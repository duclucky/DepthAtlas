//! Issuer-aware native liquidity decisions. Every plan is fixed before its evaluation frame.
use crate::{
    benchmark::RECORDING,
    decimal::*,
    fire::{ALL, Grid, N, markets},
    math::{Args, Market},
    *,
};
use serde_json::{Value as V, json};
#[path = "receipt.rs"]
pub mod receipt;
#[path = "route_replay.rs"]
mod route_replay;
#[path = "treasury.rs"]
mod treasury_report;
type Units = [usize; 9];
const METHODS: [&str; 7] = [
    "depthatlas",
    "equal",
    "tvl",
    "volume",
    "nearest",
    "buffered",
    "unfunded",
];

#[derive(Clone)]
struct Policy<'a> {
    args: Args,
    exit: i64,
    mode: &'a str,
    scope: Vec<usize>,
    priority: Option<usize>,
    mandate_reason: Option<&'a str>,
    floor: D,
}
impl<'a> Policy<'a> {
    fn parse(p: &'a V, replay: bool) -> Res<Self> {
        let mode = p["objective"].as_str().ok_or("OBJECTIVE")?;
        if !matches!(mode, "capital" | "coverage" | "robust" | "demand") {
            return Err("OBJECTIVE");
        }
        let mut basic = p.clone();
        if let Some(value) = basic
            .as_object_mut()
            .ok_or("SCOPE")?
            .remove("include_recovery")
            && (!replay || value != true || p["dataset"] != "history")
        {
            return Err("SCOPE");
        }
        if let Some(h) = basic.as_object_mut().unwrap().remove("route_horizon")
            && (!replay
                || p["dataset"] != "history"
                || (p["hours"] != 72 && !(p["hours"] == 168 && h == 24))
                || p.get("include_recovery").is_some()
                || !matches!(h.as_i64(), Some(1 | 6 | 24)))
        {
            return Err("SCOPE");
        }
        let mandate_reason = match p.get("mandate_reason") {
            None => None,
            Some(x)
                if matches!(x.as_str(), Some("issuer_launch" | "service_commitment"))
                    && p["priority_pair"] != "" =>
            {
                basic.as_object_mut().unwrap().remove("mandate_reason");
                x.as_str()
            }
            _ => return Err("MANDATE"),
        };
        let floor = if mode == "demand" {
            amount(
                &basic
                    .as_object_mut()
                    .unwrap()
                    .remove("min_turnover_pct")
                    .ok_or("TURNOVER")?,
                d(0),
                d(1000),
            )?
        } else {
            d(0)
        };
        basic["objective"] = json!(if mode == "robust" {
            "robust"
        } else {
            "capital"
        });
        let suffix = if replay { " hours observed_ms" } else { "" };
        let args = Args::parse(
            &basic,
            &format!("dataset allocator exit_pct asset_id priority_pair{suffix}"),
        )?;
        let exit = p["exit_pct"].as_i64().ok_or("EXIT")?;
        if p["allocator"] != "v2"
            || p["include_aquarius"] != false
            || !fire::EXITS.contains(&exit)
            || args.target < d(1)
            || args.target > d(5000)
        {
            return Err("SCOPE");
        }
        let priority = match p["priority_pair"].as_str() {
            Some("") => None,
            Some(k) if mode == "demand" => {
                Some(KEYS.iter().position(|&x| x == k).ok_or("PRIORITY")?)
            }
            _ => return Err("PRIORITY"),
        };
        let id = p["asset_id"].as_str().ok_or("ASSET")?;
        let links = scan::edges();
        let scope = ALL
            .into_iter()
            .filter(|&i| id == "all" || links[i].0 == id || links[i].1 == id)
            .collect::<Vec<_>>();
        if scope.is_empty() || priority.is_some_and(|x| !scope.contains(&x)) {
            return Err("ASSET");
        }
        Ok(Self {
            args,
            exit,
            mode,
            scope,
            priority,
            mandate_reason,
            floor,
        })
    }
}

