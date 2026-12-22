//! Pair-level decisions and incremental activity. The same evidence feeds web and PDF.
use super::*;
pub(super) fn report(plan: &V, review: &V, p: &Policy, network: Option<D>, evidence: &V) -> V {
    let routes = &review["paths"]["allocation"];
    let mut total = d(0);
    let mut before = d(0);
    let mut after = d(0);
    let mut rows = vec![];
    let mut measured = 0;
    let mut stressed = 0;
    let mut dependent = vec![];
    let mut issues = std::collections::BTreeSet::new();
    let edges = scan::edges();
    let cost = routes["spent_usdc"].as_str().map(dec).unwrap_or(d(0));
    for r in arr(&routes["rows"]) {
        let k = &r["pair_id"];
        let v = arr(&plan["rows"])
            .iter()
            .find(|v| v["pair_id"] == *k)
            .unwrap();
        let funded = r["units"] != 0;
        let prior = r["prior"] == true;
        let pass = r["passes"] == true;
        if let Some(amount) = v["volume_usdc"].as_str().map(dec) {
            measured += 1;
            total = total + amount;
            if prior {
                before = before + amount
            }
            if pass {
                after = after + amount
            }
        }
        if r["stress_fallback"] == true {
            stressed += 1
        }
        if pass && r["native_fallback"] != true {
            dependent.push(k)
        }
        let action = if routes["screening"]["state"] == "HOLD" {
            "HOLD"
        } else if funded && !pass {
            "CHECK_SHORTFALL"
        } else if funded && prior {
            "PROTECT_FALLBACK"
        } else if funded {
            "RESTORE"
        } else if prior {
            "ALREADY_COVERED"
        } else if pass {
            "SHARED_PATH"
        } else if r["minimum_units_before_other_deposits"].is_null() {
            "BEYOND_CAP"
        } else if p.mode == "demand" {
            "DEMAND_FILTER_OR_BUDGET"
        } else if p.mode == "robust" {
            "STRESS_OR_BUDGET"
        } else {
            "BUDGET_LIMIT"
        };
        let margin = val_max(r).map(|cost| (p.args.target - cost).bps());
        let known = evidence["known"][key(k)].as_u64();
        let bars = v["bars"].as_u64().unwrap_or(0);
        let amount = r["allocated_usdc"].as_str().map(dec).unwrap_or(d(0));
        let activity = v["volume_usdc"].as_str().map(dec);
        let agreed = KEYS.iter().position(|x| k == *x).is_some_and(|i| {
            let (a, b) = &edges[i];
            [a, b].iter().all(|id| {
                review["risk"]["assets"].as_array().is_some_and(|xs| {
                    xs.iter()
                        .any(|x| x["asset"] == id.as_str() && x["state"] == "AGREED")
                })
            })
        });
        let mut flags = vec![];
        if funded {
            if known != Some(72) {
                flags.push("BAR_GAPS")
            }
            if bars < 12 {
                flags.push("SPARSE_ACTIVITY")
            }
            if !agreed {
                flags.push("PRICE_UNCONFIRMED")
            }
            if amount <= d(0)
                || activity
                    .is_none_or(|x| x < p.args.trade || x * d(100) < amount * d(1).max(p.floor))
            {
                flags.push("THIN_DEMAND")
            }
            issues.extend(flags.iter().copied());
        }
        rows.push(json!({"evidence_flags":flags,"price_agreed":agreed,"no_record":known.and_then(|n|n.checked_sub(bars)),"missing":known.and_then(|n|72u64.checked_sub(n)),"activity_per_100_usdc":activity.filter(|_|amount>d(0)).map(|x|(x*d(100)/amount).full()),"headroom_bps":margin,"pair_id":k,"action":action,"volume_usdc":v["volume_usdc"],"bars":v["bars"],"pool_id":v["pool_id"],"amount_usdc":r["allocated_usdc"],"stressed":r["stress_fallback"],"passes":pass,"external_dependency":pass && r["native_fallback"]!=true}));
    }
    let comparable = measured == rows.len() && total > d(0);
    let gain = comparable.then(|| ((after - before) * d(100) / total).text());
    let mut triggers = vec!["NEXT_RECORDING", "THRESHOLD_BREACH"];
    if !dependent.is_empty() {
        triggers.push("EXTERNAL_DEPTH_LOST")
    }
    if routes["screening"]["state"] != "SCREENED" {
        triggers.push("REFRESH_RISK_EVIDENCE")
    }
    if !comparable {
        triggers.push("MISSING_ACTIVITY")
    } else if (after - before) * d(100) < total {
        triggers.push("GAIN_BELOW_ONE_POINT")
    }
    let priority = p.priority.map(|i| KEYS[i]);
    let mandate = priority.is_some_and(|id| {
        rows.iter()
            .any(|r| r["pair_id"] == id && r["passes"] == true && r["action"] == "RESTORE")
    });
    let (mut verdict, mut reason) = decide(
        &routes["screening"]["state"],
        review["ready"] == true,
        comparable,
        routes["spent_usdc"].as_str().is_some_and(|s| dec(s) > d(0)),
        mandate,
        (after - before) * d(100) >= total,
        rows.iter().any(|r| r["action"] == "CHECK_SHORTFALL"),
    );
    if verdict == "FUND" {
        (verdict, reason) = if mandate && p.mandate_reason.is_none() {
            ("DEFER", "MANDATE_REQUIRED")
        } else if issues.contains("PRICE_UNCONFIRMED")
            || issues.contains("BAR_GAPS")
            || issues.contains("SPARSE_ACTIVITY")
        {
            ("DEFER", "EVIDENCE_REVIEW")
        } else if rows.iter().any(|r| {
            arr(&r["evidence_flags"]).contains(&json!("THIN_DEMAND"))
                && !(mandate && r["pair_id"] == priority.unwrap())
        }) || (!mandate && (after - before) * d(100) < cost * d(1).max(p.floor))
        {
            ("WITHHOLD", "LOW_TURNOVER")
        } else {
            (verdict, reason)
        };
    }
    let network_gain = network
        .filter(|n| comparable && *n > d(0))
        .map(|n| ((after - before) * d(100) / n).full());
    json!({"policy":"economic-v1","mandate_reason":p.mandate_reason,"evidence_flags":issues,"network_gain_pp":network_gain,"network_activity_usdc":network.map(D::fixed),"increment_per_100_usdc":(comparable&&cost>d(0)).then(||((after-before)*d(100)/cost).full()),"decision":verdict,"reason":reason,"mandate":priority,"input_id":review["input_id"],"basis":"ROUTE_PROPOSAL","status":routes["screening"]["state"],"measured_pairs":measured,"pairs":rows,
 "valid_slot":review["slot"],"recheck_at_ms":review["slot"].as_i64().unwrap()+recorder::STEP,"review_triggers":triggers,
 "volume_gain_pp":gain,"incremental_activity_usdc":comparable.then(||(after-before).fixed()),"observed_activity_usdc":total.fixed(),
 "stress_fallback":stressed,"external_dependencies":dependent,"execution_authorized":false})
}

