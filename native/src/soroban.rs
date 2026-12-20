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
const EXTERNAL: &str = "CAFJZQWSED6YAWZU3GWRTOCNPPCGBN32L7QV43XX5LZLFTK6JLN34DLN";
const RED: &str = "CBMGLKUQZVSAIL5CPDDAWSUY7MAKXISHMOZEVLMBUWBMFGHRJSR4WYRF";
fn sym(s: &str) -> Res<S> {
    Ok(S::Symbol(
        s.as_bytes().to_vec().try_into().map_err(|_| "SYM")?,
    ))
}
fn view(c: &Client, id: &str, name: &str, args: Vec<S>) -> Res<(S, i64)> {
    check(matches!(name, "lastprice" | "decimals" | "estimate_swap"))?;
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

pub(crate) fn quotes(c: &Client, slot: i64) -> Res<V> {
    identity(c)?;
    let mut prices = vec![];
    for (index, id) in [EXTERNAL, RED].into_iter().enumerate() {
        let Ok((places, seq)) = view(c, id, "decimals", vec![]) else {
            continue;
        };
        let places = integer(&places)?;
        if places != [14, 8][index] {
            continue;
        }
        for (i, symbol) in ["XLM", "USDC"].into_iter().enumerate() {
            if feed::now() - slot > 100000 {
                break;
            }
            let asset = if i == 0 {
                "native".into()
            } else {
                scan::name(&DATA["pairs"][0]["quote"])
            };
            let arg = if id == EXTERNAL {
                vector(vec![sym("Other")?, sym(symbol)?])?
            } else {
                vector(vec![sym("Stellar")?, S::Address(addr(token(&asset)?))])?
            };
            let Ok((S::Map(Some(map)), ledger)) = view(c, id, "lastprice", vec![arg]) else {
                continue;
            };
            if ledger < seq || ledger - seq > 20 {
                continue;
            }
            let get = |field: &str| -> Res<i64> {
                let name = sym(field)?;
                let item = map.iter().find(|x| x.key == name).ok_or("FIELD")?;
                i64::try_from(integer(&item.val)?).map_err(|_| "PRICE")
            };
            let (Ok(raw), Ok(t)) = (get("price"), get("timestamp")) else {
                continue;
            };
            if raw <= 0 || t > 9999999999 {
                continue;
            }
            prices.push(json!({"asset":asset,"provider":(["Reflector","RedStone"][index]),"contract":id,"price":(d(raw)/d(10i64.pow(places as u32))).full(),"published_ms":t*1000,"at":feed::now(),"ledger":ledger}));
        }
    }
    Ok(json!(prices))
}
