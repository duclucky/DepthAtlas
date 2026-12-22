//! One read-only Horizon depth collector and a separate, offline comparison.
//! The collector has no history DB mount. The web reader has no network client.
use crate::{
    decimal::*,
    math::{Args, Market, Pool},
    recorder::*,
    *,
};
use std::{fs, time::Duration};

fn path(slot: i64) -> String {
    format!("/books/{}.json", slot / STEP % 3)
}
fn capture(slot: i64) -> Res<V> {
    let c = client()?;
    let head = || -> Res<i64> {
        let (root, _) = fetch(&c, H, &V::Null)?;
        check(root["network_passphrase"] == NETWORK)?;
        pos(&root["history_latest_ledger"])
    };
    let first = head()?;
    let mut rows = json!({});
    for (i, k) in KEYS.iter().enumerate() {
        if feed::now() >= slot + STEP {
            return Err("LATE");
        }
        let url = book_url(i);
        if let Ok((body, Some(ledger))) = fetch(&c, &url, &V::Null) {
            let row = json!({"body":body,"url":url,"observed_ms":feed::now(),"ledger":ledger});
            rows[*k] = json!({"source":row,"sha256":hash(&row)});
        }
    }
    let end = head()?;
    check(end >= first && feed::now() < slot + STEP)?;
    Ok(json!({"network":NETWORK,"slot":slot,"first":first,"end":end,"rows":rows}))
}
fn context_path(slot: i64) -> String {
    format!("/books/context-{}.json", slot / STEP % 3)
}
fn context(slot: i64) -> Option<V> {
    parse_context(context_path(slot), slot)
}
fn parse_context(path: String, slot: i64) -> Option<V> {
    if fs::metadata(&path).ok()?.len() > 2_000_000 {
        return None;
    }
    let mut data = wire::exact(&fs::read(path).ok()?).ok()?;
    let id = data.as_object_mut()?.remove("report_id")?;
    (id == hash(&data) && data["slot"] == slot && data["network"] == NETWORK).then_some(data)
}
#[test]
#[ignore = "public read-only probes"]
fn probes() {
    let c = client().unwrap();
    let slot = feed::now();
    let v = std::thread::scope(|scope| {
        let a = scope.spawn(|| routes::axes(&c, slot));
        let r = scope.spawn(|| risk::collect(&c, slot));
        let aq = scope.spawn(|| soroban::aqua_checks(&c, slot));
        let h = scope.spawn(|| routes::collect(&c, slot));
        (
            a.join().unwrap(),
            r.join().unwrap(),
            aq.join().unwrap(),
            h.join().unwrap(),
        )
    });
    eprintln!(
        "AXIS {:?} feeds {} flags {} pools {:?} paths {}",
        v.0.as_object().unwrap().keys(),
        v.1["feeds"],
        v.1["flags"].as_object().unwrap().len(),
        v.2.map(|x| x
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), arr(&v["samples"]).len()))
            .collect::<Vec<_>>()),
        v.3.as_object().unwrap().len()
    );
    assert!(
        !arr(&v.1["feeds"]).is_empty()
            && !v.0.as_object().unwrap().is_empty()
            && !v.3.as_object().unwrap().is_empty()
    )
}
const ARCHIVE: &str = "/books/history-v1";
// Atomic rotations publish a new inode. Preserve the old content without copying it.
fn preserve(dir: &std::path::Path, slot: i64, kind: &str, src: &str) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let dst = dir.join(format!("{slot}-{kind}.json"));
    if let Err(e) = fs::hard_link(src, &dst)
        && (e.kind() != std::io::ErrorKind::AlreadyExists || fs::read(&dst)? != fs::read(src)?)
    {
        return Err(e);
    }
    if kind == "book" && slot % 3600000 == 0 {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some((stamp, typ)) = name.to_str().and_then(|s| s.split_once('-')) else {
                continue;
            };
            if matches!(typ, "book.json" | "context.json")
                && stamp.len() == 13
                && stamp
                    .parse::<i64>()
                    .is_ok_and(|s| s > 0 && s % STEP == 0 && s < slot - 30 * 86400000)
            {
                fs::remove_file(entry.path())?;
            }
        }
    }
    Ok(())
}
fn archive(slot: i64, kind: &str, src: &str) {
    if let Err(error) = preserve(ARCHIVE.as_ref(), slot, kind, src) {
        eprintln!("archive {slot} {kind} {error}")
    }
}
pub(crate) fn historical(slot: i64) -> Option<(V, V)> {
    let p = format!("{ARCHIVE}/{slot}-book.json");
    if fs::metadata(&p).ok()?.len() > 6_000_000 {
        return None;
    }
    let book = wire::exact(&fs::read(p).ok()?).ok()?;
    let ctx = parse_context(format!("{ARCHIVE}/{slot}-context.json"), slot)?;
    (book["slot"] == slot && book["network"] == NETWORK).then_some((book, ctx))
}
#[test]
fn archive_keeps_rotated_bytes_and_refuses_overwrites() {
    let dir = std::env::temp_dir().join(format!(
        "depth-books-{}-{}",
        std::process::id(),
        feed::now()
    ));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("live");
    let name = path.to_str().unwrap();
    fs::write(&path, b"one").unwrap();
    preserve(&dir, 0, "book", name).unwrap();
    fs::remove_file(&path).unwrap();
    fs::write(&path, b"two").unwrap();
    assert!(preserve(&dir, 0, "book", name).is_err());
    assert_eq!(fs::read(dir.join("0-book.json")).unwrap(), b"one");
    fs::remove_dir_all(dir).unwrap();
}
fn supplement(slot: i64) -> Res<()> {
    let c = client()?;
    let root = fetch(&c, H, &V::Null)?.0;
    check(root["network_passphrase"] == NETWORK)?;
    let value = std::thread::scope(|scope| {
        let proof = scope.spawn(|| {
            soroban::protocol_evidence(
                &c,
                root["history_latest_ledger"].as_i64().unwrap_or_default(),
            )
        });
        let paths = scope.spawn(|| routes::collect(&c, slot));
        let axis = scope.spawn(|| routes::axes(&c, slot));
        let aqua = scope.spawn(|| soroban::aqua_checks(&c, slot).unwrap_or_default());
        let risk = scope.spawn(|| risk::collect(&c, slot));
        let curve = scope.spawn(|| soroban::curve(&c, slot).unwrap_or_default());
        let aq = aqua.join().unwrap_or_default();
        let activity = {
            events::observe(
                &c,
                root["history_latest_ledger"].as_i64().unwrap_or_default(),
                &aq,
            )
        };
        json!({"activity":activity,"proof":proof.join().unwrap_or_default(),"slot":slot,"network":NETWORK,"paths":paths.join().unwrap_or_default(),"axis":axis.join().unwrap_or_default(),"aqua":aq,"risk":risk.join().unwrap_or_default(),"curve":curve.join().unwrap_or_default()})
    });
    check(feed::now() - slot < STEP)?;
    let name = context_path(slot);
    let temp = format!("{name}.next");
    println!(
        "context {slot} paths {} axis {} aqua {} feeds {} curve {}",
        value["paths"].as_object().map_or(0, |r| r.len()),
        value["axis"].as_object().map_or(0, |r| r.len()),
        value["aqua"].as_object().map_or(0, |r| r.len()),
        value["risk"]["feeds"].as_array().map_or(0, |a| a.len()),
        value["curve"].as_array().map_or(0, |a| a.len())
    );
    fs::write(&temp, seal(value).to_string())
        .and_then(|_| fs::rename(temp, &name))
        .map_err(|_| "CONTEXT")?;
    archive(slot, "context", &name);
    Ok(())
}
pub fn collect() {
    let mut last = 0;
    loop {
        let now = feed::now();
        let slot = now / STEP * STEP;
        if slot > last && (7000..110000).contains(&(now - slot)) {
            last = slot;
            match supervise_job("books", move || capture(slot)) {
                Ok(data) => {
                    let p = path(slot);
                    let tmp = format!("{p}.next");
                    if fs::write(&tmp, data.to_string())
                        .and_then(|_| fs::rename(tmp, &p))
                        .is_ok()
                    {
                        archive(slot, "book", &p);
                        println!(
                            "books {slot} captured {}",
                            data["rows"].as_object().unwrap().len()
                        );
                        if let Err(e) = supervise_job("context", move || supplement(slot)) {
                            eprintln!("context {slot} {e}")
                        }
                    } else {
                        eprintln!("books {slot} write unavailable")
                    }
                }
                Err(e) => eprintln!("books {slot} {e}"),
            }
        }
        std::thread::sleep(Duration::from_secs(2))
    }
}
fn read(slot: i64) -> Option<V> {
    let path = path(slot);
    if fs::metadata(&path).ok()?.len() > 6_000_000 {
        return None;
    }
    wire::exact(&fs::read(path).ok()?).ok()
}
pub(crate) fn asset_match(actual: &V, expected: &V) -> bool {
    if expected["issuer"].is_null() {
        return actual["asset_type"] == "native"
            && actual["asset_code"].is_null()
            && actual["asset_issuer"].is_null();
    }
    let ty = if key(&expected["code"]).len() <= 4 {
        "credit_alphanum4"
    } else {
        "credit_alphanum12"
    };
    actual["asset_type"] == ty
        && actual["asset_code"] == expected["code"]
        && actual["asset_issuer"] == expected["issuer"]
}
pub(crate) fn walk(levels: &V, amount_in: D, buy: bool) -> Res<Option<D>> {
    let levels = list(levels)?;
    check(levels.len() <= 50 && amount_in > d(0))?;
    let (mut remaining, mut output) = (amount_in, d(0));
    let mut prior = None;
    for l in levels {
        let n = pos(&l["price_r"]["n"])?;
        let den = pos(&l["price_r"]["d"])?;
        check(n <= i32::MAX as i64 && den <= i32::MAX as i64)?;
        let price = d(n) / d(den);
        if let Some(prev) = prior {
            check(if buy { price > prev } else { price < prev })?
        }
        prior = Some(price);
        // Horizon asks are denominated in base, bids in counter.
        let offered = amount(&l["amount"], dec("0.0000001"), dec("922337203685.4775807"))?;
        let (pay, get) = if buy { (d(n), d(den)) } else { (d(den), d(n)) };
        if remaining > d(0) {
            let cap = (offered * pay / get).ceil();
            if remaining >= cap {
                remaining = remaining - cap;
                output = output + offered
            } else {
                output = output + (remaining * get / pay).down();
                remaining = d(0)
            }
        }
    }
    Ok((remaining == d(0) && output > d(0)).then_some(output))
}
pub(crate) fn check_book(data: &V, i: usize, source: &V, slot: i64, now: i64) -> Res<&'static str> {
    let row = &data["rows"][KEYS[i]];
    let s = &row["source"];
    check(
        data["network"] == NETWORK
            && data["slot"] == slot
            && s["url"] == book_url(i)
            && row["sha256"] == hash(s),
    )?;
    let at = pos(&s["observed_ms"])?;
    let l = pos(&s["ledger"])?;
    check(
        at <= now
            && at / STEP == slot / STEP
            && at.abs_diff(pos(&source["observed_ms"])?) <= 120000,
    )?;
    let native = pos(&source["freshness"]["observed_ledgers"][0])?;
    check(l.abs_diff(native) <= 30 && l >= pos(&data["first"])? && l <= pos(&data["end"])?)?;
    let b = &s["body"];
    check(
        asset_match(&b["base"], &DATA["pairs"][i]["base"])
            && asset_match(&b["counter"], &DATA["pairs"][i]["quote"]),
    )?;
    Ok("OBSERVED")
}
pub(crate) fn bps(out: D, expected: D) -> D {
    (d(1) - out / expected).max(d(0)) * d(10000)
}
pub(crate) fn compare_book(
    data: &V,
    i: usize,
    source: &V,
    slot: i64,
    m: Market,
    q: D,
    a: D,
) -> Res<V> {
    check_book(data, i, source, slot, feed::now())?;
    let row = &data["rows"][KEYS[i]];
    let s = &row["source"];
    let b = &s["body"];
    let buy = walk(&b["asks"], q, true)?;
    let sell = walk(&b["bids"], a, false)?;
    let (bid, ask) = (&b["bids"][0], &b["asks"][0]);
    if !bid.is_null() && !ask.is_null() {
        let px = |v: &V| d(pos(&v["price_r"]["n"]).unwrap()) / d(pos(&v["price_r"]["d"]).unwrap());
        check(px(bid) < px(ask))?
    }
    Ok(
        json!({"status":if buy.is_some()&&sell.is_some(){"FULL_DEPTH"}else{"INSUFFICIENT_DEPTH"},
 "asks":list(&b["asks"])?.len(),"bids":list(&b["bids"])?.len(),
 "buy_bps":buy.map(|x|bps(x,q/m.price).bps()),"sell_bps":sell.map(|x|bps(x,a*m.price).bps()),
 "observed_ms":s["observed_ms"],"ledger":s["ledger"],"sha256":row["sha256"],"source":s["url"]}),
    )
}

