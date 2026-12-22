//! Matched entry and exit observations. No backfilled sidecars or nearest-slot lookup.
use super::*;
use crate::recorder::STEP;

fn slot(f: &V) -> Option<i64> {
    if f["proof"]["retrospective"] == true {
        return None;
    }
    Some(f["proof"]["started_ms"].as_i64()? / STEP * STEP)
}
fn evidence_id(f: &V, book: &V, ctx: &V) -> String {
    let ids = KEYS
        .into_iter()
        .chain(["soroban"])
        .map(|k| &f["proof"]["sources"][k]["capture_id"])
        .collect::<Vec<_>>();
    hash(&json!([ids, book, ctx]))
}
fn same_path(a: &V, b: &V) -> bool {
    let (Some(x), Some(y)) = (a["legs"].as_array(), b["legs"].as_array()) else {
        return false;
    };
    !x.is_empty()
        && x.len() == y.len()
        && x.iter().zip(y).all(|(l, r)| {
            ["from", "to", "venue"]
                .iter()
                .all(|&k| l[k].is_string() && l[k] == r[k])
        })
}
fn valid(f: &V, b: &V, c: &V, s: i64) -> bool {
    slot(f) == Some(s)
        && c["slot"] == s
        && c["network"] == recorder::NETWORK
        && ALL.iter().all(|&i| {
            venues::compare_book(
                b,
                i,
                &f["proof"]["sources"][KEYS[i]],
                s,
                Market::read(&f["markets"][KEYS[i]]),
                d(1),
                d(1),
            )
            .is_ok()
        })
}
// This function intentionally has no exit-frame parameter. Each spare slice
// must improve a thin funded market and preserve every previously passing pair.
fn cushion(entry: &V, base: Units, target: D, quote: impl Fn(Units) -> V) -> (Units, Units) {
    let mut candidates = arr(&entry["rows"])
        .iter()
        .enumerate()
        .filter_map(|(j, r)| {
            let cost = treasury_report::val_max(r)?;
            let i = KEYS.iter().position(|k| r["pair_id"] == *k)?;
            (base[i] > 0 && r["passes"] == true && target - cost < d(2)).then_some((
                target - cost,
                i,
                j,
            ))
        })
        .collect::<Vec<_>>();
    candidates.sort();
    let mut units = base;
    let mut current = entry.clone();
    for (_, i, j) in candidates {
        if units.iter().sum::<usize>() >= N {
            break;
        }
        let mut trial = units;
        trial[i] += 1;
        let after = quote(trial);
        let prior = arr(&current["rows"]);
        let next = arr(&after["rows"]);
        if next.len() != prior.len()
            || !prior.iter().zip(next).all(|(a, b)| {
                a["pair_id"] == b["pair_id"] && (a["passes"] != true || b["passes"] == true)
            })
        {
            continue;
        }
        if let (Some(a), Some(b)) = (
            treasury_report::val_max(&prior[j]),
            treasury_report::val_max(&next[j]),
        ) && b < a
        {
            units = trial;
            current = after;
        }
    }
    // Equal extra slices, assigned in catalog order without looking at margins.
    let mut flat = base;
    let mut remaining = units.iter().sum::<usize>() - base.iter().sum::<usize>();
    for i in ALL {
        if base[i] > 0 && remaining > 0 {
            flat[i] += 1;
            remaining -= 1
        }
    }
    (units, flat)
}

