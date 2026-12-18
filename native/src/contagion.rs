use crate::{decimal::*, fire::*, math::*, *};
use serde_json::{Value as V, json};
type Path = Vec<(usize, bool)>;
fn paths(at: &str, seen: &mut Vec<String>, edges: &[(String, String); 9]) -> Vec<Path> {
    if at == edges[0].1 {
        return vec![vec![]];
    }
    let mut list = vec![];
    seen.push(at.into());
    for (i, (a, b)) in edges.iter().enumerate() {
        let (next, rev) = if at == a {
            (b, false)
        } else if at == b {
            (a, true)
        } else {
            continue;
        };
        if seen.contains(next) {
            continue;
        }
        for mut p in paths(next, seen, edges) {
            p.insert(0, (i, rev));
            list.push(p)
        }
    }
    seen.pop();
    list
}
struct Exit<'a> {
    id: &'a str,
    input: D,
    par: D,
    routes: Vec<Path>,
}
fn eval(
    exits: &[Exit],
    book: &[Option<Pool>; 9],
    pay: D,
    target: D,
    detail: bool,
) -> ((i64, D), Vec<V>) {
    let mut count = 0;
    let mut excess = d(0);
    let mut rows = vec![];
    for a in exits {
        let mut opts = vec![];
        'route: for path in &a.routes {
            let mut out = a.input;
            for &(i, rev) in path {
                let Some(pool) = book[i] else { continue 'route };
                out = pool.swap(out, rev);
            }
            let cost = ((d(1) - out * pay / a.par).max(d(0)) * d(10000)).ceil();
            opts.push((out, cost, path));
        }
        opts.sort_by_key(|(x, _, p)| {
            (
                -*x,
                p.len(),
                p.iter().map(|&(i, _)| KEYS[i]).collect::<Vec<_>>(),
            )
        });
        let ok = opts.first().is_some_and(|x| x.1 <= target);
        if let Some(x) = opts.first() {
            excess = excess + (x.1 - target).max(d(0));
        }
        count += ok as i64;
        if detail {
            let options=opts.iter().map(|(x,c,p)|json!({"output_usdc":x.text(),"loss_bps":c.text(),"swap_bps":((d(1)-*x/a.par).max(d(0))*d(10000)).bps(),
 "route":p.iter().map(|&(i,_)|KEYS[i]).collect::<Vec<_>>()})).collect::<Vec<_>>();
            rows.push(json!({"met":ok,"best":options.first(),"options":options}))
        }
    }
    ((count, -excess), rows)
}
pub fn run(p: &V, feed: &feed::Source, graph: &V) -> Res<V> {
    let t = Args::parse(p, "dataset observed_ms shock")?;
    if p["include_aquarius"] != false
        || p["dataset"] != feed.dataset
        || t.target > d(5000)
        || p["observed_ms"] != graph["end_ms"]
    {
        return Err("SCOPE");
    }
    let s = &p["shock"];
    fields(s, "type focus pct pair")?;
    let focus = arr(&graph["nodes"])
        .iter()
        .find(|a| a["id"] == s["focus"])
        .ok_or("FOCUS")?;
    let pct = s["pct"].as_i64().ok_or("PCT")?;
    let edges = scan::edges();
    let in_focus = |i: usize| arr(&focus["pairs"]).iter().any(|v| v == KEYS[i]);
    let mut keep = d(1);
    let mut pay = d(1);
    let hit = match s["type"].as_str() {
        Some("asset" | "system") if s["pair"].is_null() && (1..100).contains(&pct) => {
            keep = d(100 - pct) / d(100);
            ALL.map(|i| s["type"] == "system" || in_focus(i))
        }
        Some("depeg") if s["pair"].is_null() && (1..=50).contains(&pct) => {
            pay = d(100 - pct) / d(100);
            ALL.map(|i| edges[i].0 == graph["root"] || edges[i].1 == graph["root"])
        }
        Some("outage") if pct == 100 && arr(&focus["pairs"]).contains(&s["pair"]) => {
            keep = d(0);
            ALL.map(|i| s["pair"] == KEYS[i])
        }
        _ => return Err("SHOCK_SCOPE"),
    };
    let frame = feed.last;
    let g = Grid::new(frame, t);
    let mut exits = vec![];
    for n in arr(&graph["nodes"]) {
        if n["id"] == graph["root"] {
            continue;
        }
        let id = key(&n["id"]);
        let routes = paths(id, &mut vec![], &edges);
        let (i, rev) = routes[0][0];
        let m = g.markets[i];
        let mark = if rev { m.quote } else { m.base };
        let input = (t.trade / mark).down();
        if input <= d(0) {
            return Err("BELOW_UNIT");
        }
        exits.push(Exit {
            id,
            input,
            par: input * mark,
            routes,
        });
    }
    let reserve = |i: usize, u: usize| {
        let left = if hit[i] { keep } else { d(1) };
        if left == d(0) {
            None
        } else {
            Some(g.markets[i].pool.change(g.table[i][u], left, d(1)))
        }
    };
    let original = eval(
        &exits,
        &g.markets.map(|m| Some(m.pool)),
        d(1),
        t.target,
        true,
    );
    let mut book = ALL.map(|i| reserve(i, 0));
    let damage = eval(&exits, &book, pay, t.target, true);
    let mut units = [0usize; 9];
    let mut score = damage.0;
    let mut sequence = vec![];
    let mut order = vec![];
    for _ in 0..90 {
        let mut choice = None;
        for i in ALL {
            if book[i].is_none() {
                continue;
            }
            let mut candidate = book;
            candidate[i] = reserve(i, units[i] + 1);
            let rank = eval(&exits, &candidate, pay, t.target, false).0;
            if rank > score {
                score = rank;
                choice = Some(i);
            }
        }
        let Some(i) = choice else { break };
        if units[i] == 0 {
            order.push(i)
        }
        units[i] += 1;
        sequence.push(KEYS[i]);
        book[i] = reserve(i, units[i]);
    }
    let recovery = eval(&exits, &book, pay, t.target, true);
    let mut spent = d(0);
    let allocations=order.into_iter().map(|i|{
 let a=g.table[i][units[i]];let cost=g.markets[i].spend(a);spent=spent+cost;
 json!({"pair_id":KEYS[i],"units":units[i],"spent_usdc":cost.fixed(),"base":a.x.fixed(),"quote":a.quote.fixed()})
 }).collect::<Vec<_>>();
    if spent > t.budget {
        return Err("OVERSPEND");
    }
    let rows=exits.iter().enumerate().map(|(i,x)|{
 let a=&original.1[i];let b=&damage.1[i];
 let direct=ALL.into_iter().any(|k|hit[k]&&(edges[k].0==x.id||edges[k].1==x.id));
 let change=if b["best"].is_null(){None}else{Some((val(&b["best"]["loss_bps"])-val(&a["best"]["loss_bps"])).text())};
 json!({"id":x.id,"input_units":x.input.text(),"before":a,"stressed":b,"recovered":recovery.1[i],"delta_bps":change,
 "exposure":if direct{"DIRECT"}else if a!=b{"INDIRECT"}else{"UNCHANGED"}})
 }).collect::<Vec<_>>();
    let mut affected = ALL
        .into_iter()
        .filter(|&i| hit[i])
        .map(|i| KEYS[i])
        .collect::<Vec<_>>();
    affected.sort();
    Ok(report_at(
        feed.at,
        "CONTAGION",
        p,
        json!({"frame":frame["proof"],"scope":"NATIVE_ONLY","graph":*graph,"coverage":feed.coverage,
 "method":"NATIVE_EXIT_PATHS_V1","rows":rows,"payout":pay.text(),"allocations":allocations,"affected":affected,
 "sequence":sequence,"spent_usdc":spent.fixed(),"remaining_usdc":(t.budget-spent).fixed(),"covered":[original.0.0,damage.0.0,recovery.0.0]}),
    ))
}
