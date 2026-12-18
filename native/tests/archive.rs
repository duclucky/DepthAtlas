use depthatlas::{decimal::*, math::Pool, *};
use serde_json::json;

#[test]
fn manual_backtest_preserves_idle_reserve() {
    let reference: serde_json::Value =
        serde_json::from_str(include_str!("../../tests/fixtures/strategy.json")).unwrap();
    let mut p = reference["bt"]["params"].clone();
    let observed = strategy::backtest(&p).unwrap();
    for (a, b) in arr(&observed["rows"])
        .iter()
        .zip(arr(&reference["bt"]["rows"]))
    {
        for (actual, expected) in arr(&a["strategies"]).iter().zip(arr(&b["strategies"])) {
            for k in [
                "spent_usdc",
                "idle_usdc",
                "allocations",
                "later_hits",
                "mean_saving_bps",
                "worst_later_bps",
            ] {
                assert_eq!(actual[k], expected[k], "{} {k}", a["pair_id"]);
            }
        }
    }
    p["native_pct"] = 0.into();
    p["include_aquarius"] = false.into();
    p["objective"] = "robust".into();
    for row in arr(&strategy::backtest(&p).unwrap()["rows"]) {
        assert_eq!(row["strategies"][0]["spent_usdc"], "0.0000000");
        assert_eq!(row["strategies"][0]["idle_usdc"], "100000.0000000");
    }
}

#[test]
fn archive_uses_declared_clock_and_never_fills_gaps() {
    for id in KEYS {
        let v = timeline::window(&format!("pair={id}&days=1")).unwrap();
        assert_eq!(v["pair_id"], id);
        assert_eq!(v["missing"], 120);
        assert_eq!(v["slots"], 168);
        assert_eq!(v["partial"], 20);
        assert_eq!(v["execution_authorized"], false);
        assert_eq!(v["policy_id"], POLICY);
        for row in arr(&v["points"]) {
            assert!(row["observed_ms"].as_i64() <= v["analyzed_ms"].as_i64());
        }
    }
    for query in [
        "pair=xlm-usdc&days=0",
        "pair=xlm-usdc&days=1&days=1",
        "pair=unknown&days=30",
    ] {
        assert!(timeline::window(query).is_err());
    }
}

#[test]
fn demo_plan_evidence_matches_reference() {
    for case in arr(&DATA["demo"]["cases"]) {
        for obj in ["capital", "robust"] {
            let mut p = case["params"].clone();
            p["objective"] = obj.into();
            let expected = &case["references"][obj];
            let r = planner::plan(&p).unwrap();
            assert_eq!(r["plan_id"], expected["expected_plan_id"]);
            assert_eq!(r["state"], expected["expected_state"]);
            assert_eq!(
                r["recommendation"]["spent_quote_value"],
                expected["expected_spent_quote"]
            );
            assert_eq!(r["execution_authorized"], false);
        }
    }
}

#[test]
fn reject_cross_market_and_non_decimal_plans() {
    let mut p = DATA["demo"]["cases"][0]["params"].clone();
    p["objective"] = "robust".into();
    for bad in [
        json!("NaN"),
        json!("-1"),
        json!("1e9"),
        json!(false),
        json!(100),
        json!("0.00000001"),
    ] {
        p["trade_quote"] = bad;
        assert!(planner::plan(&p).is_err());
    }
    p["trade_quote"] = "100".into();
    p["pair_id"] = "aqua-usdc".into();
    assert!(planner::plan(&p).is_err());
}

#[test]
fn funded_amounts_stay_on_grid_and_under_cap() {
    for (x, y) in [(1, 3), (7, 11), (1000000000, 1), (1, 1000000000)] {
        let pool = Pool {
            x: d(x),
            y: d(y),
            fee: d(30),
            aqua: false,
        };
        for rate in [dec("0.000000000001"), dec("0.1155"), d(1000000000)] {
            for cap in [d(0), dec("0.0000001"), dec("7.9999999"), d(1000000000)] {
                let a = pool.fund(cap, rate);
                assert_eq!(a.x, a.x.down());
                assert_eq!(a.quote, a.quote.down());
                assert!(a.x >= d(0) && a.quote >= a.y && a.x * rate + a.quote <= cap);
            }
        }
    }
}

#[test]
fn judge_download_carries_product_and_matching_denominators() {
    let t = &tour::TOUR;
    assert_eq!(t["product"], "DepthAtlas");
    assert_eq!(t["history"][3]["summary"][0]["method"], "depthatlas");
    assert_eq!(t["history"][3]["summary"][0]["windows"], 12);
    assert_eq!(t["history"][3]["summary"][3]["windows"], 9);
    assert_eq!(t["history"][3]["windows"][0].get("quotehive"), None);
    let mut body = (**t).clone();
    let digest = body.as_object_mut().unwrap().remove("report_id").unwrap();
    assert_eq!(digest, hash(&body));
}