// An indicative range for two fee conventions, never eligible to displace a funded pool.
// SHA-256 of the published optimized mainnet pair, soroswap/core at 2adfed2e.
pub(crate) const SORO_PAIR: &str =
    "18051456816b66f12e773a56f77c5794fac1b1fb7ab6e22d4fad5a412770f73e";
pub(crate) fn soro_output(input: D, x: D, y: D) -> Option<D> {
    // Pair and library both round the input fee up to the next stroop.
    let net = input - (input * d(3) / d(1000)).ceil();
    let limit = dec("1701411834604692317316873.0371588");
    if net <= d(0) || x <= d(0) || y <= d(0) || x * y > limit || (x + net) * y > limit {
        return None;
    }
    let out = (net * y / (x + net)).down();
    (out > d(0) && out < y).then_some(out)
}
fn indicative(x: &V, m: Market, q: D, a: D) -> V {
    let mut info = x.clone();
    let (rx, ry) = (val(&x["x"]), val(&x["y"]));
    let reason = if q <= d(0) || a <= d(0) {
        "BELOW_UNIT"
    } else if rx <= d(0) || ry <= d(0) {
        "EMPTY_RESERVES"
    } else if x["venue"] == "soroswap" && x["wasm_hash"] == SORO_PAIR && x["stable"] == false {
        if let (Some(buy), Some(sell)) = (soro_output(q, ry, rx), soro_output(a, rx, ry)) {
            info["eligible"] = true.into();
            info["fee"] = 30.into();
            info["buy_bps"] = bps(buy, q / m.price).bps().into();
            info["sell_bps"] = bps(sell, a * m.price).bps().into();
            info["reason"] = "PINNED_MAINNET_PAIR".into();
            return info;
        }
        "OUTSIDE_QUOTE_BOUNDS"
    } else if x["venue"] == "soroswap" || x["fee"].is_null() {
        "FEE_UNVERIFIED"
    } else if x["stable"] != false {
        "STABLE_CURVE_UNVERIFIED"
    } else {
        let fee = val(&x["fee"]);
        let pool = Pool {
            x: rx,
            y: ry,
            fee,
            aqua: true,
        };
        let costs = |input: bool| {
            let swap = |v: D, buy: bool| {
                if input {
                    let net = v - (v * fee / d(10000)).ceil();
                    Pool {
                        fee: d(0),
                        aqua: false,
                        ..pool
                    }
                    .swap(net, buy)
                } else {
                    pool.swap(v, buy)
                }
            };
            json!({"buy_bps":bps(swap(q,true),q/m.price).bps(),"sell_bps":bps(swap(a,false),a*m.price).bps()})
        };
        info["fee_on_input"] = costs(true);
        info["fee_on_output"] = costs(false);
        "FEE_SIDE_UNVERIFIED"
    };
    info["reason"] = reason.into();
    info["eligible"] = false.into();
    info
}
pub(crate) fn compare(
    frame: &V,
    plan: &V,
    args: Args,
    exit: i64,
    hosted: bool,
    decision: &allocation::Decision,
) -> V {
    let proof = &frame["proof"];
    let slot = proof["started_ms"].as_i64().unwrap() / STEP * STEP;
    let data = if hosted {
        read(slot).unwrap_or_default()
    } else {
        V::Null
    };
    let extra = if hosted {
        context(slot).unwrap_or_default()
    } else {
        V::Null
    };
    compare_at(
        frame,
        plan,
        args,
        exit,
        hosted,
        decision,
        data,
        extra,
        feed::now(),
    )
}
pub(crate) fn compare_at(
    frame: &V,
    plan: &V,
    args: Args,
    exit: i64,
    hosted: bool,
    decision: &allocation::Decision,
    data: V,
    extra: V,
    at: i64,
) -> V {
    let proof = &frame["proof"];
    let slot = proof["started_ms"].as_i64().unwrap() / STEP * STEP;
    let mut rows = vec![];
    let prices = risk::review(frame, &extra, &data, slot, hosted, at);
    let gates = gates::Gates::read(frame, &extra, slot, &prices);
    let mut overlap = d(0);
    let mut complete = 0;
    for row in arr(&plan["rows"]) {
        let k = key(&row["pair_id"]);
        let i = KEYS.iter().position(|&x| x == k).unwrap();
        let v = &frame["markets"][k];
        let m = Market::read(v);
        let q = (args.trade / m.quote).down();
        let a = (q / m.price).down();
        let native = m
            .pool
            .change(Default::default(), d(100 - exit) / d(100), d(1));
        let (_, _, _, buy, sell) = math::cost(&[native], m.price, q);
        let book = if hosted {
            compare_book(&data, i, &proof["sources"][k], slot, m, q, a)
                .unwrap_or_else(|_| json!({"status":"UNAVAILABLE"}))
        } else {
            json!({"status":"NO_ARCHIVED_BOOK"})
        };
        let pools = v["venues"]["pools"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|x| {
                let mut v = indicative(x, m, q, a);
                if gates.no_factory && x["venue"] == "soroswap" {
                    v["eligible"] = false.into();
                    v["reason"] = "REGISTRY_MISMATCH".into();
                }
                v
            })
            .collect::<Vec<_>>();
        let select = |x: &V, base: D| {
            if !x.is_null() && val(x) < base {
                ("SDEX", val(x))
            } else {
                ("NATIVE", base)
            }
        };
        let (mut buy_on, mut best_buy) = select(&book["buy_bps"], buy);
        let (mut sell_on, mut best_sell) = select(&book["sell_bps"], sell);
        for pool in pools.iter().filter(|x| x["eligible"] == true) {
            if val(&pool["buy_bps"]) < best_buy {
                buy_on = "Soroswap";
                best_buy = val(&pool["buy_bps"])
            }
            if val(&pool["sell_bps"]) < best_sell {
                sell_on = "Soroswap";
                best_sell = val(&pool["sell_bps"])
            }
        }
        let pass = best_buy.max(best_sell) <= args.target;
        let redundant = pass && buy.max(sell) > args.target && val(&row["spent_usdc"]) > d(0);
        if redundant {
            overlap = overlap + val(&row["spent_usdc"])
        }
        if book["status"] == "FULL_DEPTH" {
            complete += 1
        }
        rows.push(json!({"pair_id":k,"planned_usdc":row["spent_usdc"],"native_buy_bps":buy.bps(),"native_sell_bps":sell.bps(),
       "book":book,"buy_on":buy_on,"sell_on":sell_on,"best_buy_bps":best_buy.bps(),"best_sell_bps":best_sell.bps(),
       "met_without_deposit":pass,"review_deposit":redundant,"soroban":pools,"gaps":v["venues"]["gaps"]}));
    }
    let paths = routes::analyze(
        frame, &data, &extra, slot, &mut rows, args, exit, decision, &gates,
    );
    let evidence = |x: &V| {
        if routes::timely(x, slot, &proof["sources"]["xlm-usdc"]) {
            x.clone()
        } else {
            V::Null
        }
    };
    let ready = hosted
        && rows.iter().all(|r| {
            matches!(
                r["book"]["status"].as_str(),
                Some("FULL_DEPTH" | "INSUFFICIENT_DEPTH")
            )
        })
        && extra["slot"] == slot
        && data["slot"] == slot;
    let evidence_id = hash(&json!([
        proof["sources"]
            .as_object()
            .unwrap()
            .values()
            .map(|v| &v["capture_id"])
            .collect::<Vec<_>>(),
        data,
        extra
    ]));
    let alternatives = if ready {
        decision.compare_policies(
            frame,
            &data,
            &extra,
            slot,
            &gates,
            &rows,
            &paths["allocation"],
        )
    } else {
        V::Null
    };
    json!({"input_id":evidence_id,"ready":ready,"alternatives":alternatives,"activity":evidence(&extra["activity"]),"registry":evidence(&extra["proof"]["registry"]),"bell":evidence(&extra["proof"]["bell"]),"curve":soroban::curve_review(&extra,slot,&proof["sources"]["xlm-usdc"]),"risk":prices,"paths":paths,"slot":slot,"basis":"NOMINAL_NATIVE_WITHDRAWAL_STATIC_BOOK","book_complete":complete,"rows":rows,
    "review_capital_usdc":overlap.fixed(),"historical_replay":false,"execution_authorized":false})
}

