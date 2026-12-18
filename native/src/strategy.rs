use crate::{decimal::*, math::*, *};
use serde_json::{Value as V, json};
use std::collections::BTreeMap;

pub fn integer(x: &V, min: i64, max: i64) -> Res<i64> {
    x.as_i64()
        .filter(|x| *x >= min && *x <= max)
        .ok_or("INTEGER")
}
pub fn frames(p: &V) -> &'static Vec<V> {
    arr(&DATA[if p["include_aquarius"] == true {
        "aquarius"
    } else {
        "frames"
    }])
}
pub fn describe(k: &str, m: &V) -> V {
    json!({"pair_id":k,"base":m["base"],"quote":m["quote"],"excluded":m["excluded"],"reference":m["reference"],"base_usdc":m["base_usdc"],"quote_usdc":m["quote_usdc"]})
}
pub fn growth(a: &V, b: &V) -> String {
    let v = |m: &V| {
        let p = Market::read(m).pool;
        (p.x * p.y).sqrt() / val(&m["shares"])
    };
    ((v(b) / v(a) - d(1)) * d(10000)).text()
}
pub fn il(r: D) -> D {
    (d(2) * r.sqrt() / (d(1) + r) - d(1)) * d(100)
}
pub fn lp(p: &V, feed: &feed::Source) -> Res<V> {
    fields(
        p,
        "dataset pair_id position_usdc pool_volume_usdc cost_usdc",
    )?;
    let k = p["pair_id"]
        .as_str()
        .filter(|k| KEYS.contains(k))
        .ok_or("PAIR")?;
    if p["dataset"] != feed.dataset {
        return Err("SCOPE");
    }
    let cap = amount(&p["position_usdc"], d(1), d(1000000000))?;
    let fee_cost = amount(&p["cost_usdc"], d(0), d(1000000000))?;
    let old = feed.first;
    let new = feed.last;
    let a = &old["markets"][k];
    let b = &new["markets"][k];
    let m = Market::read(b);
    let from = Market::read(a);
    let frac = cap / (m.tvl() + cap);
    let rate = frac * m.pool.fee / d(10000);
    let fees = if p["pool_volume_usdc"].is_null() {
        None
    } else {
        Some(amount(&p["pool_volume_usdc"], d(0), d(100000000000))? * rate)
    };
    let stress=[-30,-20,-10,-5,5,10,20,30].map(|pct|{
 let r=d(100+pct)/d(100);let hold=cap*(d(1)+r)/d(2);let lp=cap*r.sqrt();let gap=hold-lp+fee_cost;
 json!({"shock_pct":pct,"hold_usdc":hold.text(),"lp_usdc":lp.text(),"il_pct":il(r).text(),"required_fees_usdc":gap.text(),
 "net_vs_hold_usdc":fees.map(|x|(x-gap).text()),"break_even_volume_usdc":(gap/rate).bps()})
 });
    let hold = cap * (from.pool.x * m.base + from.pool.y * m.quote) / from.tvl();
    let end = cap * val(&a["shares"]) * m.tvl() / from.tvl() / val(&b["shares"]);
    Ok(report_at(
        feed.at,
        "LP_RISK",
        p,
        json!({"pair_id":k,"base":b["base"],"quote":b["quote"],"pool_id":b["pools"][0]["id"],
 "account":null,"earned_fees_usdc":null,"coverage":feed.coverage,"entry":old["proof"],"exit":new["proof"],
 "scope":"NATIVE_ONLY","confidence":"LIMITED","state":"SCENARIO","position_usdc":cap.text(),"fraction_pct":(frac*d(100)).text(),
 "fee_bps":m.pool.fee.text(),"base_quantity":(m.pool.x*cap/m.tvl()).text(),"quote_quantity":(m.pool.y*cap/m.tvl()).text(),
 "scenario_fees_usdc":fees.map(D::text),"stress":stress,"comparison":{"entry_value_usdc":cap.text(),"observed_share_value_usdc":end.text(),
 "hold_usdc":hold.text(),"delta_usdc":(end-hold).text(),"vs_hold_pct":((end/hold-d(1))*d(100)).text(),
 "il_pct":il(m.price/from.price).text(),"invariant_per_share_change_bps":growth(a,b),"method":"NORMALIZED_SHARE_REPLAY"}}),
    ))
}
#[derive(Clone)]
pub struct Basket<'a> {
    pub data: &'a V,
    pub market: Market,
    pub pools: Vec<Pool>,
}
impl<'a> Basket<'a> {
    pub fn new(data: &'a V) -> Self {
        Self {
            data,
            market: Market::read(data),
            pools: arr(&data["pools"]).iter().map(Pool::read).collect(),
        }
    }
    pub fn fund(&self, budget: D, weights: &[i64], denom: i64) -> Vec<Add> {
        let m = self.market;
        self.pools
            .iter()
            .zip(weights)
            .map(|(&p, &u)| p.fund(budget * d(u) / d(denom) / m.quote, m.base / m.quote))
            .collect()
    }
    pub fn manual(&self, budget: D, native: i64) -> Vec<Add> {
        let n = self.pools.len();
        if n == 1 {
            return self.fund(budget, &[1], 1);
        }
        let mut w = vec![100 - native; n];
        w[0] = native * (n as i64 - 1);
        self.fund(budget, &w, 100 * (n as i64 - 1))
    }
    pub fn spend(&self, adds: &[Add]) -> D {
        adds.iter().map(|&a| self.market.spend(a)).sum()
    }
    pub fn rows(&self, adds: &[Add]) -> Vec<V> {
        adds.iter().enumerate().map(|(i,&a)|{
 let p=&self.data["pools"][i];
 json!({"id":p["id"],"venue":p["venue"],"base":a.x.fixed(),"quote":a.quote.fixed(),"usdc":self.market.spend(a).fixed()})
 }).collect()
    }
    pub fn carry(&self, entry: &Basket, adds: &[Add]) -> Vec<Add> {
        assert_eq!(self.pools.len(), entry.pools.len());
        self.pools
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let j = arr(&entry.data["pools"])
                    .iter()
                    .position(|o| o["id"] == self.data["pools"][i]["id"])
                    .unwrap();
                let old = entry.pools[j];
                let f = (p.y * old.x / (p.x * old.y)).sqrt();
                let a = adds[j];
                Add {
                    x: a.x / f,
                    y: a.y * f,
                    ..a
                }
            })
            .collect()
    }
    pub fn risk(&self, adds: &[Add], t: Args) -> (D, D) {
        let mut spot = d(0);
        let mut max = d(0);
        for &(left, price) in &[
            (100, 100),
            (75, 100),
            (100, 80),
            (100, 120),
            (75, 80),
            (75, 120),
        ][..if t.robust { 6 } else { 4 }]
        {
            let shock = d(price) / d(100);
            let pools = self
                .pools
                .iter()
                .zip(adds)
                .map(|(&p, &a)| p.change(a, d(left) / d(100), shock))
                .collect::<Vec<_>>();
            let r = cost(
                &pools,
                self.market.price * shock,
                t.trade / self.market.quote,
            )
            .0;
            if left == 100 && price == 100 {
                spot = r
            }
            max = max.max(r)
        }
        (max, spot)
    }
    pub fn choices(&self, t: Args, cap: usize, pool_cap: usize) -> Vec<Option<Choice>> {
        let mut choices: Vec<Option<Choice>> = vec![None; cap + 1];
        splits(self.pools.len(), cap, pool_cap, &mut vec![], &mut |w| {
            let n = w.iter().sum::<i64>() as usize;
            let adds = self.fund(t.budget, w, 20);
            let risk = self.risk(&adds, t).0;
            let spent = self.spend(&adds);
            if choices[n]
                .as_ref()
                .is_none_or(|c| (risk, spent, w) < (c.risk, c.spent, c.weights.as_slice()))
            {
                choices[n] = Some(Choice {
                    risk,
                    spent,
                    adds,
                    weights: w.to_vec(),
                })
            }
        });
        choices
    }
}
pub fn splits(
    count: usize,
    left: usize,
    cap: usize,
    buf: &mut Vec<i64>,
    f: &mut impl FnMut(&[i64]),
) {
    if count == 0 {
        f(buf);
        return;
    }
    for n in 0..=left.min(cap) {
        buf.push(n as i64);
        splits(count - 1, left - n, cap, buf, f);
        buf.pop();
    }
}
#[derive(Clone)]
pub struct Choice {
    pub risk: D,
    pub spent: D,
    pub adds: Vec<Add>,
    pub weights: Vec<i64>,
}
pub fn backtest(p: &V) -> Res<V> {
    let t = Args::parse(p, "native_pct")?;
    let native = integer(&p["native_pct"], 0, 100)?;
    let fs = frames(p);
    let mut rows = vec![];
    for k in KEYS {
        let bs = fs
            .iter()
            .map(|f| Basket::new(&f["markets"][k]))
            .collect::<Vec<_>>();
        let first = &bs[0];
        let n = first.pools.len();
        let opts = first.choices(t, 20, 20);
        let (_, best) = opts
            .iter()
            .flatten()
            .enumerate()
            .min_by_key(|(n, c)| {
                if !t.robust && c.risk <= t.target {
                    (0, d(*n as i64), 0)
                } else {
                    (1, c.risk, *n)
                }
            })
            .unwrap();
        let baseline = bs
            .iter()
            .map(|b| b.risk(&vec![Add::default(); b.pools.len()], t).0)
            .collect::<Vec<_>>();
        let mut strategies = vec![];
        for (name, adds) in [
            // Manual backtests leave the non-native share idle if there is no
            // second venue. Existing portfolio positions have different semantics.
            (
                "manual",
                if n == 1 {
                    first.fund(t.budget, &[native], 100)
                } else {
                    first.manual(t.budget, native)
                },
            ),
            ("equal", first.fund(t.budget, &vec![1; n], n as i64)),
            ("quotehive", best.adds.clone()),
        ] {
            let spent = first.spend(&adds);
            let mut worst = d(0);
            let mut sum = d(0);
            let mut hits = 0;
            let points=bs.iter().enumerate().map(|(i,b)|{
 let moved=b.carry(first,&adds);let(risk,spot)=b.risk(&moved,t);
 let value=|items:&[Add]|items.iter().map(|a|a.x*b.market.base+a.y*b.market.quote).sum::<D>();
 let hold=value(&adds);let delta=baseline[i]-risk;
 if i>0{worst=worst.max(risk);sum=sum+delta.rounded();hits+=(risk<=t.target)as usize;}
 json!({"frame":i,"spot_bps":spot.bps(),"worst_bps":risk.bps(),"saving_bps":delta.text(),"met":risk<=t.target,
 "lp_vs_hold_pct":if hold>d(0){Some(((value(&moved)/hold-d(1))*d(100)).text())}else{None}})
 }).collect::<Vec<_>>();
            let mean = sum / d(3);
            strategies.push(json!({"strategy":name,"spent_usdc":spent.fixed(),"idle_usdc":(t.budget-spent).fixed(),"allocations":first.rows(&adds),
 "points":points,"later_hits":hits,"mean_saving_bps":mean.text(),"worst_later_bps":worst.bps(),
 "bps_per_1000_usdc":if spent>d(0){Some((mean*d(1000)/spent).text())}else{None}}));
        }
        let mut r = describe(k, first.data);
        r.as_object_mut().unwrap().extend(
            json!({"strategies":strategies,"price_history":DATA["prices"][k],
 "no_addition_bps":baseline.iter().map(|v|v.bps()).collect::<Vec<_>>(),
 "native_invariant_growth_bps":bs.iter().map(|b|growth(first.data,b.data)).collect::<Vec<_>>(),
 "lp_fees_usdc":null,"fee_status":"UNKNOWN_NO_ATTRIBUTABLE_LP_FLOWS"})
            .as_object()
            .unwrap()
            .clone(),
        );
        rows.push(r);
    }
    Ok(report(
        "STRATEGY_BACKTEST",
        p,
        json!({"rows":rows,"frames":fs.iter().map(|f|&f["proof"]).collect::<Vec<_>>(),"selection_frame":0,"held_out":3}),
    ))
}
pub fn metrics(v: &[D], limit: D) -> V {
    let n = d(v.len() as i64);
    json!({"worst_bps":v.iter().max().unwrap().bps(),"mean_bps":(v.iter().copied().sum::<D>()/n).bps(),
 "rms_bps":(v.iter().map(|&x|x*x).sum::<D>()/n).sqrt().bps(),"met":v.iter().filter(|&&x|x<=limit).count()})
}
pub struct Config {
    pub t: Args,
    pub keys: Vec<&'static str>,
    cap: usize,
    pool: usize,
    drift: i64,
}
impl Config {
    pub fn parse(p: &V) -> Res<Self> {
        let t = Args::parse(
            p,
            "pairs pair_cap_pct pool_cap_pct current_pct drift_pct source",
        )?;
        let list = p["pairs"].as_array().ok_or("PAIRS")?;
        let keys = KEYS
            .into_iter()
            .filter(|&k| list.iter().any(|x| x == k))
            .collect::<Vec<_>>();
        if keys.is_empty()
            || keys.len() != list.len()
            || p["source"] != "bundle"
            || p["current_pct"].as_object().map(|m| m.len()) != Some(keys.len())
        {
            return Err("PAIR_SCOPE");
        }
        let cap = integer(&p["pair_cap_pct"], 5, 100)? as usize;
        let pool = integer(&p["pool_cap_pct"], 5, 100)? as usize;
        let drift = integer(&p["drift_pct"], 1, 100)?;
        let mut sum = 0;
        for &k in &keys {
            sum += integer(&p["current_pct"][k], 0, 100)?;
        }
        if sum > 100 || !cap.is_multiple_of(5) || !pool.is_multiple_of(5) {
            return Err("CAP");
        }
        Ok(Self {
            t,
            keys,
            cap: cap / 5,
            pool: pool / 5,
            drift,
        })
    }
    pub fn solve(&self, p: &V, f: &V, later: Option<&V>) -> V {
        let t = self.t;
        let bs = self
            .keys
            .iter()
            .map(|&k| Basket::new(&f["markets"][k]))
            .collect::<Vec<_>>();
        let opts = bs
            .iter()
            .map(|b| b.choices(t, self.cap, self.pool))
            .collect::<Vec<_>>();
        let mut states = BTreeMap::from([(0usize, (d(0), Vec::<usize>::new()))]);
        for choices in &opts {
            let mut next = BTreeMap::new();
            for (&used, (loss, weights)) in &states {
                for (n, c) in choices.iter().enumerate() {
                    if n + used > 20 {
                        break;
                    }
                    if let Some(c) = c {
                        let penalty = if t.robust {
                            c.risk
                        } else {
                            (c.risk - t.target).max(d(0))
                        };
                        let mut w = weights.clone();
                        w.push(n);
                        let cand = (*loss + penalty * penalty, w);
                        let entry = next.entry(n + used).or_insert_with(|| cand.clone());
                        if cand < *entry {
                            *entry = cand
                        }
                    }
                }
            }
            states = next;
        }
        let (total, (loss, weights)) = states
            .into_iter()
            .min_by_key(|(n, (l, _))| (*l, *n))
            .unwrap();
        let mut rows = vec![];
        let mut needs: Vec<(V, D)> = vec![];
        let mut before = vec![];
        let mut chosen = vec![];
        let mut reference = vec![];
        let mut spent = d(0);
        let mut eq = d(0);
        let mut review = vec![];
        for (i, &k) in self.keys.iter().enumerate() {
            let b = &bs[i];
            let n = weights[i];
            let c = opts[i][n].as_ref().unwrap();
            let size = b.pools.len();
            let count = self.keys.len();
            let units = 20.min(self.cap * count).min(self.pool * size * count) as i64;
            let equal = b.fund(t.budget, &vec![units; size], (20 * count * size) as i64);
            if let Some(end) = later {
                let next = Basket::new(&end["markets"][k]);
                let risk = next.risk(&next.carry(b, &c.adds), t).0;
                let alt = next.risk(&next.carry(b, &equal), t).0;
                chosen.push(risk);
                reference.push(alt);
                rows.push(json!({"pair_id":k,"pct":n*5,"entry_bps":c.risk.bps(),"later_bps":risk.bps(),"equal_bps":alt.bps(),"met":risk<=t.target}));
                continue;
            }
            let current = p["current_pct"][k].as_i64().unwrap();
            let delta = n as i64 * 5 - current;
            let inspect = delta.abs() >= self.drift || current > self.cap as i64 * 5;
            if inspect {
                review.push(k);
            }
            let base = opts[i][0].as_ref().unwrap().risk;
            let alt = b.risk(&equal, t).0;
            before.push(base);
            chosen.push(c.risk);
            reference.push(alt);
            spent = spent + c.spent;
            eq = eq + b.spend(&equal);
            let mut pools = b.rows(&c.adds);
            for (j, a) in c.adds.iter().enumerate() {
                pools[j]["budget_pct"] = (c.weights[j] * 5).into();
                for (side, x) in [("base", a.x), ("quote", a.quote)] {
                    let asset = &b.data[side];
                    if let Some((_, amt)) = needs.iter_mut().find(|(k, _)| k == asset) {
                        *amt = *amt + x
                    } else {
                        needs.push((asset.clone(), x))
                    }
                }
            }
            let mut row = describe(k, b.data);
            row.as_object_mut().unwrap().extend(json!({"budget_pct":n*5,"spent_usdc":c.spent.fixed(),"current_pct":current,
 "delta_pct":delta,"review":inspect,"pools":pools,"before_bps":base.bps(),"equal_bps":alt.bps(),"equal_usdc":b.spend(&equal).fixed(),
 "worst_bps":c.risk.bps(),"met":c.risk<=t.target}).as_object().unwrap().clone());
            rows.push(row);
        }
        if let Some(end) = later {
            let ids = |a: &V| {
                V::Object(
                    a["proof"]["sources"]
                        .as_object()
                        .unwrap()
                        .iter()
                        .map(|(k, v)| (k.clone(), v["capture_id"].clone()))
                        .collect(),
                )
            };
            return json!({"selected_ms":f["proof"]["observed_ms"],"tested_ms":end["proof"]["observed_ms"],"test_started_ms":end["proof"]["started_ms"],
 "entry_ids":ids(f),"test_ids":ids(end),"optimized":metrics(&chosen,t.target),"equal":metrics(&reference,t.target),"rows":rows});
        }
        assert!(spent <= t.budget && eq <= t.budget);
        let required = needs
            .iter()
            .filter(|(_, x)| *x > d(0))
            .map(|(a, x)| json!({"asset":a,"amount":x.text()}))
            .collect::<Vec<_>>();
        report(
            "PORTFOLIO_OPTIMIZER",
            p,
            json!({"source_frame":f["proof"],"rows":rows,"assigned_pct":total*5,"spent_usdc":spent.fixed(),
 "idle_usdc":(t.budget-spent).fixed(),"required":required,"equal_usdc":eq.fixed(),"before":metrics(&before,t.target),
 "equal":metrics(&reference,t.target),"optimized":metrics(&chosen,t.target),"loss":loss.full(),
 "objective_metric":if t.robust{"SQUARED_STRESS"}else{"SQUARED_EXCESS"},
 "state":if chosen.iter().all(|&x|x<=t.target){"ALL_TARGETS_MET"}else{"TARGETS_MISSED"},
 "funding_status":"INVENTORY_UNVERIFIED","review_pairs":review}),
        )
    }
}
pub fn portfolio(p: &V) -> Res<V> {
    Ok(Config::parse(p)?.solve(p, &frames(p)[3], None))
}