pub(super) fn evaluate(
    data: &V,
    t: usize,
    h: usize,
    p: &Policy,
    read: &impl Fn(i64) -> Option<(V, V)>,
) -> Option<V> {
    let f = &data["frames"][t];
    let end = &data["frames"][t + h];
    let a = slot(f)?;
    let b = slot(end)?;
    if b - a != h as i64 * 3600000 || a + STEP > b {
        return None;
    }
    let (book, ctx) = read(a)?;
    let (future, extra) = read(b)?;
    if !valid(f, &book, &ctx, a) || !valid(end, &future, &extra, b) {
        return None;
    }
    let z = Decision::new(data, t, p);
    let plans = z.plans();
    let mut rows=arr(&z.preview(f)["rows"]).iter().map(|r|json!({"pair_id":r["pair_id"],"planned_usdc":r["spent_usdc"],"native_buy_bps":"0","native_sell_bps":"0"})).collect::<Vec<_>>();
    let prices = risk::review(f, &ctx, &book, a, true, a + STEP - 1);
    let gates = gates::Gates::read(f, &ctx, a, &prices);
    let paths = routes::analyze(f, &book, &ctx, a, &mut rows, p.args, p.exit, &z, &gates);
    let selected = &paths["allocation"];
    let mut u = [0; 9];
    for r in selected["rows"].as_array()? {
        let i = KEYS.iter().position(|&k| r["pair_id"] == k)?;
        u[i] = r["units"].as_u64()? as usize
    }
    let (guarded, flat) = cushion(selected, u, p.args.target, |units| {
        routes::quote_units(
            &z.g, f, &book, &ctx, a, p.exit, &p.scope, units, &gates, false,
        )
    });
    let mut out = json!({});
    let mut priced = std::collections::BTreeMap::new();
    for (id, units) in [
        ("route", u),
        ("native", plans[0]?),
        ("equal", plans[1]?),
        ("buffered", plans[5]?),
        ("unfunded", [0; 9]),
        ("cushion", guarded),
        ("flat", flat),
    ] {
        out[id] = priced
            .entry(units)
            .or_insert_with(|| {
                routes::reprice(&z.g, end, &future, &extra, b, p.exit, &p.scope, units)
            })
            .clone();
    }
    let later_prices = risk::review(end, &extra, &future, b, true, b + STEP - 1);
    let end_gates = gates::Gates::read(end, &extra, b, &later_prices);
    let mut misses = vec![];
    let mut independent = 0;
    let later = markets(end);
    for r in arr(&out["route"]["rows"]) {
        let i = KEYS.iter().position(|k| r["pair_id"] == *k)?;
        let carried = later[i].carry(z.g.markets[i], z.g.table[i][u[i]]);
        if later[i].loss(carried, p.args.trade, p.exit, 0) <= p.args.target {
            independent += 1
        }
        if r["passes"] != true
            && arr(&selected["rows"])
                .iter()
                .any(|x| x["pair_id"] == r["pair_id"] && x["passes"] == true)
        {
            misses.push(json!({"pair_id":r["pair_id"],"over_bps":treasury_report::val_max(r).map(|v|(v-p.args.target).bps())}));
        }
    }
    let matched = (val(&out["cushion"]["spent_usdc"]) - val(&out["flat"]["spent_usdc"])).abs()
        <= dec("0.00001");
    let challenge = json!({"threshold_bps":2,"units":guarded,"flat_units":flat,"matched_spend":matched,"distinct":guarded!=flat,"native_only_exit":independent,"lost":misses,"exit_screen":end_gates.report["state"]});
    let original = routes::original_paths(
        &z.g,
        end,
        &future,
        &extra,
        b,
        p.exit,
        u,
        arr(&selected["rows"]),
    );
    let mut held = 0;
    let mut same = 0;
    for (r, s) in arr(&selected["rows"])
        .iter()
        .zip(arr(&out["route"]["rows"]))
    {
        if r["passes"] == true && s["passes"] == true {
            held += 1;
            if same_path(&r["buy"], &s["buy"]) && same_path(&r["sell"], &s["sell"]) {
                same += 1
            }
        }
    }
    Some(
        json!({"original_paths":original,"challenge":challenge,"start_slot":a,"end_slot":b,"entry_id":evidence_id(f,&book,&ctx),"exit_id":evidence_id(end,&future,&extra),"entry":selected,"results":out,"retained":held,"same_best":same}),
    )
}
const START: i64 = 1_797_908_400_000; // 22 Dec 2026 03:00 UTC
fn endpoints(data: &V, last: usize) -> Vec<usize> {
    if data["daily_end"].is_i64() {
        (last - 144..=last).step_by(24).collect()
    } else {
        (last - 11..=last).collect()
    }
}
// Re-read both sidecars before every lookup. A late context or changed
// recording must miss the cache even if observed_ms and policy are unchanged.
pub(super) fn cached(data: &V, p: &Policy, h: usize, params: &V) -> V {
    use std::{
        collections::{BTreeMap, VecDeque},
        sync::Mutex,
    };
    static CACHE: Mutex<VecDeque<(String, V)>> = Mutex::new(VecDeque::new());
    let frames = arr(&data["frames"]);
    let last = frames.len() - 1;
    let mut inputs = BTreeMap::new();
    for end in endpoints(data, last) {
        for t in [end - h, end] {
            if let Some(s) = slot(&frames[t]) {
                inputs.entry(s).or_insert_with(|| venues::historical(s));
            }
        }
    }
    let key = hash(&json!([BUILD, POLICY, params, hash(data), inputs]));
    if let Ok(c) = CACHE.lock()
        && let Some((_, v)) = c.iter().find(|(k, _)| *k == key)
    {
        return v.clone();
    }
    let mut value = run(data, p, h, |s| inputs.get(&s)?.clone());
    value["input_id"] = key.clone().into();
    value["build"] = BUILD.into();
    if let Ok(mut c) = CACHE.lock() {
        c.retain(|(k, _)| *k != key);
        c.push_front((key, value.clone()));
        c.truncate(4);
    }
    value
}
pub(super) fn run(data: &V, p: &Policy, h: usize, read: impl Fn(i64) -> Option<(V, V)>) -> V {
    let frames = arr(&data["frames"]);
    let last = frames.len() - 1;
    let mut windows = vec![];
    let mut gaps = vec![];
    let mut manifest = vec![];
    let daily = data["daily_end"].as_i64();
    for end in endpoints(data, last) {
        let until = daily.or_else(|| slot(&frames[last])).unwrap() - (last - end) as i64 * 3600000;
        let start = until - h as i64 * 3600000;
        let mut day = json!({"start_ms":start,"end_ms":until,"prospective":start>=START});
        if let Some(w) = evaluate(data, end - h, h, p, &read) {
            let c = &w["challenge"];
            day["status"] = if c["matched_spend"] != true {
                "UNMATCHED_COST"
            } else if c["distinct"] != true {
                "IDENTICAL"
            } else {
                "PAIRED"
            }
            .into();
            for k in ["entry_id", "exit_id"] {
                day[k] = w[k].clone();
            }
            for k in ["cushion", "flat"] {
                day[k] = json!({"spent_usdc":w["results"][k]["spent_usdc"],"passed":w["results"][k]["covered"]})
            }
            day["window_sha256"] = hash(&w).into();
            windows.push(w)
        } else {
            day["status"] = if slot(&frames[end - h]).is_none() {
                "ENTRY_MISSING"
            } else if slot(&frames[end]).is_none() {
                "EXIT_MISSING"
            } else {
                "UNVERIFIED_INPUTS"
            }
            .into();
            gaps.push(until);
        }
        manifest.push(day);
    }
    let sum = |k: &str| windows.iter().filter_map(|w| w[k].as_u64()).sum::<u64>();
    let mut methods = json!({});
    for id in [
        "route", "native", "equal", "buffered", "unfunded", "cushion", "flat",
    ] {
        let total = windows
            .iter()
            .map(|w| val(&w["results"][id]["spent_usdc"]))
            .sum::<D>();
        let passed = windows
            .iter()
            .filter_map(|w| w["results"][id]["covered"].as_u64())
            .sum::<u64>();
        methods[id] = json!({"passed":passed,"mean_usdc":(!windows.is_empty()).then(||(total/d(windows.len() as i64)).fixed())});
    }
    let original: u64 = windows
        .iter()
        .filter_map(|w| w["original_paths"]["passed"].as_u64())
        .sum();
    let mut end = None;
    let mut disjoint = 0;
    for w in &windows {
        if end.is_none_or(|t| w["start_slot"].as_i64().unwrap() >= t) {
            disjoint += 1;
            end = w["end_slot"].as_i64()
        }
    }
    let fair = windows
        .iter()
        .filter(|w| w["challenge"]["matched_spend"] == true && w["challenge"]["distinct"] == true)
        .collect::<Vec<_>>();
    let count_pass = |id: &str| {
        fair.iter()
            .filter_map(|w| w["results"][id]["covered"].as_u64())
            .sum::<u64>()
    };
    let mut report = json!({"original_passes":original,"horizon":h,"non_overlapping":disjoint,"matched_spend":{"windows":fair.len(),"cushion":count_pass("cushion"),"flat":count_pass("flat")},"eligible":windows.len(),"missing_end_slots":gaps,"checks":windows.len()*p.scope.len(),"methods":methods,
 "initial_passes":windows.iter().filter_map(|w|w["entry"]["after"].as_u64()).sum::<u64>(),"retained":sum("retained"),"same_best":sum("same_best"),"windows":windows,"source":"RECORDED_ONLY","execution_authorized":false});
    if let Some(anchor) = daily {
        let prospective = windows
            .iter()
            .filter(|w| w["start_slot"].as_i64() >= Some(START))
            .count();
        let paired = fair
            .iter()
            .filter(|w| w["start_slot"].as_i64() >= Some(START))
            .count();
        let identical = manifest
            .iter()
            .filter(|x| x["status"] == "IDENTICAL")
            .count();
        report["daily"] = json!({"anchor_ms":anchor,"start_ms":START,"interval_ms":86400000,"required":5,"observed":prospective,"paired":paired,"identical":identical,"manifest":manifest,"policy":"margin-2bps-v1","status":if prospective<5{"COLLECTING"}else if paired<5{"INSUFFICIENT_PAIRED_DAYS"}else{"REVIEW_SAMPLE"}});
    }
    report
}
#[test]
fn route_identity_includes_split_and_asset() {
    let a = json!({"legs":[{"venue":"SDEX","from":"A","to":"B","out":"3"}]});
    let mut b = a.clone();
    b["legs"][0]["out"] = "2".into();
    assert!(same_path(&a, &b));
    b["legs"][0]["venue"] = "Native".into();
    assert!(!same_path(&a, &b));
    assert!(!same_path(&V::Null, &V::Null));
}