#[cfg(test)]
mod tests {
    use super::*;
    fn level(n: i64, den: i64, qty: &str) -> V {
        json!({"price_r":{"n":n,"d":den},"amount":qty})
    }
    #[test]
    fn level_walk_respects_sides_limits_and_rounding() {
        let asks = json!([level(2, 1, "1"), level(3, 1, "2")]);
        assert_eq!(walk(&asks, d(5), true).unwrap(), Some(d(2)));
        assert_eq!(walk(&asks, d(9), true).unwrap(), None);
        let bids = json!([level(2, 1, "2"), level(1, 1, "4")]);
        assert_eq!(walk(&bids, d(3), false).unwrap(), Some(d(4)));
        assert_eq!(walk(&bids, d(6), false).unwrap(), None);
        assert!(walk(&bids, d(2), true).is_err());
        assert!(walk(&json!([level(0, 1, "3")]), d(1), true).is_err());
        assert_eq!(
            walk(&json!([level(3, 1, "2")]), d(1), true).unwrap(),
            Some(dec("0.3333333"))
        );
    }
    #[test]
    fn stale_tampered_or_misidentified_books_are_excluded() {
        let slot = 300000;
        let src = json!({"observed_ms":slot+100,"freshness":{"observed_ledgers":[100]}});
        let mut s = json!({"url":book_url(0),"observed_ms":slot+101,"ledger":100,"body":{"base":{"asset_type":"native"},"counter":{"asset_type":"credit_alphanum4","asset_code":"USDC","asset_issuer":DATA["pairs"][0]["quote"]["issuer"]}}});
        let wrap = |s: &V| json!({"network":NETWORK,"slot":slot,"first":99,"end":104,"rows":{(KEYS[0]):{"source":s,"sha256":hash(s)}}});
        let valid = |v: &V| check_book(v, 0, &src, slot, slot + 200000).is_ok();
        assert!(valid(&wrap(&s)));
        for (k, v) in [
            ("ledger", json!(60)),
            ("observed_ms", json!(slot + 150000)),
            ("url", json!("bad")),
        ] {
            let mut wrong = s.clone();
            wrong[k] = v;
            assert!(!valid(&wrap(&wrong)))
        }
        let mut tampered = wrap(&s);
        tampered["rows"][KEYS[0]]["source"]["ledger"] = 101.into();
        assert!(!valid(&tampered));
        s["body"]["counter"]["asset_issuer"] = "other".into();
        assert!(!valid(&wrap(&s)))
    }
    #[test]
    fn soroswap_rounds_fee_up_and_requires_published_hash() {
        assert_eq!(
            soro_output(dec("0.0001001"), d(1), d(1)),
            Some(dec("0.0000996"))
        );
        assert!(soro_output(dec("0.0000001"), d(1), d(1)).is_none());
        let m = Market::read(&benchmark::RECORDING["frames"][0]["markets"][KEYS[0]]);
        let mut x = json!({"venue":"soroswap","x":"1000","y":"1000","fee":null,"wasm_hash":SORO_PAIR,"stable":false});
        assert_eq!(indicative(&x, m, d(10), d(10))["eligible"], true);
        x["wasm_hash"] = "00".into();
        assert_eq!(indicative(&x, m, d(10), d(10))["eligible"], false)
    }
    #[test]
    fn unverified_models_never_enter_best_quote() {
        let m = Market::read(&benchmark::RECORDING["frames"][0]["markets"][KEYS[0]]);
        let mut x = json!({"venue":"aquarius","x":"1000","y":"1000","fee":30,"stable":false});
        let report = |v: &V| indicative(v, m, d(10), d(10));
        assert_eq!(report(&x)["eligible"], false);
        assert!(report(&x)["fee_on_input"]["buy_bps"].is_string());
        x["stable"] = true.into();
        assert!(report(&x)["fee_on_input"].is_null());
        x["venue"] = "soroswap".into();
        assert_eq!(report(&x)["reason"], "FEE_UNVERIFIED")
    }
}
