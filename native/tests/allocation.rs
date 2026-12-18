use depthatlas::{allocation, benchmark::RECORDING, decimal::*, *};
use serde_json::{Value as V, json};

fn params(mode: &str) -> V {
    json!({"dataset":"bundle","budget_usdc":"100000","trade_usdc":"100","target_bps":"100","include_aquarius":false,
 "objective":mode,"exit_pct":50,"asset_id":"all","priority_pair":"","allocator":"v2"})
}
fn replay(mode: &str) -> V {
    let mut p = params(mode);
    p["hours"] = 12.into();
    p["observed_ms"] = RECORDING["frames"][12]["proof"]["observed_ms"].clone();
    allocation::run(&p, true, false).unwrap()
}
#[test]
fn sslx_buffer_and_baselines() {
    let r = replay("capital");
    let counts = |key: &str| {
        arr(&r["windows"])
            .iter()
            .map(|w| w["results"][key]["covered"].as_i64().unwrap())
            .sum::<i64>()
    };
    assert_eq!(counts("depthatlas"), 71);
    assert_eq!(counts("equal"), 36);
    assert_eq!(counts("nearest"), 72);
    assert_eq!(counts("buffered"), 72);
    let sslx = |method: &str| {
        arr(&r["windows"][1]["results"][method]["rows"])
            .iter()
            .find(|x| x["pair_id"] == "sslx-usdc")
            .unwrap()["met"]
            .clone()
    };
    assert_eq!(sslx("depthatlas"), false);
    assert_eq!(sslx("buffered"), true);
}
#[test]
fn frontier_and_caps() {
    for mode in ["capital", "coverage", "robust"] {
        let r = allocation::run(&params(mode), false, false).unwrap();
        let plan = &r["plan"];
        assert_eq!(r["execution_authorized"], false);
        assert!(plan["units"].as_u64().unwrap() <= 90);
        assert!(val(&plan["spent_usdc"]) <= d(100000));
        if mode == "capital" {
            assert_eq!(plan["units"], 65)
        }
        if mode == "coverage" {
            assert_eq!(plan["units"], 90)
        }
        for pair in arr(&plan["frontier"]).windows(2) {
            assert!(pair[0]["units"].as_u64() < pair[1]["units"].as_u64());
            assert!(pair[0]["covered"].as_u64() < pair[1]["covered"].as_u64());
        }
    }
}

#[test]
fn demand_floor_priority_and_missing_bars() {
    let mut p = params("demand");
    p["min_turnover_pct"] = "1".into();
    let r = allocation::run(&p, false, false).unwrap();
    let plan = &r["plan"];
    let find = |v: &V| {
        arr(&v["rows"])
            .iter()
            .find(|x| x["pair_id"] == "usdc-usdx")
            .unwrap()
            .clone()
    };
    assert_eq!(find(plan)["units"], 0);
    assert_eq!(find(plan)["demand_status"], "BELOW_FLOOR");
    assert!(val(&plan["volume_coverage_pct"]) <= d(100));
    p["priority_pair"] = "usdc-usdx".into();
    let next = allocation::run(&p, false, false).unwrap();
    assert_eq!(find(&next["plan"])["state"], "RESTORED");
    assert_eq!(find(&next["plan"])["demand_status"], "PRIORITY");
    p["priority_pair"] = "".into();
    p["hours"] = 12.into();
    p["observed_ms"] = RECORDING["frames"][12]["proof"]["observed_ms"].clone();
    let replay = allocation::run(&p, true, false).unwrap();
    assert!(replay["windows"][0]["results"]["volume"].is_null());
    assert!(replay["summary"][3]["windows"].as_i64().unwrap() < 12);
    assert!(replay["windows"][0]["results"]["depthatlas"]["volume_coverage_pct"].is_null());
    p["min_turnover_pct"] = "-1".into();
    assert!(allocation::run(&p, true, false).is_err());
}

#[test]
fn issuer_replays_reallocate_all_caps_and_separate_issuers() {
    let mut p = params("capital");
    let graph = scan::edges();
    let aqua = &graph[1].1;
    p["asset_id"] = json!(aqua);
    let r = allocation::run(&p, false, false).unwrap();
    assert_eq!(arr(&r["pairs"]).len(), 4);
    let global = allocation::run(&params("capital"), false, false).unwrap();
    assert!(arr(&r["plan"]["rows"]).iter().any(|x| {
        arr(&global["plan"]["rows"])
            .iter()
            .any(|y| x["pair_id"] == y["pair_id"] && x["units"] != y["units"])
    }));
    p["hours"] = 12.into();
    p["observed_ms"] = r["frame"]["observed_ms"].clone();
    let h = allocation::run(&p, true, false).unwrap();
    for w in arr(&h["windows"]) {
        for (name, m) in w["results"].as_object().unwrap() {
            let rows = arr(&m["rows"]);
            assert_eq!(rows.len(), 4);
            assert!(
                rows.iter()
                    .all(|x| arr(&r["pairs"]).contains(&x["pair_id"]))
            );
            let used = rows
                .iter()
                .map(|x| x["units"].as_u64().unwrap())
                .sum::<u64>();
            assert!(used <= 90);
            if name == "equal" {
                assert_eq!(used, 90)
            }
        }
    }
    let circle = &graph[0].1;
    for id in [&graph[5].0, &graph[5].1] {
        p["asset_id"] = json!(id);
        let h = allocation::run(&p, true, false).unwrap();
        if id != circle {
            assert_eq!(h["pairs"], json!(["usdc-usdc"]))
        } else {
            assert!(arr(&h["pairs"]).len() > 1)
        }
    }
}
#[test]
fn reject_mixed_scopes_and_disallowed_inputs() {
    for (k, v) in [
        ("asset_id", json!("USDC")),
        ("allocator", json!("v1")),
        ("target_bps", json!(0)),
        ("include_aquarius", json!(true)),
        ("priority_pair", json!("aqua-lsp")),
        ("sign", json!(true)),
        ("dataset", json!("history")),
    ] {
        let mut p = params("capital");
        p[k] = v;
        assert!(allocation::run(&p, false, false).is_err(), "{k}");
    }
    let mut p = params("demand");
    p["min_turnover_pct"] = "0".into();
    p["asset_id"] = "native".into();
    p["priority_pair"] = "aqua-lsp".into();
    assert!(allocation::run(&p, false, false).is_err());
    p["priority_pair"] = "".into();
    p["hours"] = 12.into();
    p["observed_ms"] = 123.into();
    assert!(allocation::run(&p, true, false).is_err());
}
