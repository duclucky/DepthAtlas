use crate::{
    benchmark::{self, RECORDING},
    decimal::d,
    fire::{ALL, EXITS},
    math::Args,
    *,
};
use serde_json::{Value as V, json};
pub static TOUR: LazyLock<V> = LazyLock::new(build);
fn build() -> V {
    let t = Args {
        trade: d(100),
        budget: d(100000),
        target: d(100),
        robust: false,
    };
    let mut snapshot: V = serde_json::from_str(include_str!(
        "../../submission/Full-Orbit/evidence/route-snapshot.json"
    ))
    .unwrap();
    let id = snapshot
        .as_object_mut()
        .unwrap()
        .remove("report_id")
        .unwrap();
    assert_eq!(id, hash(&snapshot));
    let routes = json!({"source_id":id,"at":snapshot["frame"]["observed_ms"],"ledger":snapshot["venue_review"]["bell"]["ledger"],"exit_pct":snapshot["params"]["exit_pct"],"plan":snapshot["venue_review"]["paths"]["allocation"]});
    let drill = fire::run(t);
    let outcomes=EXITS.into_iter().map(|pct|{
 let windows=benchmark::windows(&RECORDING,t,pct);
 let results=windows.iter().map(|w|{
 let mut row=json!({"entry":w["entry"],"exit":w["exit"],"entry_id":w["entry_id"],"exit_id":w["exit_id"]});
 for k in ["quotehive","equal","tvl","volume"]{row[if k=="quotehive"{"depthatlas"}else{k}]=w["results"][k]["covered"].clone();}
 row
 }).collect::<Vec<_>>();
 let mut summary=benchmark::summary(&windows,&ALL);
 for entry in summary.as_array_mut().unwrap(){
 if entry["method"]=="quotehive"{entry["method"]="depthatlas".into()}
 if let Some(value)=entry.as_object_mut().unwrap().remove("qh_matched_pct"){entry["matched_pct"]=value;}
 }
 json!({"exit_pct":pct,"windows":results,"summary":summary,"window_digest":hash(&json!(windows))})
 }).collect::<Vec<_>>();
    seal(
        json!({"product":"DepthAtlas","kind":"JUDGE_REPLAY","version":1,"network":"MAINNET","policy_id":POLICY,"execution_authorized":false,
 "draft_authorized":false,"network_called":false,"claim_status":"ASSUMED","engine":"Rust","trade_usdc":"100","target_bps":"100",
 "budget_usdc":"100000","routes":routes,"graph":*scan::GRAPH,"cases":drill["cases"],"history":outcomes,
 "archive":DATA["frames"][3]["proof"],"anchors":arr(&RECORDING["frames"]).iter().map(|f|&f["proof"]).collect::<Vec<_>>(),
 "method":"Independent native pool shocks at archived reserves. A separate rolling replay allocates from earlier data and checks the next hour. Market counts measure the cost target, never yield."}),
    )
}