#[test]
fn matched_quotes_reject_gaps_and_do_not_replan_at_exit() {
    let p = json!({"dataset":"history","budget_usdc":"100000","trade_usdc":"100","target_bps":"100","include_aquarius":false,"objective":"capital","exit_pct":50,"asset_id":"all","priority_pair":"","allocator":"v2","hours":72,"observed_ms":1});
    let policy = Policy::parse(&p, true).unwrap();
    let mut data = RECORDING.clone();
    let start = slot(&data["frames"][11]).unwrap();
    let asset = |a: &V| {
        if a["issuer"].is_null() {
            json!({"asset_type":"native"})
        } else {
            json!({"asset_type":if key(&a["code"]).len()<=4{"credit_alphanum4"}else{"credit_alphanum12"},"asset_code":a["code"],"asset_issuer":a["issuer"]})
        }
    };
    for t in [11, 12] {
        let f = &mut data["frames"][t];
        for k in KEYS {
            f["proof"]["sources"][k]["freshness"]["observed_ledgers"] = json!([100]);
        }
    }
    let books = |s: i64| {
        let mut book =
            json!({"network":recorder::NETWORK,"slot":s,"first":100,"end":100,"rows":{}});
        for i in ALL {
            let pair = &DATA["pairs"][i];
            let row = json!({"url":recorder::book_url(i),"observed_ms":s+15000,"ledger":100,"body":{"base":asset(&pair["base"]),"counter":asset(&pair["quote"]),"bids":[],"asks":[]}});
            book["rows"][KEYS[i]] = json!({"source":row,"sha256":hash(&row)});
        }
        Some((book, json!({"slot":s,"network":recorder::NETWORK})))
    };
    // Synthetic clocks, only one possible match per horizon. Neither a missing
    // endpoint nor a modified book may enter any policy's denominator.
    for h in [1usize, 6, 24] {
        let mut anchors = vec![V::Null; 79];
        let mut volumes = vec![V::Null; 79];
        for (t, source_slot) in [(78 - h, 11), (78, 12)] {
            let mut frame = data["frames"][source_slot].clone();
            let timestamp = start - (78 - t) as i64 * 3600000;
            frame["proof"]["started_ms"] = timestamp.into();
            frame["proof"]["observed_ms"] = (timestamp + 18000).into();
            for k in KEYS {
                frame["proof"]["sources"][k]["observed_ms"] = (timestamp + 15000).into();
            }
            anchors[t] = frame;
            volumes[t] = data["volumes"][source_slot].clone();
        }
        let series = json!({"frames":anchors,"volumes":volumes});
        let report = run(&series, &policy, h, &books);
        assert_eq!(report["eligible"], 1);
        assert_eq!(report["checks"], 9);
        assert_eq!(arr(&report["missing_end_slots"]).len(), 11);
        let w = &report["windows"][0];
        assert_eq!(
            w["end_slot"].as_i64().unwrap() - w["start_slot"].as_i64().unwrap(),
            h as i64 * 3600000
        );
        assert_eq!(w["results"].as_object().unwrap().len(), 7);
        assert_eq!(report["non_overlapping"], 1);
        for (method, r) in w["results"].as_object().unwrap() {
            assert_eq!(arr(&r["rows"]).len(), 9);
            assert_eq!(report["methods"][method]["passed"], r["covered"]);
        }
        let bad = run(&series, &policy, h, |s| {
            let (mut book, c) = books(s)?;
            if s == start {
                book["rows"][KEYS[5]]["source"]["ledger"] = 101.into();
            }
            Some((book, c))
        });
        assert_eq!(bad["eligible"], 0);
        assert!(bad["methods"]["route"]["mean_usdc"].is_null());
    }
    let original = evaluate(&data, 11, 1, &policy, &books).unwrap();
    assert_eq!(
        original["results"]["route"]["spent_usdc"],
        original["entry"]["spent_usdc"]
    );
    assert_eq!(original["results"]["unfunded"]["spent_usdc"], "0.0000000");
    assert!(evaluate(&data, 11, 1, &policy, &|_| books(start)).is_none());
    assert!(evaluate(&data, 11, 1, &policy, &|_| None).is_none());
    let old = data["frames"][12]["markets"].clone();
    data["frames"][12]["markets"] = data["frames"][11]["markets"].clone();
    assert_eq!(
        original["entry"],
        evaluate(&data, 11, 1, &policy, &books).unwrap()["entry"]
    );
    data["frames"][12]["markets"] = old;
    data["frames"][12]["proof"]["retrospective"] = true.into();
    assert!(evaluate(&data, 11, 1, &policy, &books).is_none());
}