#[derive(Clone, Default)]
struct Signal {
    depth: Vec<D>,
    tail: D,
    rms: D,
    volume: Option<D>,
    bars: usize,
}
fn signals(data: &V, t: usize, g: &Grid) -> [Signal; 9] {
    let mut s: [Signal; 9] = std::array::from_fn(|_| Signal::default());
    // Only adjacent, complete hourly endpoints through the decision may inform the stress.
    let frames = &arr(&data["frames"])[t.saturating_sub(6)..=t];
    for pair in frames.windows(2) {
        if pair.iter().any(V::is_null) {
            continue;
        }
        let a = markets(&pair[0]);
        let b = markets(&pair[1]);
        for i in ALL {
            let (x, y) = (a[i].pool, b[i].pool);
            let delta = (y.x * y.y / (x.x * x.y)).sqrt() - d(1);
            s[i].depth.push(delta);
        }
    }
    let v = &data["volumes"][t];
    for i in ALL {
        let m = &mut s[i];
        let n = m.depth.len();
        if n > 0 {
            m.depth.sort();
            m.rms = (m.depth.iter().map(|&x| x * x).sum::<D>() / d(n as i64)).sqrt();
            m.tail = (-m.depth[0]).max(d(0));
        }
        m.bars = v["sources"][KEYS[i]].as_array().map_or(0, Vec::len);
        if m.bars > 0 && !v["base"][KEYS[i]].is_null() {
            m.volume = Some(val(&v["base"][KEYS[i]]) * g.markets[i].base)
        }
    }
    s
}
fn shock(mut m: Market, delta: D) -> Market {
    m.pool.x = m.pool.x * (d(1) + delta);
    m.pool.y = m.pool.y * (d(1) + delta);
    m
}
pub(crate) struct Decision<'a> {
    g: Grid,
    policy: &'a Policy<'a>,
    signal: [Signal; 9],
    needs: Units,
    normal: Units,
    before: [D; 9],
}
impl<'a> Decision<'a> {
    fn risk(&self, i: usize, u: usize, stress: bool) -> D {
        let p = self.policy;
        let m = self.g.markets[i];
        let a = self.g.table[i][u];
        let base = m.loss(a, p.args.trade, p.exit, 0);
        if !stress {
            return base;
        }
        base.max(fire::loss(
            shock(m, -self.signal[i].tail),
            a,
            p.args,
            p.exit,
        ))
    }
    fn new(data: &V, t: usize, p: &'a Policy<'a>) -> Self {
        let g = Grid::new(&data["frames"][t], p.args);
        let signal = signals(data, t, &g);
        Self::from_signals(g, signal, p)
    }
    fn from_signals(g: Grid, signal: [Signal; 9], p: &'a Policy<'a>) -> Self {
        let mut z = Self {
            g,
            policy: p,
            signal,
            needs: [N + 1; 9],
            normal: [N + 1; 9],
            before: [d(0); 9],
        };
        for &i in &p.scope {
            z.before[i] = z.risk(i, 0, false);
            // Sweep rather than assuming exact monotonicity at stroop boundaries.
            for u in 0..=N {
                if z.risk(i, u, false) <= p.args.target {
                    z.normal[i] = z.normal[i].min(u);
                    if !p.args.robust || z.risk(i, u, true) <= p.args.target {
                        z.needs[i] = u;
                        break;
                    }
                }
            }
        }
        z
    }
    fn split(&self, weights: [D; 9]) -> Units {
        let mut u = [0; 9];
        let mut ids = self.policy.scope.clone();
        let total = ids.iter().map(|&i| weights[i]).sum::<D>();
        if total == d(0) {
            return u;
        }
        let exact = ALL.map(|i| {
            if ids.contains(&i) {
                weights[i] * d(N as i64) / total
            } else {
                d(0)
            }
        });
        for &i in &ids {
            u[i] = exact[i].int() as usize;
        }
        ids.sort_by_key(|&i| (d(u[i] as i64) - exact[i], KEYS[i]));
        let left = N - u.iter().sum::<usize>();
        for &i in ids.iter().take(left) {
            u[i] += 1
        }
        u
    }
    fn cheapest(&self, needs: Units) -> Units {
        let mut ids = self.policy.scope.clone();
        ids.sort_by_key(|&i| {
            (
                needs[i],
                self.g.markets[i].spend(self.g.table[i][needs[i].min(N)]),
                KEYS[i],
            )
        });
        let mut u = [0; 9];
        let mut left = N;
        for i in ids {
            if needs[i] > left {
                break;
            }
            u[i] = needs[i];
            left -= u[i]
        }
        u
    }
    fn pad(&self, mut u: Units, full: bool, stress: bool) -> Units {
        // Use spare slices on the thinnest funded margins. The buffered baseline gets at most one each.
        let start = u;
        for _ in u.iter().sum::<usize>()..N {
            let next = self
                .policy
                .scope
                .iter()
                .copied()
                .filter(|&i| u[i] > 0 && (full || u[i] == start[i]))
                .filter_map(|i| {
                    let v = self.risk(i, u[i], stress);
                    (v <= self.policy.args.target && self.risk(i, u[i] + 1, stress) < v)
                        .then_some((v, i))
                })
                .max();
            if let Some((_, i)) = next {
                u[i] += 1
            } else {
                break;
            }
        }
        u
    }
    pub(crate) fn route_units(
        &self,
        minimum: [Option<usize>; 9],
        hold: bool,
        capital: Units,
    ) -> Units {
        if hold {
            return [0; 9];
        }
        match self.policy.mode {
            "demand" => {
                let mut needs = minimum.map(|n| n.unwrap_or(N + 1));
                for &i in &self.policy.scope {
                    if needs[i] > 0 && self.policy.priority != Some(i) && self.signal[i].bars == 0 {
                        needs[i] = N + 1
                    }
                }
                self.demand_for(needs)
            }
            // Independent fallback when all external liquidity disappears.
            "robust" => self.pad(self.cheapest(self.needs), false, true),
            "coverage" => self.pad(capital, true, false),
            _ => capital,
        }
    }
    pub(crate) fn mode(&self) -> &str {
        self.policy.mode
    }
    pub(crate) fn fallback(&self, i: usize, u: usize) -> (bool, bool) {
        let nominal = self.risk(i, u, false) <= self.policy.args.target;
        let stressed = fire::loss(
            shock(self.g.markets[i], -self.signal[i].tail),
            self.g.table[i][u],
            Args {
                robust: true,
                ..self.policy.args
            },
            self.policy.exit,
        ) <= self.policy.args.target;
        (nominal, nominal && stressed)
    }
    fn demand_status(&self, i: usize) -> &'static str {
        self.status_for(i, self.needs)
    }
    fn demand(&self) -> Units {
        self.demand_for(self.needs)
    }
    fn status_for(&self, i: usize, needs: Units) -> &'static str {
        let s = &self.signal[i];
        if needs[i] > N {
            return "UNMET";
        }
        if self.policy.priority == Some(i) {
            return "PRIORITY";
        }
        if needs[i] == 0 {
            return "INTACT";
        }
        let Some(v) = s.volume else { return "MISSING" };
        if v <= d(0) || v * d(100) < self.spend(i, needs[i]) * self.policy.floor {
            return "BELOW_FLOOR";
        }
        "ELIGIBLE"
    }
    fn demand_weight(&self, i: usize, total: D, bars: D) -> D {
        let signal = &self.signal[i];
        if total <= d(0) || bars <= d(0) {
            return d(0);
        }
        let n = d(signal.bars as i64);
        let reliability = n.min(d(12)) / d(12);
        // Weights combine turnover and activity, with a discount for sparse observations.
        (d(80) * signal.volume.unwrap_or_default() / total + d(20) * n / bars) * reliability
    }
    fn demand_for(&self, needs: Units) -> Units {
        let (total, bars) = self.totals();
        let mut picked = [0; 9];
        let mut left = N;
        let mut options = vec![];
        for &i in &self.policy.scope {
            match self.status_for(i, needs) {
                "PRIORITY" => {
                    picked[i] = needs[i];
                    left -= picked[i]
                }
                "ELIGIBLE" => options.push((i, self.demand_weight(i, total, bars))),
                _ => (),
            }
        }
        // Exact binary knapsack over at most nine markets. Pay only the first passing cost.
        let mut best = (d(0), left);
        let mut result = picked;
        for mask in 1..(1usize << options.len()) {
            let mut value = d(0);
            let mut units = picked;
            let mut used = 0;
            for (j, &(i, w)) in options.iter().enumerate() {
                if mask & (1 << j) != 0 {
                    value = value + w;
                    units[i] = needs[i];
                    used += units[i];
                }
            }
            if used <= left && (value, left - used) > best {
                best = (value, left - used);
                result = units
            }
        }
        result
    }
    fn totals(&self) -> (D, D) {
        let ids = &self.policy.scope;
        (
            ids.iter().filter_map(|&i| self.signal[i].volume).sum(),
            ids.iter().map(|&i| d(self.signal[i].bars as i64)).sum(),
        )
    }
    fn demand_metrics(&self, rows: &[V]) -> V {
        let mut covered = d(0);
        let mut total = d(0);
        let mut available = 0;
        let mut risk = d(0);
        for (&i, row) in self.policy.scope.iter().zip(rows) {
            let passes = row["met"] == true;
            if !passes {
                risk = risk + val(&row["spent_usdc"])
            }
            if let Some(v) = self.signal[i].volume {
                available += 1;
                total = total + v;
                if passes {
                    covered = covered + v
                }
            }
        }
        json!({"markets_observed":available,"observed_usdc":total.fixed(),"covered_usdc":covered.fixed(),
 "volume_coverage_pct":if available==rows.len(){percentage(covered,total)}else{None},
 "off_target_capital_usdc":risk.fixed()})
    }
    fn plans(&self) -> [Option<Units>; 7] {
        let ids = &self.policy.scope;
        let mut failing = ids
            .iter()
            .copied()
            .filter(|&i| self.before[i] > self.policy.args.target)
            .collect::<Vec<_>>();
        failing.sort_by_key(|&i| (self.before[i], KEYS[i]));
        failing.truncate(3);
        let flat = |id: bool| if id { d(1) } else { d(0) };
        let capital = self.cheapest(self.normal);
        let selected = match self.policy.mode {
            "robust" => self.pad(self.cheapest(self.needs), false, true),
            "coverage" => self.pad(capital, true, false),
            "demand" => self.demand(),
            _ => capital,
        };
        let volume = ids.iter().all(|&i| self.signal[i].volume.is_some())
            && ids
                .iter()
                .any(|&i| self.signal[i].volume.unwrap_or_default() > d(0));
        [
            Some(selected),
            Some(self.split([d(1); 9])),
            Some(self.split(self.g.markets.map(|m| m.tvl()))),
            volume.then(|| self.split(ALL.map(|i| self.signal[i].volume.unwrap_or_default()))),
            Some(self.split(ALL.map(|i| flat(failing.contains(&i))))),
            Some(self.pad(capital, false, false)),
            Some([0; 9]),
        ]
    }
    fn spend(&self, i: usize, u: usize) -> D {
        self.g.markets[i].spend(self.g.table[i][u])
    }
    fn frontier(&self) -> V {
        let mut sorted = self.policy.scope.clone();
        sorted.sort_by_key(|&i| (self.needs[i], self.spend(i, self.needs[i].min(N)), KEYS[i]));
        let mut n = 0;
        let mut covered = 0;
        let mut steps = vec![];
        let mut cost = d(0);
        for i in sorted {
            let need = self.needs[i];
            if n + need > N {
                break;
            }
            if need > 0 {
                steps.push(json!({"units":n,"covered":covered,"spent_usdc":cost.fixed()}))
            }
            cost = cost + self.spend(i, need);
            n += need;
            covered += 1;
        }
        steps.push(json!({"units":n,"covered":covered,"spent_usdc":cost.fixed()}));
        json!(steps)
    }
    fn preview(&self, frame: &V) -> V {
        let p = self.policy;
        let plans = self.plans();
        let u = plans[0].unwrap();
        let eq = plans[1].unwrap();
        let mut spent = d(0);
        let mut rows = vec![];
        let mut covered = 0;
        let (total, bars) = self.totals();
        let mut risk_capital = d(0);
        let mut equal_spend = d(0);
        let mut idle_rows = Vec::new();
        let (mut probe, mut idle_cost) = (d(0), d(0));
        let mut before = 0;
        let mut equal = 0;
        for &i in &p.scope {
            let m = self.g.markets[i];
            let a = self.g.table[i][u[i]];
            let original = self.risk(i, 0, p.args.robust);
            let after = self.risk(i, u[i], p.args.robust);
            let equal_cost = self.risk(i, eq[i], p.args.robust);
            let pass = after <= p.args.target;
            let prior = impact::quote_cost(m, Default::default(), p.args.trade, p.exit);
            let next = impact::quote_cost(m, a, p.args.trade, p.exit);
            idle_cost = idle_cost + prior;
            probe = probe + next;
            equal_spend = equal_spend + self.spend(i, eq[i]);
            idle_rows.push(json!({"met":original<=p.args.target,"spent_usdc":"0"}));
            before += usize::from(original <= p.args.target);
            covered += usize::from(pass);
            equal += usize::from(equal_cost <= p.args.target);
            let state = if pass && u[i] == 0 {
                "INTACT"
            } else if pass {
                "RESTORED"
            } else if self.needs[i] > N {
                "UNMET"
            } else {
                "DEFERRED"
            };
            let s = &self.signal[i];
            let cost = self.spend(i, u[i]);
            spent = spent + cost;
            let misses = s
                .depth
                .iter()
                .filter(|&&v| shock(m, v).loss(a, p.args.trade, p.exit, 0) > p.args.target)
                .count();
            let needed = self.needs[i];
            if misses > 0 {
                risk_capital = risk_capital + cost
            }
            let gain = if cost > d(0) {
                Some(((original - after) * d(1000) / cost).text())
            } else {
                None
            };
            rows.push(json!({"pair_id":KEYS[i],"pool_id":frame["markets"][KEYS[i]]["pools"][0]["id"],"units":u[i],"required_units":(needed<=N).then_some(needed),
 "state":state,"spent_usdc":cost.fixed(),"base":a.x.fixed(),"quote":a.quote.fixed(),"before_bps":original.bps(),"after_bps":after.bps(),"equal_bps":equal_cost.bps(),
 "met":pass,"probe_savings_usdc":(prior-next).text(),"volume_usdc":s.volume.map(D::text),"bars":s.bars,"demand_status":self.demand_status(i),
 "demand_weight":self.demand_weight(i,total,bars).text(),"turnover_pct":s.volume.and_then(|v|if needed<=N{percentage(v,self.spend(i,needed))}else{None}),
 "nominal_bps":self.risk(i,u[i],false).bps(),"buffer_units":u[i].saturating_sub(needed),"rms_depth_pct":(s.rms*d(100)).text(),
 "tail_drop_pct":(s.tail*d(100)).text(),"shock_samples":s.depth.len(),"shock_misses":misses,"gain_bps_per_1000":gain}));
        }
        assert!(spent <= p.args.budget);
        let mut result = self.demand_metrics(&rows);
        let base = json!({"rows":rows,"units":u.iter().sum::<usize>(),"exit_pct":p.exit,"spent_usdc":spent.fixed(),"remaining_usdc":(p.args.budget-spent).fixed(),
 "covered":covered,"before":before,"equal":equal,"frontier":self.frontier(),"utilization_pct":percentage(spent,p.args.budget),
 "cost_per_recovery":(covered>before).then(||(spent/d((covered-before) as i64)).fixed()),"shock_exposed_usdc":(!self.signal[p.scope[0]].depth.is_empty()).then(||risk_capital.fixed())});
        result
            .as_object_mut()
            .unwrap()
            .extend(base.as_object().unwrap().clone());
        result["probe_cost_usdc"] = probe.text().into();
        let mut idle = self.demand_metrics(&idle_rows);
        idle["covered"] = before.into();
        idle["probe_cost_usdc"] = idle_cost.text().into();
        let mut effect = impact::Comparison::default();
        effect.observe(&result, &idle, &json!({"spent_usdc":equal_spend.fixed()}));
        result["impact"] = effect.report();
        result["unfunded"] = idle;
        result
    }
}

