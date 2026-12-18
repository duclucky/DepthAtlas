use crate::{decimal::*, fire::*, math::*, *};
use serde_json::{Value as V, json};
pub static RECORDING: LazyLock<V> =
    LazyLock::new(|| serde_json::from_str(include_str!("../recording.json")).unwrap());
const METHODS: [&str; 4] = ["quotehive", "equal", "tvl", "volume"];
pub fn split(weights: [D; 9]) -> [usize; 9] {
    let total = weights.iter().copied().sum::<D>();
    let exact = weights.map(|x| x * d(90) / total);
    let mut result = exact.map(|x| x.int() as usize);
    let mut order = ALL;
    order.sort_by_key(|&i| (d(result[i] as i64) - exact[i], KEYS[i]));
    let n = N - result.iter().sum::<usize>();
    for &i in &order[..n] {
        result[i] += 1
    }
    result
}
fn window(data: &V, index: usize, t: Args, pct: i64) -> V {
    let f = &data["frames"][index];
    let end = &data["frames"][index + 1];
    let g = Grid::new(f, t);
    let future = markets(end);
    let q = g.plan(pct, &ALL);
    let vol = &data["volumes"][index];
    let mut results = json!({});
    let missing = KEYS
        .into_iter()
        .filter(|&k| vol["base"][k].is_null())
        .collect::<Vec<_>>();
    for method in METHODS {
        let units = match method {
            "equal" => [10usize; 9],
            "quotehive" => ALL.map(|i| q["rows"][i]["units"].as_u64().unwrap() as usize),
            "tvl" => split(g.markets.map(|m| m.tvl())),
            _ if missing.is_empty() => {
                split(ALL.map(|i| val(&vol["base"][KEYS[i]]) * g.markets[i].base))
            }
            _ => continue,
        };
        let mut spent = d(0);
        let mut covered = 0;
        let rows=ALL.map(|i|{
 let a=g.table[i][units[i]];let s=g.markets[i].spend(a);spent=spent+s;
 let risk=loss(future[i],future[i].carry(g.markets[i],a),t,pct);
 let ok=risk<=t.target;covered+=ok as usize;
 json!({"pair_id":KEYS[i],"units":units[i],"spent_usdc":s.fixed(),"loss_bps":risk.bps(),"met":ok})
 });
        assert!(spent <= t.budget);
        results[method] = json!({"rows":rows,"spent_usdc":spent.fixed(),"covered":covered,"unused_usdc":(t.budget-spent).fixed()});
    }
    let entered = &f["proof"]["observed_ms"];
    let decision = vol.get("decision").unwrap_or(entered);
    assert!(decision.as_i64().unwrap() < end["proof"]["started_ms"].as_i64().unwrap());
    json!({"entry":entered,"exit":end["proof"]["observed_ms"],"decision":decision,
 "volume_source_ids":vol["sources"],"observed_base_volume":vol["base"],"missing_volume":missing,
 "entry_id":hash(&f["proof"]),"exit_id":hash(&end["proof"]),"results":results})
}
pub fn windows(data: &V, t: Args, pct: i64) -> Vec<V> {
    (0..arr(&data["frames"]).len() - 1)
        .filter(|&i| !data["frames"][i].is_null() && !data["frames"][i + 1].is_null())
        .map(|i| window(data, i, t, pct))
        .collect()
}
pub fn summary(windows: &[V], scope: &[usize]) -> V {
    let score = |side: &V| {
        let count = scope
            .iter()
            .filter(|&&i| side["rows"][i]["met"] == true)
            .count() as i64;
        let spend = if scope.len() == 9 {
            val(&side["spent_usdc"])
        } else {
            scope
                .iter()
                .map(|&i| val(&side["rows"][i]["spent_usdc"]))
                .sum()
        };
        (count, spend)
    };
    V::Array(METHODS.iter().map(|&name|{
 let mut x=0;let mut y=0;let mut yy=0;let mut n=0;
 let mut wins=0;let mut losses=0;let mut spend=d(0);let mut saving=d(0);
 for w in windows{
 let r=&w["results"];
 if r[name].is_null(){continue}
 let(a,qa)=score(&r["quotehive"]);let(b,qb)=score(&r[name]);
 n+=1;x+=a;y+=b;yy+=b*b;spend=spend+qb;
 if a>=b{saving=saving+qb-qa;if a>b{wins+=1}}else{losses+=1}
 }
 if n==0{return json!({"method":name,"windows":0})}
 let den=d(n*scope.len()as i64);
 json!({"method":name,"windows":n,"pass_pct":(d(y*100)/den).text(),"qh_matched_pct":(d(x*100)/den).text(),
 "sd_pairs":(d(yy*n-y*y).sqrt()/d(n)).text(),"wins":wins,"losses":losses,"ties":n-wins-losses,
 "mean_spend_usdc":(spend/d(n)).fixed(),"noninferior_windows":n-losses,
 "saving_usdc":if n>losses{Some((saving/d(n-losses)).text())}else{None}})
 }).collect())
}
pub fn desks(graph: &V, g: &Grid, pct: i64, windows: &[V]) -> V {
    let global = g.plan(pct, &ALL);
    V::Array(arr(&graph["nodes"]).iter().map(|node|{
 let ids=ALL.into_iter().filter(|&i|arr(&node["pairs"]).iter().any(|k|k==KEYS[i])).collect::<Vec<_>>();
 let mut plan=g.plan(pct,&ids);
 let mut global_count=0;let mut restored=0;
 let history=ids.iter().map(|&i|{
 let k=KEYS[i];let linked=&global["rows"][i];
 let r=plan["rows"].as_array_mut().unwrap().iter_mut().find(|r|r["pair_id"]==k).unwrap();
 r["global_state"]=linked["state"].clone();
 if matches!(key(&linked["state"]),"INTACT"|"RESTORED"){global_count+=1;}
 if r["state"]=="RESTORED"{restored+=1;}
 r["required_usdc"]=r["required_units"].as_u64().map(|a|g.markets[i].spend(g.table[i][a as usize]).fixed()).into();
 let passed=windows.iter().filter(|w|w["results"]["quotehive"]["rows"][i]["met"]==true).count();
 json!({"pair_id":k,"tested":windows.len(),"passed":passed})
 }).collect::<Vec<_>>();
 plan["rows"].as_array_mut().unwrap().sort_by_key(|r|(r["required_units"].as_u64().unwrap_or(91),r["required_usdc"].as_str().map(dec).unwrap_or_default(),key(&r["pair_id"]).to_owned()));
 json!({"asset":node,"effective_pools":(d(1)/val(&node["hhi"])).text(),"plan":plan["rows"],
 "covered":plan["covered"],"global_covered":global_count,"restored":restored,"spent_usdc":plan["spent_usdc"],
 "remaining_usdc":plan["remaining_usdc"],"comparison":summary(windows,&ids),"history":history,
 "cost_per_recovery":if restored>0{Some((val(&plan["spent_usdc"])/d(restored)).fixed())}else{None}})
 }).collect())
}
pub fn run(p: &V, graph: &V, feed: &feed::Source) -> Res<V> {
    let t = Args::parse(p, "dataset exit_pct observed_ms")?;
    let pct = p["exit_pct"].as_i64().ok_or("EXIT")?;
    let frame = feed.last;
    if !EXITS.contains(&pct)
        || p["observed_ms"] != frame["proof"]["observed_ms"]
        || p["dataset"] != feed.dataset
        || p["include_aquarius"] != false
        || t.target > d(5000)
    {
        return Err("SCOPE");
    }
    let data = feed.anchors;
    let w = windows(data, t, pct);
    Ok(report_at(
        feed.at,
        "BENCHMARK",
        p,
        json!({"method":"MATCHED_WALK_FORWARD_V1","coverage":data.get("coverage").unwrap_or(&feed.coverage),"frame":frame["proof"],"scope":"NATIVE_ONLY",
 "anchors":arr(&data["frames"]).iter().filter(|x|!x.is_null()).map(|x|&x["proof"]).collect::<Vec<_>>(),
 "summary":summary(&w,&ALL),"desks":desks(graph,&Grid::new(frame,t),pct,&w),"windows":w}),
    ))
}
pub fn coverage() -> V {
    json!({"mode":"ARCHIVED","samples":4,"stalled":false})
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn held_out() {
        let t = Args {
            budget: d(100000),
            trade: d(100),
            target: d(100),
            robust: false,
        };
        for (pct, passed) in EXITS.into_iter().zip([84, 84, 83, 71, 71, 59]) {
            let w = windows(&RECORDING, t, pct);
            assert_eq!(
                w.iter()
                    .map(|x| x["results"]["quotehive"]["covered"].as_i64().unwrap())
                    .sum::<i64>(),
                passed
            );
            assert_eq!(summary(&w, &ALL)[3]["windows"], 9);
        }
    }
}
