//! Independent, single-trade paths. No route may revisit an asset.
//! A split uses two distinct sources on one hop, never two overlapping paths.
use crate::{
    decimal::*,
    math::{Args, Market, Pool},
    recorder::*,
    venues::*,
    *,
};
use std::collections::BTreeSet;

#[derive(Clone, Copy)]
enum Source<'a> {
    Native(Pool),
    Book(&'a V),
    Soro(D, D),
    Aqua(Pool, &'a str),
    Axis(&'a V),
}
impl Source<'_> {
    fn label(self) -> &'static str {
        match self {
            Self::Native(_) => "Native",
            Self::Book(_) => "SDEX",
            Self::Soro(..) => "Soroswap",
            Self::Aqua(..) => "Aquarius",
            Self::Axis(_) => "AXIS",
        }
    }
    fn description(self) -> String {
        match self {
            Self::Aqua(_, id) => format!("Aquarius {id}"),
            _ => self.label().to_owned(),
        }
    }
    fn out(self, input: D, buy: bool) -> Option<D> {
        if input <= d(0) {
            return None;
        }
        let side = if buy { "asks" } else { "bids" };
        let out = match self {
            Self::Native(p) => p.swap(input, buy),
            Self::Aqua(p, _) => {
                let net = input - (input * p.fee / d(10000)).ceil();
                if net <= d(0) {
                    return None;
                }
                Pool {
                    fee: d(0),
                    aqua: false,
                    ..p
                }
                .swap(net, buy)
            }
            Self::Soro(x, y) => {
                if buy {
                    soro_output(input, y, x)?
                } else {
                    soro_output(input, x, y)?
                }
            }
            Self::Book(v) => walk(&v[side], input, buy).ok()??,
            Self::Axis(v) => axis_walk(&v[side], input, buy).ok()?,
        };
        (out > d(0) && out <= dec("922337203685.4775807")).then_some(out)
    }
}
fn axis_valid(ax: &V) -> bool {
    let price = |side: &str| ax[side][0][0].as_str().map(dec);
    if axis_walk(&ax["asks"], d(0), true).is_err() || axis_walk(&ax["bids"], d(0), false).is_err() {
        return false;
    }
    match (price("asks"), price("bids")) {
        (Some(a), Some(b)) => a > b,
        (None, None) => false,
        _ => true,
    }
}
fn axis_walk(levels: &V, input: D, buy: bool) -> Res<D> {
    let mut left = input;
    let mut total = d(0);
    let mut last = None;
    check(list(levels)?.len() <= 50)?;
    for l in list(levels)? {
        let s = strv(&l[0])?;
        let (a, b) = s.split_once('.').unwrap_or((s, ""));
        check(
            !a.is_empty()
                && a.len() <= 12
                && b.len() <= 18
                && a.bytes().chain(b.bytes()).all(|v| v.is_ascii_digit()),
        )?;
        let price = dec(s);
        check(price > d(0))?;
        if let Some(prev) = last {
            check(if buy { price > prev } else { price < prev })?
        }
        last = Some(price);
        let size = amount(&l[1], dec("0.0000001"), dec("922337203685.4775807"))?;
        if left == d(0) {
            continue;
        }
        let qty = if buy {
            (left / price).down().min(size)
        } else {
            left.min(size)
        };
        if buy {
            total = total + qty;
            left = left - (qty * price).ceil()
        } else {
            total = total + (qty * price).down();
            left = left - qty
        }
        if buy && qty < size {
            left = d(0);
        }
    }
    if left == d(0) {
        Ok(total)
    } else {
        Err("DEPTH")
    }
}
struct Edge<'a> {
    base: String,
    quote: String,
    sources: Vec<Source<'a>>,
}
fn best(sources: &[Source], input: D, buy: bool) -> Option<(D, String)> {
    let mut best = (d(0), String::new());
    for (j, &s) in sources.iter().enumerate() {
        if let Some(y) = s.out(input, buy)
            && y > best.0
        {
            best = (y, s.description())
        }
        for &t in &sources[..j] {
            for part in 1..10 {
                let chunk = (input * d(part) / d(10)).down();
                if let (Some(y), Some(z)) = (s.out(chunk, buy), t.out(input - chunk, buy))
                    && y + z > best.0
                {
                    best = (
                        y + z,
                        format!(
                            "{} {}% + {} {}%",
                            s.description(),
                            part * 10,
                            t.description(),
                            100 - part * 10
                        ),
                    );
                }
            }
        }
    }
    (best.0 > d(0)).then_some(best)
}
fn search(edges: &[Edge], path: &mut Vec<String>, target: &str, input: D) -> Option<(D, Vec<V>)> {
    let mut result = None;
    if path.len() > 3 {
        return None;
    }
    for e in edges {
        let from = path.last()?;
        let (to, buy) = if *from == e.quote {
            (&e.base, true)
        } else if *from == e.base {
            (&e.quote, false)
        } else {
            continue;
        };
        if path.contains(to) {
            continue;
        }
        let Some((out, via)) = best(&e.sources, input, buy) else {
            continue;
        };
        let leg = json!({"from":from,"to":to,"venue":via,"in":input.fixed(),"out":out.fixed()});
        path.push(to.clone());
        let next = if to == target {
            Some((out, vec![]))
        } else {
            search(edges, path, target, out)
        };
        path.pop();
        if let Some((value, mut steps)) = next
            && result.as_ref().is_none_or(|(x, _)| value > *x)
        {
            steps.insert(0, leg);
            result = Some((value, steps))
        }
    }
    result
}
fn route(edges: &[Edge], from: &str, to: &str, input: D, expected: D, limit: D) -> V {
    if expected <= d(0) {
        return V::Null;
    }
    if let Some((out, steps)) = search(edges, &mut vec![from.to_string()], to, input) {
        let cost = bps(out, expected);
        json!({"legs":steps,"cost_bps":cost.bps(),"passes":cost<=limit,"output":out.fixed()})
    } else {
        V::Null
    }
}

