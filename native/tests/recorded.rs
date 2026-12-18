use depthatlas::{recorder::*, *};
use rusqlite::Connection;
use serde_json::{Value as V, json};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};
fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../.quotehive/mainnet-readonly/benchmark-1305ccacce49.sqlite3")
}
const AT: i64 = 1797544529642;

#[test]
fn frozen_readback() {
    let p = fixture();
    if !p.exists() {
        eprintln!("External recorder fixture missing");
        return;
    }
    assert_eq!(
        hex::encode(sha2::Sha256::digest(std::fs::read(&p).unwrap())),
        "1305ccacce49eee20bce74dd2266c96a659e0830cb666dc4c2ded25deb99c41c"
    );
    let get = |task: &str, arg: &str| history::read(&p, task, arg, 1, AT).unwrap();
    let ready = get("status", "native");
    assert_eq!(ready["ready"], true);
    assert_eq!(
        history::read(&p, "status", "native", 1, AT + 600000).unwrap()["state"],
        "STALLED"
    );
    for k in KEYS {
        let a = get("timeline", k);
        let old = timeline::window(&format!("pair={k}&days=1")).unwrap();
        assert_eq!(a["points"], old["points"]);
        assert_eq!(a["slots"], 168)
    }
    for task in ["scanner", "benchmark", "comparison", "intelligence"] {
        let result = get(task, "native");
        assert_eq!(result["slot"], ready["slot"]);
        if task == "benchmark" {
            let w = benchmark::windows(
                &result["anchors"],
                math::Args {
                    budget: decimal::d(100000),
                    trade: decimal::d(100),
                    target: decimal::d(100),
                    robust: false,
                },
                50,
            );
            assert_eq!(w.len(), 12);
            assert_eq!(
                benchmark::summary(&w, &fire::ALL)[0]["pass_pct"],
                "65.7407407"
            )
        }
        if task == "scanner" {
            let f = &result["frames"][1];
            feed::validate(f, AT).unwrap();
            let baseline = &benchmark::RECORDING["frames"][12];
            for k in KEYS {
                for field in [
                    "pools",
                    "excluded",
                    "shares",
                    "reference",
                    "base_usdc",
                    "quote_usdc",
                ] {
                    assert_eq!(
                        f["markets"][k][field], baseline["markets"][k][field],
                        "{k} {field}"
                    )
                }
            }
            assert_eq!(f["proof"], baseline["proof"]);
        }
    }
    for days in [1, 3, 7] {
        let x = history::read(&p, "performance", "native", days, AT).unwrap();
        assert_eq!(arr(&x["anchors"]["frames"]).len(), days as usize * 24 + 1);
        assert_eq!(x["anchors"]["coverage"]["missing_anchors"], days * 24 - 13);
    }
    assert!(history::read(&p, "performance", "native", 30, AT).is_err());
    let intel = get("intelligence", "aqua");
    assert_eq!(arr(&intel["folds"]).len(), 8);
}

#[test]
fn single_writer_stop_recovery_and_corruption() {
    let tmp = std::env::temp_dir().join(format!(
        "depthatlas-check-{}-{}",
        std::process::id(),
        feed::now()
    ));
    std::fs::create_dir(&tmp).unwrap();
    let db = tmp.join("history.sqlite3");
    let first = AT / STEP * STEP;
    assert!(history::begin(&db, first).unwrap());
    assert!(!history::begin(&db, first + 1000).unwrap());
    let c = Connection::open(&db).unwrap();
    c.execute("UPDATE control SET stop=1", []).unwrap();
    assert!(!history::begin(&db, first + STEP).unwrap());
    assert_eq!(history::probe(&db).unwrap()["state"], "STOPPED");
    c.execute("UPDATE control SET stop=0", []).unwrap();
    let next = first + STEP;
    assert!(history::begin(&db, next).unwrap());
    assert_eq!(
        c.query_row("SELECT state FROM cycles WHERE slot=?", [first], |r| r
            .get::<_, String>(
            0
        ))
        .unwrap(),
        "INTERRUPTED"
    );
    let m = |s| json!({"started_ms":s,"slot":s,"observed_ms":s+1,"state":"PARTIAL","ids":{},"rows":KEYS.map(|k|json!({"pair_id":k}))});
    assert!(history::save(&db, &m(first), &BTreeMap::new()).is_err());
    let mut broken = m(next);
    broken["ids"] = json!({"bad":"invalid"});
    let raw = BTreeMap::from([("bad".to_owned(), json!({}))]);
    assert!(history::save(&db, &broken, &raw).is_err());
    history::save(&db, &m(next), &BTreeMap::new()).unwrap();
    assert!(history::save(&db, &m(next), &BTreeMap::new()).is_err());
    assert_eq!(
        history::read(&db, "status", "native", 1, next + 2).unwrap()["state"],
        "DEGRADED"
    );
    c.execute("UPDATE cycles SET checksum='corrupt' WHERE slot=?", [next])
        .unwrap();
    assert!(history::read(&db, "status", "native", 1, next + 2).is_err());
    assert!(history::begin(&db, next + 30 * DAY).unwrap());
    assert_eq!(
        c.query_row("SELECT count(*) FROM cycles", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    drop(c);
    std::fs::remove_file(db).unwrap();
    std::fs::remove_dir(tmp).unwrap();
}

#[test]
fn missing_trade_bar_preserves_reserves_but_blocks_recorded_decisions() {
    let path = std::env::temp_dir().join(format!(
        "depthatlas-gap-{}-{}.sqlite3",
        std::process::id(),
        feed::now()
    ));
    let slot = AT / STEP * STEP;
    let observed = slot + 40000;
    assert!(history::begin(&path, slot).unwrap());
    let rows = KEYS.map(|k| {
        json!({
            "pair_id": k, "native_price": "1.003", "depth": "42000",
            "coverage": [], "anomalies": [], "pools": [], "bar": null
        })
    });
    let partial = json!({
        "slot": slot, "started_ms": slot, "observed_ms": observed,
        "state": "PARTIAL", "usable": true, "rows": rows, "sources": {},
        "ids": {}, "failures": KEYS.map(|k| format!("bar/{k}"))
    });
    history::save(&path, &partial, &BTreeMap::new()).unwrap();
    let read = |task, arg| history::read(&path, task, arg, 1, observed + 1);
    let status = read("status", "native").unwrap();
    assert_eq!(status["pairs"], 9);
    assert_eq!(status["ready"], false);
    assert_eq!(status["state"], "DEGRADED");
    for task in ["scanner", "benchmark", "comparison", "intelligence"] {
        assert!(read(task, "native").is_err());
    }
    let t = read("timeline", "xlm-yxlm").unwrap();
    assert_eq!(t["partial"], 1);
    assert_eq!(t["bars"], 0);
    let point = &t["points"][0];
    assert_eq!(point["depth"], "42000");
    assert_eq!(point["volume_state"], "UNAVAILABLE");
    assert!(point["volume"].is_null() && point["trades"].is_null());
    std::fs::remove_file(path).unwrap();
}

#[test]
fn bad_input_and_cross_network_rejected() {
    assert!(wire::exact(br#"{"a":1,"a":2}"#).is_err());
    assert!(envelope(&json!({"network":"TESTNET"}), "POOL_CAPTURE", "").is_err());
    assert!(bar(0, AT, &V::Null, AT).is_err());
    assert!(history::read(&fixture(), "timeline", "xlm-usdc", 31, AT).is_err());
}
use sha2::Digest;
