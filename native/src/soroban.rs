//! Read only public network identity and persistent Soroban entries. Catalog metadata
//! is never sufficient on its own to establish a reserve or a token identity.
use crate::{decimal::*, recorder::*, *};
use reqwest::blocking::Client;
use std::collections::{BTreeMap, BTreeSet};
use stellar_xdr::{self as x, ReadXdr, ScVal as S, WriteXdr};

const FACTORY: &str = "CA4HEQTL2WPEUYKYKCDOHCDNIV4QHNJ7EL4J4NQ6VADP7SYHVRYZ7AW2";
const ROUTER: &str = "CBQDHNBFBZYE4MKPWBSJOPIYLW4SFSXAXUTSXJN76GNKYVYPCKWC6QUK";
fn limits() -> x::Limits {
    x::Limits {
        depth: 64,
        len: 64000,
    }
}
fn contract(c: &str) -> Res<x::ContractId> {
    c.parse().map_err(|_| "CONTRACT")
}
pub(crate) fn token(label: &str) -> Res<x::ContractId> {
    let asset = if label == "native" {
        x::Asset::Native
    } else {
        let (code, id) = label.split_once(':').ok_or("LABEL")?;
        check((1..=12).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_alphanumeric()))?;
        let issuer = id.parse().map_err(|_| "ISSUER")?;
        if code.len() <= 4 {
            x::Asset::CreditAlphanum4(x::AlphaNum4 {
                asset_code: code.parse().map_err(|_| "ASSET")?,
                issuer,
            })
        } else {
            x::Asset::CreditAlphanum12(x::AlphaNum12 {
                asset_code: code.parse().map_err(|_| "ASSET")?,
                issuer,
            })
        }
    };
    let pre = x::HashIdPreimage::ContractId(x::HashIdPreimageContractId {
        network_id: x::Hash(Sha256::digest(NETWORK.as_bytes()).into()),
        contract_id_preimage: x::ContractIdPreimage::Asset(asset),
    });
    Ok(x::ContractId(x::Hash(
        Sha256::digest(pre.to_xdr(limits()).map_err(|_| "ASSET")?).into(),
    )))
}
fn addr(id: x::ContractId) -> x::ScAddress {
    x::ScAddress::Contract(id)
}
fn key_for(c: &str, k: S) -> Res<String> {
    x::LedgerKey::ContractData(x::LedgerKeyContractData {
        contract: addr(contract(c)?),
        key: k,
        durability: x::ContractDataDurability::Persistent,
    })
    .to_xdr_base64(limits())
    .map_err(|_| "KEY")
}
fn instance(c: &str) -> Res<String> {
    key_for(c, S::LedgerKeyContractInstance)
}
fn vector(v: Vec<S>) -> Res<S> {
    Ok(S::Vec(Some(v.try_into().map_err(|_| "VEC")?)))
}
fn address(v: &S) -> Res<String> {
    if let S::Address(x::ScAddress::Contract(c)) = v {
        Ok(c.to_string())
    } else {
        Err("ADDRESS")
    }
}
fn items(v: &S) -> Res<&[S]> {
    if let S::Vec(Some(a)) = v {
        Ok(a.as_slice())
    } else {
        Err("VECTOR")
    }
}
fn integer(v: &S) -> Res<u128> {
    match v {
        S::U32(n) => Ok((*n).into()),
        S::U64(n) => Ok((*n).into()),
        S::I32(n) if *n >= 0 => Ok(*n as u128),
        S::I128(n) if n.hi >= 0 => Ok((n.hi as u128) << 64 | n.lo as u128),
        S::U128(n) if n.hi <= i64::MAX as u64 => Ok((n.hi as u128) << 64 | n.lo as u128),
        _ => Err("INTEGER"),
    }
}
fn storage(v: &S) -> Res<BTreeMap<String, &S>> {
    let S::ContractInstance(i) = v else {
        return Err("INSTANCE");
    };
    let mut out = BTreeMap::new();
    for kv in i.storage.as_ref().ok_or("STORAGE")?.iter() {
        let k = match &kv.key {
            S::Vec(Some(a)) if a.len() == 1 => &a[0],
            v => v,
        };
        let k = match k {
            S::Symbol(s) => String::from_utf8(s.clone().into()).map_err(|_| "KEY")?,
            v => match integer(v) {
                Ok(n) => n.to_string(),
                Err(_) => continue,
            },
        };
        check(out.insert(k, &kv.val).is_none())?
    }
    Ok(out)
}
struct Transport<'a> {
    client: Option<&'a Client>,
    rows: Vec<V>,
    index: usize,
    ledger: i64,
    seen: Vec<i64>,
}
impl Transport<'_> {
    fn request(&mut self, p: V) -> Res<V> {
        check(self.index < 12)?;
        let (url, method) = if p.is_null() {
            (CATALOG, "GET")
        } else {
            (RPC, "POST")
        };
        let req = json!({"url":url,"method":method,"payload":p});
        if let Some(c) = self.client {
            let data = fetch(c, url, &p).ok().map(|x| x.0);
            self.rows.push(json!({"request":req,"status":data.as_ref().map(|_|200),"body_sha256":digest(data.as_ref().unwrap_or(&V::Null)),"body":data,"observed_ms":feed::now()}));
        }
        let o = self.rows.get(self.index).ok_or("MISSING")?;
        check(o["request"] == req)?;
        self.index += 1;
        check(o["status"] == 200 && o["body"].is_object())?;
        Ok(o["body"].clone())
    }
    fn rpc(&mut self, method: &str, params: V) -> Res<V> {
        let id = self.index + 1;
        let v = self.request(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))?;
        check(
            v["jsonrpc"] == "2.0"
                && v["id"] == id
                && v.get("error").is_none()
                && v["result"].is_object(),
        )?;
        Ok(v["result"].clone())
    }
    fn network(&mut self) -> Res<()> {
        check(self.rpc("getNetwork", json!({}))?["passphrase"] == NETWORK)
    }
    fn entries(&mut self, keys: &[String]) -> Res<BTreeMap<String, S>> {
        check(
            !keys.is_empty()
                && keys.len() <= 10
                && keys.iter().collect::<BTreeSet<_>>().len() == keys.len(),
        )?;
        let r = self.rpc("getLedgerEntries", json!({"keys":keys}))?;
        let seq = pos(&r["latestLedger"])?;
        check(seq >= self.ledger)?;
        self.ledger = seq;
        let mut data = BTreeMap::new();
        let mut seen = BTreeSet::new();
        if let Some(entries) = r.get("entries") {
            for e in list(entries)? {
                let k = strv(&e["key"])?;
                let body = strv(&e["xdr"])?;
                check(keys.iter().any(|a| a == k) && seen.insert(k) && body.len() <= 64000)?;
                let obj = x::LedgerEntryData::from_xdr_base64(body, limits()).map_err(|_| "XDR")?;
                check(obj.to_xdr_base64(limits()).map_err(|_| "XDR")? == body)?;
                let x::LedgerEntryData::ContractData(cd) = obj else {
                    return Err("SCHEMA");
                };
                let expected = x::LedgerKey::ContractData(x::LedgerKeyContractData {
                    contract: cd.contract,
                    key: cd.key,
                    durability: cd.durability,
                });
                check(
                    expected.to_xdr_base64(limits()).map_err(|_| "KEY")? == k
                        && pos(&e["lastModifiedLedgerSeq"])? <= seq,
                )?;
                if number(&e["liveUntilLedgerSeq"])? >= seq {
                    data.insert(k.to_owned(), cd.val);
                }
            }
        }
        self.seen.push(seq);
        Ok(data)
    }
    fn catalog(&mut self) -> Res<Vec<Candidate>> {
        let v = self.request(V::Null)?;
        let rows = list(&v["results"])?;
        check(rows.len() <= 10 && number(&v["count"])? >= rows.len() as i64)?;
        let mut out = vec![];
        for row in rows {
            let labels = list(&row["tokens_str"])?;
            let ids = list(&row["tokens_addresses"])?;
            check((2..=8).contains(&ids.len()) && ids.len() == labels.len())?;
            let mut assets = vec![];
            for (a, c) in labels.iter().zip(ids) {
                let s = strv(a)?;
                let id = token(s)?;
                check(c == &id.to_string() && !assets.iter().any(|(other, _)| other == &id))?;
                assets.push((id, s.to_owned()))
            }
            let fee = amount(&row["fee"], d(0), dec("0.9999"))? * d(10000);
            check(fee == d(fee.int()))?;
            check(matches!(
                row["pool_type"].as_str(),
                Some("stable" | "constant_product")
            ))?;
            out.push(Candidate {
                id: strv(&row["address"])?.to_owned(),
                assets,
                fee: Some(fee.int()),
                stable: row["pool_type"] == "stable",
            })
        }
        Ok(out)
    }
    fn factory(&mut self) -> Res<Vec<Candidate>> {
        let mut pairs = vec![];
        let mut keys = vec![instance(FACTORY)?];
        // Original recordings requested three pairs. Preserve exact request replay.
        let count = if self.client.is_none()
            && self
                .rows
                .get(self.index)
                .and_then(|r| r["request"]["payload"]["params"]["keys"].as_array())
                .is_some_and(|k| k.len() == 4)
        {
            3
        } else {
            KEYS.len()
        };
        for i in 0..count {
            let mut assets = vec![];
            for field in ["base", "quote"] {
                let label = scan::name(&DATA["pairs"][i][field]);
                assets.push((token(&label)?, label))
            }
            assets.sort();
            let name = S::Symbol(
                b"PairAddressesByTokens"
                    .to_vec()
                    .try_into()
                    .map_err(|_| "NAME")?,
            );
            let pair = vector(
                assets
                    .iter()
                    .map(|(c, _)| S::Address(addr(c.clone())))
                    .collect(),
            )?;
            keys.push(key_for(FACTORY, vector(vec![name, pair])?)?);
            pairs.push(assets)
        }
        let data = self.entries(&keys)?;
        let f = storage(data.get(&keys[0]).ok_or("FACTORY")?)?;
        check(integer(f.get("TotalPairs").ok_or("COUNT")?)? <= u128::from(u32::MAX))?;
        let mut out = vec![];
        for (assets, k) in pairs.into_iter().zip(&keys[1..]) {
            if let Some(v) = data.get(k) {
                out.push(Candidate {
                    id: address(v)?,
                    assets,
                    fee: None,
                    stable: false,
                })
            }
        }
        Ok(out)
    }
    fn venue(&mut self, aqua: bool) -> Res<Vec<V>> {
        self.network()?;
        let candidates = if aqua {
            self.catalog()?
        } else {
            self.factory()?
        };
        let mut out = vec![];
        if !candidates.is_empty() {
            let keys = candidates
                .iter()
                .map(|c| instance(&c.id))
                .collect::<Res<Vec<_>>>()?;
            let entries = self.entries(&keys)?;
            for (k, c) in keys.iter().zip(candidates) {
                if let Some(v) = entries.get(k)
                    && let Ok(p) = c.pool(v, self.ledger)
                {
                    out.push(p)
                }
            }
        }
        self.network()?;
        Ok(out)
    }
}
struct Candidate {
    id: String,
    assets: Vec<(x::ContractId, String)>,
    fee: Option<i64>,
    stable: bool,
}
impl Candidate {
    fn pool(&self, v: &S, seq: i64) -> Res<V> {
        let fields = storage(v)?;
        let wasm = match v {
            S::ContractInstance(instance) => match &instance.executable {
                x::ContractExecutable::Wasm(h) => Some(hex::encode(h.0)),
                _ => None,
            },
            _ => None,
        };
        let get = |s: &str| fields.get(s).copied().ok_or("FIELD");
        let (tokens, reserves) = if let Some(fee) = self.fee {
            check(address(get("Router")?)? == ROUTER)?;
            let decimals = items(get("Decimals")?)?;
            check(
                decimals.len() == self.assets.len() && decimals.iter().all(|v| integer(v) == Ok(7)),
            )?;
            if self.stable {
                check(integer(get("Fee")?)? == fee as u128)?;
                (
                    items(get("Tokens")?)?.iter().collect(),
                    items(get("Reserves")?)?.iter().collect(),
                )
            } else {
                check(integer(get("FeeFraction")?)? == fee as u128)?;
                (
                    vec![get("TokenA")?, get("TokenB")?],
                    vec![get("ReserveA")?, get("ReserveB")?],
                )
            }
        } else {
            check(address(get("4")?)? == FACTORY)?;
            (vec![get("0")?, get("1")?], vec![get("2")?, get("3")?])
        };
        check(tokens.len() == self.assets.len() && reserves.len() == tokens.len())?;
        let mut amounts = BTreeMap::new();
        for ((c, label), (t, r)) in self.assets.iter().zip(tokens.into_iter().zip(reserves)) {
            check(address(t)? == c.to_string())?;
            let n = integer(r)?;
            let value = format!("{}.{:07}", n / 10000000, n % 10000000);
            amounts.insert(
                label,
                value.trim_end_matches('0').trim_end_matches('.').to_owned(),
            );
        }
        Ok(
            json!({"id":self.id,"ledger":seq,"wasm_hash":wasm,"venue":if self.fee.is_some(){"aquarius"}else{"soroswap"},"stable":self.stable,"fee":self.fee,"amounts":amounts}),
        )
    }
}
pub fn inspect(c: Option<&Client>, b: Option<&V>) -> Res<(V, V, V)> {
    let start = feed::now();
    let rows = if let Some(b) = b {
        envelope(b, "MAINNET_DEX_CAPTURE", RPC)?;
        list(&b["observations"])?.clone()
    } else {
        vec![]
    };
    let mut t = Transport {
        client: c,
        rows,
        index: 0,
        ledger: 0,
        seen: vec![],
    };
    let mut pools = json!({});
    for (k, aqua) in [("aquarius", true), ("soroswap", false)] {
        if let Ok(rows) = t.venue(aqua) {
            pools[k] = rows.into()
        }
    }
    check(t.index == t.rows.len() && t.index > 0)?;
    let bundle = b.cloned().unwrap_or_else(|| {
        json!({"schema_version":1,"kind":"MAINNET_DEX_CAPTURE","network":"MAINNET","source":RPC,
 "started_ms":start,"observed_ms":feed::now(),"observations":t.rows})
    });
    let consistency = if t.seen.is_empty() {
        "UNKNOWN"
    } else if t.seen.iter().all(|s| s == &t.seen[0]) {
        "SAME_LEDGER_OBSERVED"
    } else {
        "CROSSED_LEDGER"
    };
    let e = evidence(&bundle, &t.seen, consistency)?;
    Ok((bundle, e, pools))
}

