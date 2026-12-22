//! SQLite v1 history. Only recorder entrypoints can acquire a writer.
use crate::{decimal::*, recorder::*, *};
use flate2::{Compression, bufread::ZlibDecoder, write::ZlibEncoder};
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    path::Path,
    time::Duration,
};

fn sql<T>(r: rusqlite::Result<T>) -> Res<T> {
    r.map_err(|_| "SQLITE")
}
fn open(path: &Path, write: bool) -> Res<Connection> {
    let db = sql(Connection::open_with_flags(
        path,
        if write {
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE
        } else {
            OpenFlags::SQLITE_OPEN_READ_ONLY
        },
    ))?;
    sql(db.busy_timeout(Duration::from_secs(8)))?;
    sql(db.execute_batch("PRAGMA foreign_keys=ON;PRAGMA trusted_schema=OFF;"))?;
    if write {
        sql(db.execute_batch("PRAGMA journal_mode=WAL;PRAGMA synchronous=FULL;
 CREATE TABLE IF NOT EXISTS cycles(slot INTEGER PRIMARY KEY, started INTEGER NOT NULL, ended INTEGER,state TEXT NOT NULL, summary TEXT, checksum TEXT);
 CREATE TABLE IF NOT EXISTS raw(slot INTEGER REFERENCES cycles(slot) ON DELETE CASCADE,name TEXT, ident TEXT, body BLOB NOT NULL, PRIMARY KEY(slot,name));
 CREATE TABLE IF NOT EXISTS control(id INTEGER PRIMARY KEY,stop INTEGER NOT NULL);
 INSERT OR IGNORE INTO control VALUES(1,0);"))?;
    } else {
        sql(db.execute_batch("PRAGMA query_only=ON;BEGIN;"))?
    }
    Ok(db)
}
fn stopped(db: &Connection) -> Res<bool> {
    sql(
        db.query_row("SELECT stop FROM control WHERE id=1", [], |r| {
            r.get::<_, i64>(0)
        }),
    )
    .map(|x| x != 0)
}
// Keep WAL and shared-memory files alive between ticks. A read-only mount
// cannot create them, and immutable=1 would miss active WAL transactions.
pub(crate) fn writer_session(path: &Path) -> Res<Connection> {
    let db = open(path, true)?;
    stopped(&db)?;
    Ok(db)
}
pub fn begin(path: &Path, start: i64) -> Res<bool> {
    let mut db = open(path, true)?;
    let tx = sql(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let slot = start / STEP * STEP;
    let last: Option<i64> = sql(tx.query_row("SELECT max(slot) FROM cycles", [], |r| r.get(0)))?;
    if last >= Some(slot) || stopped(&tx)? {
        return Ok(false);
    }
    sql(tx.execute(
        "UPDATE cycles SET state='INTERRUPTED' WHERE state='READING'",
        [],
    ))?;
    sql(tx.execute("DELETE FROM cycles WHERE slot<=?", [slot - 30 * DAY]))?;
    sql(tx.execute(
        "INSERT INTO cycles(slot,started,state) VALUES(?,?,'READING')",
        params![slot, start],
    ))?;
    sql(tx.commit())?;
    Ok(true)
}
pub fn save(path: &Path, v: &V, raw: &BTreeMap<String, V>) -> Res<()> {
    let mut db = open(path, true)?;
    let tx = sql(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let slot = pos(&v["slot"])?;
    let start = pos(&v["started_ms"])?;
    let end = pos(&v["observed_ms"])?;
    check(
        start / STEP * STEP == slot
            && start <= end
            && v["ids"]
                .as_object()
                .is_some_and(|ids| ids.len() == raw.len()),
    )?;
    let n=sql(tx.execute("UPDATE cycles SET ended=?,state=?,summary=?,checksum=? WHERE slot=? AND started=? AND state='READING'",
 params![end,strv(&v["state"])?,canonical(v),digest(v),slot,start]))?;
    if n != 1 {
        return Err("STALE_WRITER");
    }
    for (k, b) in raw {
        let id = digest(b);
        check(v["ids"][k] == id)?;
        let mut z = ZlibEncoder::new(vec![], Compression::default());
        z.write_all(canonical(b).as_bytes()).map_err(|_| "ZIP")?;
        sql(tx.execute(
            "INSERT INTO raw VALUES(?,?,?,?)",
            params![slot, k, id, z.finish().map_err(|_| "ZIP")?],
        ))?;
    }
    sql(tx.commit())
}
fn raw(db: &Connection, m: &V, k: &str) -> Res<V> {
    let (id, body): (String, Vec<u8>) = sql(db.query_row(
        "SELECT ident,body FROM raw WHERE slot=? AND name=? AND length(body)<=4100000",
        params![pos(&m["slot"])?, k],
        |r| Ok((r.get(0)?, r.get(1)?)),
    ))?;
    check(m["ids"][k] == id)?;
    let mut z = ZlibDecoder::new(body.as_slice());
    let mut data = vec![];
    z.by_ref()
        .take(4000001)
        .read_to_end(&mut data)
        .map_err(|_| "ZIP")?;
    check(data.len() <= 4000000 && z.total_in() == body.len() as u64)?;
    let v = wire::exact(&data)?;
    check(digest(&v) == id)?;
    Ok(v)
}
type Row = (
    i64,
    i64,
    Option<i64>,
    String,
    Option<String>,
    Option<String>,
);
fn row(r: &rusqlite::Row) -> rusqlite::Result<Row> {
    Ok((
        r.get(0)?,
        r.get(1)?,
        r.get(2)?,
        r.get(3)?,
        r.get(4)?,
        r.get(5)?,
    ))
}
fn checked(r: &Row, at: i64) -> Res<V> {
    let (slot, start, end, state, summary, checksum) = r;
    let end = end.ok_or("INCOMPLETE")?;
    let s = summary.as_ref().ok_or("INCOMPLETE")?;
    check(
        s.len() <= 200000
            && checksum.as_deref() == Some(&hex::encode(Sha256::digest(s.as_bytes()))),
    )?;
    let v: V = serde_json::from_str(s).map_err(|_| "JSON")?;
    check(
        v["slot"] == *slot
            && v["started_ms"] == *start
            && v["observed_ms"] == end
            && v["state"] == *state
            && slot % STEP == 0
            && start >= slot
            && *start <= end
            && end <= at,
    )?;
    check(
        list(&v["rows"])?.len() == 9
            && fire::ALL
                .into_iter()
                .all(|i| v["rows"][i]["pair_id"] == KEYS[i]),
    )?;
    Ok(v)
}
pub(crate) fn partial_ranges(path: &Path) -> Res<Vec<(i64, i64, Option<usize>)>> {
    let db = open(path, false)?;
    let mut q =
        sql(db.prepare("SELECT * FROM cycles WHERE state='PARTIAL' ORDER BY slot DESC LIMIT 64"))?;
    let mut gaps = vec![];
    for r in sql(q.query_map([], row))? {
        let r = sql(r)?;
        let m = checked(&r, feed::now())?;
        for (i, k) in KEYS.iter().enumerate() {
            if m["ids"][format!("bar/{k}")].is_null() {
                gaps.push((r.0 - STEP, r.0, Some(i)))
            }
        }
    }
    Ok(gaps)
}
pub(crate) fn boundaries(path: &Path) -> Res<Vec<(V, V)>> {
    let db = open(path, false)?;
    let mut q = sql(db.prepare("SELECT slot FROM cycles WHERE state='COMPLETE' ORDER BY slot"))?;
    let slots =
        sql(sql(q.query_map([], |r| r.get::<_, i64>(0)))?.collect::<rusqlite::Result<Vec<_>>>())?;
    let point = |s: i64| -> Res<V> {
        let m = checked(
            &sql(db.query_row("SELECT * FROM cycles WHERE slot=?", [s], row))?,
            feed::now(),
        )?;
        let mut out = json!({"slot":s});
        for (i, k) in KEYS.into_iter().enumerate() {
            let b = raw(&db, &m, k)?;
            let (src, p) = replay_native(&b, i)?;
            check(src["capture_id"] == m["ids"][k])?;
            out[k] = json!({"id":src["capture_id"],"ledger":p["ledger"],"pool":b["observations"][1]["body"]["_embedded"]["records"][0]});
        }
        Ok(out)
    };
    let mut gaps = vec![];
    for p in slots.windows(2) {
        if p[1] - p[0] <= STEP || p[1] - p[0] > 7 * DAY {
            continue;
        }
        let n: i64 = sql(db.query_row(
            "SELECT count(*) FROM cycles WHERE slot>? AND slot<? AND ended IS NOT NULL",
            [p[0], p[1]],
            |r| r.get(0),
        ))?;
        if n == 0 {
            gaps.push((point(p[0])?, point(p[1])?))
        }
    }
    Ok(gaps)
}
fn status(db: &Connection, at: i64) -> Res<V> {
    let mut out = json!({"network":"MAINNET","policy_id":POLICY,"execution_authorized":false,"signing_available":false,"submission_available":false,
 "ready":false,"pairs":0,"state":"NO_DATA","slot":null,"observed_ms":null});
    if stopped(db)? {
        out["state"] = "STOPPED".into();
        return Ok(out);
    }
    let Some(r) = sql(db
        .query_row(
            "SELECT * FROM cycles WHERE ended IS NOT NULL ORDER BY slot DESC LIMIT 1",
            [],
            row,
        )
        .optional())?
    else {
        return Ok(out);
    };
    let v = checked(&r, at)?;
    let pairs = arr(&v["rows"])
        .iter()
        .filter(|x| x["native_price"].is_string())
        .count();
    out["pairs"] = pairs.into();
    out["slot"] = r.0.into();
    out["observed_ms"] = v["observed_ms"].clone();
    let ok = r.3 == "COMPLETE"
        && v["usable"] == true
        && pairs == 9
        && v["ids"].as_object().is_some_and(|m| m.len() == 19)
        && KEYS.into_iter().chain(["soroban"]).all(|k| {
            v["sources"][k]["freshness"]["policy_id"] == POLICY
                && v["sources"][k]["capture_id"] == v["ids"][k]
        });
    out["state"] = if at / STEP - r.0 / STEP > 1 {
        "STALLED"
    } else if !ok {
        "DEGRADED"
    } else {
        out["ready"] = true.into();
        "CURRENT"
    }
    .into();
    Ok(out)
}
pub fn probe(path: &Path) -> Res<V> {
    status(&open(path, false)?, feed::now())
}

fn rebase(s: &mut V, at: i64) -> Res<()> {
    let f = &mut s["freshness"];
    let t = pos(&f["observed_ms"])?;
    check(f["policy_id"] == POLICY && t <= at && f["execution_authorized"] == false)?;
    f["analyzed_ms"] = at.into();
    f["capture_age_ms"] = (at - t).into();
    Ok(())
}
fn timeline(db: &Connection, k: &str, days: i64, at: i64) -> Res<V> {
    let i = KEYS.iter().position(|&x| k == x).ok_or("PAIR")?;
    let pair = &DATA["pairs"][i];
    let end = at / STEP * STEP;
    let first = end + STEP - days * DAY;
    let mut q = sql(db.prepare("SELECT * FROM cycles WHERE slot BETWEEN ? AND ? ORDER BY slot"))?;
    let mut points = vec![];
    let mut latest = V::Null;
    let mut adjacent = 0;
    let mut usable = 0;
    let mut partial = 0;
    let mut bars = 0;
    let mut last = None;
    let mut damaged = 0;
    let mut interrupted = 0;
    let mut count = 0;
    let mut state = String::from("NO_DATA");
    for item in sql(q.query_map([first, end], row))? {
        let r = sql(item)?;
        count += 1;
        state = r.3.clone();
        if matches!(state.as_str(), "READING" | "INTERRUPTED") {
            if r.0 < end || state == "INTERRUPTED" {
                interrupted += 1
            }
            continue;
        }
        let Ok(v) = checked(&r, at) else {
            damaged += 1;
            continue;
        };
        if r.3 != "COMPLETE" {
            partial += 1
        }
        if v["usable"] == true {
            usable += 1;
            if last == Some(r.0 - STEP) {
                adjacent += 1
            }
            last = Some(r.0)
        }
        let prior = if latest["slot"] == r.0 - STEP {
            Some(&latest["rows"][i])
        } else {
            None
        };
        let p = timeline::point(&v["rows"][i], prior, r.0, &v["observed_ms"]);
        if p["volume_state"] == "OBSERVED" {
            bars += 1
        }
        points.push(p);
        latest = v
    }
    if !latest.is_null() {
        for s in latest["sources"]
            .as_object_mut()
            .ok_or("SOURCES")?
            .values_mut()
            .filter(|s| !s.is_null())
        {
            rebase(s, at)?
        }
        for x in latest["rows"].as_array_mut().ok_or("SAMPLES")? {
            if !x["bar"].is_null() {
                rebase(&mut x["bar"], at)?
            }
        }
    }
    Ok(
        json!({"kind":"MARKET_HISTORY","network":"MAINNET","policy_id":POLICY,"analyzed_ms":at,
 "execution_authorized":false,"draft_authorized":false,"network_called":false,"claim_status":"INFERRED",
 "pair_id":k,"base":pair["base"],"quote":pair["quote"],"days":days,"step_ms":STEP,"start_ms":first,"end_slot_ms":end,
 "expected":days*288,"slots":count,"missing":days*288-count,"interrupted":interrupted,"damaged":damaged,"partial":partial,
 "usable":usable,"adjacent":adjacent,"bars":bars,"latest":latest,"points":points,"recovery":recovery::timeline(i,first,end,&points),"last_state":state,
 "stalled":latest["slot"].as_i64().is_none_or(|s|end-s>STEP)}),
    )
}
fn frame(db: &Connection, m: &V, at: i64, aqua: bool, comparison: bool) -> Res<V> {
    let dex = raw(db, m, "soroban")?;
    let (_, e, venues) = soroban::inspect(None, Some(&dex))?;
    if aqua {
        check(venues["aquarius"].as_array().is_some_and(|a| !a.is_empty()))?
    }
    let mut sources = json!({"soroban":e});
    let mut start = pos(&dex["started_ms"])?;
    let mut end = pos(&dex["observed_ms"])?;
    let mut markets = json!({});
    let mut prices = BTreeMap::new();
    for (i, k) in KEYS.into_iter().enumerate() {
        let b = raw(db, m, k)?;
        let (s, p) = replay_native(&b, i)?;
        start = start.min(pos(&b["started_ms"])?);
        end = end.max(pos(&b["observed_ms"])?);
        let x = val(&p["base"]);
        let y = val(&p["quote"]);
        check(x.min(y) > d(0))?;
        let raw_pool = &b["observations"][1]["body"]["_embedded"]["records"][0];
        check(val(&raw_pool["total_shares"]) > d(0))?;
        let mut models = vec![
            json!({"id":p["id"],"venue":"native","x":p["base"],"y":p["quote"],"fee":"30","model_status":"VERIFIED_PROTOCOL_FORMULA","capture_id":s["capture_id"]}),
        ];
        let mut excluded = vec![];
        let (more, gaps) = aligned(i, &venues);
        let mut context = Vec::new();
        for entry in more {
            let venue = key(&entry["venue"]);
            let row = arr(&venues[venue])
                .iter()
                .find(|v| v["id"] == entry["id"])
                .ok_or("POOL")?;
            if comparison {
                context.push(
                    json!({"id":entry["id"],"ledger":entry["ledger"],"venue":venue,
                "x":entry["base"],"y":entry["quote"],"fee":row["fee"],"stable":row["stable"],"wasm_hash":row["wasm_hash"]}),
                );
            }
            let reason = if val(&entry["base"]).min(val(&entry["quote"])) <= d(0) {
                Some("NONPOSITIVE_RESERVES")
            } else if venue == "soroswap" {
                Some("FEE_UNKNOWN")
            } else if row["stable"] == true {
                Some("STABLE_MODEL_UNSUPPORTED")
            } else if !aqua {
                Some("AQUARIUS_ASSUMPTION_NOT_ENABLED")
            } else {
                None
            };
            if let Some(reason) = reason {
                excluded.push(json!({"id":entry["id"],"venue":venue,"reason":reason}));
                continue;
            }
            models.push(json!({"id":entry["id"],"venue":venue,"x":entry["base"],"y":entry["quote"],"fee":row["fee"].to_string(),
 "model_status":"ASSUMED_CONSTANT_PRODUCT","capture_id":sources["soroban"]["capture_id"]}));
        }
        models[1..].sort_by(|a, b| key(&a["id"]).cmp(key(&b["id"])));
        if models.len() > 3 {
            for p in models.drain(3..) {
                excluded
                    .push(json!({"id":p["id"],"venue":p["venue"],"reason":"SEARCH_POOL_LIMIT_3"}))
            }
        }
        sources[k] = s;
        let pair = &DATA["pairs"][i];
        let ratio = ratio_text(key(&p["quote"]), key(&p["base"]), 80);
        check(dec(&ratio) > d(0))?;
        let base = scan::name(&pair["base"]);
        let quote = scan::name(&pair["quote"]);
        if i == 0 {
            prices.insert(quote.clone(), String::from("1"));
        }
        if matches!(i, 0 | 2 | 3) {
            prices.insert(base, ratio.clone());
        } else if i != 1 {
            let mark = ratio_text(prices.get(&base).ok_or("MARK")?, &ratio, 80);
            check(dec(&mark) > d(0))?;
            prices.insert(quote, mark);
        }
        markets[k] = json!({"base":pair["base"],"quote":pair["quote"],"pools":models,"excluded":excluded,"reference":ratio,"shares":raw_pool["total_shares"]});
        if comparison {
            markets[k]["venues"] = json!({"pools":context,"gaps":gaps});
        }
    }
    check(
        start >= pos(&m["started_ms"])? && end <= pos(&m["observed_ms"])? && end - start <= 120000,
    )?;
    for k in KEYS.into_iter().chain(["soroban"]) {
        let s = &mut sources[k];
        let old = &m["sources"][k];
        check(
            s["capture_id"] == old["capture_id"]
                && s["observed_ms"] == old["observed_ms"]
                && s["freshness"]["observed_ledgers"] == old["freshness"]["observed_ledgers"],
        )?;
        rebase(s, at)?;
    }
    for k in KEYS {
        for side in ["base", "quote"] {
            let name = scan::name(&markets[k][side]);
            markets[k][format!("{side}_usdc")] = prices.get(&name).ok_or("MARK")?.clone().into();
        }
    }
    Ok(json!({"markets":markets,"proof":{"started_ms":start,"observed_ms":end,"sources":sources}}))
}
fn later(a: &V, b: &V) -> Res<()> {
    check(pos(&a["proof"]["observed_ms"])? < pos(&b["proof"]["started_ms"])?)?;
    for k in KEYS.into_iter().chain(["soroban"]) {
        let ledgers = |v: &V| {
            list(&v["proof"]["sources"][k]["freshness"]["observed_ledgers"])?
                .iter()
                .map(pos)
                .collect::<Res<Vec<_>>>()
        };
        let (old, new) = (ledgers(a)?, ledgers(b)?);
        check(!old.is_empty() && !new.is_empty() && old.iter().max() < new.iter().min())?
    }
    Ok(())
}

fn series(db: &Connection, task: &str, arg: &str, days: i64, at: i64) -> Res<V> {
    if task == "status" {
        return status(db, at);
    }
    if task == "timeline" {
        return timeline(db, arg, days, at);
    }
    let ready = status(db, at)?;
    check(ready["ready"] == true)?;
    let slot = pos(&ready["slot"])?;
    let daily = task == "daily";
    let task = if daily { "allocation" } else { task };
    let anchor = if daily {
        (slot - 10800000).div_euclid(DAY) * DAY + 10800000
    } else {
        slot
    };
    let mut meta = BTreeMap::new();
    let mut activity = json!({});
    let mut known: [Vec<(i64, i64)>; 9] = std::array::from_fn(|_| vec![]);
    let mut volumes: [Vec<(i64, i64, D, String)>; 9] = std::array::from_fn(|_| vec![]);
    for k in KEYS {
        activity[k] = json!({"bars":[],"points":[],"ids":[]})
    }
    // Include the first decision endpoint and its six-hour volume lookback.
    let from = if matches!(task, "performance" | "allocation") {
        anchor - days * DAY - 6 * 3600000
    } else {
        at / STEP * STEP + STEP - days * DAY
    };
    let mut q=sql(db.prepare("SELECT * FROM cycles WHERE slot BETWEEN ? AND ? AND ended<=? AND state IN ('COMPLETE','PARTIAL') ORDER BY slot"))?;
    for item in sql(q.query_map([from, slot, at], row))? {
        let r = sql(item)?;
        let t = r.0;
        if daily && t != slot && (t > anchor || (anchor - t) % DAY > 21600000) {
            continue;
        }
        let m = checked(&r, at)?;
        if m["usable"] == true {
            meta.insert(t, ());
        }
        if !matches!(task, "scanner" | "benchmark" | "performance" | "allocation")
            || task == "scanner" && m["usable"] != true
        {
            continue;
        }
        for (i, k) in KEYS.into_iter().enumerate() {
            let x = &m["rows"][i];
            let name = format!("bar/{k}");
            let a = &mut activity[k];
            if task == "scanner" {
                a["points"].as_array_mut().unwrap().push(json!([t, x]));
                a["ids"].as_array_mut().unwrap().push(json!(r.5));
                a["latest"] = x.clone();
            }
            if !m["ids"][&name].is_null() {
                let raw = raw(db, &m, &name)?;
                let b = bar(i, t, &raw, pos(&m["observed_ms"])?)?;
                check(
                    b["observation_id"] == x["bar"]["observation_id"]
                        && b["base_volume"] == x["bar"]["base_volume"],
                )?;
                known[i].push((t, pos(&raw["observed_ms"])?));
                if b["state"] == "OBSERVED" {
                    a["bars"]
                        .as_array_mut()
                        .unwrap()
                        .push(json!([t - STEP, b["base_volume"]]));
                    volumes[i].push((
                        t,
                        pos(&raw["observed_ms"])?,
                        val(&b["base_volume"]),
                        key(&m["ids"][&name]).to_owned(),
                    ))
                }
            }
        }
    }
    let slots = meta
        .keys()
        .copied()
        .filter(|t| !matches!(task, "performance" | "allocation") || *t >= slot - days * DAY)
        .collect::<Vec<_>>();
    check(slots.last() == Some(&slot))?;
    let first = slots[0];
    let mut cache = BTreeMap::new();
    let mut load = |s: i64| -> Res<V> {
        if let Some(v) = cache.get(&s) {
            return Ok(V::clone(v));
        }
        let m = checked(
            &sql(db.query_row("SELECT * FROM cycles WHERE slot=?", [s], row))?,
            at,
        )?;
        let f = frame(db, &m, at, arg == "aqua", task == "allocation")?;
        cache.insert(s, f.clone());
        Ok(f)
    };
    let end = load(slot)?;
    if task == "intelligence" {
        let pairs = slots
            .windows(2)
            .filter(|w| w[1] - w[0] == STEP)
            .collect::<Vec<_>>();
        let n = pairs.len();
        let mut folds = vec![];
        for i in 0..n.min(8) {
            let w = pairs[if n > 8 { i * (n - 1) / 7 } else { i }];
            if let (Ok(a), Ok(b)) = (load(w[0]), load(w[1]))
                && later(&a, &b).is_ok()
            {
                folds.push([a, b])
            }
        }
        return Ok(
            json!({"at":at,"slot":slot,"current":end,"folds":folds,"coverage":{"latest_slot":slot,"stalled":false,
 "eligible":n,"attempted":n.min(8),"skipped":n.min(8)-folds.len(),"slots":slots.len()}}),
        );
    }
    let start = load(first)?;
    later(&start, &end)?;
    let mut out = json!({"at":at,"slot":slot,"activity":activity,"frames":[start,end],
 "coverage":{"mode":"RECORDED","samples":slots.len(),"start_slot":first,"last_slot":slot,"stalled":false}});
    if matches!(task, "benchmark" | "performance" | "allocation") {
        let mut frames = vec![];
        let mut amounts = vec![];
        let mut missing = 0;
        let hours = if matches!(task, "performance" | "allocation") {
            days * 24 + if task == "allocation" { 6 } else { 0 }
        } else {
            12
        };
        for h in (0..=hours).rev() {
            let t = anchor - h * 3600000;
            if !meta.contains_key(&t) {
                frames.push(V::Null);
                amounts.push(V::Null);
                missing += 1;
                continue;
            }
            let f = load(t)?;
            let decision: i64 =
                sql(db.query_row("SELECT ended FROM cycles WHERE slot=?", [t], |r| r.get(0)))?;
            if let Some(prev) = frames.last().filter(|v| !v.is_null()) {
                later(prev, &f)?;
                let last: &V = amounts.last().ok_or("WINDOW")?;
                check(pos(&last["decision"])? < pos(&f["proof"]["started_ms"])?)?;
            }
            let mut v = json!({"base":{},"sources":{},"decision":decision});
            for (i, k) in KEYS.into_iter().enumerate() {
                let mut sum = d(0);
                v["known"][k] = json!(
                    known[i]
                        .iter()
                        .filter(|&&(s, o)| s > t - 21600000 && s <= t && o <= decision)
                        .count()
                );
                let mut ids = vec![];
                for (s, observed, value, id) in &volumes[i] {
                    if *s > t - 21600000 && *s <= t && *observed <= decision {
                        sum = sum + *value;
                        ids.push(id)
                    }
                }
                if !ids.is_empty() {
                    v["base"][k] = sum.full().into();
                    v["sources"][k] = json!(ids)
                }
            }
            frames.push(f);
            amounts.push(v)
        }
        out["anchors"] = json!({"frames":frames,"volumes":amounts,"coverage":{"mode":"RECORDED","samples":slots.len(),"last_slot":slot,"stalled":false,"missing_anchors":missing}});
    }
    if daily {
        out["anchors"]["daily_end"] = anchor.into();
        out["anchors"]["current_proof"] = out["frames"][1]["proof"].clone();
        out["anchors"]["coverage"]
            .as_object_mut()
            .unwrap()
            .remove("missing_anchors");
    }
    Ok(out)
}
pub fn read(path: &Path, task: &str, arg: &str, days: i64, at: i64) -> Res<V> {
    if !matches!(
        task,
        "status"
            | "timeline"
            | "scanner"
            | "comparison"
            | "benchmark"
            | "intelligence"
            | "performance"
            | "allocation"
            | "daily"
    ) || if task == "daily" {
        days != 7
    } else if matches!(task, "performance" | "allocation") {
        !matches!(days, 1 | 3 | 7)
    } else {
        !matches!(days, 1 | 7 | 30)
    } || !(KEYS.contains(&arg) || matches!(arg, "native" | "aqua"))
    {
        return Err("QUERY");
    }
    let db = open(path, false)?;
    let result = series(&db, task, arg, days, at)?;
    drop(db);
    if !matches!(task, "timeline" | "status") {
        let current = status(&open(path, false)?, at)?;
        check(current["ready"] == true && current["slot"] == result["slot"])?
    }
    Ok(result)
}

#[cfg(test)]
mod writer_tests {
    use super::*;
    #[test]
    fn writer_keeps_read_only_wal_visible_between_cycles() {
        let dir = std::env::temp_dir().join(format!(
            "depthatlas-wal-{}-{}",
            std::process::id(),
            feed::now()
        ));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("trial.sqlite3");
        let session = writer_session(&path).unwrap();
        let slot = feed::now() / STEP * STEP - STEP;
        assert!(begin(&path, slot).unwrap());
        let data = json!({"slot":slot,"started_ms":slot,"observed_ms":slot+1,"state":"PARTIAL","ids":{},"rows":KEYS.map(|k|json!({"pair_id":k}))});
        save(&path, &data, &BTreeMap::new()).unwrap();
        assert!(dir.join("trial.sqlite3-shm").is_file());
        assert!(dir.join("trial.sqlite3-wal").is_file());
        assert_eq!(probe(&path).unwrap()["state"], "DEGRADED");
        drop(session);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
