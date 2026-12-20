//! Separate public observations from model assumptions. No interpolation across missing feeds.
use crate::{decimal::*, math::Market, recorder::*, *};
use reqwest::blocking::Client;
fn catalog() -> Vec<String> {
    scan::edges()
        .into_iter()
        .flat_map(|(a, b)| [a, b])
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect()
}
fn url(asset: &str) -> Option<String> {
    let (code, issuer) = asset.split_once(':')?;
    Some(format!("{H}assets?asset_code={code}&asset_issuer={issuer}"))
}
pub(crate) fn collect(c: &Client, slot: i64) -> V {
    let mut flags = json!({});
    let feeds = soroban::quotes(c, slot).unwrap_or_default();
    for asset in catalog() {
        if feed::now() - slot > 105000 {
            break;
        }
        let Some(u) = url(&asset) else { continue };
        let Ok((r, Some(seq))) = fetch(c, &u, &V::Null) else {
            continue;
        };
        let a = &r["_embedded"]["records"][0];
        if let (Some(code), Some(issuer)) = (a["asset_code"].as_str(), a["asset_issuer"].as_str())
            && format!("{code}:{issuer}") == asset
            && [
                "auth_required",
                "auth_immutable",
                "auth_revocable",
                "auth_clawback_enabled",
            ]
            .iter()
            .all(|k| a["flags"][k].is_boolean())
        {
            flags[asset] = json!({"at":feed::now(),"ledger":seq,"url":u,"flags":a["flags"]})
        }
    }
    json!({"flags":flags,"feeds":feeds})
}
fn consensus(feeds: &[V], clock: i64) -> V {
    let mut checked = vec![];
    let mut valid = std::collections::BTreeMap::new();
    for f in feeds {
        let mut v = f.clone();
        let Some(t) = f["published_ms"].as_i64() else {
            continue;
        };
        let limit = match f["provider"].as_str() {
            Some("Reflector") => 900000,
            Some("RedStone") => 3600000,
            _ => continue,
        };
        let p = key(&f["price"]);
        if p.len() > 27
            || !p.bytes().all(|x| x.is_ascii_digit() || x == b'.')
            || p.matches('.').count() > 1
            || p == "."
            || p.is_empty()
        {
            continue;
        }
        let price = dec(p);
        let good = t > 0
            && t <= f["at"].as_i64().unwrap_or_default()
            && t <= clock
            && clock - t <= limit
            && price > d(0);
        v["accepted"] = good.into();
        v["max_age_ms"] = limit.into();
        if good {
            valid.insert(key(&f["provider"]), price);
        }
        checked.push(v);
    }
    let mut mid = None;
    let mut spread = None;
    let state = if valid.len() < 2 {
        "INSUFFICIENT"
    } else {
        let a = valid["Reflector"];
        let b = valid["RedStone"];
        let avg = (a + b) / d(2);
        let gap = (a - b).abs() * d(10000) / avg;
        spread = Some(gap.bps());
        if gap > d(100) {
            "DIVERGENT"
        } else {
            mid = Some(avg.full());
            "AGREED"
        }
    };
    json!({"state":state,"price_usd":mid,"spread_bps":spread,"feeds":checked})
}
pub(crate) fn review(frame: &V, extra: &V, slot: i64, hosted: bool) -> V {
    let src = &frame["proof"]["sources"]["xlm-usdc"];
    let risk = &extra["risk"];
    let now = feed::now();
    let assets = catalog()
        .into_iter()
        .map(|asset| {
            let row = &risk["flags"][&asset];
            let flag = if routes::timely(row, slot, src)
                && row["url"].as_str() == url(&asset).as_deref()
            {
                row.clone()
            } else {
                V::Null
            };
            let feeds = risk["feeds"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|f| f["asset"] == asset && routes::timely(f, slot, src))
                .cloned()
                .collect::<Vec<_>>();
            let mut v = consensus(&feeds, now);
            v["asset"] = asset.clone().into();
            v["issuer_controls"] = flag;
            if asset == scan::name(&DATA["pairs"][0]["quote"]) && v["price_usd"].is_string() {
                let b = (val(&v["price_usd"]) - d(1)).abs() * d(10000);
                v["peg_gap_bps"] = b.bps().into();
                v["depeg_alert"] = (b > d(100)).into()
            }
            v
        })
        .collect::<Vec<_>>();
    let ref_price = |asset: &str| {
        assets
            .iter()
            .find(|a| a["asset"] == asset)
            .and_then(|a| a["price_usd"].as_str())
            .map(dec)
    };
    let mut gaps = json!({});
    for (i, (a, b)) in scan::edges().iter().enumerate() {
        if let (Some(x), Some(y)) = (ref_price(a), ref_price(b)) {
            let mid = Market::read(&frame["markets"][KEYS[i]]).price;
            let delta = (mid * y / x - d(1)).abs() * d(10000);
            gaps[KEYS[i]] = json!({"gap_bps":delta.bps(),"alert":delta>d(100)})
        }
    }
    json!({"assets":assets,"market_deviations":gaps,"as_of_ms":if hosted{Some(now)}else{None},"status":if !hosted{"ARCHIVE"}else if risk.is_null(){"UNAVAILABLE"}else{"RECORDED"}})
}
#[test]
fn reject_bad_consensus() {
    let a = json!({"provider":"Reflector","price":"1","at":4000000,"published_ms":3999000});
    let mut b = a.clone();
    b["provider"] = "RedStone".into();
    let state = |b: V| consensus(&[a.clone(), b], 4000000)["state"].clone();
    assert_eq!(state(b.clone()), "AGREED");
    assert_eq!(state(a.clone()), "INSUFFICIENT");
    b["price"] = "0.95".into();
    assert_eq!(state(b.clone()), "DIVERGENT");
    b["published_ms"] = json!(1);
    assert_eq!(state(b.clone()), "INSUFFICIENT");
    b["published_ms"] = json!(4000001);
    assert_eq!(state(b), "INSUFFICIENT");
    assert_eq!(catalog().len(), 9);
}
