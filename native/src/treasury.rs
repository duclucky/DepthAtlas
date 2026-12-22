//! Pair-level decisions and incremental activity. The same evidence feeds web and PDF.
use super::*;
pub(super) fn report(plan: &V, review: &V, p: &Policy) -> V {
    let routes = &review["paths"]["allocation"];
    let mut total = d(0);
    let mut before = d(0);
    let mut after = d(0);
    let mut rows = vec![];
    let mut measured = 0;
    let mut stressed = 0;
    let mut dependent = vec![];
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
        rows.push(json!({"headroom_bps":margin,"pair_id":k,"action":action,"volume_usdc":v["volume_usdc"],"bars":v["bars"],"pool_id":v["pool_id"],"amount_usdc":r["allocated_usdc"],"stressed":r["stress_fallback"],"passes":pass,"external_dependency":pass && r["native_fallback"]!=true}));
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
    let (verdict, reason) = decide(
        &routes["screening"]["state"],
        review["ready"] == true,
        comparable,
        routes["spent_usdc"].as_str().is_some_and(|s| dec(s) > d(0)),
        mandate,
        (after - before) * d(100) >= total,
        rows.iter().any(|r| r["action"] == "CHECK_SHORTFALL"),
    );
    json!({"decision":verdict,"reason":reason,"mandate":priority,"input_id":review["input_id"],"basis":"ROUTE_PROPOSAL","status":routes["screening"]["state"],"measured_pairs":measured,"pairs":rows,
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
    let v = report(&plan, &review, &policy);
    assert_eq!(val(&v["volume_gain_pp"]), dec("0.1"));
    assert_eq!(v["external_dependencies"], json!(["a"]));
    assert_eq!(v["pairs"][1]["action"], "RESTORE");
    assert!(arr(&v["review_triggers"]).contains(&json!("GAIN_BELOW_ONE_POINT")));
    plan["rows"][0]["volume_usdc"] = V::Null;
    assert!(report(&plan, &review, &policy)["volume_gain_pp"].is_null());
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