#[test]
fn incomplete_activity_never_implies_zero_and_dependent_routes_remain_visible() {
    let p = json!({"dataset":"bundle","budget_usdc":"100000","trade_usdc":"100","target_bps":"100","include_aquarius":false,"objective":"capital","exit_pct":50,"asset_id":"all","priority_pair":"","allocator":"v2"});
    let policy = Policy::parse(&p, false).unwrap();
    let mut plan =
        json!({"rows":[{"pair_id":"a","volume_usdc":"999"},{"pair_id":"b","volume_usdc":"1"}]});
    let review = json!({"slot":300000,"paths":{"allocation":{"screening":{"state":"SCREENED"},"rows":[{"pair_id":"a","units":0,"native_fallback":false,"prior":true,"passes":true},{"pair_id":"b","units":3,"native_fallback":true,"prior":false,"passes":true}]}}});
    let v = report(&plan, &review, &policy, None, &V::Null);
    assert_eq!(val(&v["volume_gain_pp"]), dec("0.1"));
    assert_eq!(v["external_dependencies"], json!(["a"]));
    assert_eq!(v["pairs"][1]["action"], "RESTORE");
    assert!(arr(&v["review_triggers"]).contains(&json!("GAIN_BELOW_ONE_POINT")));
    plan["rows"][0]["volume_usdc"] = V::Null;
    assert!(report(&plan, &review, &policy, None, &V::Null)["volume_gain_pp"].is_null());
}

