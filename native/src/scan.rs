use crate::{decimal::*, fire::*, math::*, *};
use serde_json::{Value as V, json};
use std::collections::BTreeSet;
pub fn name(asset: &V) -> String {
    if asset["issuer"].is_null() {
        "native".into()
    } else {
        format!("{}:{}", key(&asset["code"]), key(&asset["issuer"]))
    }
}
pub fn edges() -> [(String, String); 9] {
    ALL.map(|i| {
        (
            name(&DATA["pairs"][i]["base"]),
            name(&DATA["pairs"][i]["quote"]),
        )
    })
}
pub fn graph() -> V {
    graph_for(&feed::archive())
}
pub fn graph_for(feed: &feed::Source) -> V {
    let first = feed.first;
    let last = feed.last;
    let ms = markets(last);
    let total = ms.iter().map(|m| m.tvl()).sum::<D>();
    let links = edges();
    let root = links[0].1.clone();
    let mut ids = vec![];
    let edges=ALL.map(|i|{
 let (a,b)=&links[i];
 for v in [a,b]{if !ids.contains(v){ids.push(v.clone())}}
 let k=KEYS[i];let m=ms[i];let new=&last["markets"][k];let old=&first["markets"][k];
 let p=m.pool;let q=Pool::read(&old["pools"][0]);
 json!({"pair_id":k,"pool_id":new["pools"][0]["id"],"a":a,"b":b,"value_usdc":m.tvl().text(),
 "base_units":p.x.text(),"quote_units":p.y.text(),"lp_change_pct":((val(&new["shares"])/val(&old["shares"])-d(1))*d(100)).text(),
 "depth_change_pct":(((p.x*p.y/(q.x*q.y)).sqrt()-d(1))*d(100)).text(),
 "reserve_delta_usdc":((p.x-q.x)*m.base+(p.y-q.y)*m.quote).text()})
 });
    let sq = |x: D| x * x;
    let nodes=ids.iter().map(|id|{
 let mut pairs=vec![];let mut weights=vec![];let mut asset=V::Null;
 let mut connected=BTreeSet::new();if id!=&root{connected.insert(root.clone());}
 for _ in 0..9{for(a,b)in &links{if a!=id&&b!=id{
 if connected.contains(a){connected.insert(b.clone());}
 if connected.contains(b){connected.insert(a.clone());}
 }}}
 let lost=ids.iter().filter(|x|*x!=id&&!connected.contains(*x)).collect::<BTreeSet<_>>();
 for (i,(a,b)) in links.iter().enumerate(){
 let m=ms[i];
 if a==id||b==id{
 pairs.push(KEYS[i]);weights.push(if a==id{m.pool.x*m.base}else{m.pool.y*m.quote});
 asset=DATA["pairs"][i][if a==id{"base"}else{"quote"}].clone();
 }}
 let balance=weights.iter().copied().sum::<D>();
 let top=(0..weights.len()).max_by_key(|&i|weights[i]).unwrap();
 json!({"id":id,"asset":asset,"pairs":pairs,"disconnected":lost,"reserve_usdc":balance.text(),
 "share_pct":(d(100)*balance/total).text(),"top_pair":pairs[top],"top_pct":(d(100)*weights[top]/balance).text(),
 "hhi":weights.iter().map(|&v|sq(v/balance)).sum::<D>().text()})
 }).collect::<Vec<_>>();
    json!({"root":root,"method":"NATIVE_GRAPH_V1","nodes":nodes,"edges":edges,"total_usdc":total.text(),
 "hhi":ms.iter().map(|m|sq(m.tvl()/total)).sum::<D>().text(),"start":first["proof"],"end_ms":last["proof"]["observed_ms"]})
}
pub static GRAPH: LazyLock<V> = LazyLock::new(graph);
fn analyze(i: usize, t: Args, feed: &feed::Source) -> V {
    let k = KEYS[i];
    let raw = &feed.last["markets"][k];
    let m = Market::read(raw);
    let a = &feed.activity[k];
    let l = &a["latest"];
    let bars = arr(&a["bars"]);
    let volume = bars.iter().map(|v| val(&v[1])).sum::<D>() * m.base;
    let mut changes = a["prices"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .windows(2)
        .filter(|p| p[1][0].as_i64().unwrap() - p[0][0].as_i64().unwrap() == 300000)
        .map(|p| val(&p[1][1]) / val(&p[0][1]) - d(1))
        .collect::<Vec<_>>();
    let mut loss = None;
    for w in arr(&a["points"]).windows(2) {
        let (s, x) = (w[0][0].as_i64().unwrap(), &w[0][1]);
        let (u, y) = (w[1][0].as_i64().unwrap(), &w[1][1]);
        if u - s != 300000 {
            continue;
        }
        let item = timeline::point(y, Some(x), u, &V::Null);
        if arr(&item["alerts"]).iter().any(|v| v == "LEDGER_CONFLICT") {
            continue;
        }
        changes.push(val(&y["native_price"]) / val(&x["native_price"]) - d(1));
        if !item["depth_change_pct"].is_null() {
            loss = Some(loss.unwrap_or(d(0)).max(-val(&item["depth_change_pct"])))
        }
    }
    let rms = if changes.is_empty() {
        None
    } else {
        Some((changes.iter().map(|&x| x * x).sum::<D>() / d(changes.len() as i64)).sqrt() * d(100))
    };
    let mut options = vec![];
    for n in 0..=20 {
        let add = m.fund(t.budget * d(n) / d(20));
        let risk = m.risk(add, t.trade, t.robust);
        options.push((risk, m.spend(add)));
    }
    let risk = options[0].0;
    let gain = risk - m.risk(m.fund(d(1000)), t.trade, t.robust);
    let hit = options.iter().find(|(cost, _)| *cost <= t.target);
    let &(after, spent) = hit.unwrap_or_else(|| options.iter().min().unwrap());
    let clip = |x: D| x.clamp(d(0), d(1));
    let gap = d(35) * clip((risk - t.target) / d(100).max(t.target * d(4)));
    let benefit = d(25) * clip(gain / d(50));
    let demand = d(15) * clip(volume.rounded() / (t.trade * d(10)));
    let volatility = rms.map(|x| d(5) * clip(x.rounded() / d(2)));
    let conc = if arr(&l["coverage"]).is_empty() && !l["top_pct"].is_null() {
        Some(d(10) * clip((val(&l["top_pct"]) - d(50)) / d(50)))
    } else {
        None
    };
    let depth = loss.map(|x| x.min(d(10)));
    let score = (gap
        + depth.unwrap_or_default()
        + benefit
        + demand
        + volatility.unwrap_or_default()
        + conc.unwrap_or_default()
        + dec("0.5"))
    .int();
    let met = risk <= t.target;
    let impact = [t.trade / d(2), t.trade, t.trade * d(2)]
        .map(|x| json!({"trade_usdc":x.text(),"bps":m.loss(Add::default(),x,0,0).bps()}));
    json!({"pair_id":k,"base":raw["base"],"quote":raw["quote"],"excluded":raw["excluded"],"reference":raw["reference"],
 "base_usdc":raw["base_usdc"],"quote_usdc":raw["quote_usdc"],"move_source":if feed.dataset=="history"{"NATIVE_RATIO"}else{"TRADE_VWAP"},"volume_usdc":if bars.is_empty(){None}else{Some(volume.text())},
 "bars":bars.len(),"first_bar_ms":bars.first().map(|v|&v[0]),"last_bar_ms":bars.last().map(|v|&v[0]),
 "changes":changes.len(),"rms_pct":rms.map(D::text),"depth_loss_pct":loss.map(D::text),"coverage":l["coverage"],"top_pct":l["top_pct"],"top_venue":l["top_venue"],
 "trade_source":a["trade_source"],"evidence_id":hash(&a["ids"]),"score":score,"confidence":if changes.len()>=12&&bars.len()>=12&&depth.is_some()&&conc.is_some(){"MODERATE"}else{"LIMITED"},
 "priority":if met{"TARGET_MET"}else if score>=60{"HIGH"}else if score>=35{"MEDIUM"}else{"WATCH"},
 "factors":{"gap":gap.text(),"benefit":benefit.text(),"demand":if bars.is_empty(){None}else{Some(demand.text())},"volatility":volatility.map(D::text),"depth_loss":depth.map(D::text),"concentration":conc.map(D::text)},
 "impact":impact,"before_bps":risk.bps(),"after_bps":after.bps(),"benefit_bps":gain.text(),"needed_usdc":hit.map(|x|x.1.fixed()),
 "funding":if met{"MET"}else if hit.is_some(){"REACHABLE"}else{"UNMET"},"best_usdc":spent.fixed(),"pool_id":raw["pools"][0]["id"],
 "budget_quote":(t.budget/m.quote).fixed(),"trade_quote":(t.trade/m.quote).fixed()})
}
fn by<'a>(rows: &'a [V], k: &V) -> &'a V {
    rows.iter().find(|x| x["pair_id"] == *k).unwrap()
}
fn warnings(feed: &feed::Source, rows: &[V], cases: &[V], t: Args) -> V {
    let mut w=rows.iter().map(|r|{
 let k=&r["pair_id"];let breach=cases.iter().find(|c|val(&by(arr(&c["rows"]),k)["before_bps"])>t.target).map(|c|c["exit_pct"].as_i64().unwrap());
 let trend=trend(arr(&feed.activity[key(k)]["points"]),&r["pool_id"]);
 let mut reasons=arr(&trend["signals"]).iter().map(key).collect::<Vec<_>>();
 match breach{Some(0)=>reasons.push("MODEL_OVER_TARGET"),Some(1..=25)=>reasons.push("THIN_BUFFER"),_=>()}
 if arr(&r["coverage"]).is_empty()&&!r["top_pct"].is_null()&&val(&r["top_pct"])>=d(90){reasons.push("VENUE_CONCENTRATION")}
 json!({"pair_id":k,"pool_id":r["pool_id"],"level":if reasons.contains(&"SHARP_DEPTH_LOSS"){"CRITICAL"}else if !arr(&trend["signals"]).is_empty(){"WARNING"}else if !reasons.is_empty(){"WATCH"}else if trend["state"]=="READY"&&arr(&r["coverage"]).is_empty(){"QUIET"}else{"LIMITED"},"reasons":reasons,
 "first_breach_pct":breach,"venue_gaps":r["coverage"],"evidence_id":r["evidence_id"],
 "trend":trend})
 }).collect::<Vec<_>>();
    let levels = ["CRITICAL", "WARNING", "WATCH", "LIMITED", "QUIET", "PAUSED"];
    w.sort_by_key(|x| levels.iter().position(|&k| x["level"] == k));
    let counts = levels
        .map(|k| (k, w.iter().filter(|x| x["level"] == k).count()))
        .into_iter()
        .collect::<std::collections::BTreeMap<_, _>>();
    json!({"method":"DEPTH_WATCH_V1","baseline_steps":12,"interval_ms":300000,"rows":w,
 "counts":counts})
}
fn briefs(
    feed: &feed::Source,
    graph: &V,
    p: &V,
    rows: &[V],
    w: &V,
    cases: &[V],
    t: Args,
) -> Vec<V> {
    arr(&graph["nodes"]).iter().map(|n|{
 let keys=arr(&n["pairs"]);let watches=arr(&w["rows"]);
 let review=watches.iter().find(|x|matches!(key(&x["level"]),"CRITICAL"|"WARNING"|"WATCH")&&keys.contains(&x["pair_id"])).map(|x|&x["pair_id"]);
 let markets=keys.iter().map(|k|{
 let r=by(rows,k);let ok=arr(&r["coverage"]).is_empty();
 json!({"market":by(arr(&graph["edges"]),k),"base":r["base"],"quote":r["quote"],"worst_bps":r["before_bps"],
 "top_venue":ok.then_some(&r["top_venue"]),"top_pct":ok.then_some(&r["top_pct"]),"warning":by(watches,k)})
 }).collect::<Vec<_>>();
 let stress=cases.iter().map(|c|{
 let subset=arr(&c["rows"]).iter().filter(|r|keys.contains(&r["pair_id"])).collect::<Vec<_>>();
 let count=|s:&str|subset.iter().filter(|x|val(&x[s])<=t.target).count();
 json!({"exit_pct":c["exit_pct"],"before":count("before_bps"),"equal":count("equal_bps"),"targeted":count("after_bps"),
 "spent_usdc":subset.iter().map(|r|val(&r["spent_usdc"])).sum::<D>().text(),
 "restored":subset.iter().filter(|r|r["state"]=="RESTORED").map(|r|&r["pair_id"]).collect::<Vec<_>>()})
 }).collect::<Vec<_>>();
 report_at(feed.at,"PROTOCOL_INTELLIGENCE",p,json!({"scope":"NATIVE_ONLY","coverage":feed.coverage,"start":graph["start"],
 "frame":feed.last["proof"],"markets":markets,"stress":stress,"asset":n,"review_pair":review,
 "methodology":"Nine-pool global allocation projected onto the selected asset. Reports overlap. Endpoint LP changes are net issuance. Venue depth is sampled separately. No yield forecast."}))
 }).collect()
}
pub fn run(p: &V, feed: &feed::Source, graph: &V) -> Res<V> {
    let t = Args::parse(p, "dataset")?;
    if p["dataset"] != feed.dataset || p["include_aquarius"] != false || t.target > d(5000) {
        return Err("NATIVE_SCOPE");
    }
    let mut rows = ALL.map(|i| analyze(i, t, feed));
    rows.sort_by_key(|r| {
        (
            r["priority"] == "TARGET_MET",
            -r["score"].as_i64().unwrap(),
            key(&r["pair_id"]).to_owned(),
        )
    });
    let drill = fire::run_for(t, feed);
    let cases = arr(&drill["cases"]);
    let w = warnings(feed, &rows, cases, t);
    let docs = briefs(feed, graph, p, &rows, &w, cases, t);
    Ok(report_at(
        feed.at,
        "OPPORTUNITY_SCAN",
        p,
        json!({"rows":rows,"coverage":feed.coverage,"liquidity_map":graph,
 "fire_drill":drill,"early_warning":w,"protocol_reports":docs,"frame":feed.last["proof"],
 "scope":"NATIVE_ONLY","method":"PRIORITY_V1"}),
    ))
}

