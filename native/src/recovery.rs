//! Retrospective reserve history in a separate, immutable file. No raw cycles are rewritten.
use crate::{decimal::*, recorder::*, *};
use std::{fs, path::Path};
const VERSION: &str = "HORIZON_EFFECTS_V1";
const FILE: &str = "/books/recovered-v1.json";
fn pool(i: usize) -> &'static str {
    key(&DATA["frames"][3]["markets"][KEYS[i]]["pools"][0]["id"])
}
fn amounts(i: usize, p: &V) -> Res<V> {
    check(p["id"] == pool(i) && p["fee_bp"] == 30 && p["type"] == "constant_product")?;
    let reserves = list(&p["reserves"])?;
    check(reserves.len() == 2)?;
    let mut a = vec![];
    for side in ["base", "quote"] {
        let id = scan::name(&DATA["pairs"][i][side]);
        a.push(reserves.iter().find(|x| x["asset"] == id).ok_or("ASSET")?["amount"].clone());
    }
    a.push(p["total_shares"].clone());
    for x in &a {
        amount(x, dec("0.0000001"), dec("922337203685.4775807"))?;
    }
    Ok(json!(a))
}
fn cursor(v: &V) -> Res<(i64, i64)> {
    let (a, b) = strv(v)?.split_once('-').ok_or("CURSOR")?;
    let n = a.parse::<i64>().map_err(|_| "CURSOR")?;
    let j = b.parse::<i64>().map_err(|_| "CURSOR")?;
    check(n > 0 && j > 0 && format!("{n}-{j}") == strv(v)?)?;
    Ok((n, j))
}
fn events(c: &reqwest::blocking::Client, i: usize, a: &V, b: &V, part: &Path) -> Res<V> {
    let start = pos(&a["ledger"])?;
    let end = pos(&b["ledger"])?;
    check(start < end && end < 1 << 31)?;
    let mut token = ((start + 1) << 32, 0i64);
    let mut series =
        vec![json!({"time":a["slot"],"state":a["state"],"ledger":start,"origin":a["capture_id"]})];
    let mut pages = vec![];
    let mut last_time = pos(&a["slot"])?;
    for _ in 0..1800 {
        let u = format!(
            "{H}liquidity_pools/{}/effects?cursor={}-{}&limit=200&order=asc",
            pool(i),
            token.0,
            token.1
        );
        let path = part.with_extension(format!("{}-{}-{}.page", KEYS[i], token.0, token.1));
        let (d, l) = if let Some(v) = fs::read(&path)
            .ok()
            .and_then(|raw| wire::exact(&raw).ok())
            .and_then(unseal)
            .filter(|v| v["url"] == u)
        {
            (v["body"].clone(), v["ledger"].as_i64())
        } else {
            let (mut d, l) = fetch(c, &u, &V::Null)?;
            let id = hash(&d);
            // Discard unrelated account details. Keep the cursor for every row.
            let rows=list(&d["_embedded"]["records"])?.iter().map(|v|{
                if v["liquidity_pool"]["id"]==pool(i){
                    json!({"paging_token":v["paging_token"],"type":v["type"],"liquidity_pool":v["liquidity_pool"],"created_at":v["created_at"]})
                }else{json!({"paging_token":v["paging_token"]})}
            }).collect::<Vec<_>>();
            d = json!({"hash":id,"_embedded":{"records":rows}});
            fs::write(
                &path,
                seal(json!({"url":u,"body":d,"ledger":l})).to_string(),
            )
            .map_err(|_| "CACHE")?;
            std::thread::sleep(std::time::Duration::from_millis(750));
            (d, l)
        };
        // Horizon effects pages may omit Latest-Ledger. Require the separately read
        // Horizon head to cover both anchors and reject any contradictory page header.
        if l.is_some_and(|s| s < end) {
            return Err("LEDGER_BEHIND");
        }
        pages.push(json!({"url":u,"hash":d["hash"],"ledger":l}));
        let rows = list(&d["_embedded"]["records"])?;
        check(rows.len() <= 200)?;
        let mut done = rows.len() < 200;
        for row in rows {
            let next = cursor(&row["paging_token"])?;
            check(next > token)?;
            token = next;
            let ledger = token.0 >> 32;
            if ledger > end {
                done = true;
                break;
            }
            let p = &row["liquidity_pool"];
            if p["id"] != pool(i) {
                continue;
            }
            check(matches!(
                strv(&row["type"])?,
                "liquidity_pool_trade"
                    | "liquidity_pool_deposited"
                    | "liquidity_pool_withdrew"
                    | "liquidity_pool_revoked"
            ))?;
            let t = i64::try_from(time_ms(&row["created_at"])?).map_err(|_| "CLOCK")?;
            check(t >= last_time)?;
            last_time = t;
            let state = amounts(i, p)?;
            series
                .push(json!({"time":t,"ledger":ledger,"state":state,"origin":row["paging_token"]}));
        }
        if pages.len() % 25 == 0 {
            eprintln!(
                "{} page {} ledger {}/{}",
                KEYS[i],
                pages.len(),
                token.0 >> 32,
                end
            )
        }
        if done {
            if series.last().unwrap()["state"] != b["state"] {
                return Err("ENDPOINT_MISMATCH");
            }
            return Ok(json!({"events":series,"pages":pages,"start":a,"end":b,"pool":pool(i)}));
        }
    }
    Err("PAGE_CAP")
}
pub fn build(db: &Path, output: &Path) -> Res<()> {
    let c = client()?;
    let root = fetch(&c, H, &V::Null)?.0;
    check(root["network_passphrase"] == NETWORK)?;
    let head = pos(&root["history_latest_ledger"])?;
    let bounds = history::boundaries(db)?;
    let mut windows = vec![];
    for (lo, hi) in bounds {
        let mut markets = json!({});
        let gather = |i: usize| -> Res<V> {
            let k = &KEYS[i];
            let point = |v: &V| -> Res<V> {
                let x = &v[*k];
                Ok(
                    json!({"capture_id":x["id"],"ledger":x["ledger"],"slot":v["slot"],"state":amounts(i,&x["pool"])?}),
                )
            };
            let (a, b) = (point(&lo)?, point(&hi)?);
            check(pos(&b["ledger"])? <= head)?;
            let part = output.with_extension(format!("{}-{k}.part", lo["slot"]));
            let cached = fs::read(&part)
                .ok()
                .and_then(|raw| wire::exact(&raw).ok())
                .and_then(unseal)
                .filter(|r| r["start"] == a && r["end"] == b && r["pool"] == pool(i));
            let r = if let Some(v) = cached {
                v
            } else {
                let v = events(&c, i, &a, &b, &part)
                    .inspect_err(|e| eprintln!("{} {k} {e}", lo["slot"]))?;
                fs::write(&part, seal(v.clone()).to_string()).map_err(|_| "CACHE")?;
                v
            };
            eprintln!(
                "{} {k}: {} reserve points on {} pages reconciled",
                lo["slot"],
                arr(&r["events"]).len(),
                arr(&r["pages"]).len()
            );
            Ok(r)
        };
        for group in [vec![1, 2, 0], vec![4, 3, 8], vec![5, 6, 7]] {
            std::thread::scope(|scope| -> Res<()> {
                let jobs = group
                    .into_iter()
                    .map(|i| (i, scope.spawn(move || gather(i))))
                    .collect::<Vec<_>>();
                for (i, h) in jobs {
                    markets[KEYS[i]] = h.join().map_err(|_| "WORKER")??;
                }
                Ok(())
            })?;
        }
        windows.push(json!({"from":lo["slot"],"to":hi["slot"],"markets":markets}));
    }
    check(!windows.is_empty())?;
    let out = seal(
        json!({"version":VERSION,"network":NETWORK,"recovered_ms":feed::now(),"windows":windows}),
    );
    check(!output.exists())?;
    fs::write(output, out.to_string()).map_err(|_| "WRITE")?;
    eprintln!("recovery {}", out["report_id"]);
    Ok(())
}
fn unseal(mut v: V) -> Option<V> {
    let id = v.as_object_mut()?.remove("report_id")?;
    (id == hash(&v)).then_some(v)
}

