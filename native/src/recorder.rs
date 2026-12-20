//! Fixed public market requests only. No credentials, wallet, redirects or submission.
use crate::{decimal::*, feed::now, *};
use reqwest::blocking::Client;
use std::{collections::BTreeMap, io::Read, path::Path, time::Duration};
pub const DB: &str = "/history/history-v1.sqlite3";
pub const STEP: i64 = 300000;
pub const DAY: i64 = 86400000;
pub const NETWORK: &str = "Public Global Stellar Network ; September 2015";
pub(crate) const H: &str = "https://horizon.stellar.org/";
pub const RPC: &str = "https://mainnet.sorobanrpc.com";
pub const CATALOG: &str = "https://amm-api.aqua.network/api/external/v2/pools/?page=1";
pub fn check(ok: bool) -> Res<()> {
    if ok {
        Ok(())
    } else {
        Err("INVALID_OBSERVATION")
    }
}
pub fn strv(v: &V) -> Res<&str> {
    v.as_str().ok_or("STRING")
}
pub fn list(v: &V) -> Res<&Vec<V>> {
    v.as_array().ok_or("LIST")
}
pub fn number(v: &V) -> Res<i64> {
    if let Some(i) = v.as_i64() {
        check(i >= 0)?;
        return Ok(i);
    }
    let s = strv(v)?;
    check(s.len() <= 19 && s.bytes().all(|x| x.is_ascii_digit()))?;
    s.parse().map_err(|_| "INTEGER")
}
pub fn pos(v: &V) -> Res<i64> {
    let n = number(v)?;
    check(n > 0)?;
    Ok(n)
}
pub fn canonical(v: &V) -> String {
    use std::fmt::Write;
    let s = v.to_string();
    if s.is_ascii() && !s.contains('\u{7f}') {
        return s;
    }
    let mut out = String::with_capacity(s.len());
    for c in s.encode_utf16() {
        if c < 127 {
            out.push(c as u8 as char)
        } else {
            write!(out, "\\u{c:04x}").unwrap()
        }
    }
    out
}
pub fn digest(v: &V) -> String {
    hex::encode(Sha256::digest(canonical(v).as_bytes()))
}
fn token(v: &V) -> Res<D> {
    amount(v, d(0), dec("922337203685.4775807"))
}
pub fn client() -> Res<Client> {
    Client::builder()
        .https_only(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(12))
        .connect_timeout(Duration::from_secs(5))
        .user_agent("DepthAtlas/1.0")
        .build()
        .map_err(|_| "CLIENT")
}
pub(crate) fn fetch(c: &Client, url: &str, p: &V) -> Res<(V, Option<i64>)> {
    fetch_with_deadline(c, url, p, None)
}
fn final_bar_attempt(deadline: Option<i64>, at: i64) -> bool {
    deadline.is_some_and(|end| end.saturating_sub(at) >= 27000)
}
fn fetch_with_deadline(
    c: &Client,
    url: &str,
    p: &V,
    deadline: Option<i64>,
) -> Res<(V, Option<i64>)> {
    let req = if url == RPC {
        check(matches!(
            p["method"].as_str(),
            Some(
                "getNetwork"
                    | "getLedgerEntries"
                    | "simulateTransaction"
                    | "queryEvents"
                    | "getEvents"
            )
        ))?;
        c.post(RPC)
            .header("Content-Type", "application/json")
            .body(canonical(p))
    } else {
        check(
            p.is_null()
                && (url == CATALOG
                    || url == H
                    || url.starts_with("https://api.axis.markets/depth?market=")
                    || [
                        "ledgers/",
                        "liquidity_pools?",
                        "liquidity_pools/",
                        "trade_aggregations?",
                        "order_book?",
                        "paths/strict-send?",
                        "assets?",
                    ]
                    .iter()
                    .any(|k| url.strip_prefix(H).is_some_and(|x| x.starts_with(k)))),
        )?;
        c.get(url)
    };
    for attempt in 0..3 {
        let timeout = if attempt == 2 {
            if !final_bar_attempt(deadline, now()) {
                return Err("UPSTREAM");
            }
            Duration::from_secs(25)
        } else {
            Duration::from_secs(12)
        };
        let response = req
            .try_clone()
            .ok_or("REQUEST")?
            .header("Accept", "application/json")
            .timeout(timeout)
            .send();
        if deadline.is_some() {
            match &response {
                Ok(res) if res.status().is_server_error() => eprintln!(
                    "candle attempt {} HTTP {}",
                    attempt + 1,
                    res.status().as_u16()
                ),
                Err(e) => eprintln!(
                    "candle attempt {} transport timeout={} connect={}",
                    attempt + 1,
                    e.is_timeout(),
                    e.is_connect()
                ),
                _ => (),
            }
        }
        match response {
            Ok(resp) if resp.status().as_u16() == 200 => {
                let seq = resp
                    .headers()
                    .get("Latest-Ledger")
                    .map(|v| pos(&json!(v.to_str().unwrap_or(""))))
                    .transpose()?;
                let mut body = vec![];
                let cap = if url.starts_with("https://horizon.stellar.org/liquidity_pools/") {
                    1600000
                } else {
                    512000
                };
                resp.take(cap + 1)
                    .read_to_end(&mut body)
                    .map_err(|_| "READ")?;
                check(body.len() <= cap as usize)?;
                let data = wire::exact(&body)?;
                check(data.is_object())?;
                return Ok((data, seq));
            }
            Ok(r) if r.status().as_u16() == 429 => return Err("RATE_LIMIT"),
            Ok(r) if !r.status().is_server_error() => return Err("HTTP"),
            _ if attempt == 0 => std::thread::sleep(Duration::from_millis(600)),
            _ if attempt == 1 && final_bar_attempt(deadline, now()) => {
                eprintln!("candle request delayed, one bounded retry");
                std::thread::sleep(Duration::from_millis(1500))
            }
            Err(e) if e.is_timeout() => return Err("TIMEOUT"),
            _ => return Err("UPSTREAM"),
        }
    }
    Err("UPSTREAM")
}
fn obs(c: &Client, url: String) -> Res<V> {
    observation(c, url, None)
}
fn observation(c: &Client, url: String, deadline: Option<i64>) -> Res<V> {
    let (body, seq) = fetch_with_deadline(c, &url, &V::Null, deadline)?;
    Ok(
        json!({"url":url,"body":body,"latest_ledger":seq,"observed_ms":now(),"body_sha256":digest(&body)}),
    )
}
fn names(i: usize) -> [String; 2] {
    ["base", "quote"].map(|s| scan::name(&DATA["pairs"][i][s]))
}
fn pool_url(i: usize) -> String {
    let [a, b] = names(i).map(|s| s.replace(':', "%3A"));
    format!("{H}liquidity_pools?reserves={a}%2C{b}&limit=20&order=asc")
}
pub(crate) fn asset_query(i: usize, side: &str, prefix: &str) -> String {
    let x = &DATA["pairs"][i][side];
    if x["issuer"].is_null() {
        format!("{prefix}_asset_type=native")
    } else {
        let code = key(&x["code"]);
        let issuer = key(&x["issuer"]);
        let n = if code.len() <= 4 { 4 } else { 12 };
        format!(
            "{prefix}_asset_type=credit_alphanum{n}&{prefix}_asset_code={code}&{prefix}_asset_issuer={issuer}"
        )
    }
}
pub(crate) fn book_url(i: usize) -> String {
    format!(
        "{H}order_book?{}&{}&limit=50",
        asset_query(i, "base", "selling"),
        asset_query(i, "quote", "buying")
    )
}
fn trade_url(i: usize, slot: i64) -> String {
    format!(
        "{H}trade_aggregations?{}&{}&resolution=300000&order=asc&limit=1&start_time={}&end_time={slot}",
        asset_query(i, "base", "base"),
        asset_query(i, "quote", "counter"),
        slot - STEP
    )
}
pub fn fresh(at: i64, t: i64, ledgers: &[i64]) -> V {
    let evidence = if ledgers.is_empty() {
        "UNKNOWN"
    } else if ledgers.iter().all(|x| x == &ledgers[0]) {
        "SAME_LEDGER_OBSERVED_NOT_ATOMIC"
    } else {
        "CROSSED_LEDGER"
    };
    json!({"policy_id":POLICY,"purpose":"HISTORICAL_RESEARCH","claim_status":"INFERRED","observed_ms":t,"analyzed_ms":at,
 "capture_age_ms":at-t,"source_time_ms":null,"oracle_time_ms":null,"publication_evidence":"UNKNOWN","oracle_requirement":"NOT_USED_BY_RESERVE_MODEL",
 "expires_at_ms":null,"ledger_evidence":evidence,"observed_ledgers":ledgers,"age_is_veto":false,"execution_authorized":false})
}
pub fn evidence(bundle: &V, ledgers: &[i64], consistency: &str) -> Res<V> {
    let t = pos(&bundle["observed_ms"])?;
    let mut f = fresh(t, t, ledgers);
    if bundle["kind"] == "POOL_CAPTURE" {
        f["oracle_requirement"] = "NOT_CONFIGURED_FOR_PUBLIC_READ".into();
        if consistency == "CHANGED" {
            f["ledger_evidence"] = "CROSSED_LEDGER".into()
        }
    } else {
        f["ledger_evidence"] = consistency.into()
    }
    Ok(
        json!({"capture_id":digest(bundle),"observed_ms":t,"ledger_consistency":consistency,"freshness":f}),
    )
}
pub fn envelope(b: &V, kind: &str, url: &str) -> Res<()> {
    check(
        b["network"] == "MAINNET"
            && b["schema_version"] == 1
            && b["source"] == url
            && b["kind"] == kind,
    )?;
    let mut t = pos(&b["started_ms"])?;
    for row in list(&b["observations"])? {
        let x = pos(&row["observed_ms"])?;
        check(x >= t && row["body_sha256"] == digest(&row["body"]))?;
        t = x
    }
    check(t <= pos(&b["observed_ms"])?)
}
fn capture(c: &Client, i: usize) -> Res<V> {
    let start = now();
    let first = obs(c, H.into())?;
    let pool = obs(c, pool_url(i))?;
    let n = pos(&pool["latest_ledger"])?;
    let ledger = obs(c, format!("{H}ledgers/{n}"))?;
    let end = obs(c, H.into())?;
    Ok(
        json!({"kind":"POOL_CAPTURE","network":"MAINNET","schema_version":1,"source":H,"started_ms":start,"observed_ms":now(),"observations":[first,pool,ledger,end]}),
    )
}
pub(crate) fn time_ms(v: &V) -> Res<i128> {
    let s = strv(v)?;
    check((s.len() == 20 || (s.len() == 24 && s.as_bytes()[19] == b'.')) && s.ends_with('Z'))?;
    Ok(
        time::OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339)
            .map_err(|_| "TIME")?
            .unix_timestamp_nanos()
            / 1000000,
    )
}
fn native(b: &V, i: usize) -> Res<(V, V)> {
    envelope(b, "POOL_CAPTURE", H)?;
    let o = list(&b["observations"])?;
    check(o.len() == 4 && o[1]["url"] == pool_url(i))?;
    let n = pos(&o[1]["latest_ledger"])?;
    let mut same = true;
    for j in [0, 3] {
        check(o[j]["url"] == H && o[j]["body"]["network_passphrase"] == NETWORK)?;
        same &= pos(&o[j]["body"]["history_latest_ledger"])? == n
    }
    let ledger = &o[2]["body"];
    let id = strv(&ledger["hash"])?;
    check(
        o[2]["url"] == format!("{H}ledgers/{n}")
            && pos(&ledger["sequence"])? == n
            && id.len() == 64
            && id
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
    )?;
    pos(&ledger["base_fee_in_stroops"])?;
    pos(&ledger["base_reserve_in_stroops"])?;
    let close = time_ms(&ledger["closed_at"])?;
    let rows = list(&o[1]["body"]["_embedded"]["records"])?;
    check(rows.len() == 1)?;
    let r = &rows[0];
    check(
        r["type"] == "constant_product"
            && r["fee_bp"] == 30
            && r["id"] == DATA["frames"][3]["markets"][KEYS[i]]["pools"][0]["id"]
            && pos(&r["last_modified_ledger"])? <= n
            && time_ms(&r["last_modified_time"])? <= close,
    )?;
    number(&r["total_trustlines"])?;
    token(&r["total_shares"])?;
    let reserves = list(&r["reserves"])?;
    check(reserves.len() == 2)?;
    let mut values = vec![];
    for a in names(i) {
        let v = &reserves.iter().find(|s| s["asset"] == a).ok_or("ASSET")?["amount"];
        token(v)?;
        values.push(v)
    }
    Ok((
        evidence(
            b,
            &[n],
            if same {
                "SAME_LEDGER_OBSERVED"
            } else {
                "CHANGED"
            },
        )?,
        json!({"id":r["id"],"venue":"native","ledger":n,"base":values[0],"quote":values[1]}),
    ))
}
pub fn bar(i: usize, slot: i64, v: &V, at: i64) -> Res<V> {
    let t = pos(&v["observed_ms"])?;
    check(
        t >= slot
            && t <= at
            && v["url"] == trade_url(i, slot)
            && v["body_sha256"] == digest(&v["body"]),
    )?;
    let seq = if v["latest_ledger"].is_null() {
        vec![]
    } else {
        vec![pos(&v["latest_ledger"])?]
    };
    let rows = list(&v["body"]["_embedded"]["records"])?;
    check(rows.len() <= 1)?;
    let mut out = json!({"interval_start_ms":slot-STEP,"interval_end_ms":slot,"observation_id":digest(v),"freshness":fresh(t,t,&seq),
 "state":"NO_RECORD","base_volume":null,"quote_volume":null,"trades":null,"price":null});
    if let Some(r) = rows.first() {
        let [lo, hi, a, b, price, x, y] = [
            "low",
            "high",
            "open",
            "close",
            "avg",
            "base_volume",
            "counter_volume",
        ]
        .map(|k| token(&r[k]));
        let (lo, hi, a, b, price, x, y) = (lo?, hi?, a?, b?, price?, x?, y?);
        check(
            pos(&r["timestamp"])? == slot - STEP
                && lo > d(0)
                && lo <= a.min(b)
                && hi >= a.max(b)
                && x.min(y).min(price) > d(0)
                && (price - y / x).abs() <= dec("0.0000001"),
        )?;
        out["state"] = "OBSERVED".into();
        out["trades"] = pos(&r["trade_count"])?.into();
        out["price"] = r["avg"].clone();
        for k in ["base_volume", "counter_volume"] {
            out[if k == "base_volume" {
                k
            } else {
                "quote_volume"
            }] = r[k].clone()
        }
    }
    Ok(out)
}

