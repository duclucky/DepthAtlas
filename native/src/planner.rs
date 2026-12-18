use crate::{decimal::*, math::*, *};
use serde_json::{Value as V, json};
use std::collections::{BTreeMap, BTreeSet};
static INPUT: LazyLock<V> =
    LazyLock::new(|| serde_json::from_str(include_str!("../planner.json")).unwrap());
const ENGINE: &str = "quotehive-liquidity-planner-v4";
const SCENES: [(&str, i64, i64, i64); 8] = [
    ("current", 100, 100, 1),
    ("external_withdrawal_25pct", 75, 100, 1),
    ("base_price_down_20pct", 100, 80, 1),
    ("base_price_up_20pct", 100, 120, 1),
    ("trade_size_4x", 100, 100, 4),
    ("largest_pool_unavailable", 100, 100, 1),
    ("withdrawal_25pct_price_down_20pct", 75, 80, 1),
    ("withdrawal_25pct_price_up_20pct", 75, 120, 1),
];
#[derive(Clone)]
struct Inputs<'a> {
    s: &'a V,
    budget: D,
    trade: D,
    price: D,
    target: D,
    mode: usize,
    a: D,
    b: D,
    base: D,
    quote: D,
    caps: Vec<D>,
    pools: Vec<Pool>,
}
fn source(p: &V) -> Res<&'static V> {
    arr(&INPUT["sets"])
        .iter()
        .find(|s| {
            [
                "pair_id",
                "pool_capture_id",
                "soroban_capture_id",
                "include_aquarius",
            ]
            .iter()
            .all(|&k| p[k] == s[k])
        })
        .ok_or("CAPTURE_SCOPE")
}
fn parse(p: &V) -> Res<Inputs<'static>> {
    fields(
        p,
        "pair_id pool_capture_id soroban_capture_id include_aquarius budget_quote reference_price trade_quote max_shortfall_bps inventory pool_limits objective",
    )?;
    let s = source(p)?;
    let mode = match p["objective"].as_str() {
        Some("capital") => 0,
        Some("robust") => 1,
        _ => return Err("OBJECTIVE"),
    };
    let inv = &p["inventory"];
    fields(inv, "base_balance quote_balance base_keep quote_keep")?;
    let amt = |x: &str| amount(&inv[x], d(0), d(100000000000));
    let base = amt("base_balance")?;
    let quote = amt("quote_balance")?;
    let a = base - amt("base_keep")?;
    let b = quote - amt("quote_keep")?;
    let budget = amount(&p["budget_quote"], d(0), d(1000000000))?;
    let trade = amount(&p["trade_quote"], dec("0.0000001"), d(1000000000))?;
    let target = amount(&p["max_shortfall_bps"], d(0), d(5000))?;
    let raw = p["reference_price"].as_str().ok_or("PRICE")?;
    if raw.is_empty()
        || raw.len() > 40
        || raw.starts_with('.')
        || raw.ends_with('.')
        || raw.matches('.').count() > 1
        || !raw.bytes().all(|x| x.is_ascii_digit() || x == b'.')
    {
        return Err("PRICE");
    }
    let price = dec(raw);
    if price < dec("0.000000000001")
        || price > d(1000000000)
        || a < d(0)
        || b < d(0)
        || (trade / (price * dec("1.2"))).down() == d(0)
    {
        return Err("PLANNER_RANGE");
    }
    let pools = arr(&s["pools"]).iter().map(Pool::read).collect::<Vec<_>>();
    let mut caps = vec![budget; pools.len()];
    let mut seen = BTreeSet::new();
    for item in p["pool_limits"].as_array().ok_or("CAPS")? {
        fields(item, "id max_quote_value")?;
        let i = arr(&s["pools"])
            .iter()
            .position(|pool| pool["id"] == item["id"])
            .ok_or("CAP_ID")?;
        if !seen.insert(i) {
            return Err("DUPLICATE_CAP");
        }
        caps[i] = amount(&item["max_quote_value"], d(0), d(1000000000))?;
    }
    Ok(Inputs {
        s,
        budget,
        trade,
        price,
        target,
        mode,
        a,
        b,
        base,
        quote,
        caps,
        pools,
    })
}
fn concentration(values: &[D]) -> V {
    let total = values.iter().copied().sum::<D>();
    if total == d(0) {
        return V::Null;
    }
    let hhi = values.iter().map(|&v| v / total * (v / total)).sum::<D>();
    json!({"largest_share_bps":(*values.iter().max().unwrap()/total*d(10000)).bps(),"hhi":(hhi*d(10000)).text()})
}
#[derive(Clone)]
struct Choice {
    pct: i64,
    w: Vec<i64>,
    adds: Vec<Add>,
    costs: [D; 2],
    spent: D,
    a: D,
    b: D,
    values: Vec<D>,
}
impl Inputs<'_> {
    fn assess(&self, adds: &[Add], skip: Option<usize>, details: bool) -> ([D; 2], Vec<V>) {
        let mut rows = vec![];
        let mut worst = [d(0); 2];
        for (j, &(id, left, factor, size)) in SCENES.iter().enumerate() {
            if (!details && (j == 4 || j == 5)) || (details && self.mode == 0 && j >= 6) {
                continue;
            }
            let shock = d(factor) / d(100);
            let price = self.price * shock;
            let q = self.trade * d(size);
            let mut pools = self
                .pools
                .iter()
                .zip(adds)
                .enumerate()
                .filter(|(i, _)| Some(*i) != skip)
                .map(|(_, (&p, &a))| p.change(a, d(left) / d(100), shock))
                .collect::<Vec<_>>();
            if j == 5 && !pools.is_empty() {
                let index = (0..pools.len())
                    .max_by_key(|&i| {
                        (
                            pools[i].x * self.price + pools[i].y,
                            key(&self.s["pools"][i]["id"]),
                        )
                    })
                    .unwrap();
                pools.remove(index);
            }
            let (r, buy, sell, bc, sc) = cost(&pools, price, q);
            let needed = j != 4 && j != 5;
            if j < 4 {
                worst[0] = worst[0].max(r)
            }
            if needed {
                worst[1] = worst[1].max(r)
            }
            if details {
                rows.push(json!({"id":id,"required":needed,"available":!pools.is_empty(),"buy_base_out":(!pools.is_empty()).then(||buy.text()),
 "sell_quote_out":(!pools.is_empty()).then(||sell.text()),"buy_input_quote":q.text(),"sell_input_base":(q/price).down().text(),
 "worst_shortfall_bps":r.bps(),"buy_shortfall_bps":bc.bps(),"sell_shortfall_bps":sc.bps()}))
            }
        }
        (worst, rows)
    }
    fn choice(&self, w: Vec<i64>, adds: Vec<Add>) -> Choice {
        let values = adds
            .iter()
            .map(|a| a.x * self.price + a.quote)
            .collect::<Vec<_>>();
        let spent = values.iter().copied().sum();
        let a = adds.iter().map(|a| a.x).sum();
        let b = adds.iter().map(|a| a.quote).sum();
        let costs = self.assess(&adds, None, false).0;
        Choice {
            pct: w.iter().sum(),
            w,
            adds,
            costs,
            spent,
            a,
            b,
            values,
        }
    }
    fn allocations(&self, x: &Choice) -> Vec<V> {
        x.adds.iter().enumerate().map(|(i,a)|{
 let p=&self.s["pools"][i];
 json!({"id":p["id"],"venue":p["venue"],"budget_percent":x.w[i],"quote_value":x.values[i].text(),
 "add_base":a.x.text(),"add_quote":a.quote.text(),"modeled_add_base":a.x.text(),"modeled_add_quote":a.y.text(),
 "quote_rounding_buffer":(a.quote-a.y).max(d(0)).text()})
 }).collect()
    }
    fn summary(&self, x: &Choice) -> V {
        json!({"spent_quote_value":x.spent.text(),"assigned_budget_percent":x.pct,"standard_worst_bps":x.costs[0].bps(),
 "stressed_worst_bps":x.costs[1].bps(),"standard_target_met":x.costs[0]<=self.target,
 "stressed_target_met":x.costs[1]<=self.target,"allocations":self.allocations(x),"new_capital":concentration(&x.values)})
    }
    fn funded(&self, x: &Choice) -> bool {
        x.a <= self.a && x.b <= self.b && x.values.iter().zip(&self.caps).all(|(a, b)| a <= b)
    }
    fn measure(&self, pct: &[i64], mode: usize) -> V {
        let adds = self
            .pools
            .iter()
            .zip(pct)
            .map(|(&p, &w)| p.fund(self.budget * d(w) / d(100), self.price))
            .collect();
        let x = self.choice(pct.to_vec(), adds);
        if !self.funded(&x) {
            return json!({"state":"UNFUNDED"});
        }
        let before = self.assess(&vec![Add::default(); pct.len()], None, false).0[mode];
        json!({"state":if x.costs[mode]<=self.target{"MET"}else{"MISSED"},"before_bps":before.bps(),
 "after_bps":x.costs[mode].bps(),"spent_quote_value":x.spent.text(),"base_required":x.a.text(),"quote_required":x.b.text()})
    }
    fn history(&self, chosen: [&Choice; 2]) -> V {
        if self.s["mode"] != "demo" {
            return json!({"state":"NO_MATCHING_ARCHIVE"});
        }
        let mut rows = vec![];
        for s in arr(&INPUT["sets"])
            .iter()
            .filter(|z| z["mode"] == "later" && z["include_aquarius"] == self.s["include_aquarius"])
        {
            let mut later = self.clone();
            later.s = s;
            later.pools = arr(&s["pools"]).iter().map(Pool::read).collect();
            let matched = arr(&s["pools"])
                .iter()
                .map(|x| &x["id"])
                .eq(arr(&self.s["pools"]).iter().map(|x| &x["id"]));
            let measure = |i: usize, m| {
                if matched {
                    later.measure(&chosen[i].w, m)
                } else {
                    json!({"state":"POOL_SET_CHANGED"})
                }
            };
            let mut r = measure(self.mode, self.mode);
            r["sources"] = s["sources"].clone();
            let a = s["sources"][0]["observed_ms"].as_i64().unwrap();
            let b = s["sources"][1]["observed_ms"].as_i64().unwrap();
            r["observed_ms"] = a.max(b).into();
            r["source_skew_ms"] = (a - b).abs().into();
            r["six_case_comparison"] = json!({"capital":measure(0,1),"robust":measure(1,1)});
            rows.push(r);
        }
        let counts = |mode: Option<&str>| {
            V::Object(
                ["MET", "MISSED", "UNFUNDED", "POOL_SET_CHANGED"]
                    .into_iter()
                    .map(|k| {
                        (
                            k.to_owned(),
                            rows.iter()
                                .filter(|x| {
                                    mode.map_or(
                                        &x["state"],
                                        |m| &x["six_case_comparison"][m]["state"],
                                    ) == k
                                })
                                .count()
                                .into(),
                        )
                    })
                    .collect(),
            )
        };
        json!({"state":"REPLAYED","method":"FROZEN_BUDGET_PERCENTAGES","price_risk":INPUT["price_risk"],"index_digest":INPUT["index"],
 "selection_cutoff_ms":arr(&self.s["sources"]).iter().filter_map(|s|s["observed_ms"].as_i64()).max(),"counts":counts(None),
 "six_case_counts":{"capital":counts(Some("capital")),"robust":counts(Some("robust"))},"rows":rows})
    }
}
pub fn review(payload: &V) -> Res<V> {
    fields(payload, "params plan_id current")?;
    let p = &payload["params"];
    let ids = &payload["current"];
    fields(ids, "pool_capture_id soroban_capture_id")?;
    let mut now = p.clone();
    for field in ["pool_capture_id", "soroban_capture_id"] {
        if ids[field].is_null() != p[field].is_null() {
            return Err("REVIEW_SCOPE");
        }
        now[field] = ids[field].clone();
    }
    let q = parse(p)?;
    let old = plan(p)?;
    let prior = &old["recommendation"];
    if old["plan_id"] != payload["plan_id"] || prior.is_null() {
        return Err("PLAN_ID");
    }
    let current = source(&now)?;
    let mut r = json!({"kind":"PLAN_REVIEW","network":"MAINNET","policy_id":POLICY,"pair_id":p["pair_id"],
 "plan_id":old["plan_id"],"claim_status":"ASSUMED","analyzed_ms":DATA["at"],"objective":p["objective"],
 "current":ids,"original_bps":prior["worst_shortfall_bps"],"limit_bps":p["max_shortfall_bps"],
 "network_called":false,"draft_authorized":false,"execution_authorized":false,"replacement":null,"frozen":null});
    let done = |mut r: V, state: &str| {
        r["state"] = state.into();
        Ok(r)
    };
    let cutoff = arr(&q.s["sources"])
        .iter()
        .filter_map(|s| s["observed_ms"].as_i64())
        .max();
    if current["starts"]
        .as_object()
        .unwrap()
        .values()
        .any(|v| v.as_i64() <= cutoff)
    {
        return done(r, "AWAITING_NEW_SOURCES");
    }
    r["sources"] = current["sources"].clone();
    let weights: BTreeMap<_, _> = arr(&prior["allocations"])
        .iter()
        .map(|x| (key(&x["id"]), x["budget_percent"].as_i64().unwrap()))
        .collect();
    let pools = arr(&current["pools"]);
    if pools.len() != weights.len() || pools.iter().any(|x| !weights.contains_key(key(&x["id"]))) {
        return done(r, "POOL_SET_CHANGED");
    }
    for (a, b) in arr(&q.s["sources"]).iter().zip(arr(&current["sources"])) {
        let ledgers = |s: &V| {
            arr(&s["freshness"]["observed_ledgers"])
                .iter()
                .filter_map(V::as_i64)
                .collect::<Vec<_>>()
        };
        let (before, after) = (ledgers(a), ledgers(b));
        if before.is_empty() || after.is_empty() || after.iter().min() < before.iter().max() {
            return done(r, "LEDGER_REGRESSION");
        }
    }
    let new = parse(&now)?;
    let pct = pools
        .iter()
        .map(|x| weights[key(&x["id"])])
        .collect::<Vec<_>>();
    let frozen = new.measure(&pct, new.mode);
    let proposal = plan(&now)?;
    let best = &proposal["recommendation"];
    if best.is_null() {
        return done(r, "POOL_SET_CHANGED");
    }
    let changed = arr(&best["allocations"])
        .iter()
        .any(|a| a["budget_percent"] != weights[key(&a["id"])]);
    r["replacement"] = json!({"plan_id":proposal["plan_id"],"target_met":best["target_met"],"worst_bps":best["worst_shortfall_bps"],
 "spent_quote":best["spent_quote_value"],"allocations":best["allocations"],"weights_changed":changed});
    let state = if frozen["state"] == "UNFUNDED" {
        "FUNDING_SHORTFALL"
    } else if best["target_met"] != true {
        "NO_FUNDED_TARGET"
    } else if frozen["state"] == "MISSED" {
        "REALLOCATE_TO_MEET"
    } else if changed
        && new.mode == 0
        && val(&best["spent_quote_value"]) < val(&frozen["spent_quote_value"])
    {
        "CAPITAL_SAVING"
    } else if changed
        && new.mode == 1
        && val(&best["worst_shortfall_bps"]) < val(&frozen["after_bps"])
    {
        "LOWER_STRESS"
    } else {
        "WITHIN_TARGET"
    };
    r["frozen"] = frozen;
    done(r, state)
}
pub fn plan(p: &V) -> Res<V> {
    let q = parse(p)?;
    let b = q.budget;
    let l = q.target;
    let mode = q.mode;
    let n = q.pools.len();
    if n == 0 {
        return Err("NO_POOLS");
    }
    let step: i64 = if n == 3 { 5 } else { 1 };
    let div = if b > d(0) { 100 / step } else { 0 };
    let models=arr(&q.s["pools"]).iter().map(|x|{
 let a=x["venue"]=="aquarius";
 json!({"venue":x["venue"],"id":x["id"],"capture_id":x["capture_id"],"reserve_base":val(&x["x"]).text(),
 "reserve_quote":val(&x["y"]).text(),"fee_bps":val(&x["fee"]).int(),
 "model_status":if a{"ASSUMED_ARCHIVED_AQUARIUS_OUTPUT_FEE"}else{"VERIFIED_PROTOCOL_FORMULA"},"fee_placement":if a{"OUTPUT"}else{"INPUT"}})
 }).collect::<Vec<_>>();
    let id = hash(&json!({"engine":ENGINE,"params":p,"models":models}));
    let table = q
        .pools
        .iter()
        .map(|p| {
            (0..=div)
                .map(|i| p.fund(b * d(i * step) / d(100), q.price))
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let mut all = vec![];
    strategy::splits(n, div as usize, div as usize, &mut vec![], &mut |w| {
        let a = w
            .iter()
            .enumerate()
            .map(|(i, &u)| table[i][u as usize])
            .collect();
        all.push(q.choice(w.iter().map(|x| x * step).collect(), a));
    });
    let feasible = all.iter().filter(|x| q.funded(x)).collect::<Vec<_>>();
    let rank = |c: &Choice, m: usize| {
        let cost = c.costs[m];
        let pass = m == 0 && cost <= l;
        (
            !pass,
            if pass { d(c.pct) } else { cost },
            if pass { cost } else { d(c.pct) },
            c.spent,
            c.w.clone(),
        )
    };
    let selected = [0, 1].map(|m| *feasible.iter().min_by_key(|c| rank(c, m)).unwrap());
    let x = selected[mode];
    let u = all.iter().min_by_key(|c| rank(c, mode)).unwrap();
    let legacy = *feasible
        .iter()
        .filter(|c| c.w.iter().all(|x| x % 10 == 0))
        .min_by_key(|c| {
            let cost = c.costs[0];
            let pass = cost <= l;
            (
                !pass,
                if pass { c.spent } else { cost },
                if pass { cost } else { c.spent },
                c.w.clone(),
            )
        })
        .unwrap();
    let groups = [0, 1].map(|m| {
        let mut out: BTreeMap<i64, &Choice> = BTreeMap::new();
        for &c in &feasible {
            if out
                .get(&c.pct)
                .is_none_or(|old| (c.costs[m], c.spent, &c.w) < (old.costs[m], old.spent, &old.w))
            {
                out.insert(c.pct, c);
            }
        }
        out
    });
    let frontier=(0..=div).map(|n|{let pct=n*step;let item=groups[mode].get(&pct);
 json!({"budget_percent":pct,"constraints_feasible":item.is_some(),"worst_shortfall_bps":item.map(|x|x.costs[mode].bps()),
 "spent_quote_value":item.map(|x|x.spent.text())})}).collect::<Vec<_>>();
    let before = q
        .pools
        .iter()
        .map(|p| p.x * q.price + p.y)
        .collect::<Vec<_>>();
    let after = x
        .adds
        .iter()
        .zip(&before)
        .map(|(a, &v)| v + a.x * q.price + a.y)
        .collect::<Vec<_>>();
    let outages = (0..n)
        .map(|i| {
            let score = q.assess(&x.adds, Some(i), false).0[mode];
            json!({"id":models[i]["id"],"venue":models[i]["venue"],"available":n>1,
 "worst_shortfall_bps":(n>1).then(||score.bps()),"target_met":n>1&&score<=l})
        })
        .collect::<Vec<_>>();
    let start = &all[0];
    let cases = q.assess(&x.adds, None, true).1;
    let worst = cases
        .iter()
        .rev()
        .filter(|r| r["required"] == true)
        .max_by_key(|r| val(&r["worst_shortfall_bps"]))
        .unwrap();
    let pair = arr(&DATA["pairs"])
        .iter()
        .find(|k| k["id"] == p["pair_id"])
        .unwrap();
    let ok = x.costs[mode] <= l;
    let mut out = json!({"kind":"LIQUIDITY_PLAN","network":"MAINNET","engine_version":ENGINE,"plan_id":id,"params":p,
 "claim_status":"ASSUMED","calculation_status":"OFFLINE_SIMULATION","analyzed_ms":DATA["at"],
 "llm_used":false,"network_called":false,"execution_authorized":false,"draft_authorized":false,
 "pair_id":p["pair_id"],"base":pair["base"],"quote":pair["quote"],"freshness":{"policy_id":POLICY,"age_is_veto":false,"execution_authorized":false},
 "sources":q.s["sources"],"model_pools":models,"excluded_pools":q.s["excluded"],"objective":p["objective"],
 "method":if mode==1{"FUNDED_GRID_MINIMAX"}else{"FUNDED_GRID_LEAST_CAPITAL"},"grid_step_percent":step,
 "formula_source":"https://github.com/stellar/stellar-protocol/blob/80a3e8547d2b93824525b4542f3bb2c951e08a05/core/cap-0038.md",
 "state":if ok{"FUNDED_GRID_TARGET_MET"}else{"NO_FUNDED_GRID_PLAN_MEETS_TARGET"},
 "assumptions":["Balances are unverified inputs. No conversions or deposits occur.","Native input fees and optional archived Aquarius output fees. Deployed Aquarius code identity unknown.","Standard tests four cases. Robust adds two joint shocks. Outages and 4x trades are diagnostics."],
 "required_scenarios":cases.iter().filter(|x|x["required"]==true).map(|x|&x["id"]).collect::<Vec<_>>(),
 "baseline":{"worst_shortfall_bps":start.costs[mode].bps(),"scenarios":q.assess(&start.adds,None,true).1,
 "largest_modeled_pool_share_bps":concentration(&before)["largest_share_bps"]},
 "recommendation":{"target_met":ok,"funding_feasible":true,"worst_shortfall_bps":x.costs[mode].bps(),"spent_quote_value":x.spent.text(),
 "unallocated_quote_value":(b-x.spent).text(),"base_required":x.a.text(),"quote_required":x.b.text(),"allocations":q.allocations(x),
 "largest_modeled_pool_share_bps":concentration(&after)["largest_share_bps"],"scenarios":cases},
 "objective_comparison":{"capital":q.summary(selected[0]),"robust":q.summary(selected[1])}});
    out["inventory"] = json!({"claim_status":"PROVIDED","verification":"MANUAL_UNVERIFIED","base_balance":q.base.text(),
 "quote_balance":q.quote.text(),"base_keep":(q.base-q.a).text(),"quote_keep":(q.quote-q.b).text(),
 "base_available":q.a.text(),"quote_available":q.b.text(),"spendable_quote_value":(q.a*q.price+q.b).text()});
    out["pool_limits"] = V::Array(
        (0..n)
            .map(|i| json!({"id":models[i]["id"],"max_quote_value":q.caps[i].text()}))
            .collect(),
    );
    out["funding"] = json!({"base_used":x.a.text(),"quote_used":x.b.text(),"base_remaining":(q.base-x.a).text(),
 "quote_remaining":(q.quote-x.b).text(),"base_spendable_remaining":(q.a-x.a).text(),"quote_spendable_remaining":(q.b-x.b).text()});
    out["unconstrained_comparison"] = json!({"status":"COMPARISON_ONLY_NOT_A_FUNDED_PLAN","target_met":u.costs[mode]<=l,
 "worst_shortfall_bps":u.costs[mode].bps(),"spent_quote_value":u.spent.text(),"base_required":u.a.text(),"quote_required":u.b.text(),
 "missing_base":(u.a-q.a).max(d(0)).text(),"missing_quote":(u.b-q.b).max(d(0)).text(),"allocations":q.allocations(u),
 "pool_limit_violations":(0..n).filter(|&i|u.values[i]>q.caps[i]).map(|i|json!({"id":models[i]["id"],"excess_quote_value":(u.values[i]-q.caps[i]).text()})).collect::<Vec<_>>()});
    out["frontier"] = frontier.into();
    out["candidates_evaluated"] = all.len().into();
    out["constraint_statistics"] = json!({"total_candidates":all.len(),"funded_candidates":feasible.len(),
 "rejected_inventory":all.iter().filter(|x|x.a>q.a||x.b>q.b).count(),
 "rejected_pool_limits":all.iter().filter(|x|x.values.iter().zip(&q.caps).any(|(a,b)|a>b)).count()});
    out["risk"] = json!({"scope":"MODELED_POOLS_ONLY","before":concentration(&before),"after":concentration(&after),
 "new_capital":concentration(&x.values),"limiting_scenario":worst["id"],"headroom_bps":(l-x.costs[mode].ceil()).text(),
 "all_outages_pass":outages.iter().all(|x|x["target_met"]==true),"single_pool_outages":outages});
    out["legacy_comparison"] = json!({"grid_step_percent":10,"spent_quote_value":legacy.spent.text(),"target_met":legacy.costs[0]<=l,
 "worst_shortfall_bps":legacy.costs[0].bps(),"budget_percent_by_pool":V::Object((0..n).map(|i|(key(&models[i]["id"]).to_owned(),legacy.w[i].into())).collect())});
    out["history"] = q.history(selected);
    out["efficiency"] = json!({"version":1,"method":"FUNDED_BUDGET_CEILING","step_percent":step,"max_funded_percent":groups[0].last_key_value().unwrap().0,
 "marginal_floor_percent":95,"pool_ids":models.iter().map(|p|&p["id"]).collect::<Vec<_>>(),
 "curves":{"capital":curve(&groups[0],0,&q,step),"robust":curve(&groups[1],1,&q,step)}});
    Ok(out)
}
fn curve(groups: &BTreeMap<i64, &Choice>, mode: usize, input: &Inputs, step: i64) -> V {
    let mut best = groups[&0];
    let mut prev = None;
    let mut first = None;
    let mut points = vec![];
    let last = *groups.last_key_value().unwrap().0;
    for i in 0..=last / step {
        let pct = i * step;
        let Some(&x) = groups.get(&pct) else {
            points.push(V::Null);
            prev = None;
            continue;
        };
        if x.costs[mode] < best.costs[mode] {
            best = x
        }
        let score = best.costs[mode].ceil();
        let met = score <= input.target;
        if met && first.is_none() {
            first = Some(pct);
        }
        let gain = prev.map(|v: D| (v - score).text());
        prev = Some(score);
        points.push(json!({"ceiling_percent":pct,"ceiling_quote":(input.budget*d(pct)/d(100)).full(),"assigned_percent":best.pct,
 "spent_quote":best.spent.text(),"worst_bps":score.text(),"target_met":met,"gain_bps":gain,"weights":best.w,
 "pool_quote":best.values.iter().map(|x|x.text()).collect::<Vec<_>>() }));
    }
    let mut boundary = None;
    if points.len() >= 3 && points.iter().all(|p| !p.is_null()) {
        let threshold = val(&points[1]["gain_bps"]) * d(95);
        if threshold > d(0) {
            let j = (1..points.len())
                .rev()
                .find(|&i| val(&points[i]["gain_bps"]) * d(100) >= threshold)
                .unwrap();
            if j + 1 < points.len() {
                boundary = Some(step * j as i64)
            }
        }
    }
    json!({"points":points,"first_target_percent":first,"diminishing_after_percent":boundary})
}
