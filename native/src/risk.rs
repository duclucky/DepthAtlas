//! Separate public observations from model assumptions. No interpolation across missing feeds.
use crate::{decimal::*, math::Market, recorder::*, *};
use reqwest::blocking::Client;
pub(crate) fn catalog() -> Vec<String> {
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
    let mut dex = None;
    let mut valid = std::collections::BTreeMap::new();
    for f in feeds {
        let mut v = f.clone();
        let Some(t) = f["published_ms"].as_i64() else {
            continue;
        };
        let limit = match f["provider"].as_str() {
            Some("Reflector" | "Reflector DEX") => 900000,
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
        let relative = f["provider"] == "Reflector DEX";
        let good = f["unit"] == if relative { "USDC" } else { "USD" }
            && t > 0
            && t <= f["at"].as_i64().unwrap_or_default()
            && t <= clock
            && clock - t <= limit
            && price > d(0);
        v["accepted"] = good.into();
        v["max_age_ms"] = limit.into();
        if good && relative {
            dex = Some(p.to_owned());
        } else if good {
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
    json!({"dex_usdc":dex,"state":state,"price_usd":mid,"spread_bps":spread,"feeds":checked})
}
// Two-sided SDEX midpoints are independent of native pool reserves, not oracle attestations.
// Bridge only through an already anchored asset. Do not recursively promote book quotes.
fn references(frame: &V, book: &V, assets: &mut [V], slot: i64) {
    let circle = scan::name(&DATA["pairs"][0]["quote"]);
    let usd = assets
        .iter()
        .find(|a| a["asset"] == circle)
        .and_then(|a| a["price_usd"].as_str())
        .map(dec);
    let mut anchors = std::collections::BTreeMap::new();
    for a in assets.iter_mut() {
        if let Some(p) = a["price_usd"].as_str() {
            anchors.insert(key(&a["asset"]).to_string(), (dec(p), "TWO_USD_FEEDS"));
        } else if let Some(p) = a["dex_usdc"].as_str().map(dec)
            && let Some(peg) = usd
            && a["state"] != "DIVERGENT"
        {
            let value = p * peg;
            a["reference_usd"] = value.full().into();
            a["reference_kind"] = "REFLECTOR_DEX_VIA_USDC".into();
            anchors.insert(key(&a["asset"]).to_string(), (value, "SINGLE_DEX_FEED"));
        }
    }
    for a in assets {
        let id = key(&a["asset"]).to_owned();
        let mut best = None;
        for (i, (base, quote)) in scan::edges().into_iter().enumerate() {
            let (other, invert) = if id == base {
                (quote, false)
            } else if id == quote {
                (base, true)
            } else {
                continue;
            };
            let Some(&(unit, kind)) = anchors.get(&other) else {
                continue;
            };
            let k = KEYS[i];
            let m = Market::read(&frame["markets"][k]);
            if venues::compare_book(book, i, &frame["proof"]["sources"][k], slot, m, d(1), d(1))
                .is_err()
            {
                continue;
            }
            let s = &book["rows"][k]["source"];
            if let Some((mid, spread)) = book_mid(&s["body"], invert)
                && best.as_ref().is_none_or(|(gap, _)| spread < *gap)
            {
                best = Some((
                    spread,
                    json!({"pair":k,"via":other,"anchor":kind,"usd":(mid*unit).full(),"spread_bps":spread.bps(),"ledger":s["ledger"],"observed_ms":s["observed_ms"],"source":s["url"],"wide":spread>d(500)}),
                ));
            }
        }
        if let Some((_, b)) = best {
            a["book_reference"] = b;
        }
    }
}
fn book_mid(v: &V, invert: bool) -> Option<(D, D)> {
    let price = |s: &str| -> Option<D> {
        let r = &v[s][0]["price_r"];
        let n = pos(&r["n"]).ok()?;
        let den = pos(&r["d"]).ok()?;
        if n > i32::MAX as i64 || den > i32::MAX as i64 {
            return None;
        }
        Some(d(n) / d(den))
    };
    let (b, a) = (price("bids")?, price("asks")?);
    if b >= a {
        return None;
    }
    let (lo, hi) = if invert { (d(1) / a, d(1) / b) } else { (b, a) };
    Some(((lo + hi) / d(2), (hi - lo) * d(20000) / (hi + lo)))
}
#[test]
fn separate_marks() {
    let v = json!({"bids":[{"price_r":{"n":2,"d":1}}],"asks":[{"price_r":{"n":4,"d":1}}]});
    assert_eq!(book_mid(&v, false).unwrap().0, d(3));
    assert_eq!(book_mid(&v, true).unwrap().0, dec("0.375"));
    assert!(book_mid(&json!({}), false).is_none());
    let dex = json!({"provider":"Reflector DEX","unit":"USDC","published_ms":1000,"at":1000,"price":"0.1"});
    let usd =
        json!({"provider":"RedStone","unit":"USD","published_ms":1000,"at":1000,"price":"0.1"});
    let x = consensus(&[dex.clone(), usd], 1001);
    assert_eq!(x["dex_usdc"], "0.1");
    assert!(x["price_usd"].is_null());
    assert!(consensus(&[dex], 902000)["dex_usdc"].is_null());
}
pub(crate) fn review(frame: &V, extra: &V, book: &V, slot: i64, hosted: bool) -> V {
    let src = &frame["proof"]["sources"]["xlm-usdc"];
    let risk = &extra["risk"];
    let now = feed::now();
    let mut assets = catalog()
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
    references(frame, book, &mut assets, slot);
    let ref_price = |asset: &str| {
        assets.iter().find(|a| a["asset"] == asset).and_then(|a| {
            a["price_usd"]
                .as_str()
                .map(|s| (dec(s), "DUAL_USD"))
                .or_else(|| {
                    a["reference_usd"]
                        .as_str()
                        .map(|s| (dec(s), "SINGLE_DEX_FEED"))
                })
        })
    };
    let mut gaps = json!({});
    for (i, (a, b)) in scan::edges().iter().enumerate() {
        if let (Some((x, base)), Some((y, quote))) = (ref_price(a), ref_price(b)) {
            let mid = Market::read(&frame["markets"][KEYS[i]]).price;
            let delta = (mid * y / x - d(1)).abs() * d(10000);
            gaps[KEYS[i]] = json!({"base_source":base,"quote_source":quote,"gap_bps":delta.bps(),"alert":delta>d(100)})
        }
    }
    json!({"assets":assets,"market_deviations":gaps,"as_of_ms":if hosted{Some(now)}else{None},"status":if !hosted{"ARCHIVE"}else if risk.is_null(){"UNAVAILABLE"}else{"RECORDED"}})
}
#[test]
fn reject_bad_consensus() {
    let a = json!({"provider":"Reflector","unit":"USD","price":"1","at":4000000,"published_ms":3999000});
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