pub(super) fn val_max(r: &V) -> Option<D> {
    Some(dec(r["buy"]["cost_bps"].as_str()?).max(dec(r["sell"]["cost_bps"].as_str()?)))
}
fn decide(
    status: &V,
    ready: bool,
    measured: bool,
    spent: bool,
    mandate: bool,
    material: bool,
    shortfall: bool,
) -> (&'static str, &'static str) {
    if status == "HOLD" {
        return ("WITHHOLD", "RISK_HOLD");
    }
    if !ready || status != "SCREENED" {
        return ("DEFER", "INCOMPLETE_CHECKS");
    }
    if !measured {
        return ("DEFER", "UNKNOWN_ACTIVITY");
    }
    if shortfall {
        return ("DEFER", "FUNDED_MISS");
    }
    if !spent {
        return ("WITHHOLD", "NO_NEW_DEPOSIT");
    }
    if mandate {
        return ("FUND", "LAUNCH_PRIORITY");
    }
    if !material {
        return ("WITHHOLD", "LOW_GAIN");
    }
    ("FUND", "ACTIVITY_GAIN")
}

impl Decision<'_> {
    // Compare on the same immutable books, context and signals as the active proposal.
    pub(crate) fn compare_policies(
        &self,
        f: &V,
        book: &V,
        extra: &V,
        slot: i64,
        gates: &gates::Gates,
        rows: &[V],
        current: &V,
    ) -> V {
        let mut choices = vec![
            json!({"objective":"unfunded","after":current["before"],"spent_usdc":"0","volume_gain_pp":"0"}),
        ];
        for mode in ["capital", "demand", "robust", "coverage"] {
            let p = Policy {
                args: Args {
                    robust: mode == "robust",
                    ..self.policy.args
                },
                mode,
                priority: if mode == "demand" {
                    self.policy.priority
                } else {
                    None
                },
                floor: if mode == "demand" && self.policy.mode == "demand" {
                    self.policy.floor
                } else {
                    d(1)
                },
                ..self.policy.clone()
            };
            let a = if mode == self.policy.mode {
                current.clone()
            } else {
                let z = Decision::from_signals(Grid::new(f, p.args), self.signal.clone(), &p);
                routes::alternative(f, book, extra, slot, rows, p.args, p.exit, &z, gates)
            };
            let mut total = d(0);
            let mut delta = d(0);
            let mut measured = true;
            for r in arr(&a["rows"]) {
                let i = KEYS.iter().position(|k| r["pair_id"] == *k).unwrap();
                if let Some(v) = self.signal[i].volume {
                    total = total + v;
                    if r["passes"] == true {
                        delta = delta + v
                    }
                    if r["prior"] == true {
                        delta = delta - v
                    }
                } else {
                    measured = false
                }
            }
            choices.push(json!({"objective":mode,"after":a["after"],"spent_usdc":a["spent_usdc"],"stress_pass":arr(&a["rows"]).iter().filter(|r|r["stress_fallback"]==true).count(),
 "volume_gain_pp":(measured&&total>d(0)).then(||(delta*d(100)/total).text()),
 "floor_pct":(mode=="demand").then(||p.floor.text()),"priority":p.priority.map(|i|KEYS[i])}));
        }
        V::Array(choices)
    }
}
#[test]
fn decision_never_overrides_missing_evidence_or_hold() {
    let ok = json!("SCREENED");
    assert_eq!(
        decide(&ok, true, true, true, false, false, false).0,
        "WITHHOLD"
    );
    assert_eq!(decide(&ok, true, true, true, true, false, false).0, "FUND");
    assert_eq!(decide(&ok, true, true, true, false, true, false).0, "FUND");
    assert_eq!(decide(&ok, true, false, true, true, true, false).0, "DEFER");
    assert_eq!(decide(&ok, true, true, true, true, true, true).0, "DEFER");
    assert_eq!(
        decide(&json!("HOLD"), true, true, true, true, true, false).0,
        "WITHHOLD"
    );
    assert_eq!(decide(&ok, false, true, true, true, true, false).0, "DEFER");
}

