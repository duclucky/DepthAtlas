//! Read-only, bounded contract activity. Count validated event records, never infer volume.
use crate::{recorder::*, *};
use reqwest::blocking::Client;
use std::collections::BTreeSet;
use stellar_xdr::{ReadXdr, ScVal};
const LIMIT: usize = 80;
const PAGES: usize = 6;
fn classify(v: &V) -> Res<&'static str> {
    let ts = list(&v["topic"])?;
    check(!ts.is_empty() && ts.len() <= 4)?;
    let decode = |s: &V| {
        ScVal::from_xdr_base64(
            strv(s)?,
            stellar_xdr::Limits {
                len: 32000,
                depth: 24,
            },
        )
        .map_err(|_| "XDR")
    };
    let _ = decode(&v["value"])?;
    let mut tags = vec![];
    for t in ts {
        match decode(t)? {
            ScVal::Symbol(x) => tags.push(String::from_utf8(x.into()).map_err(|_| "SYMBOL")?),
            ScVal::String(x) => tags.push(String::from_utf8(x.into()).map_err(|_| "STRING")?),
            _ => {}
        }
    }
    Ok(match tags.first().map(String::as_str) {
        Some("swap" | "trade" | "TokenExchange" | "token_exchange" | "exchange" | "Swap") => "swap",
        Some("deposit" | "add_liquidity" | "AddLiquidity" | "Deposit") => "deposit",
        Some(
            "withdraw"
            | "remove_liquidity"
            | "RemoveLiquidity"
            | "RemoveLiquidityOne"
            | "RemoveLiquidityImbalance"
            | "Withdraw",
        ) => "withdraw",
        _ => "other",
    })
}
struct Scan<'a> {
    ids: &'a [String],
    lo: i64,
    hi: i64,
    seen: BTreeSet<String>,
    counts: V,
    checkpoint: i64,
}
impl<'a> Scan<'a> {
    fn new(ids: &'a [String], lo: i64, hi: i64) -> Self {
        let mut counts = json!({});
        for id in ids {
            counts[id] = json!({"swap":0,"deposit":0,"withdraw":0,"other":0});
        }
        Self {
            ids,
            lo,
            hi,
            seen: BTreeSet::new(),
            counts,
            checkpoint: lo - 1,
        }
    }
    fn record(&mut self, r: &V) -> Res<()> {
        let l = pos(&r["ledger"])?;
        let c = strv(&r["contractId"])?;
        let id = strv(&r["id"])?;
        let (a, b) = id.split_once('-').ok_or("EVENT_ID")?;
        check(
            a.len() == 19
                && b.len() == 10
                && a.bytes().chain(b.bytes()).all(|x| x.is_ascii_digit())
                && (a.parse::<i64>().map_err(|_| "ID")? >> 32) == l
                && self.ids.iter().any(|i| i == c)
                && r["type"] == "contract"
                && l >= self.lo
                && l <= self.hi
                && self.seen.insert(id.to_owned()),
        )?;
        let k = classify(r)?;
        self.counts[c][k] = (number(&self.counts[c][k])? + 1).into();
        Ok(())
    }
    fn page(&mut self, r: &V) -> Res<Option<String>> {
        let checkpoint = number(&r["scannedLedger"])?;
        check(
            checkpoint >= self.checkpoint
                && checkpoint <= self.hi
                && pos(&r["oldestLedger"])? <= self.lo
                && pos(&r["latestLedger"])? >= self.hi,
        )?;
        let rows = list(&r["events"])?;
        check(rows.len() <= LIMIT)?;
        for x in rows {
            self.record(x)?;
        }
        self.checkpoint = checkpoint;
        match strv(&r["scanStatus"])? {
            "COMPLETE" if checkpoint == self.hi && r["cursor"].is_null() => Ok(None),
            "HAS_MORE" => Ok(Some(cursor(r)?)),
            _ => Err("INCOMPLETE"),
        }
    }
}
fn cursor(r: &V) -> Res<String> {
    let s = strv(&r["cursor"])?;
    check(!s.is_empty() && s.len() < 8192)?;
    Ok(s.to_owned())
}
fn read(c: &Client, method: &str, params: V) -> Res<V> {
    let v = fetch(
        c,
        RPC,
        &json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}),
    )?
    .0;
    check(v["id"] == 1 && v["jsonrpc"] == "2.0")?;
    if v["error"]["code"] == -32601 {
        return Err("UNSUPPORTED");
    }
    check(v.get("error").is_none() && v["result"].is_object())?;
    Ok(v["result"].clone())
}
fn query(c: &Client, s: &mut Scan) -> Res<()> {
    let mut params = json!({"minLedger":s.lo,"maxLedger":s.hi,"order":"asc","limit":LIMIT,
  "filters":s.ids.iter().map(|id|json!({"contractId":id,"type":"contract"})).collect::<Vec<_>>()});
    let mut cursors = BTreeSet::new();
    for _ in 0..PAGES {
        let r = read(c, "queryEvents", params)?;
        let Some(next) = s.page(&r)? else {
            return Ok(());
        };
        check(cursors.insert(next.clone()))?;
        params = json!({"cursor":next,"limit":LIMIT});
    }
    Err("PAGE_LIMIT")
}
// getEvents uses an exclusive endLedger. Subsequent cursor requests forbid
// either bound. Reject duplicates and stop at the original inclusive high mark.
fn recent(c: &Client, s: &mut Scan) -> Res<()> {
    let filters = json!([{"type":"contract","contractIds":s.ids}]);
    let mut params = json!({"startLedger":s.lo,"endLedger":s.hi+1,"filters":filters,"pagination":{"limit":LIMIT}});
    let mut cursors = BTreeSet::new();
    let mut last = String::new();
    for _ in 0..PAGES {
        let page = read(c, "getEvents", params)?;
        check(pos(&page["oldestLedger"])? <= s.lo && pos(&page["latestLedger"])? >= s.hi)?;
        let rows = list(&page["events"])?;
        check(rows.len() <= LIMIT)?;
        for r in rows {
            let id = strv(&r["id"])?;
            check(id > last.as_str())?;
            if pos(&r["ledger"])? > s.hi {
                return Ok(());
            }
            check(r["inSuccessfulContractCall"] != false)?;
            s.record(r)?;
            last = id.to_owned();
        }
        if rows.len() < LIMIT {
            return Ok(());
        }
        let next = cursor(&page)?;
        check(cursors.insert(next.clone()))?;
        params = json!({"filters":filters,"pagination":{"limit":LIMIT,"cursor":next}});
    }
    Err("PAGE_LIMIT")
}
fn collect(c: &Client, seq: i64, ids: &[String]) -> Res<V> {
    check(!ids.is_empty() && ids.len() <= 9 && seq > 362)?;
    let hi = seq - 2;
    let lo = hi - 359;
    let mut counts = json!({});
    let mut n = 0;
    let mut fallback = false;
    for chunk in ids.chunks(5) {
        let mut scan = Scan::new(chunk, lo, hi);
        if !fallback {
            match query(c, &mut scan) {
                Err("UNSUPPORTED") if n == 0 && scan.seen.is_empty() && counts == json!({}) => {
                    fallback = true
                }
                r => r?,
            }
        }
        if fallback {
            recent(c, &mut scan)?
        }
        n += scan.seen.len();
        for k in chunk {
            counts[k] = scan.counts[k].clone();
        }
    }
    Ok(
        json!({"method":if fallback{"getEvents"}else{"queryEvents"},"query_status":if fallback{"UNSUPPORTED"}else{"COMPLETE"},"min":lo,"max":hi,"at":feed::now(),"counts":counts,"events":n}),
    )
}
pub(crate) fn observe(c: &Client, seq: i64, aqua: &V) -> V {
    let mut ids = soroban::CURVE
        .iter()
        .map(|(id, _)| id.to_string())
        .collect::<Vec<_>>();
    ids.extend(
        aqua.as_object()
            .into_iter()
            .flatten()
            .filter(|(_, p)| {
                p["hash"] == routes::AQUA_HASH
                    && p["samples"].as_array().is_some_and(|x| x.len() == 4)
            })
            .take(5)
            .map(|(id, _)| id.clone()),
    );
    let data = read(c, "getNetwork", json!({})).and_then(|net| {
        check(net["passphrase"] == NETWORK)?;
        collect(c, seq, &ids)
    });
    match data {
        Ok(mut v) => {
            v["state"] = "COMPLETE".into();
            v["ledger"] = seq.into();
            v
        }
        Err(e) => json!({"state":e,"method":"Soroban RPC","ledger":seq,"at":feed::now()}),
    }
}
#[test]
#[ignore = "Mainnet bounded event scan"]
fn activity_probe() {
    let c = client().unwrap();
    let seq = pos(&fetch(&c, H, &V::Null).unwrap().0["history_latest_ledger"]).unwrap();
    let v = observe(
        &c,
        seq,
        &json!({"CA6GAFOJCW4MGQQBUCQUSA3CLIH25G4SNKB2JHYKZCVWZTNW5VXMSC4O":{"hash":routes::AQUA_HASH,"samples":[0,1,2,3]}}),
    );
    eprintln!("{v}");
    assert_eq!(v["state"], "COMPLETE");
    assert_eq!(pos(&v["max"]).unwrap() - pos(&v["min"]).unwrap(), 359);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn events_bound_to_ledger_contract_and_unique_id() {
        use stellar_xdr::WriteXdr;
        let ids = ["pool".to_string()];
        let mut s = Scan::new(&ids, 10, 20);
        let mut r = json!({"ledger":13,"id":format!("{:019}-0000000001",13i64<<32),"contractId":"pool","type":"contract","value":"AAAAAQ=="});
        for (name, kind) in [
            ("swap", "swap"),
            ("deposit", "deposit"),
            ("withdraw", "withdraw"),
            ("transfer", "other"),
        ] {
            let tag = ScVal::Symbol(name.as_bytes().to_vec().try_into().unwrap())
                .to_xdr_base64(stellar_xdr::Limits::none())
                .unwrap();
            r["topic"] = json!([tag]);
            assert_eq!(classify(&r).unwrap(), kind);
        }
        s.record(&r).unwrap();
        assert!(s.record(&r).is_err());
        r["ledger"] = 14.into();
        assert!(s.record(&r).is_err());
        r["contractId"] = "other".into();
        assert!(s.record(&r).is_err());
    }
    #[test]
    fn fuzz_malformed_event_records() {
        let mut seed = 0x5e11a2u64;
        let mut next = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            (seed >> 32) as usize
        };
        let raw=br#"{"type":"contract","contractId":"pool","ledger":13,"topic":["AAAADwAAAARzd2Fw"],"value":"AAAAAQ==","id":"0000000055834574848-0000000001"}"#;
        let ids = ["pool".to_string()];
        let mut baseline = Scan::new(&ids, 10, 20);
        baseline.record(&wire::exact(raw).unwrap()).unwrap();
        assert_eq!(baseline.counts["pool"]["swap"], 1);
        for _ in 0..4096 {
            let mut b = raw.to_vec();
            for _ in 0..1 + next() % 5 {
                let index = next() % b.len();
                b[index] ^= 1 << (next() % 8);
            }
            if let Ok(v) = wire::exact(&b) {
                let mut s = Scan::new(&ids, 10, 20);
                if s.record(&v).is_ok() {
                    assert_eq!(v["contractId"], "pool");
                    assert_eq!(v["type"], "contract");
                    assert!(s.record(&v).is_err());
                }
            }
        }
    }
    #[test]
    fn checkpoints_are_not_page_lengths() {
        let ids = ["test".to_string()];
        let mut s = Scan::new(&ids, 10, 20);
        let mut r = json!({"events":[],"scanStatus":"HAS_MORE","scannedLedger":11,"oldestLedger":1,"latestLedger":25,"cursor":"next"});
        assert_eq!(s.page(&r).unwrap().unwrap(), "next");
        r["scannedLedger"] = 10.into();
        assert!(s.page(&r).is_err());
        r["scannedLedger"] = 20.into();
        r["cursor"] = V::Null;
        for state in ["HAS_MORE", "OLDEST_REACHED", "WAITING_FOR_LEDGERS"] {
            r["scanStatus"] = state.into();
            assert!(s.page(&r).is_err());
        }
        r["scanStatus"] = "COMPLETE".into();
        assert!(s.page(&r).unwrap().is_none());
    }
}
