#![recursion_limit = "512"]
pub mod allocation;
pub mod benchmark;
pub mod contagion;
pub mod decimal;
mod events;
pub mod feed;
pub mod fire;
pub mod impact;
pub mod intel;
pub mod launch;
pub mod math;
pub mod planner;
pub mod recovery;
pub mod risk;
pub mod routes;
pub mod scan;
mod stable;
pub mod strategy;
pub mod timeline;
pub mod tour;
pub mod venues;
use serde_json::{Value as V, json};
use sha2::{Digest, Sha256};
use std::sync::LazyLock;
pub type Res<T> = Result<T, &'static str>;
pub const BUILD: &str = match option_env!("DEPTHATLAS_REVISION") {
    Some(x) => x,
    None => "local",
};
pub const POLICY: &str = "quotehive-stellar-freshness-v2";
pub static DATA: LazyLock<V> =
    LazyLock::new(|| serde_json::from_str(include_str!("../inputs.json")).unwrap());
pub const KEYS: [&str; 9] = [
    "xlm-usdc",
    "xlm-aqua",
    "aqua-usdc",
    "sslx-usdc",
    "aqua-lsp",
    "usdc-usdc",
    "xlm-yxlm",
    "usdc-usdx",
    "aqua-blnd",
];
pub fn hash(v: &V) -> String {
    hex::encode(Sha256::digest(serde_json::to_vec(v).unwrap()))
}
pub fn arr(x: &V) -> &Vec<V> {
    x.as_array().expect("array")
}
pub fn key(x: &V) -> &str {
    x.as_str().expect("string")
}
pub fn fields(p: &V, names: &str) -> Res<()> {
    let names = names.split_whitespace().collect::<Vec<_>>();
    if !p.is_object()
        || p.as_object().unwrap().len() != names.len()
        || names.iter().any(|k| p.get(k).is_none())
    {
        return Err("INVALID_FIELDS");
    }
    Ok(())
}
pub fn seal(mut out: V) -> V {
    out["report_id"] = hash(&out).into();
    out
}
pub fn report(kind: &str, p: &V, body: V) -> V {
    report_at(&DATA["at"], kind, p, body)
}
pub fn report_at(at: &V, kind: &str, p: &V, mut body: V) -> V {
    let base = json!({"params":p,"kind":kind,"mode":"OFFLINE_SIMULATION","version":1,"step_pct":5,
 "claim_status":"ASSUMED","policy_id":POLICY,"network":"MAINNET","unit":DATA["pairs"][0]["quote"],
 "analyzed_ms":at,"execution_authorized":false,"network_called":false,"draft_authorized":false});
    body.as_object_mut()
        .unwrap()
        .extend(base.as_object().unwrap().clone());
    if kind == "PROTOCOL_INTELLIGENCE" {
        body.as_object_mut().unwrap().remove("step_pct");
    }
    seal(body)
}

mod gates;
pub mod history;
pub mod recorder;
mod soroban;
pub mod wire;

pub mod performance;
pub mod snapshot;
