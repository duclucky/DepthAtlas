//! Compare equal-unit quotes only within a currency group.
//! A depeg shock discounts the received asset, holding the sampled output fixed.
use crate::{decimal::*, *};
use std::collections::BTreeMap;
const SHOCKS: [i64; 6] = [0, 1, 3, 5, 10, 20];
fn loss(output: D, input: i64, shock: i64) -> D {
    (d(1) - output * d(100 - shock) / d(100) / d(input)) * d(10000)
}
pub(crate) fn compare(pools: &[&V]) -> V {
    let mut pairs = BTreeMap::new();
    for (_, ids) in soroban::CURVE {
        for &a in ids {
            for &b in ids {
                if a == b {
                    continue;
                }
                for size in [1, 100] {
                    pairs.entry((a, b, size)).or_insert_with(Vec::new);
                }
            }
        }
    }
    let mut balances = vec![];
    for p in pools {
        let coins = arr(&p["coins"]);
        let total = coins
            .iter()
            .map(|a| val(&a["reserve"]))
            .fold(d(0), |x, y| x + y);
        let weights=coins.iter().map(|a|json!({"coin":a["symbol"],"share_pct":(val(&a["reserve"])*d(100)/total).fixed()})).collect::<Vec<_>>();
        balances.push(json!({"contract":p["contract"],"weights":weights}));
        for q in arr(&p["quotes"]) {
            let index = |s: &V| soroban::COINS.iter().position(|c| s == c.0);
            let (Some(i), Some(j), Some(n)) =
                (index(&q["from"]), index(&q["to"]), q["input"].as_i64())
            else {
                continue;
            };
            if let Some(candidates) = pairs.get_mut(&(i, j, n)) {
                candidates.push((val(&q["output"]), key(&p["contract"]), q["ledger"].clone()));
            }
        }
    }
    let rows=pairs.iter().map(|(&(i,j,n),values)|{
 let mut row=json!({"from":soroban::COINS[i].0,"to":soroban::COINS[j].0,"currency":if i<3{"USD"}else{"EUR"},"input":n,"candidates":values.len()});
 if let Some((out,id,l))=values.iter().max_by_key(|v|v.0){
   row["contract"]=json!(id);row["ledger"]=l.clone();row["output"]=out.fixed().into();
   row["loss_bps"]=json!(SHOCKS.map(|x|loss(*out,n,x).bps()));
   let opposite=&pairs[&(j,i,n)];
   row["two_sided"]=(!opposite.is_empty()).into();
 }
 row
 }).collect::<Vec<_>>();
    json!({"shocks_pct":SHOCKS,"directions":rows,"balances":balances,"basis":"FIXED_OUTPUT_PARITY","allocation_eligible":false})
}
#[test]
fn compare_only_like_quotes() {
    let p = json!({"contract":"a","coins":[{"symbol":"USDC","reserve":"9"},{"symbol":"USDT0","reserve":"1"}],"quotes":[{"from":"USDC","to":"USDT0","input":1,"output":"0.9","ledger":80}]});
    let mut b = p.clone();
    b["contract"] = "b".into();
    b["quotes"][0]["output"] = "1".into();
    let v = compare(&[&p, &b]);
    let rows = arr(&v["directions"]);
    assert_eq!(rows.len(), 16);
    let r = rows.iter().find(|r| r["output"].is_string()).unwrap();
    assert_eq!(r["contract"], "b");
    assert_eq!(r["candidates"], 2);
    assert_eq!(r["two_sided"], false);
    assert_eq!(val(&r["loss_bps"][3]), d(500));
    assert_eq!(val(&v["balances"][0]["weights"][0]["share_pct"]), d(90));
    assert_eq!(rows.iter().filter(|r| r["output"].is_null()).count(), 15);
}