// Trade aggregates are separate evidence. A missing five-minute candle never means zero.
const BAR_FILE: &str = "/books/recovered-bars-v1.json";
pub fn recover_bars(db: &Path, path: &Path) -> Res<()> {
    check(!path.exists())?;
    let c = client()?;
    check(fetch(&c, H, &V::Null)?.0["network_passphrase"] == NETWORK)?;
    let mut ranges = history::boundaries(db)?
        .into_iter()
        .map(|(a, b)| Ok((pos(&a["slot"])?, pos(&b["slot"])? - STEP, None)))
        .collect::<Res<Vec<_>>>()?;
    ranges.extend(history::partial_ranges(db)?);
    let mut batches = vec![];
    for (lo, end, only) in ranges {
        let mut from = lo;
        while from < end {
            let to = (from + 200 * STEP).min(end);
            for (i, k) in KEYS.iter().enumerate() {
                if only.is_some_and(|x| x != i) {
                    continue;
                }
                let url = format!(
                    "{H}trade_aggregations?{}&{}&resolution=300000&order=asc&limit=200&start_time={from}&end_time={to}",
                    asset_query(i, "base", "base"),
                    asset_query(i, "quote", "counter")
                );
                let cache = path.with_extension(format!("{k}-{from}-{to}.batch"));
                if let Some(batch) = fs::read(&cache)
                    .ok()
                    .and_then(|v| wire::exact(&v).ok())
                    .and_then(unseal)
                    .filter(|x| x["url"] == url)
                {
                    batches.push(batch);
                    continue;
                }
                let (data, _) =
                    fetch(&c, &url, &V::Null).inspect_err(|e| eprintln!("{from} {k} {e}"))?;
                let rows = list(&data["_embedded"]["records"])?;
                let mut prev = from - STEP;
                for r in rows {
                    let t = pos(&r["timestamp"])?;
                    check(t >= from && t < to && t % STEP == 0 && t > prev)?;
                    prev = t;
                }
                batches.push(json!({"pair":k,"url":url,"from":from,"to":to,"rows":rows,"hash":hash(&data),"at":feed::now()}));
                fs::write(cache, seal(batches.last().unwrap().clone()).to_string())
                    .map_err(|_| "CACHE")?;
                std::thread::sleep(std::time::Duration::from_millis(800));
            }
            eprintln!("finished {from}..{to}");
            from = to;
        }
    }
    let v = seal(json!({"network":NETWORK,"version":"HORIZON_BARS_V1","batches":batches}));
    let count = bar_index(&v)?.len();
    eprintln!("verified {count} aggregates {}", v["report_id"]);
    fs::write(path, v.to_string()).map_err(|_| "WRITE")
}
type Bars = std::collections::BTreeMap<(i64, usize), V>;
fn bar_index(v: &V) -> Res<Bars> {
    check(v["network"] == NETWORK && v["version"] == "HORIZON_BARS_V1")?;
    let mut map = Bars::new();
    for batch in list(&v["batches"])? {
        let i = KEYS
            .iter()
            .position(|k| batch["pair"] == *k)
            .ok_or("ASSET")?;
        let (from, to) = (pos(&batch["from"])?, pos(&batch["to"])?);
        check(
            from < to
                && from % STEP == 0
                && to % STEP == 0
                && pos(&batch["at"])? <= feed::now()
                && to <= pos(&batch["at"])?
                && to - from <= 200 * STEP
                && batch["url"]
                    == format!(
                        "{H}trade_aggregations?{}&{}&resolution=300000&order=asc&limit=200&start_time={from}&end_time={to}",
                        asset_query(i, "base", "base"),
                        asset_query(i, "quote", "counter")
                    ),
        )?;
        for r in list(&batch["rows"])? {
            let t = pos(&r["timestamp"])?;
            check(t >= from && t < to && t % STEP == 0)?;
            let parse = |k: &str| amount(&r[k], dec("0.0000001"), dec("922337203685.4775807"));
            let (Ok(x), Ok(y), Ok(avg), Ok(n)) = (
                parse("base_volume"),
                parse("counter_volume"),
                parse("avg"),
                pos(&r["trade_count"]),
            ) else {
                continue;
            };
            if (avg - y / x).abs() > dec("0.0000001") {
                continue;
            }
            let record = json!({"value":x.fixed(),"trades":n,"interval_start_ms":t,"retrieved_ms":batch["at"],"observation_id":hash(r),"batch_hash":batch["hash"]});
            if map.insert((t + STEP, i), record).is_some() {
                return Err("DUPLICATE_BAR");
            }
        }
    }
    Ok(map)
}