// Unsigned, view-only calls. The caller has no account, key, auth entry or user-provided XDR.
const DEX: &str = "CALI2BYU2JE6WVRUFYTS6MSBNEHGJ35P4AVCZYF3B6QOE3QKOB2PLE6M";
const EXTERNAL: &str = "CAFJZQWSED6YAWZU3GWRTOCNPPCGBN32L7QV43XX5LZLFTK6JLN34DLN";
const RED: &str = "CBMGLKUQZVSAIL5CPDDAWSUY7MAKXISHMOZEVLMBUWBMFGHRJSR4WYRF";
fn sym(s: &str) -> Res<S> {
    Ok(S::Symbol(
        s.as_bytes().to_vec().try_into().map_err(|_| "SYM")?,
    ))
}
// The three optional readers share one public RPC. Reserve monotonically spaced
// start times without holding the lock across sleep or network I/O.
fn pace_view() -> Res<()> {
    use std::{
        sync::Mutex,
        time::{Duration, Instant},
    };
    static NEXT: Mutex<Option<Instant>> = Mutex::new(None);
    let mut next = NEXT.lock().map_err(|_| "PACE")?;
    let now = Instant::now();
    let start = next.unwrap_or(now).max(now);
    *next = Some(start + Duration::from_millis(850));
    drop(next);
    std::thread::sleep(start.saturating_duration_since(Instant::now()));
    Ok(())
}
fn view(c: &Client, id: &str, name: &str, args: Vec<S>) -> Res<(S, i64)> {
    check(matches!(
        name,
        "lastprice"
            | "decimals"
            | "estimate_swap"
            | "assets"
            | "base"
            | "get_dy"
            | "get_balances"
            | "fetch_contract_id"
            | "config"
    ))?;
    let invocation = x::InvokeContractArgs {
        contract_address: addr(contract(id)?),
        function_name: name.as_bytes().to_vec().try_into().map_err(|_| "SYM")?,
        args: args.try_into().map_err(|_| "ARGS")?,
    };
    let op = x::Operation {
        source_account: None,
        body: x::OperationBody::InvokeHostFunction(x::InvokeHostFunctionOp {
            host_function: x::HostFunction::InvokeContract(invocation),
            auth: Default::default(),
        }),
    };
    let env = x::TransactionEnvelope::Tx(x::TransactionV1Envelope {
        tx: x::Transaction {
            fee: 100,
            operations: vec![op].try_into().map_err(|_| "OP")?,
            ..Default::default()
        },
        signatures: Default::default(),
    });
    let payload = json!({"jsonrpc":"2.0","id":1,"method":"simulateTransaction","params":{"transaction":env.to_xdr_base64(limits()).map_err(|_|"ENC")?}});
    pace_view()?;
    let r = fetch(c, RPC, &payload)?.0;
    let x = &r["result"];
    #[cfg(test)]
    if !x["error"].is_null() {
        eprintln!("{}: {:.120}", name, x["error"].to_string())
    }
    check(
        r["id"] == 1
            && r["jsonrpc"] == "2.0"
            && r.get("error").is_none()
            && x.get("error").is_none()
            && x.get("restorePreamble").is_none()
            && list(&x["results"])?.len() == 1,
    )?;
    let v = &x["results"][0];
    check(v["auth"].is_null() || list(&v["auth"])?.is_empty())?;
    Ok((
        S::from_xdr_base64(strv(&v["xdr"])?, limits()).map_err(|_| "READ")?,
        pos(&x["latestLedger"])?,
    ))
}
// Mainnet root published independently by stellar-registry/ui and its CLI.
const ROOT: &str = "CDU4M3LDIOUJJ5F3YXKJ4EJEP5VPRPG6N2LJ5HOQIMN7MNGL3NS3EGUY";
fn resolve(c: &Client, parent: &str, name: &str) -> Res<(String, i64)> {
    let arg = S::String(name.as_bytes().to_vec().try_into().map_err(|_| "NAME")?);
    let (v, l) = view(c, parent, "fetch_contract_id", vec![arg])?;
    Ok((address(&v)?, l))
}
// Soroswap core, public/mainnet.contracts.json at 2adfed2.
const FACTORY_WASM: &str = "5db738b05d9148128a240b0e2c1cb935c2805192bf98a579421aacda364c8dae";
fn registry_state(name_ok: bool, code: Option<&str>, expected: &str) -> &'static str {
    if !name_ok || code.is_some_and(|c| c != expected) {
        "MISMATCH"
    } else if code.is_none() {
        "UNAVAILABLE"
    } else {
        "MATCH"
    }
}
#[test]
fn distinguish_unavailable_from_mismatch() {
    assert_eq!(
        registry_state(false, Some(FACTORY_WASM), FACTORY_WASM),
        "MISMATCH"
    );
    assert_eq!(registry_state(true, None, FACTORY_WASM), "UNAVAILABLE");
    assert_eq!(
        registry_state(true, Some("other"), FACTORY_WASM),
        "MISMATCH"
    );
    assert_eq!(
        registry_state(true, Some(FACTORY_WASM), FACTORY_WASM),
        "MATCH"
    );
}
fn registry(c: &Client) -> Res<V> {
    let mut t = Transport {
        client: Some(c),
        rows: vec![],
        index: 0,
        ledger: 0,
        seen: vec![],
    };
    t.network()?;
    let keys = [instance(ROOT)?, instance(FACTORY)?, instance(COINS[0].1)?];
    let entries = t.entries(&keys)?;
    let code = |i: usize| -> Res<String> {
        let Some(S::ContractInstance(v)) = entries.get(&keys[i]) else {
            return Err("INSTANCE");
        };
        Ok(match &v.executable {
            x::ContractExecutable::Wasm(h) => hex::encode(h.0),
            x::ContractExecutable::StellarAsset => "STELLAR_ASSET".into(),
            _ => return Err("EXTERNAL_CODE"),
        })
    };
    let mut rows = vec![];
    for (i, project, name, expected) in [
        (1, "soroswap", "factory", FACTORY),
        (2, "circle", "usdc", COINS[0].1),
    ] {
        let mut row = json!({"project":project,"name":name,"expected":expected,"state":"UNAVAILABLE","code":code(i).ok()});
        if let Ok((sub, l)) = resolve(c, ROOT, project) {
            row["registry"] = sub.clone().into();
            if let Ok((actual, n)) = resolve(c, &sub, name)
                && l.abs_diff(t.ledger) <= 15
                && n.abs_diff(t.ledger) <= 15
            {
                row["resolved"] = actual.clone().into();
                row["ledger"] = n.into();
                let expected_code = if i == 1 {
                    FACTORY_WASM
                } else {
                    "STELLAR_ASSET"
                };
                row["state"] =
                    registry_state(actual == expected, code(i).ok().as_deref(), expected_code)
                        .into();
                if i == 1 {
                    row["manifest_revision"] = "2adfed2e30cdc37a9d783509be3f89c84b7a1186".into();
                    row["manifest_package_version"] = "0.0.2".into();
                    row["manifest_wasm"] = FACTORY_WASM.into();
                }
            }
        }
        rows.push(row);
    }
    Ok(json!({"root":ROOT,"root_wasm":code(0)?,"ledger":t.ledger,"at":feed::now(),"rows":rows}))
}
fn bell_at(v: &V, now: i64) -> Res<V> {
    let h = x::LedgerHeader::from_xdr_base64(strv(&v["header_xdr"])?, limits())
        .map_err(|_| "HEADER")?;
    let hash = hex::encode(Sha256::digest(h.to_xdr(limits()).map_err(|_| "XDR")?));
    let s = h.scp_value.close_time.0;
    check(
        h.ledger_version >= 30
            && v["protocol_version"] == h.ledger_version
            && v["hash"] == hash
            && v["sequence"] == h.ledger_seq,
    )?;
    let ms = match &h.scp_value.ext {
        x::StellarValueExt::SignedMs(x) => Some(x.close_time_ms.0),
        x::StellarValueExt::EmptyTxSetMs(x) => Some(x.close_time_ms.0),
        _ => None,
    };
    let text = time_ms(&v["closed_at"])?;
    check(
        text / 1000 == s as i128
            && ms.is_none_or(|n| {
                n / 1000 == s
                    && (strv(&v["closed_at"]).is_ok_and(|a| a.len() == 20) || text == n as i128)
            }),
    )?;
    let close = ms.unwrap_or(s.checked_mul(1000).ok_or("TIME")?);
    check(close <= now as u64 && now as u64 - close <= 120000)?;
    Ok(
        json!({"at":now,"ledger":h.ledger_seq,"protocol":h.ledger_version,"hash":hash,"close_ms":close,"precision":if ms.is_some(){"MILLISECOND"}else{"SECOND"}}),
    )
}
pub(crate) fn protocol_evidence(c: &Client, seq: i64) -> V {
    let header = fetch(c, &format!("{H}ledgers/{seq}"), &V::Null)
        .and_then(|(v, _)| {
            check(v["sequence"] == seq)?;
            bell_at(&v, feed::now())
        })
        .ok();
    let registry = registry(c).ok();
    json!({"bell":header,"registry":registry})
}
#[test]
fn reject_tampered_header() {
    let mut h = x::LedgerHeader {
        ledger_seq: 10,
        ledger_version: 30,
        ..Default::default()
    };
    h.scp_value.close_time = x::TimePoint(1797806536);
    h.scp_value.ext = x::StellarValueExt::SignedMs(x::StellarValueSignedMsValue {
        close_time_ms: x::TimePointMs(1797806536818),
        ..Default::default()
    });
    let mut v = json!({"hash":hex::encode(Sha256::digest(h.to_xdr(limits()).unwrap())),"header_xdr":h.to_xdr_base64(limits()).unwrap(),"closed_at":"2026-12-20T22:42:16Z","sequence":10,"protocol_version":30});
    let at = 1797806536900;
    assert_eq!(bell_at(&v, at).unwrap()["close_ms"], 1797806536818i64);
    assert!(bell_at(&v, at - 1000).is_err());
    assert!(bell_at(&v, at + 120001).is_err());
    v["closed_at"] = "2026-12-20T22:42:16.812Z".into();
    assert!(bell_at(&v, at).is_err());
    v["closed_at"] = "2026-12-20T22:42:16.818Z".into();
    assert!(bell_at(&v, at).is_ok());
    v["hash"] = "unrelated".into();
    assert!(bell_at(&v, at).is_err());
}
#[test]
#[ignore = "public Mainnet registry resolution and header"]
fn registry_probe() {
    let c = client().unwrap();
    let seq = pos(&fetch(&c, H, &V::Null).unwrap().0["history_latest_ledger"]).unwrap();
    let v = protocol_evidence(&c, seq);
    eprintln!("{v}");
    assert_eq!(v["bell"]["ledger"], seq);
    assert!(
        arr(&v["registry"]["rows"])
            .iter()
            .all(|r| r["state"] == "MATCH")
    );
}