fn window(data: &V, t: usize, p: &Policy) -> V {
    let entry = &data["frames"][t];
    let later = &data["frames"][t + 1];
    let vol = &data["volumes"][t];
    let z = Decision::new(data, t, p);
    let plans = z.plans();
    let future = markets(later);
    let mut results = json!({});
    for (name, units) in METHODS.iter().zip(plans) {
        let Some(u) = units else { continue };
        let mut probe = d(0);
        let mut covered = 0;
        let mut spent = d(0);
        let mut rows = vec![];
        for &i in &p.scope {
            let a = z.g.table[i][u[i]];
            let cost = z.spend(i, u[i]);
            spent = spent + cost;
            let carried = future[i].carry(z.g.markets[i], a);
            let loss = future[i].loss(carried, p.args.trade, p.exit, 0);
            probe = probe + impact::quote_cost(future[i], carried, p.args.trade, p.exit);
            let met = loss <= p.args.target;
            covered += usize::from(met);
            rows.push(json!({"pair_id":KEYS[i],"units":u[i],"spent_usdc":cost.fixed(),"loss_bps":loss.bps(),"met":met}));
        }
        assert!(spent <= p.args.budget);
        let mut result = z.demand_metrics(&rows);
        result["probe_cost_usdc"] = probe.text().into();
        result["covered"] = covered.into();
        result["spent_usdc"] = spent.fixed().into();
        result["rows"] = V::Array(rows);
        results[*name] = result;
    }
    json!({"entry":entry["proof"]["observed_ms"],"decision":vol["decision"],"demand":p.scope.iter().map(|&i|json!({"pair_id":KEYS[i],"bars":z.signal[i].bars,"volume_usdc":z.signal[i].volume.map(D::text),"status":z.demand_status(i),"tail_drop_pct":(z.signal[i].tail*d(100)).text(),"shock_samples":z.signal[i].depth.len()})).collect::<Vec<_>>(),"exit":later["proof"]["observed_ms"],"results":results})
}
fn percentage(a: D, b: D) -> Option<String> {
    (b > d(0)).then(|| (d(100) * a / b).text())
}
fn summary(w: &[V], size: usize) -> V {
    let rows = METHODS.map(|name| {
        let (mut total,mut covered,mut at_risk,mut spent)=(d(0),d(0),d(0),d(0));
        let (mut n,mut wins,mut ties,mut passes,mut matched,mut weighted_hours)=(0,0,0,0,0,0);
        let mut effect=impact::Comparison::default();
        for v in w {
            let x=&v["results"][name];
            if x.is_null(){continue}
            effect.observe(x,&v["results"]["unfunded"],&v["results"]["equal"]);
            let a=v["results"]["depthatlas"]["covered"].as_i64().unwrap();
            let b=x["covered"].as_i64().unwrap();
            n+=1;
            passes+=b;
            matched+=a;
            spent=spent+val(&x["spent_usdc"]);
            if !x["volume_coverage_pct"].is_null(){
                weighted_hours+=1;
                total=total+val(&x["observed_usdc"]);
                covered=covered+val(&x["covered_usdc"]);
            }
            at_risk=at_risk+val(&x["off_target_capital_usdc"]);
            if a>b{wins+=1}else if a==b{ties+=1}
        }
        let denominator=d(n*size as i64);
        json!({
            "method":name,"impact":effect.report(),"windows":n,"passed":passes,"matched":matched,
            "pass_pct":percentage(d(passes),denominator),"matched_pct":percentage(d(matched),denominator),
            "volume_coverage_pct":percentage(covered,total),"volume_hours":weighted_hours,
            "mean_off_target_usdc":(n>0).then(||(at_risk/d(n)).text()),
            "wins":wins,"ties":ties,"losses":n-wins-ties,
            "mean_spend_usdc":(n>0).then(||(spent/d(n)).text())
        })
    });
    json!(rows)
}