pub fn aligned(i: usize, dex: &V) -> (Vec<V>, Vec<String>) {
    let [a, b] = names(i);
    let mut pools = vec![];
    let mut gaps = vec![];
    for venue in ["aquarius", "soroswap"] {
        let before = pools.len();
        if let Some(entries) = dex[venue].as_array() {
            for entry in entries {
                let m = &entry["amounts"];
                if m.as_object().is_some_and(|x| x.len() == 2)
                    && m[&a].is_string()
                    && m[&b].is_string()
                {
                    pools.push(json!({"venue":venue,"id":entry["id"],"ledger":entry["ledger"],"base":m[&a],"quote":m[&b]}))
                }
            }
            if before == pools.len() {
                gaps.push(format!("{}_NOT_OBSERVED", venue.to_uppercase()))
            }
        } else {
            gaps.push(format!("{}_UNAVAILABLE", venue.to_uppercase()))
        }
    }
    (pools, gaps)
}
pub fn summary(i: usize, pool: Option<V>, dex: &V, trade: &V) -> V {
    let (mut pools, mut gaps) = aligned(i, dex);
    if let Some(p) = pool {
        pools.push(p)
    } else {
        gaps.insert(0, "NATIVE_UNAVAILABLE".to_owned())
    }
    pools.sort_by(|a, b| (key(&a["venue"]), key(&a["id"])).cmp(&(key(&b["venue"]), key(&b["id"]))));
    let mut depth = BTreeMap::new();
    let mut price = None;
    let mut empty = false;
    for p in &pools {
        let (x, y) = (val(&p["base"]), val(&p["quote"]));
        if x.min(y) == d(0) {
            empty = true
        } else if p["venue"] == "native" {
            price = Some(ratio_text(key(&p["quote"]), key(&p["base"]), 70))
        }
        let z = depth.entry(key(&p["venue"])).or_insert(d(0));
        *z = *z + (x * y).sqrt();
    }
    let total = depth.values().copied().sum::<D>();
    let top = depth
        .iter()
        .rev()
        .max_by_key(|e| e.1)
        .filter(|_| total > d(0));
    let pct = top.map(|(_, v)| {
        let n = (*v / total * d(1000000) + dec("0.5")).int();
        format!("{}.{:04}", n / 10000, n % 10000)
    });
    let mut anomalies = vec![];
    if price.is_none() {
        anomalies.push("NO_NATIVE_PRICE")
    }
    if empty {
        anomalies.push("EMPTY_RESERVE")
    }
    json!({"pair_id":KEYS[i],"native_price":price,"pools":pools,"coverage":gaps,"anomalies":anomalies,
 "depth":(!pools.is_empty()).then(||total.full()),"top_venue":top.map(|(k,_)|k),"top_pct":pct,"bar":trade})
}
pub fn replay_native(b: &V, i: usize) -> Res<(V, V)> {
    native(b, i)
}
fn job(c: &Client, j: usize, slot: i64) -> Res<(V, V, V)> {
    if j == 0 {
        return soroban::inspect(Some(c), None);
    }
    if j <= 9 {
        let b = capture(c, j - 1)?;
        let (e, p) = native(&b, j - 1)?;
        return Ok((b, e, p));
    }
    let i = j - 10;
    let b = observation(c, trade_url(i, slot), Some(slot + 120000))?;
    let x = bar(i, slot, &b, now())?;
    Ok((b, V::Null, x))
}
pub fn tick(path: &Path) -> Res<Option<V>> {
    let start = now();
    let slot = start / STEP * STEP;
    if !history::begin(path, start)? {
        return Ok(None);
    }
    let c = client()?;
    let work = std::sync::atomic::AtomicUsize::new(0);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        for _ in 0..3 {
            let (tx, c, work) = (tx.clone(), &c, &work);
            scope.spawn(move || {
                loop {
                    let i = work.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if i >= 19 || now() - start > 130000 {
                        break;
                    }
                    if let Ok((b, e, p)) = job(c, i, slot)
                        .inspect_err(|code| eprintln!("source {i} slot {slot} {code}"))
                        && canonical(&b).len() <= 4000000
                    {
                        let _ = tx.send((i, b, e, p));
                    }
                }
            });
        }
    });
    drop(tx);
    let labels: Vec<String> = std::iter::once("soroban".to_owned())
        .chain(KEYS.map(str::to_owned))
        .chain(KEYS.map(|k| format!("bar/{k}")))
        .collect();
    let mut values: [V; 19] = std::array::from_fn(|_| V::Null);
    let mut sources = json!({});
    let mut raw = BTreeMap::new();
    let mut lo = i64::MAX;
    let mut hi = 0;
    for (i, b, e, p) in rx {
        if i <= 9 {
            let a = pos(&b["started_ms"])?;
            let z = pos(&b["observed_ms"])?;
            check(start <= a && a <= z && z <= now())?;
            lo = lo.min(a);
            hi = hi.max(z);
            sources[&labels[i]] = e
        }
        raw.insert(labels[i].clone(), b);
        values[i] = p;
    }
    for k in &labels[..10] {
        if sources.get(k).is_none() {
            sources[k] = V::Null
        }
    }
    let failures = labels
        .iter()
        .filter(|k| !raw.contains_key(*k))
        .collect::<Vec<_>>();
    let rows = fire::ALL.map(|i| {
        summary(
            i,
            (!values[i + 1].is_null()).then(|| values[i + 1].clone()),
            &values[0],
            &values[i + 10],
        )
    });
    let usable = labels[..10].iter().all(|k| raw.contains_key(k))
        && hi - lo <= 120000
        && rows.iter().all(|x| x["native_price"].is_string());
    let state = if usable && failures.is_empty() {
        "COMPLETE"
    } else if raw.is_empty() {
        "FAILED"
    } else {
        "PARTIAL"
    };
    let end = now();
    check(end >= start)?;
    let data = json!({"slot":slot,"state":state,"started_ms":start,"observed_ms":end,"failures":failures,"usable":usable,"rows":rows,"sources":sources,
 "ids":raw.iter().map(|(k,v)|(k,digest(v))).collect::<BTreeMap<_,_>>()});
    history::save(path, &data, &raw)?;
    Ok(Some(
        json!({"state":state,"slot":slot,"observed_ms":end,"usable":usable,"failures":failures,"count":raw.len()}),
    ))
}
// A stalled blocking worker cannot be safely detached and retried against SQLite.
// Terminate the entire single writer. Compose restarts it, and begin() fences the old slot.
fn bounded<T: Send + 'static>(
    deadline: Duration,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let _ = tx.send(work());
    });
    rx.recv_timeout(deadline).ok()
}
pub(crate) fn supervise_job<T: Send + 'static>(
    label: &str,
    work: impl FnOnce() -> T + Send + 'static,
) -> T {
    bounded(Duration::from_secs(185), work).unwrap_or_else(|| {
        eprintln!("{label} deadline or worker failure; restarting isolated service");
        std::process::exit(75)
    })
}
#[test]
fn bar_retry_has_a_hard_cutoff() {
    assert!(final_bar_attempt(Some(120000), 93000));
    assert!(!final_bar_attempt(Some(120000), 93001));
    assert!(!final_bar_attempt(None, 0));
    assert!(!final_bar_attempt(Some(1), 500));
}
#[test]
fn stalled_job_does_not_block_supervisor() {
    let (_tx, rx) = std::sync::mpsc::channel::<()>();
    assert!(bounded(Duration::from_millis(20), move || rx.recv()).is_none());
    assert_eq!(bounded(Duration::from_secs(2), || 42), Some(42));
    assert_eq!(
        time_ms(&json!("2026-12-18T06:30:09.123Z")).unwrap()
            - time_ms(&json!("2026-12-18T06:30:09Z")).unwrap(),
        123
    );
    assert!(time_ms(&json!("2026-12-18T06:30:09.1234Z")).is_err());
}
pub fn supervise(path: &Path) -> ! {
    let _session = history::writer_session(path).unwrap_or_else(|_| {
        eprintln!("recorder database unavailable");
        std::process::exit(1)
    });
    let mut attempted = -1;
    loop {
        let at = now();
        let slot = at / STEP * STEP;
        if slot > attempted && at - slot >= 10000 && at - slot < STEP - 60000 {
            let db = path.to_owned();
            attempted = slot;
            match supervise_job("recorder", move || tick(&db)) {
                Ok(Some(row)) => {
                    println!("{row}");
                }
                Ok(None) => {}
                Err(code) => eprintln!("recorder {slot} {code}"),
            }
        }
        std::thread::sleep(Duration::from_millis(
            (slot + STEP + 10000 - now()).clamp(500, 3000) as u64,
        ));
    }
}

// The former async main never yielded. Test the exact boundary without ever parking
// the suite forever on a 129th blocking client startup. No HTTP request is sent.
#[test]
fn collector_survives_cooperative_budget() {
    use std::task::{Context, Waker};
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        #[cfg(not(debug_assertions))]
        for _ in 0..128 {
            drop(client().unwrap())
        }
        #[cfg(debug_assertions)]
        for _ in 0..128 {
            tokio::task::consume_budget().await;
        }
        let (tx, rx) = tokio::sync::oneshot::channel();
        tx.send(42).unwrap();
        let mut f = std::pin::pin!(rx);
        let mut cx = Context::from_waker(Waker::noop());
        assert!(
            f.as_mut().poll(&mut cx).is_pending(),
            "ready startup signal should stall on the former main thread"
        );
        assert!(!tokio::task::coop::has_budget_remaining());
        for _ in 0..160 {
            bounded(Duration::from_secs(10), || {
                assert!(tokio::runtime::Handle::try_current().is_err());
                drop(client().unwrap());
            })
            .expect("independent collector stalled");
        }
        tokio::task::yield_now().await;
        assert_eq!(f.await.unwrap(), 42);
    });
}