// Fixed, independent probes only. The UI never forwards user-selected URLs.
pub(crate) fn axis_url(i: usize) -> Res<String> {
    let (a, b) = scan::edges()[i].clone();
    Ok(format!(
        "https://api.axis.markets/depth?market={}/{}&limit=50",
        soroban::token(&a)?,
        soroban::token(&b)?
    ))
}
fn horizon_url(i: usize, buy: bool) -> String {
    let (a, b) = scan::edges()[i].clone();
    let dest = if buy { a } else { b }.replace(':', "%3A");
    let src = asset_query(i, if buy { "quote" } else { "base" }, "source");
    format!("{H}paths/strict-send?{src}&source_amount=100&destination_assets={dest}")
}
fn path_sample(c: &reqwest::blocking::Client, i: usize, buy: bool) -> Res<V> {
    let url = horizon_url(i, buy);
    let (data, ledger) = fetch(c, &url, &V::Null)?;
    let mut best = d(0);
    let mut path = vec![];
    let expected = &DATA["pairs"][i];
    for row in list(&data["_embedded"]["records"])? {
        let mut labels = vec![];
        for (prefix, side) in [
            ("source", if buy { "quote" } else { "base" }),
            ("destination", if buy { "base" } else { "quote" }),
        ] {
            let a = json!({"asset_type":row[format!("{prefix}_asset_type")],"asset_code":row[format!("{prefix}_asset_code")],"asset_issuer":row[format!("{prefix}_asset_issuer")]});
            check(asset_match(&a, &expected[side]))?;
        }
        check(amount(&row["source_amount"], d(100), d(100))? == d(100))?;
        for a in list(&row["path"])? {
            labels.push(if a["asset_type"] == "native" {
                "native".to_owned()
            } else {
                let label = format!("{}:{}", strv(&a["asset_code"])?, strv(&a["asset_issuer"])?);
                soroban::token(&label)?;
                label
            });
        }
        let out = amount(
            &row["destination_amount"],
            d(0),
            dec("922337203685.4775807"),
        )?;
        if out > best {
            best = out;
            path = labels
        }
    }
    check(best > d(0))?;
    Ok(
        json!({"input":"100","output":best.fixed(),"via":path,"ledger":ledger.ok_or("LEDGER")?,"url":url,"at":feed::now()}),
    )
}
pub(crate) fn collect(c: &reqwest::blocking::Client, slot: i64) -> V {
    let mut result = json!({});
    for (i, k) in KEYS.iter().enumerate() {
        if feed::now() - slot > 100000 {
            break;
        }
        for (side, buy) in [("buy", true), ("sell", false)] {
            if let Ok(v) = path_sample(c, i, buy) {
                result[*k][side] = v
            }
        }
    }
    result
}
pub(crate) fn axes(c: &reqwest::blocking::Client, slot: i64) -> V {
    let mut rows = json!({});
    for (i, k) in KEYS.iter().enumerate() {
        if feed::now() - slot > 100000 {
            break;
        }
        if let Ok(url) = axis_url(i)
            && let Ok((mut data, _)) = fetch(c, &url, &V::Null)
            && data["asks"].is_array()
            && data["bids"].is_array()
        {
            data["at"] = feed::now().into();
            data["url"] = url.into();
            rows[*k] = data;
        }
    }
    rows
}
pub(crate) fn timely(v: &V, slot: i64, source: &V) -> bool {
    let Some(at) = v["at"].as_i64() else {
        return false;
    };
    let Some(l) = v["ledger"].as_i64() else {
        return false;
    };
    let Some(n) = source["freshness"]["observed_ledgers"][0].as_i64() else {
        return false;
    };
    let Some(obs) = source["observed_ms"].as_i64() else {
        return false;
    };
    at <= feed::now()
        && at / STEP == slot / STEP
        && obs.abs_diff(at) <= 120000
        && n.abs_diff(l) <= 30
}
pub(crate) fn analyze(
    frame: &V,
    book: &V,
    extra: &V,
    slot: i64,
    rows: &mut [V],
    args: Args,
    exit: i64,
) -> V {
    let pairs = scan::edges();
    let graph = KEYS
        .iter()
        .enumerate()
        .map(|(i, &k)| {
            let v = &frame["markets"][k];
            let m = Market::read(v);
            let src = &frame["proof"]["sources"][k];
            let mut sources = vec![Source::Native(m.pool.change(
                Default::default(),
                d(100 - exit) / d(100),
                d(1),
            ))];
            if compare_book(book, i, src, slot, m, d(1), d(1)).is_ok() {
                sources.push(Source::Book(&book["rows"][k]["source"]["body"]))
            }
            let ax = &extra["axis"][k];
            if timely(ax, slot, src)
                && axis_valid(ax)
                && ax["url"] == axis_url(i).unwrap_or_default()
                && ax["timestamp"]
                    .as_i64()
                    .is_some_and(|t| t.abs_diff(ax["at"].as_i64().unwrap() / 1000) <= 90)
            {
                sources.push(Source::Axis(ax))
            }
            let mut seen = BTreeSet::new();
            for p in v["venues"]["pools"].as_array().into_iter().flatten() {
                if !seen.insert(p["id"].as_str())
                    || !p["ledger"]
                        .as_i64()
                        .zip(src["freshness"]["observed_ledgers"][0].as_i64())
                        .is_some_and(|(a, b)| a.abs_diff(b) <= 30)
                {
                    continue;
                }
                let (x, y) = (val(&p["x"]), val(&p["y"]));
                if x.min(y) <= d(0) || p["stable"] != false {
                    continue;
                }
                if p["venue"] == "soroswap" && p["wasm_hash"] == SORO_PAIR {
                    sources.push(Source::Soro(x, y))
                }
                if p["venue"] == "aquarius" && verified_aqua(p, extra, slot, src) {
                    sources.push(Source::Aqua(
                        Pool {
                            x,
                            y,
                            fee: val(&p["fee"]),
                            aqua: false,
                        },
                        key(&p["id"]),
                    ))
                }
            }
            Edge {
                base: pairs[i].0.clone(),
                quote: pairs[i].1.clone(),
                sources,
            }
        })
        .collect::<Vec<_>>();
    let mut review = d(0);
    let mut counts = [0; 2];
    for r in rows {
        let k = key(&r["pair_id"]).to_string();
        let i = KEYS.iter().position(|x| x == &k).unwrap();
        let v = &frame["markets"][&k];
        let m = Market::read(v);
        let q = (args.trade / m.quote).down();
        let a = (q / m.price).down();
        let (base, quote) = &pairs[i];
        let mut routes =
            json!({"sources":graph[i].sources.iter().map(|s|s.label()).collect::<Vec<_>>()});
        let ax = &extra["axis"][&k];
        if graph[i]
            .sources
            .iter()
            .any(|s| matches!(s, Source::Axis(_)))
        {
            routes["axis"] = json!({"ledger":ax["ledger"],"at":ax["at"],"url":ax["url"],"timestamp":ax["timestamp"]});
        }
        for p in v["venues"]["pools"].as_array().into_iter().flatten() {
            if p["venue"] == "aquarius"
                && p["stable"] == false
                && verified_aqua(p, extra, slot, &frame["proof"]["sources"][&k])
            {
                routes["aqua_checks"][key(&p["id"])] = extra["aqua"][key(&p["id"])].clone();
            }
        }
        let mut passed = true;
        for (j, (side, from, to, input, expected)) in [
            ("buy", quote, base, q, q / m.price),
            ("sell", base, quote, a, a * m.price),
        ]
        .into_iter()
        .enumerate()
        {
            let result = route(&graph, from, to, input, expected, args.target);
            if result["passes"] == true {
                counts[j] += 1
            } else {
                passed = false
            }
            routes[side] = result;
            let probe = &extra["paths"][&k][side];
            if timely(probe, slot, &frame["proof"]["sources"][&k])
                && probe["url"] == horizon_url(i, j == 0)
            {
                routes["horizon"][side] = probe.clone()
            }
        }
        let suspect =
            passed && val(&r["native_buy_bps"]).max(val(&r["native_sell_bps"])) > args.target;
        let deposit = val(&r["planned_usdc"]);
        routes["review_usdc"] = if suspect {
            review = review + deposit;
            deposit
        } else {
            d(0)
        }
        .fixed()
        .into();
        r["routes"] = routes;
    }
    json!({"buy_pass":counts[0],"sell_pass":counts[1],"review_usdc":review.fixed(),"scenario":"ALL_NATIVE_WITHDRAWAL","hop_limit":3,"split_step_pct":10})
}