#[test]
fn captured_usdx_and_controls() {
    let mut params = json!({"dataset":"history","budget_usdc":"100000","trade_usdc":"100","target_bps":"100","include_aquarius":false,"objective":"capital","exit_pct":50,"asset_id":"all","priority_pair":"","allocator":"v2"});
    let id = "usdc-usdx";
    let (a, b) = scan::edges()[KEYS.iter().position(|&k| k == id).unwrap()].clone();
    let eval = |p: &V, slot: i64, vol: &str, amount: &str, bars: u64, known: u64, price: &str| {
        let plan = json!({"rows":[{"pair_id":id,"volume_usdc":vol,"bars":bars}]});
        let review = json!({"ready":true,"slot":slot,"risk":{"assets":[{"asset":a,"state":"AGREED"},{"asset":b,"state":price}]},"paths":{"allocation":{"spent_usdc":amount,"screening":{"state":"SCREENED"},"rows":[{"pair_id":id,"prior":false,"units":1,"passes":true,"allocated_usdc":amount}]}}});
        report(
            &plan,
            &review,
            &Policy::parse(p, false).unwrap(),
            Some(d(100000)),
            &json!({"known":{(id):known}}),
        )
    };
    // Public dc5067b observations. Grant full fetch coverage to isolate the sparse-demand defect.
    for (slot, vol, amount, bars, old, price) in [
        (
            1797903900000,
            "0.0022284",
            "28888.8888886",
            1,
            "FUND",
            "INSUFFICIENT",
        ),
        (
            1797904200000,
            "0.0022284",
            "28888.8888886",
            1,
            "FUND",
            "INSUFFICIENT",
        ),
    ] {
        let r = eval(&params, slot, vol, amount, bars, 72, price);
        assert_eq!(old, "FUND");
        assert_eq!(r["reason"], "EVIDENCE_REVIEW");
        assert_eq!(r["decision"], "DEFER");
        assert_eq!(r["pairs"][0]["no_record"], 71);
        assert_eq!(r["volume_gain_pp"], "100.0000000");
        assert!(val(&r["network_gain_pp"]) < d(1));
    }
    let run =
        |p: &V, v: &str, k: u64| eval(p, 300000, v, "20000", 12, k, "AGREED")["decision"].clone();
    assert_eq!(run(&params, "500", 72), "FUND");
    assert_eq!(run(&params, "100", 72), "WITHHOLD");
    params["objective"] = "demand".into();
    params["min_turnover_pct"] = "1".into();
    params["priority_pair"] = id.into();
    assert_eq!(run(&params, "100", 72), "DEFER");
    params["mandate_reason"] = "issuer_launch".into();
    assert_eq!(run(&params, "100", 72), "FUND");
    assert_eq!(run(&params, "100", 71), "DEFER");
    params["mandate_reason"] = "arbitrary".into();
    assert!(Policy::parse(&params, false).is_err());
}