fn identity(c: &Client) -> Res<()> {
    let r = fetch(
        c,
        RPC,
        &json!({"jsonrpc":"2.0","id":1,"method":"getNetwork","params":{}}),
    )?
    .0;
    check(r["result"]["passphrase"] == NETWORK && r["id"] == 1)
}
pub(crate) fn aqua_checks(c: &Client, slot: i64) -> Res<V> {
    let mut t = Transport {
        client: Some(c),
        rows: vec![],
        index: 0,
        ledger: 0,
        seen: vec![],
    };
    let candidates = t.venue(true)?;
    let mut checked = json!({});
    for p in candidates {
        if feed::now() - slot > 100000 {
            break;
        }
        if p["stable"] != false || p["wasm_hash"] != crate::routes::AQUA_HASH {
            continue;
        }
        let id = strv(&p["id"])?;
        let mut tokens = p["amounts"]
            .as_object()
            .ok_or("AMOUNTS")?
            .iter()
            .map(|(a, b)| Ok((token(a)?, val(b))))
            .collect::<Res<Vec<_>>>()?;
        tokens.sort();
        if tokens.len() != 2 || tokens[0].1.min(tokens[1].1) <= d(0) {
            continue;
        }
        let mut samples = vec![];
        for i in [0usize, 1] {
            for units in [10000000i64, 1000000001] {
                let Ok((v, seq)) = view(
                    c,
                    id,
                    "estimate_swap",
                    vec![
                        S::U32(i as u32),
                        S::U32((1 - i) as u32),
                        S::U128(x::UInt128Parts {
                            hi: 0,
                            lo: units as u64,
                        }),
                    ],
                ) else {
                    continue;
                };
                let input = d(units) / d(10000000);
                let fee = val(&p["fee"]);
                let net = input - (input * fee / d(10000)).ceil();
                let expected = (tokens[1 - i].1 * net / (tokens[i].1 + net)).down();
                if expected > d(0)
                    && integer(&v)? == (expected * d(10000000)).int() as u128
                    && seq.abs_diff(t.ledger) <= 8
                {
                    samples.push(json!({"ledger":seq,"index":i,"input":input.fixed(),"output":expected.fixed()}));
                }
            }
        }
        checked[id] = json!({"hash":p["wasm_hash"],"fee":p["fee"],"ledger":t.ledger,"at":feed::now(),"samples":samples});
    }
    Ok(checked)
}