// Only the retrospective endpoints can request this overlay. It cannot satisfy /readyz.
use std::collections::BTreeMap;
struct Archive {
    id: String,
    fetched: i64,
    slots: BTreeMap<i64, V>,
    bars: Bars,
}
fn load_file(path: &Path) -> Res<V> {
    check(fs::metadata(path).map_err(|_| "MISSING")?.len() <= 24_000_000)?;
    let raw = fs::read(path).map_err(|_| "READ")?;
    let v = wire::exact(&raw)?;
    unseal(v).ok_or("CHECKSUM")
}
fn validate_events(i: usize, m: &V, lo: &V, hi: &V) -> Res<()> {
    check(m["pool"] == pool(i))?;
    for (side, b) in [("start", lo), ("end", hi)] {
        let a = &b[KEYS[i]];
        check(
            m[side]["capture_id"] == a["id"]
                && m[side]["slot"] == b["slot"]
                && m[side]["ledger"] == a["ledger"]
                && m[side]["state"] == amounts(i, &a["pool"])?,
        )?;
    }
    let rows = list(&m["events"])?;
    let first = rows.first().ok_or("NO_START")?;
    let start = pos(&m["start"]["ledger"])?;
    let end = pos(&m["end"]["ledger"])?;
    check(
        first["state"] == m["start"]["state"]
            && first["time"] == lo["slot"]
            && first["ledger"] == start
            && first["origin"] == m["start"]["capture_id"]
            && rows.last().ok_or("NO_END")?["state"] == m["end"]["state"]
            && start < end,
    )?;
    let mut prev = (start << 32, 0);
    let mut time = pos(&lo["slot"])?;
    for r in &rows[1..] {
        let next = cursor(&r["origin"])?;
        let ledger = pos(&r["ledger"])?;
        let stamp = pos(&r["time"])?;
        check(
            next > prev
                && ledger == next.0 >> 32
                && ledger > start
                && ledger <= end
                && stamp >= time
                && stamp <= pos(&hi["slot"])? + STEP
                && list(&r["state"])?.len() == 3,
        )?;
        for n in arr(&r["state"]) {
            amount(n, dec("0.0000001"), dec("922337203685.4775807"))?;
        }
        time = stamp;
        prev = next;
    }
    check(!list(&m["pages"])?.is_empty())
}
fn before(rows: &[V], t: i64) -> Option<&V> {
    let pos = rows.partition_point(|r| r["time"].as_i64().is_some_and(|s| s <= t));
    rows.get(pos.checked_sub(1)?)
}
impl Archive {
    fn load(db: &Path, source: &Path, volumes: &Path) -> Res<Self> {
        let raw = load_file(source)?;
        check(raw["version"] == VERSION && raw["network"] == NETWORK)?;
        let fetched = pos(&raw["recovered_ms"])?;
        check(fetched <= feed::now())?;
        let id = hash(&raw);
        let mut slots = BTreeMap::new();
        let bounds = history::boundaries(db)?;
        for w in list(&raw["windows"])? {
            let from = pos(&w["from"])?;
            let to = pos(&w["to"])?;
            let Some((lo, hi)) = bounds
                .iter()
                .find(|(a, b)| a["slot"] == from && b["slot"] == to)
            else {
                continue;
            };
            check(to <= fetched && to - from <= 7 * DAY)?;
            let markets = &w["markets"];
            for (i, k) in KEYS.iter().enumerate() {
                validate_events(i, &markets[*k], lo, hi)?;
            }
            for t in (from + STEP..to).step_by(STEP as usize) {
                let mut point = json!({});
                for k in KEYS {
                    point[k] = before(arr(&markets[k]["events"]), t)
                        .ok_or("NO_STATE")?
                        .clone();
                }
                check(slots.insert(t, point).is_none())?;
            }
        }
        let bars = load_file(volumes)
            .and_then(|v| bar_index(&v))
            .unwrap_or_default();
        Ok(Self {
            id,
            fetched,
            slots,
            bars,
        })
    }
    fn frame(&self, t: i64) -> Res<V> {
        let mut sources = json!({});
        let mut markets = json!({});
        let mut marks = BTreeMap::new();
        let snapshot = self.slots.get(&t).ok_or("NO_RECOVERY")?;
        for (i, k) in KEYS.iter().copied().enumerate() {
            let point = &snapshot[k];
            let s = &point["state"];
            let pair = &DATA["pairs"][i];
            let (base, quote) = (scan::name(&pair["base"]), scan::name(&pair["quote"]));
            let ratio = ratio_text(key(&s[1]), key(&s[0]), 80);
            check(dec(&ratio) > d(0))?;
            if i == 0 {
                marks.insert(quote.clone(), String::from("1"));
            }
            if matches!(i, 0 | 2 | 3) {
                marks.insert(base, ratio.clone());
            } else if i != 1 {
                let p = ratio_text(marks.get(&base).ok_or("MARK")?, &ratio, 80);
                check(dec(&p) > d(0))?;
                marks.insert(quote, p);
            }
            let capture = hash(&json!([self.id, k, t, point]));
            sources[k] = json!({"capture_id":capture,"last_change_or_anchor_ms":point["time"],"ledger":point["ledger"],"origin":point["origin"],"pool_id":pool(i)});
            markets[k] = json!({"base":pair["base"],"quote":pair["quote"],"pools":[{"id":pool(i),"venue":"native","x":s[0],"y":s[1],"fee":"30","capture_id":capture}],"reference":ratio,"shares":s[2],"excluded":[]});
        }
        for k in KEYS {
            for side in ["base", "quote"] {
                let name = scan::name(&markets[k][side]);
                markets[k][format!("{side}_usdc")] = marks.get(&name).ok_or("MARK")?.clone().into();
            }
        }
        // observed_ms is the logical replay clock only. retrieved_ms records the actual data read.
        Ok(
            json!({"markets":markets,"proof":{"kind":VERSION,"retrospective":true,"policy_id":POLICY,"execution_authorized":false,"archive_id":self.id,"retrieved_ms":self.fetched,"as_of_ms":t,"started_ms":t,"observed_ms":t,"sources":sources}}),
        )
    }
    fn apply(&self, data: &mut V, slot: i64) -> Res<()> {
        let n = list(&data["frames"])?.len();
        check(n > 0 && !data["frames"][n - 1].is_null() && list(&data["volumes"])?.len() == n)?;
        let mut filled = 0;
        for i in 0..n - 1 {
            let t = slot - (n - i - 1) as i64 * 3600000;
            if !data["frames"][i].is_null() || !self.slots.contains_key(&t) {
                continue;
            }
            data["frames"][i] = self.frame(t)?;
            // Keep reconstructed market prices out of live demand and volume policy evidence.
            data["volumes"][i] = json!({"decision":t,"base":{},"sources":{}});
            filled += 1;
        }
        data["recovery"] = json!({"archive_id":self.id,"reconstructed_anchors_including_warmup":filled,"retrieved_ms":self.fetched,"native_slots":self.slots.len()});
        Ok(())
    }
}
static CACHE: LazyLock<Option<Archive>> =
    LazyLock::new(|| Archive::load(Path::new(DB), Path::new(FILE), Path::new(BAR_FILE)).ok());
