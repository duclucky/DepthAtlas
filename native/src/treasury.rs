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
        rows.push(json!({"pair_id":k,"action":action,"volume_usdc":v["volume_usdc"],"bars":v["bars"],"pool_id":v["pool_id"],"amount_usdc":r["allocated_usdc"],"stressed":r["stress_fallback"],"passes":pass,"external_dependency":pass && r["native_fallback"]!=true}));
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
    json!({"basis":"ROUTE_PROPOSAL","status":routes["screening"]["state"],"measured_pairs":measured,"pairs":rows,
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