// Reprice each policy under the same two tests so that unlike pass criteria
// never appear in a single comparison column.
fn network(z: &Decision) -> Option<D> {
    z.signal.iter().try_fold(d(0), |s, m| Some(s + m.volume?))
}
fn treasury(data: &V, t: usize, p: &Policy, plan: &V, venue: &V) -> V {
    let frame = &data["frames"][t];
    let strategies=["capital","coverage","robust","demand"].map(|mode|{
     let scenario=Policy{args:Args{robust:mode=="robust",..p.args},mode,scope:p.scope.clone(),
         exit:p.exit,mandate_reason:p.mandate_reason,priority:if mode=="demand"{p.priority}else{None},
         floor:if p.mode=="demand"{p.floor}else{d(1)}};
     let z=Decision::new(data,t,&scenario);
     let u=z.plans()[0].unwrap();
     let mut spent=d(0);
     let mut nominal=0;
     let mut stressed=0;
     let mut rows=vec![];
     for &i in &p.scope{
        let amount=z.spend(i,u[i]);
        let v=z.risk(i,u[i],false);
        let stress=fire::loss(shock(z.g.markets[i],-z.signal[i].tail),z.g.table[i][u[i]],
          Args{robust:true,..p.args},p.exit).max(v);
        spent=spent+amount;
        nominal+=usize::from(v<=p.args.target);
        stressed+=usize::from(stress<=p.args.target);
        rows.push(json!({"pair_id":KEYS[i],"spent_usdc":amount.fixed(),"met":v<=p.args.target,"stress_met":stress<=p.args.target}));
     }
     let fractions=z.demand_metrics(&rows);
     json!({"objective":mode,"spent_usdc":spent.fixed(),"nominal":nominal,"stressed":stressed,
        "volume_coverage_pct":fractions["volume_coverage_pct"],"rows":rows})
 });
    let prev = t
        .checked_sub(1)
        .map(|i| &data["frames"][i])
        .filter(|v| !v.is_null());
    let mut alerts = 0;
    let rows = p
        .scope
        .iter()
        .enumerate()
        .map(|(idx, &i)| {
            let k = KEYS[i];
            let r = &plan["rows"][idx];
            let route = &venue["rows"][idx];
            let m = Market::read(&frame["markets"][k]);
            let now = m.loss(Default::default(), p.args.trade, p.exit, 0);
            let changes = prev.map(|f| {
                let was = Market::read(&f["markets"][k]);
                let old = was.loss(Default::default(), p.args.trade, p.exit, 0);
                let change =
                    ((m.pool.x * m.pool.y / (was.pool.x * was.pool.y)).sqrt() - d(1)) * d(100);
                (
                    change,
                    now - old,
                    old <= p.args.target && now > p.args.target,
                )
            });
            let warning = match changes {
                None => "NO_PRIOR",
                Some((_, _, true)) => "NEW_BREACH",
                Some((x, _, _)) if x <= d(-5) => "DEPTH_DROP",
                Some((_, x, _)) if x >= d(10) => "COST_UP",
                _ => "STABLE",
            };
            if !matches!(warning, "STABLE" | "NO_PRIOR") {
                alerts += 1
            }
            let action = if route["review_deposit"] == true {
                "CHECK_VENUE"
            } else if r["state"] == "INTACT" {
                "HOLD"
            } else if r["state"] == "RESTORED" {
                "FUND"
            } else if route["met_without_deposit"] == true && now > p.args.target {
                "CHECK_VENUE"
            } else if r["state"] == "UNMET" {
                "REVIEW_LIMIT"
            } else if p.mode == "demand"
                && matches!(r["demand_status"].as_str(), Some("BELOW_FLOOR" | "MISSING"))
            {
                "CHECK_DEMAND"
            } else {
                "DEFER"
            };
            json!({"pair_id":k,"action":action,"warning":warning,"spent_usdc":r["spent_usdc"],
       "depth_change_pct":changes.map(|x|x.0.text()),"cost_change_bps":changes.map(|x|x.1.text())})
        })
        .collect::<Vec<_>>();
    json!({"strategies":strategies,"prior_ms":prev.map(|f|&f["proof"]["observed_ms"]),"alerts":alerts,"rows":rows,
    "demand_floor_pct":if p.mode=="demand"{p.floor.text()}else{"1".to_string()},"priority":p.priority.map(|i|KEYS[i])})
}