#[test]
fn spare_slice_requires_improvement_and_cannot_break_other_markets() {
    let row = |k: &str, cost: &str, ok: bool| json!({"pair_id":k,"passes":ok,"buy":{"cost_bps":cost},"sell":{"cost_bps":"1"}});
    let input = json!({"rows":[row(KEYS[0],"99",true),row(KEYS[1],"99.9",true)]});
    let mut base = [0; 9];
    base[0] = 45;
    base[1] = 44;
    let (p, q) = cushion(
        &input,
        base,
        d(100),
        |_| json!({"rows":[row(KEYS[0],"99",true),row(KEYS[1],"97",true)]}),
    );
    assert_eq!((p[0], p[1], q[0], q[1]), (45, 45, 46, 44));
    assert_eq!(
        cushion(
            &input,
            base,
            d(100),
            |_| json!({"rows":[row(KEYS[0],"101",false),row(KEYS[1],"97",true)]})
        )
        .0,
        base
    );
    assert_eq!(cushion(&input, base, d(100), |_| input.clone()).0, base);
    assert_eq!(cushion(&input, p, d(100), |_| panic!("already full")).0, p);
}

#[test]
fn weekly_manifest_keeps_every_gap_including_last() {
    let params = json!({"dataset":"history","budget_usdc":"100000","trade_usdc":"100","target_bps":"100","include_aquarius":false,"objective":"capital","exit_pct":50,"asset_id":"all","priority_pair":"","allocator":"v2","hours":168,"route_horizon":24,"observed_ms":1});
    let data = json!({"daily_end":START+7*86400000,"frames":vec![V::Null;175]});
    let r = run(
        &data,
        &Policy::parse(&params, true).unwrap(),
        24,
        |_| panic!(),
    );
    let m = arr(&r["daily"]["manifest"]);
    assert_eq!(m.len(), 7);
    assert_eq!(m[0]["start_ms"], START);
    assert!(m.windows(2).all(|w| w[0]["end_ms"] == w[1]["start_ms"]));
    assert_eq!(r["daily"]["observed"], 0);
    assert_eq!(r["eligible"], 0);
    assert_eq!(arr(&r["missing_end_slots"]).len(), 7);
}
