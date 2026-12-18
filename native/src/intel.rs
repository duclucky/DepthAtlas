use crate::{decimal::*, math::*, strategy::*, *};
use serde_json::{Value as V, json};
fn concentration(values: &[D], budget: D) -> V {
    let total = values.iter().copied().sum::<D>();
    json!({"largest_budget_pct":(values.iter().max().copied().unwrap_or_default()*d(100)/budget).text(),
 "hhi":if total>d(0){Some(values.iter().map(|&v|v/total*(v/total)).sum::<D>().text())}else{None}})
}
pub fn run(p: &V, recorded: Option<&V>) -> Res<V> {
    fields(
        p,
        "portfolio days dataset fixed_usdc turnover_bps trades_per_pair native_pct",
    )?;
    let q = &p["portfolio"];
    let cfg = Config::parse(q)?;
    if p["dataset"]
        != if recorded.is_some() {
            "history"
        } else {
            "bundle"
        }
        || !matches!(p["days"].as_i64(), Some(1 | 7 | 30))
    {
        return Err("DATASET");
    }
    let fixed = amount(&p["fixed_usdc"], d(0), d(1000000000))?;
    let rate = amount(&p["turnover_bps"], d(0), d(10000))?;
    let rounds = integer(&p["trades_per_pair"], 1, 1000000)?;
    let native = integer(&p["native_pct"], 0, 100)?;
    let fs = frames(q);
    let f = recorded.map_or(&fs[3], |v| &v["current"]);
    let t = cfg.t;
    let opt = cfg.solve(q, f, None);
    let mut prev = vec![];
    let mut next = vec![];
    let mut gross = d(0);
    let mut before = vec![];
    let mut rows = vec![];
    for (i, &k) in cfg.keys.iter().enumerate() {
        let rec = &opt["rows"][i];
        let b = Basket::new(&f["markets"][k]);
        let adds = b.manual(t.budget * val(&q["current_pct"][k]) / d(100), native);
        let risk = b.risk(&adds, t).0;
        before.push(risk);
        let after = val(&rec["worst_bps"]);
        let change = risk.ceil() - after;
        gross = gross + change * t.trade / d(10000);
        let current = b.spend(&adds) * d(100) / t.budget;
        let delta = val(&rec["budget_pct"]) - current;
        let mut flags = std::collections::BTreeSet::new();
        let mut pools = vec![];
        for (j, &a) in adds.iter().enumerate() {
            let value = b.market.spend(a);
            let plan = &rec["pools"][j];
            let pct = value * d(100) / t.budget;
            prev.push(value);
            next.push(val(&plan["usdc"]));
            if pct > val(&q["pool_cap_pct"]) + dec("0.000001") {
                flags.insert("POOL_CAP");
            }
            let mut without = adds.clone();
            without[j] = Add::default();
            pools.push(json!({"id":plan["id"],"venue":plan["venue"],"current_usdc":value.text(),"proposed_usdc":plan["usdc"],
 "pct":pct.text(),"base":plan["base"],"quote":plan["quote"],
 "marginal_bps_per_1000":if value>d(0){Some(((b.risk(&without,t).0-risk)*d(1000)/value).text())}else{None}}));
        }
        for (ok, name) in [
            (
                current > val(&q["pair_cap_pct"]) + dec("0.000001"),
                "PAIR_CAP",
            ),
            (
                delta.abs() + dec("0.0000005") >= val(&q["drift_pct"]),
                "DRIFT",
            ),
            (risk > t.target, "ABOVE_TARGET"),
            (after > t.target, "RESIDUAL_RISK"),
            (change < d(0), "WORSE_AFTER"),
        ] {
            if ok {
                flags.insert(name);
            }
        }
        rows.push(json!({"pair_id":k,"base":rec["base"],"quote":rec["quote"],"current_pct":current.text(),"proposed_pct":rec["budget_pct"],
 "delta_pct":delta.text(),"before_bps":risk.bps(),"after_bps":after.bps(),"improvement_bps":change.text(),"pools":pools,"flags":flags}));
    }
    let mut turnover = (prev
        .iter()
        .zip(&next)
        .map(|(&a, &b)| (a - b).abs())
        .sum::<D>()
        + (prev.iter().copied().sum::<D>() - next.iter().copied().sum::<D>()).abs())
        / d(2);
    if turnover < dec("0.000001") {
        turnover = d(0);
    }
    let cost = if turnover > d(0) {
        fixed + turnover * rate / d(10000)
    } else {
        d(0)
    };
    let total = gross * d(rounds);
    let economics = json!({"turnover_usdc":turnover.text(),"cost_usdc":cost.text(),"gross_usdc":total.text(),"net_usdc":(total-cost).text(),"positive":total>cost,
 "break_even_rounds":if gross>d(0)&&turnover>d(0){let x=cost/gross;Some(x.int()+i64::from(x>d(x.int())))}else{None}});
    let folds = if let Some(v) = recorded {
        arr(&v["folds"])
            .iter()
            .map(|w| cfg.solve(q, &w[0], Some(&w[1])))
            .collect()
    } else {
        fs.windows(2)
            .map(|w| cfg.solve(q, &w[0], Some(&w[1])))
            .collect::<Vec<_>>()
    };
    let coverage=recorded.map(|v|v["coverage"].clone()).unwrap_or_else(||json!({"eligible":3,"attempted":3,"slots":4,"skipped":0,"latest_slot":null,"stalled":false}));
    let state = if turnover == d(0) {
        "UNCHANGED"
    } else if total <= cost {
        "COST_NOT_COVERED"
    } else if folds.len() < 2 {
        "INSUFFICIENT_EVIDENCE"
    } else {
        "REVIEW_REALLOCATION"
    };
    Ok(report_at(
        recorded.map_or(&DATA["at"], |v| &v["at"]),
        "PORTFOLIO_INTELLIGENCE",
        p,
        json!({"state":state,"account":null,"confidence":"LIMITED","turnover_model":"ONE_WAY_INCLUDING_IDLE",
 "cost_model":"SHORTFALL_PROXY_NOT_LP_REVENUE","source_frame":f["proof"],"coverage":coverage,
 "rows":rows,"folds":folds,"economics":economics,"modeled_budget_usdc":t.budget.text(),"required":opt["required"],
 "before":metrics(&before,t.target),"after":opt["optimized"],"current_concentration":concentration(&prev,t.budget),
 "proposed_concentration":concentration(&next,t.budget),"account_read":false}),
    ))
}