fn compute(p: &V, policy: &Policy, data: &V, at: i64, hours: usize, replay: bool) -> Res<V> {
    let frames = arr(&data["frames"]);
    let volumes = arr(&data["volumes"]);
    let last = frames.len().checked_sub(1).ok_or("FEED")?;
    let warmup = if p["dataset"] == "history" { 6 } else { 0 };
    let daily = data["daily_end"].as_i64();
    if volumes.len() != frames.len()
        || last != hours + warmup
        || (daily.is_none() && frames[last].is_null())
    {
        return Err("FEED");
    }
    let end = if daily.is_some() {
        &data["current_proof"]
    } else {
        &frames[last]["proof"]
    };
    if replay && p["observed_ms"] != end["observed_ms"] {
        return Err("FEED");
    }
    let mut windows = vec![];
    for (t, f) in frames.iter().enumerate() {
        if f.is_null() {
            continue;
        }
        if p["include_recovery"] == true && replay {
            recovery::validate(f, at)?;
        } else {
            feed::validate(f, at)?;
        }
        let decision = volumes[t]["decision"].as_i64().ok_or("FEED")?;
        let time = f["proof"]["observed_ms"].as_i64().ok_or("FEED")?;
        let slot = f["proof"]["started_ms"].as_i64().ok_or("FEED")? / 300000;
        if decision < time
            || decision > at
            || slot + 12 * (last - t) as i64
                != daily.unwrap_or(end["started_ms"].as_i64().ok_or("FEED")?) / 300000
        {
            return Err("FEED");
        }
        if t > 0 && !frames[t - 1].is_null() {
            if volumes[t - 1]["decision"].as_i64().ok_or("FEED")?
                >= f["proof"]["started_ms"].as_i64().ok_or("FEED")?
            {
                return Err("FEED");
            }
            if replay && t > warmup {
                if p.get("route_horizon").is_none() {
                    windows.push(window(data, t - 1, policy))
                }
            }
        }
    }
    let n = policy.scope.len();
    let mut body = json!({"scope":"NATIVE_ONLY","method":"ALLOCATION_V2","frame":end,"budget_slices":N,"pairs":policy.scope.iter().map(|&i|KEYS[i]).collect::<Vec<_>>(),
 "replay":if p["dataset"]=="history"{"RECORDED"}else{"ARCHIVED"}});
    if let Some(h) = p["route_horizon"].as_u64() {
        body["scope"] = "MULTI_VENUE".into();
        body["route_replay"] = route_replay::cached(data, policy, h as usize, p);
    } else if replay {
        body["warmup_hours"] = warmup.into();
        body["summary"] = summary(&windows, n);
        body["requested_hours"] = hours.into();
        body["eligible_hours"] = windows.len().into();
        body["missed_hours"] = (hours - windows.len()).into();
        body["anchors"] = json!(frames.iter().map(|f| &f["proof"]).collect::<Vec<_>>());
        if p["include_recovery"] == true {
            let count = frames[warmup..]
                .windows(2)
                .filter(|w| {
                    w.iter().all(|f| !f.is_null())
                        && w.iter().any(|f| f["proof"]["retrospective"] == true)
                })
                .count();
            body["recovery"] = data["recovery"].clone();
            body["recovery"]["reconstructed_hours"] = json!(count);
            body["replay"] = "RETROSPECTIVE".into();
        }
        body["windows"] = V::Array(windows);
    } else {
        let z = Decision::new(data, last, policy);
        body["plan"] = z.preview(&frames[last]);
        body["venue_review"] = venues::compare(
            &frames[last],
            &body["plan"],
            policy.args,
            policy.exit,
            p["dataset"] == "history",
            &z,
        );
        body["proposal"] = treasury_report::report(
            &body["plan"],
            &body["venue_review"],
            policy,
            network(&z),
            &volumes[last],
        );
        body["treasury"] = treasury(data, last, policy, &body["plan"], &body["venue_review"]);
        body["build"] = BUILD.into();
        body["rows"] = json!(ALL.map(|i| {
            let k = KEYS[i];
            let m = &frames[last]["markets"][k];
            json!({"pair_id":k,"base":m["base"],"quote":m["quote"],"excluded":m["excluded"]})
        }));
        body["liquidity_map"] = json!({"nodes":arr(&scan::GRAPH["nodes"]).iter().map(|x|json!({"asset":x["asset"],"id":x["id"],"pairs":x["pairs"]})).collect::<Vec<_>>(),
 "edges":scan::edges().into_iter().enumerate().map(|(i,(a,b))|json!({"a":a,"b":b,"pair_id":KEYS[i]})).collect::<Vec<_>>()});
        body["coverage"] = json!({"mode":body["replay"]});
    }
    let mut r = report_at(
        &json!(at),
        if replay { "PERFORMANCE" } else { "ALLOCATION" },
        p,
        body,
    );
    let obj = r.as_object_mut().unwrap();
    obj.remove("step_pct");
    obj.remove("report_id");
    Ok(seal(r))
}
// Reuse only validated raw inputs for one slot and horizon. Never cache a user's policy.
pub(crate) fn inputs(h: usize) -> Res<std::sync::Arc<V>> {
    use std::sync::{Arc, Mutex};
    static INPUT: Mutex<Option<(usize, Arc<V>)>> = Mutex::new(None);
    let status = feed::read("status", "native", 1)?;
    if status["ready"] != true {
        return Err("FEED");
    }
    if let Some((hours, data)) = INPUT.lock().map_err(|_| "CACHE")?.as_ref()
        && *hours == h
        && data["slot"] == status["slot"]
    {
        return Ok(Arc::clone(data));
    }
    let data = Arc::new(feed::read("allocation", "native", h as i64 / 24)?);
    if data["slot"] != status["slot"] {
        return Err("FEED");
    }
    feed::recorded(&data)?;
    *INPUT.lock().map_err(|_| "CACHE")? = Some((h, Arc::clone(&data)));
    Ok(data)
}