pub fn available() -> bool {
    CACHE.as_ref().is_some_and(|a| !a.slots.is_empty())
}
pub(crate) fn replay(input: &V) -> Res<V> {
    let mut data = input["anchors"].clone();
    let archive = CACHE.as_ref().ok_or("FEED")?;
    check(!archive.slots.is_empty() && archive.fetched <= pos(&input["at"])?)?;
    archive.apply(&mut data, pos(&input["slot"])?)?;
    Ok(data)
}
pub(crate) fn validate(f: &V, at: i64) -> Res<()> {
    if f["proof"]["kind"] != VERSION {
        return feed::validate(f, at);
    }
    let a = CACHE.as_ref().ok_or("FEED")?;
    let t = pos(&f["proof"]["as_of_ms"])?;
    check(t < a.fetched && a.fetched <= at && a.frame(t)? == *f)
}
pub(crate) fn timeline(i: usize, start: i64, end: i64, raw: &[V]) -> V {
    let Some(a) = CACHE.as_ref() else {
        return V::Null;
    };
    let observed = raw
        .iter()
        .map(|p| (p["slot"].as_i64().unwrap_or_default(), p))
        .collect::<BTreeMap<_, _>>();
    let mut points = vec![];
    for t in (start..=end).step_by(STEP as usize) {
        let r = a
            .slots
            .get(&t)
            .filter(|_| !observed.contains_key(&t))
            .map(|v| &v[KEYS[i]]);
        let bar = a
            .bars
            .get(&(t, i))
            .filter(|_| observed.get(&t).is_none_or(|p| p["volume"].is_null()));
        if r.is_none() && bar.is_none() {
            continue;
        }
        points.push(json!({"slot":t,"price":r.map(|v|ratio_text(key(&v["state"][1]),key(&v["state"][0]),16)),"reserves":r.map(|v|&v["state"]),"origin":r.map(|v|&v["origin"]),"ledger":r.map(|v|&v["ledger"]),"volume":bar.map(|b|&b["value"]),"aggregate":bar}));
    }
    json!({"archive_id":a.id,"retrieved_ms":a.fetched,"points":points,"kind":VERSION})
}
pub fn verify(db: &Path, source: &Path, volumes: &Path) -> Res<()> {
    let a = Archive::load(db, source, volumes)?;
    check(!a.slots.is_empty() && !a.bars.is_empty())?;
    for t in a.slots.keys() {
        a.frame(*t)?;
    }
    println!(
        "{} slots, {} native pool states, {} candles, {}",
        a.slots.len(),
        a.slots.len() * 9,
        a.bars.len(),
        a.id
    );
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_future_or_invented_state() {
        let rows = [
            json!({"time":5}),
            json!({"time":20}),
            json!({"time":20,"id":3}),
        ];
        assert!(before(&rows, 4).is_none());
        assert_eq!(before(&rows, 19).unwrap()["time"], 5);
        assert_eq!(before(&rows, 20).unwrap()["id"], 3);
        assert!(cursor(&json!("21-0")).is_err());
        assert!(cursor(&json!("21-01")).is_err());
        let mut report = seal(json!({"x":1}));
        report["x"] = json!(2);
        assert!(unseal(report).is_none());
        assert!(feed::validate(&json!({"proof":{"kind":VERSION}}), 100).is_err());
    }
    #[test]
    fn reject_wrong_candle_range_and_duplicates() {
        let url = format!(
            "{H}trade_aggregations?{}&{}&resolution=300000&order=asc&limit=200&start_time=300000&end_time=600000",
            asset_query(0, "base", "base"),
            asset_query(0, "quote", "counter")
        );
        let batch = json!({"pair":KEYS[0],"from":STEP,"to":2*STEP,"at":3*STEP,"url":url,
          "rows":[{"timestamp":STEP,"base_volume":"1","counter_volume":"0.4","avg":"0.4","trade_count":1}]});
        let mut data = json!({"network":NETWORK,"version":"HORIZON_BARS_V1","batches":[batch]});
        assert_eq!(bar_index(&data).unwrap()[&(2 * STEP, 0)]["trades"], 1);
        data["batches"] = json!([batch, batch]);
        assert!(bar_index(&data).is_err());
        data["batches"] = json!([batch]);
        data["batches"][0]["rows"][0]["timestamp"] = json!(2 * STEP);
        assert!(bar_index(&data).is_err());
        data["batches"][0] = batch;
        data["batches"][0]["pair"] = KEYS[1].into();
        assert!(bar_index(&data).is_err());
    }
    #[test]
    fn no_overwrite() {
        let mut a = Archive {
            id: "test".into(),
            fetched: 100,
            slots: BTreeMap::new(),
            bars: Bars::new(),
        };
        a.slots.insert(3600000, json!({}));
        let mut data = json!({"frames":[{"observed":1},null,{"observed":2}],"volumes":[{},{},{}]});
        let original = data["frames"].clone();
        a.apply(&mut data, 10800000).unwrap();
        assert_eq!(data["frames"], original);
        data["frames"][2] = V::Null;
        assert!(a.apply(&mut data, 10800000).is_err());
    }
}