fn field<'a>(v: &'a S, k: &str) -> Res<&'a S> {
    let S::Map(Some(m)) = v else {
        return Err("MAP");
    };
    let symbol = sym(k)?;
    m.iter()
        .find(|x| x.key == symbol)
        .map(|x| &x.val)
        .ok_or("FIELD")
}
fn stellar_asset(name: &str) -> Res<S> {
    vector(vec![sym("Stellar")?, S::Address(addr(token(name)?))])
}
pub(crate) fn quotes(c: &Client, slot: i64) -> Res<V> {
    identity(c)?;
    let usd = vector(vec![sym("Other")?, sym("USD")?])?;
    let usdc = scan::name(&DATA["pairs"][0]["quote"]);
    let mut prices = vec![];
    for (id, provider, scale) in [
        (EXTERNAL, "Reflector", 14),
        (RED, "RedStone", 8),
        (DEX, "Reflector DEX", 14),
    ] {
        let Ok((places, seq)) = view(c, id, "decimals", vec![]) else {
            continue;
        };
        let Ok((base, _)) = view(c, id, "base", vec![]) else {
            continue;
        };
        if integer(&places).ok() != Some(scale as u128)
            || base
                != if id == DEX {
                    stellar_asset(&usdc)?
                } else {
                    usd.clone()
                }
        {
            continue;
        }
        let mut listed = None;
        if id != EXTERNAL {
            if let Ok((assets, _)) = view(c, id, "assets", vec![]) {
                listed = Some(assets)
            } else {
                continue;
            }
        }
        for asset in risk::catalog() {
            if feed::now() - slot > 95000 {
                break;
            }
            let arg = if id == EXTERNAL {
                let symbol = if asset == "native" {
                    "XLM"
                } else if asset == usdc {
                    "USDC"
                } else {
                    continue;
                };
                vector(vec![sym("Other")?, sym(symbol)?])?
            } else {
                let arg = stellar_asset(&asset)?;
                if !listed
                    .as_ref()
                    .and_then(|s| items(s).ok())
                    .is_some_and(|v| v.contains(&arg))
                {
                    continue;
                }
                arg
            };
            let Ok((m, ledger)) = view(c, id, "lastprice", vec![arg]) else {
                continue;
            };
            if ledger < seq || ledger - seq > 20 {
                continue;
            }
            let get = |k: &str| -> Res<i64> {
                i64::try_from(integer(field(&m, k)?)?).map_err(|_| "PRICE")
            };
            let (Ok(raw), Ok(t)) = (get("price"), get("timestamp")) else {
                continue;
            };
            if raw <= 0 || t <= 0 || t > 9999999999 {
                continue;
            }
            prices.push(json!({"asset":asset,"provider":provider,"contract":id,"unit":if id==DEX{"USDC"}else{"USD"},"price":(d(raw)/d(10i64.pow(scale))).full(),"published_ms":t*1000,"at":feed::now(),"ledger":ledger}));
        }
    }
    Ok(json!(prices))
}