pub fn run(p: &V, replay: bool, hosted: bool) -> Res<V> {
    let policy = Policy::parse(p, replay)?;
    let h = if replay {
        p["hours"].as_u64().ok_or("HOURS")? as usize
    } else if p["dataset"] == "history" {
        24
    } else {
        12
    };
    if p["dataset"] == "bundle" && h == 12 {
        let r = compute(
            p,
            &policy,
            &RECORDING,
            RECORDING["at"].as_i64().unwrap(),
            h,
            replay,
        )?;
        return Ok(if replay {
            r
        } else {
            issue(r, RECORDING["at"].as_i64().unwrap(), true)
        });
    }
    if !hosted || p["dataset"] != "history" || !matches!(h, 24 | 72 | 168) {
        return Err("SCOPE");
    }
    let daily = h == 168 && p["route_horizon"] == 24;
    let data = if daily {
        std::sync::Arc::new(feed::read("daily", "native", 7)?)
    } else {
        inputs(h)?
    };
    let f = feed::recorded(&data)?;
    if f.last["proof"]
        != (if daily {
            &f.anchors["current_proof"]
        } else {
            &f.anchors["frames"][h + 6]["proof"]
        })
        .clone()
    {
        return Err("FEED");
    }
    let recovered = if replay && p["include_recovery"] == true {
        Some(recovery::replay(&data)?)
    } else {
        None
    };
    let result = compute(
        p,
        &policy,
        recovered.as_ref().unwrap_or(f.anchors),
        f.at.as_i64().ok_or("FEED")?,
        h,
        replay,
    )?;
    feed::fresh(&data, feed::now())?;
    let status = feed::read("status", "native", 1)?;
    if status["ready"] != true || status["slot"] != data["slot"] {
        return Err("FEED");
    }
    if replay {
        Ok(result)
    } else {
        Ok(issue(result, feed::now(), false))
    }
}