fn trend(points: &[V], pool: &V) -> V {
    let mut recent: Vec<D> = vec![];
    let mut prior = None;
    let mut state = if points.is_empty() {
        "ARCHIVE_NO_TREND"
    } else {
        "WARMING_UP"
    };
    for row in points.iter().rev().take(14) {
        let slot = row[0].as_i64().unwrap();
        let mut native = arr(&row[1]["pools"])
            .iter()
            .filter(|p| p["venue"] == "native" && p["id"] == *pool);
        let Some(p) = native.next() else {
            state = "POOL_CHANGED";
            break;
        };
        if native.next().is_some() {
            state = "POOL_CHANGED";
            break;
        }
        let ledger = p["ledger"].as_i64().unwrap();
        if let Some((new, l)) = prior {
            if new - slot != 300000 {
                state = "GAP";
                break;
            }
            if ledger >= l {
                state = "LEDGER_NOT_ADVANCING";
                break;
            }
        }
        let (x, y) = (val(&p["base"]), val(&p["quote"]));
        if x.min(y) <= d(0) {
            state = "EMPTY_RESERVE";
            break;
        }
        recent.push((x * y).sqrt());
        prior = Some((slot, ledger));
    }
    let changes = recent
        .windows(2)
        .map(|w| (w[0] / w[1] - d(1)) * d(100))
        .collect::<Vec<_>>();
    let mut signals = vec![];
    if changes.first().is_some_and(|&x| x <= d(-10)) {
        signals.push("SHARP_DEPTH_LOSS")
    }
    if changes.len() >= 3
        && changes[..3].iter().all(|&x| x < d(0))
        && recent[0] <= dec("0.98") * recent[3]
    {
        signals.push("SUSTAINED_DECLINE")
    }
    let mut threshold = None;
    if changes.len() == 13 {
        let median = |mut v: Vec<D>| {
            v.sort();
            (v[5] + v[6]) / d(2)
        };
        let center = median(changes[1..].to_vec());
        let mad = median(changes[1..].iter().map(|&x| (x - center).abs()).collect());
        let cutoff = d(-1).min(center - dec("4.5") * dec("1.4826") * mad);
        state = "READY";
        threshold = Some(cutoff.text());
        if changes[0] <= cutoff {
            signals.push("UNUSUAL_DROP")
        }
    }
    json!({"state":state,"baseline":changes.len().saturating_sub(1),"signals":signals,"latest_slot":points.last().map(|x|&x[0]),
 "change_pct":changes.first().map(|v|v.text()),"threshold_pct":threshold})
}
#[cfg(test)]
mod recorded_tests {
    use super::*;
    #[test]
    fn trend_stops_at_gaps_and_stale_ledgers() {
        let mut samples=(0..14).map(|i|json!([i*300000,{"pools":[{"venue":"native","id":"id","ledger":i,"base":if i==13{"60"}else{"100"},"quote":"100"}]}])).collect::<Vec<_>>();
        let id = json!("id");
        let t = trend(&samples, &id);
        assert_eq!(t["state"], "READY");
        assert_eq!(t["signals"][0], "SHARP_DEPTH_LOSS");
        samples[12][1]["pools"][0]["ledger"] = 13.into();
        assert_eq!(trend(&samples, &id)["state"], "LEDGER_NOT_ADVANCING");
        samples.remove(12);
        assert_eq!(trend(&samples, &id)["state"], "GAP");
    }
}
