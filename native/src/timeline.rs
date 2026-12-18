//! Market history uses the last recorded clock, never today's time.
use crate::{benchmark::RECORDING, decimal::*, *};
use std::collections::BTreeMap;
pub(crate) fn point(x: &V, prior: Option<&V>, slot: i64, observed: &V) -> V {
    let mut alerts = arr(&x["anomalies"]).clone();
    let gaps = &x["coverage"];
    let complete = arr(gaps).is_empty();
    let mut change = V::Null;
    if complete && !x["top_pct"].is_null() && val(&x["top_pct"]) >= d(90) {
        alerts.push("CONCENTRATION".into())
    }
    if let Some(y) = prior {
        let pools = |r: &V| {
            arr(&r["pools"])
                .iter()
                .map(|p| {
                    (
                        (p["venue"].clone().to_string(), p["id"].to_string()),
                        p.clone(),
                    )
                })
                .collect::<BTreeMap<_, _>>()
        };
        let new = pools(x);
        let old = pools(y);
        if new.keys().ne(old.keys()) || gaps != &y["coverage"] {
            alerts.push("COVERAGE_CHANGED".into())
        } else if new
            .iter()
            .any(|(k, p)| p != &old[k] && p["ledger"].as_i64() <= old[k]["ledger"].as_i64())
        {
            alerts.push("LEDGER_CONFLICT".into())
        } else if complete
            && !x["depth"].is_null()
            && !y["depth"].is_null()
            && val(&y["depth"]) > d(0)
        {
            let diff = (val(&x["depth"]) / val(&y["depth"]) - d(1)) * d(100);
            let n = (diff.abs() * d(10000) + dec("0.5")).int();
            change = format!(
                "{}{}.{:04}",
                if diff < d(0) { "-" } else { "" },
                n / 10000,
                n % 10000
            )
            .into();
            if diff <= d(-10) {
                alerts.push("DEPTH_DOWN".into())
            }
        }
        if !x["native_price"].is_null()
            && !y["native_price"].is_null()
            && val(&y["native_price"]) > d(0)
            && (val(&x["native_price"]) / val(&y["native_price"]) - d(1)).abs() >= dec("0.1")
        {
            alerts.push("PRICE_JUMP".into())
        }
    }
    let bar = &x["bar"];
    json!({"slot":slot,"price":x["native_price"],"depth":x["depth"],"top_pct":x["top_pct"],"top_venue":x["top_venue"],
 "volume":bar["base_volume"],"trades":bar["trades"],"volume_state":bar["state"].as_str().unwrap_or("UNAVAILABLE"),
 "gaps":gaps,"alerts":alerts,"depth_change_pct":change,"observed_ms":observed})
}
pub fn window(query: &str) -> Res<V> {
    let (id, days) = query
        .strip_prefix("pair=")
        .and_then(|x| x.split_once("&days="))
        .ok_or("QUERY")?;
    let days = match days {
        "1" => 1,
        "7" => 7,
        "30" => 30,
        _ => return Err("WINDOW"),
    };
    let i = KEYS.iter().position(|k| *k == id).ok_or("PAIR")?;
    let pair = &DATA["pairs"][i];
    let at = RECORDING["at"].as_i64().unwrap();
    let step = 300000;
    let end = at / step * step;
    let expected = days * 288;
    let first = end + step - expected * step;
    let mut points = vec![];
    let mut partial = 0;
    let mut adjacent = 0;
    let mut bars = 0;
    let mut usable = 0;
    let mut last = None;
    let mut previous = None;
    let mut recent = None;
    for row in arr(&RECORDING["samples"]) {
        let slot = row["slot"].as_i64().unwrap();
        if slot < first || slot > end {
            continue;
        }
        if row["state"] != "COMPLETE" {
            partial += 1
        }
        if row["usable"] == true {
            usable += 1;
            if last == Some(slot - step) {
                adjacent += 1
            }
            last = Some(slot)
        }
        let x = &row["rows"][i];
        if x["pair_id"] != id {
            return Err("DATA");
        }
        let p = point(
            x,
            if recent == Some(slot - step) {
                previous
            } else {
                None
            },
            slot,
            &row["observed_ms"],
        );
        if p["volume_state"] == "OBSERVED" {
            bars += 1
        }
        points.push(p);
        previous = Some(x);
        recent = Some(slot);
    }
    let mut latest = arr(&RECORDING["samples"]).last().unwrap().clone();
    for s in latest["sources"]
        .as_object_mut()
        .unwrap()
        .values_mut()
        .filter(|x| !x.is_null())
    {
        s["freshness"]["analyzed_ms"] = at.into();
        s["freshness"]["capture_age_ms"] = (at - s["observed_ms"].as_i64().unwrap()).into();
    }
    for sample in latest["rows"].as_array_mut().unwrap() {
        if !sample["bar"].is_null() {
            let f = &mut sample["bar"]["freshness"];
            f["analyzed_ms"] = at.into();
            f["capture_age_ms"] = (at - f["observed_ms"].as_i64().unwrap()).into();
        }
    }
    Ok(
        json!({"kind":"MARKET_HISTORY","network":"MAINNET","policy_id":POLICY,"analyzed_ms":at,"archived":true,
 "execution_authorized":false,"draft_authorized":false,"network_called":false,"claim_status":"INFERRED",
 "pair_id":id,"base":pair["base"],"quote":pair["quote"],"days":days,"step_ms":step,"start_ms":first,"end_slot_ms":end,
 "expected":expected,"slots":points.len(),"missing":expected-points.len()as i64,"interrupted":0,"damaged":0,"partial":partial,
 "usable":usable,"adjacent":adjacent,"bars":bars,"latest":latest,"points":points,"last_state":latest["state"],
 "stalled":end-recent.ok_or("EMPTY")?>step}),
    )
}