fn issue(mut r: V, now: i64, archive: bool) -> V {
    let ready = r["venue_review"]["ready"] == true;
    let q = &mut r["proposal"];
    let expired = q["recheck_at_ms"].as_i64().is_none_or(|ms| now >= ms);
    let state = if archive {
        "ARCHIVED"
    } else if expired {
        "EXPIRED"
    } else if !ready {
        "PENDING"
    } else {
        "CURRENT"
    };
    if expired && !archive && q["reason"] != "RISK_HOLD" {
        q["decision"] = "DEFER".into();
        q["reason"] = "RECHECK_DUE".into();
    }
    q["lifecycle"] = json!({"state":state,"checked_ms":now,"current":state=="CURRENT"});
    r.as_object_mut().unwrap().remove("report_id");
    seal(r)
}

#[test]
fn recheck_is_exclusive_even_when_context_is_late() {
    let mut r = json!({"venue_review":{"ready":true},"proposal":{"recheck_at_ms":300000,"decision":"FUND","reason":"LAUNCH_PRIORITY"}});
    assert_eq!(
        issue(r.clone(), 299999, false)["proposal"]["lifecycle"]["current"],
        true
    );
    for now in [300000, 300001] {
        let out = issue(r.clone(), now, false);
        assert_eq!(out["proposal"]["decision"], "DEFER");
        assert_eq!(out["proposal"]["reason"], "RECHECK_DUE");
    }
    assert_eq!(
        issue(r.clone(), 1, true)["proposal"]["lifecycle"]["state"],
        "ARCHIVED"
    );
    r["venue_review"]["ready"] = false.into();
    assert_eq!(
        issue(r.clone(), 299999, false)["proposal"]["lifecycle"]["state"],
        "PENDING"
    );
    r["proposal"]["reason"] = "RISK_HOLD".into();
    r["proposal"]["decision"] = "WITHHOLD".into();
    assert_eq!(issue(r, 300000, false)["proposal"]["decision"], "WITHHOLD");
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> V {
        json!({"dataset":"bundle","budget_usdc":"100000","trade_usdc":"100","target_bps":"100","include_aquarius":false,"objective":"robust","exit_pct":50,"asset_id":"all","priority_pair":"","allocator":"v2","hours":12,"observed_ms":RECORDING["frames"][12]["proof"]["observed_ms"]})
    }
    #[test]
    fn route_replay_requires_observed_endpoints() {
        let mut p = sample();
        p["route_horizon"] = 1.into();
        assert!(Policy::parse(&p, true).is_err());
        p["dataset"] = "history".into();
        p["hours"] = 72.into();
        assert!(Policy::parse(&p, true).is_ok());
        p["route_horizon"] = 3.into();
        assert!(Policy::parse(&p, true).is_err());
        p["hours"] = 168.into();
        p["route_horizon"] = 6.into();
        assert!(Policy::parse(&p, true).is_err());
        p["route_horizon"] = 24.into();
        assert!(Policy::parse(&p, true).is_ok());
        p["include_recovery"] = true.into();
        assert!(Policy::parse(&p, true).is_err());
    }
    #[test]
    fn routes_obey_issuer_demand_stress_and_hold() {
        for mode in ["capital", "demand", "robust", "coverage"] {
            let mut p = sample();
            p["objective"] = mode.into();
            if mode == "demand" {
                p["min_turnover_pct"] = "1000".into();
            }
            let policy = Policy::parse(&p, true).unwrap();
            let z = Decision::new(&RECORDING, 12, &policy);
            let mut u = [0; 9];
            u[0] = 5;
            assert_eq!(z.route_units([Some(5); 9], true, u), [0; 9]);
            let chosen = z.route_units([Some(5); 9], false, u);
            assert!(chosen.iter().sum::<usize>() <= 90);
            if mode == "robust" {
                for i in ALL {
                    if chosen[i] > 0 {
                        assert!(z.fallback(i, chosen[i]).1)
                    }
                }
            }
            if mode == "demand" {
                for i in ALL {
                    if chosen[i] > 0 {
                        assert!(z.signal[i].volume.unwrap() >= z.spend(i, chosen[i]) * d(10))
                    }
                }
            }
        }
    }
    #[test]
    fn treasury_warns_only_from_adjacent_data() {
        let p = sample();
        let policy = Policy::parse(&p, true).unwrap();
        let mut data = RECORDING.clone();
        let plan = Decision::new(&data, 12, &policy).preview(&data["frames"][12]);
        let mut venue = venues::compare(
            &data["frames"][12],
            &plan,
            policy.args,
            policy.exit,
            false,
            &Decision::new(&data, 12, &policy),
        );
        let k = KEYS[0];
        for field in ["x", "y"] {
            data["frames"][11]["markets"][k]["pools"][0][field] =
                (val(&data["frames"][12]["markets"][k]["pools"][0][field]) * d(2))
                    .text()
                    .into();
        }
        venue["rows"][0]["review_deposit"] = true.into();
        let check = treasury(&data, 12, &policy, &plan, &venue);
        assert_eq!(check["rows"][0]["warning"], "DEPTH_DROP");
        assert_eq!(check["rows"][0]["action"], "CHECK_VENUE");
        data["frames"][11] = V::Null;
        let missing = treasury(&data, 12, &policy, &plan, &venue);
        assert_eq!(missing["alerts"], 0);
        assert_eq!(missing["rows"][0]["warning"], "NO_PRIOR");
        assert!(missing["rows"][0]["cost_change_bps"].is_null())
    }
    #[test]
    fn gaps_and_no_future_signals() {
        let p = sample();
        let policy = Policy::parse(&p, true).unwrap();
        let mut data = RECORDING.clone();
        data["frames"][5] = V::Null;
        let at = data["at"].as_i64().unwrap();
        let r = compute(&p, &policy, &data, at, 12, true).unwrap();
        assert_eq!(r["eligible_hours"], 10);
        assert_eq!(r["windows"][4]["demand"][0]["shock_samples"], 4);
        let original = window(&data, 7, &policy);
        data["frames"][8]["markets"]["sslx-usdc"]["pools"][0]["x"] = "50000000".into();
        data["volumes"][8]["base"]["sslx-usdc"] = "500000".into();
        let changed = window(&data, 7, &policy);
        assert_eq!(original["demand"], changed["demand"]);
        for method in METHODS {
            let units = |x: &V| {
                x["results"][method]["rows"]
                    .as_array()
                    .map(|a| a.iter().map(|y| y["units"].clone()).collect::<Vec<_>>())
            };
            assert_eq!(units(&original), units(&changed))
        }
        data["volumes"][7]["decision"] = data["frames"][8]["proof"]["started_ms"].clone();
        assert!(compute(&p, &policy, &data, at, 12, true).is_err());
    }
    #[test]
    fn frozen_issuer_warmup_and_backtest() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../.quotehive/mainnet-readonly/benchmark-1305ccacce49.sqlite3");
        if !path.exists() {
            eprintln!("External recorder fixture missing");
            return;
        }
        let at = 1797544529642;
        let v = history::read(&path, "allocation", "native", 1, at).unwrap();
        let mut p = sample();
        p["dataset"] = "history".into();
        p["hours"] = 24.into();
        p["asset_id"] = json!(scan::edges()[1].1);
        let policy = Policy::parse(&p, true).unwrap();
        assert_eq!(v["frames"][1]["proof"], v["anchors"]["frames"][30]["proof"]);
        let r = compute(&p, &policy, &v["anchors"], at, 24, true).unwrap();
        assert_eq!(r["warmup_hours"], 6);
        assert_eq!(r["pairs"].as_array().unwrap().len(), 4);
        assert!(r["eligible_hours"].as_i64().unwrap() >= 12);
        assert_eq!(
            r["windows"].as_array().unwrap().last().unwrap()["exit"],
            p["observed_ms"]
        );
    }
}