pub(crate) const CURVE_FACTORY: &str = "CC2DWZ5RDSC5BZKEDQ5BABNUATX5EFJ4GCOENDXULEDVBHH2OKXFKYS5";
pub(crate) const COINS: [(&str, &str); 5] = [
    (
        "USDC",
        "CCW67TSZV3SSS2HXMBQ5JFGCKJNXKZM7UQUWUZPUTHXSTZLEO7SJMI75",
    ),
    (
        "USDT0",
        "CBSJZEIO5C7KC2SF3MKSNXXJSW5G3VTNBX4ATMKUI3B2MR4JKM4R26YF",
    ),
    (
        "PYUSD",
        "CCCRWH6Q3FNP3I2I57BDLM5AFAT7O6OF6GKQOC6SSJNDAVRZ57SPHGU2",
    ),
    (
        "EURC",
        "CDTKPWPLOURQA2SGTKTUQOWRCBZEORB4BWBOMJ3D3ZTQQSGE5F6JBQLV",
    ),
    (
        "EURQ",
        "CAA56M3OKR2IHHJB4ZAUPAJDYOGFXSVYN6NFJGN7PJN4NUMRKSDFABYI",
    ),
];
pub(crate) const CURVE: [(&str, &[usize]); 4] = [
    (
        "CDBO7EYIJEORR5OFQ6S7CD53GLJXSQIKKABDIXDPGYRCINOXDHK35NJQ",
        &[1, 0],
    ),
    (
        "CCCIPCJDDIGV7HAVUNAWHOLD3LGJ7N6OLS5RMGQXJFT2QBDNHMF2DKNI",
        &[0, 1, 2],
    ),
    (
        "CD3P4C5ALF5PCM4H26KQNDOF6OMVV4K4YKIKCHUW6J24KVWSN7ERV3GK",
        &[1, 0],
    ),
    (
        "CDGKGEF2XOJ7X7K4NL7N3WIMN72NRCZIL2G3T65EILX6MX44CR6VUOLG",
        &[3, 4],
    ),
];
fn curve_config(config: &S, indices: &[usize]) -> Res<()> {
    check(address(field(config, "factory")?)? == CURVE_FACTORY)?;
    let ids = items(field(config, "tokens")?)?;
    let places = items(field(config, "coin_decimals")?)?;
    check(ids.len() == indices.len() && places.len() == ids.len())?;
    for (j, i) in indices.iter().enumerate() {
        check(address(&ids[j])? == COINS[*i].1 && integer(&places[j])? == 7)?;
    }
    Ok(())
}
fn curve_read(c: &Client, id: &str, indices: &[usize], slot: i64) -> Res<V> {
    let (config, first) = view(c, id, "config", vec![])?;
    curve_config(&config, indices)?;
    let (balances, seq) = view(c, id, "get_balances", vec![])?;
    check(seq >= first && seq - first <= 8)?;
    let stored = items(&balances)?;
    check(stored.len() == indices.len())?;
    let mut coins = vec![];
    let units = |v: &S| -> Res<D> {
        let n = i64::try_from(integer(v)?).map_err(|_| "BOUNDS")?;
        check(n > 0)?;
        Ok(d(n) / d(10000000))
    };
    for (j, &i) in indices.iter().enumerate() {
        coins.push(
            json!({"symbol":COINS[i].0,"token":COINS[i].1,"reserve":units(&stored[j])?.fixed()}),
        );
    }
    let mut quotes = vec![];
    let mut last = seq;
    for (i, &a) in indices.iter().enumerate() {
        for (j, &b) in indices.iter().enumerate() {
            if i == j {
                continue;
            }
            for n in [1, 100] {
                if feed::now() - slot > 100000 {
                    break;
                }
                let Ok((result, l)) = view(
                    c,
                    id,
                    "get_dy",
                    vec![
                        S::U32(i as u32),
                        S::U32(j as u32),
                        S::I128(x::Int128Parts {
                            hi: 0,
                            lo: n * 10000000,
                        }),
                    ],
                ) else {
                    continue;
                };
                let Ok(out) = units(&result) else { continue };
                if l < last || l - first > 12 || out >= units(&stored[j])? {
                    continue;
                }
                last = l;
                quotes.push(json!({"from":COINS[a].0,"to":COINS[b].0,"input":n,"output":out.fixed(),"ledger":l}));
            }
        }
    }

    Ok(
        json!({"contract":id,"factory":CURVE_FACTORY,"config_ledger":first,"balance_ledger":seq,"ledger":last,"at":feed::now(),"coins":coins,"quotes":quotes}),
    )
}
pub(crate) fn curve(c: &Client, slot: i64) -> Res<V> {
    identity(c)?;
    check(token(&scan::name(&DATA["pairs"][0]["quote"]))?.to_string() == COINS[0].1)?;
    let mut rows = vec![];
    for (id, indices) in CURVE {
        if feed::now() - slot > 90000 {
            break;
        }
        if let Ok(r) = curve_read(c, id, indices, slot) {
            rows.push(r)
        }
    }
    Ok(json!(rows))
}
pub(crate) fn curve_review(extra: &V, slot: i64, src: &V) -> V {
    let matched = extra["curve"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| {
            let Some((_, ids)) = CURVE.iter().find(|(id, _)| p["contract"] == *id) else {
                return false;
            };
            p["factory"] == CURVE_FACTORY
                && routes::timely(p, slot, src)
                && p["config_ledger"].as_i64().is_some_and(|first| {
                    let Some(balance) = p["balance_ledger"].as_i64() else {
                        return false;
                    };
                    let Some(last) = p["ledger"].as_i64() else {
                        return false;
                    };
                    first > 0
                        && balance >= first
                        && balance - first <= 8
                        && last >= balance
                        && last - first <= 12
                        && p["quotes"].as_array().is_some_and(|quotes| {
                            quotes.iter().all(|q| {
                                q["ledger"]
                                    .as_i64()
                                    .is_some_and(|l| (balance..=last).contains(&l))
                                    && matches!(q["input"].as_u64(), Some(1 | 100))
                                    && q["from"] != q["to"]
                                    && ["from", "to"]
                                        .iter()
                                        .all(|side| ids.iter().any(|&i| q[*side] == COINS[i].0))
                                    && amount(
                                        &q["output"],
                                        dec("0.0000001"),
                                        dec("922337203685.4775807"),
                                    )
                                    .is_ok()
                            })
                        })
                })
                && p["coins"].as_array().is_some_and(|cs| {
                    cs.len() == ids.len()
                        && cs.iter().zip(ids.iter()).all(|(c, &i)| {
                            c["token"] == COINS[i].1
                                && c["symbol"] == COINS[i].0
                                && amount(
                                    &c["reserve"],
                                    dec("0.0000001"),
                                    dec("922337203685.4775807"),
                                )
                                .is_ok()
                        })
                })
        })
        .collect::<Vec<_>>();
    json!({"comparison":stable::compare(&matched),"mode":"MAINNET_REFERENCE_ONLY","method":"get_dy","tracked":CURVE.len(),"pools":matched,"execution_authorized":false})
}
#[test]
fn reject_unmatched_curve_observations() {
    let t = feed::now() / STEP * STEP;
    let src = json!({"observed_ms":t,"freshness":{"observed_ledgers":[100]}});
    let (id, ids) = CURVE[0];
    let coins = ids
        .iter()
        .map(|&i| json!({"token":COINS[i].1,"symbol":COINS[i].0,"reserve":"2"}))
        .collect::<Vec<_>>();
    let data = json!({"curve":[{"factory":CURVE_FACTORY,"contract":id,"coins":coins,"at":t,
          "config_ledger":99,"balance_ledger":100,"ledger":101,"quotes":[{"from":COINS[1].0,"to":COINS[0].0,"input":1,"output":"0.99","ledger":101}]}]});
    let count = |v: &V| arr(&curve_review(v, t, &src)["pools"]).len();
    assert_eq!(count(&data), 1);
    for path in [
        "/curve/0/coins/0/token",
        "/curve/0/contract",
        "/curve/0/factory",
        "/curve/0/quotes/0/output",
        "/curve/0/quotes/0/ledger",
    ] {
        let mut v = data.clone();
        *v.pointer_mut(path).unwrap() = V::Null;
        assert_eq!(count(&v), 0);
    }
    let mut old = data;
    old["curve"][0]["at"] = (t - STEP).into();
    assert_eq!(count(&old), 0);
}
#[test]
#[ignore = "opt-in public view verification"]
fn stable_references() {
    let c = client().unwrap();
    let data = curve(&c, feed::now()).unwrap();
    for r in arr(&data) {
        eprintln!("{} {} quotes", r["contract"], arr(&r["quotes"]).len());
    }
    assert!(arr(&data).iter().any(|r| arr(&r["quotes"]).len() >= 4));
    let feeds = quotes(&c, feed::now()).unwrap();
    for f in arr(&feeds) {
        eprintln!("{} {} {}", f["provider"], f["asset"], f["unit"]);
    }
    assert!(arr(&feeds).iter().any(|r| r["provider"] == "Reflector DEX"));
}