pub(crate) const AQUA_HASH: &str =
    "ba2e2579b70bb3bf1df0ce47908b4c490bb17a926d3836fd5fc033e598b556b5";
fn verified_aqua(p: &V, extra: &V, slot: i64, src: &V) -> bool {
    let c = &extra["aqua"][key(&p["id"])];
    p["wasm_hash"] == AQUA_HASH
        && c["hash"] == AQUA_HASH
        && c["fee"] == p["fee"]
        && timely(c, slot, src)
        && c["samples"].as_array().is_some_and(|s| s.len() == 4)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_crossed_or_stale() {
        let mut ax = json!({"asks":[["2","3"]],"bids":[["1","2"]],"at":300020,"ledger":100});
        let src = json!({"observed_ms":300010,"freshness":{"observed_ledgers":[100]}});
        assert!(axis_valid(&ax) && timely(&ax, 300000, &src));
        ax["bids"] = json!([["2", "10"]]);
        assert!(!axis_valid(&ax));
        ax["bids"] = json!([["1", "2"], ["1.2", "1"]]);
        assert!(!axis_valid(&ax));
        ax["ledger"] = json!(131);
        assert!(!timely(&ax, 300000, &src));
        ax["ledger"] = json!(100);
        ax["at"] = json!(420011);
        assert!(!timely(&ax, 300000, &src));
        assert!(!timely(&ax, 600000, &src));
    }
    #[test]
    fn splitting_and_paths() {
        let pool = Pool {
            x: d(1000),
            y: d(1000),
            fee: d(30),
            aqua: false,
        };
        let leg = |a: &str, b: &str| Edge {
            base: a.into(),
            quote: b.into(),
            sources: vec![Source::Native(pool)],
        };
        let mut edges = vec![leg("A", "B"), leg("B", "C"), leg("C", "A")];
        edges[2].sources.clear();
        let v = route(&edges, "A", "C", d(100), d(100), d(100));
        assert_eq!(arr(&v["legs"]).len(), 2);
        assert_eq!(v["passes"], false);
        let single = pool.swap(d(100), true);
        let (split, via) = best(
            &[Source::Native(pool), Source::Soro(d(1000), d(1000))],
            d(100),
            true,
        )
        .unwrap();
        assert!(split > single && via.contains("50%"));
        let (_, via) = best(
            &[Source::Aqua(pool, "first"), Source::Aqua(pool, "second")],
            d(100),
            true,
        )
        .unwrap();
        assert!(via.contains("first") && via.contains("second"));
        assert!(route(&edges, "A", "D", d(100), d(100), d(100)).is_null());
        assert_eq!(axis_walk(&json!([["2", "3"]]), d(4), true).unwrap(), d(2));
        assert!(axis_walk(&json!([["2", "3"]]), d(8), true).is_err());
        assert_eq!(axis_walk(&json!([["2", "3"]]), d(2), false).unwrap(), d(4));
    }
}
