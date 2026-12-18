//! Hosted data is scoped to a single request. Never mix a recorded frame and a bundled frame.
use crate::*;
use serde_json::Value as V;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Source<'a> {
    pub first: &'a V,
    pub last: &'a V,
    pub activity: &'a V,
    pub coverage: V,
    pub at: &'a V,
    pub dataset: &'static str,
    pub anchors: &'a V,
}
pub fn archive() -> Source<'static> {
    Source {
        first: &DATA["frames"][0],
        last: &DATA["frames"][3],
        activity: &DATA["activity"],
        coverage: benchmark::coverage(),
        at: &DATA["at"],
        dataset: "bundle",
        anchors: &DATA,
    }
}
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
pub fn fresh(v: &V, clock: i64) -> Res<()> {
    let slot = v["slot"].as_i64().ok_or("FEED")?;
    let at = v["at"].as_i64().ok_or("FEED")?;
    if slot < 0
        || slot % 300000 != 0
        || slot > at
        || at > clock
        || clock / 300000 - slot / 300000 > 1
    {
        return Err("FEED");
    }
    Ok(())
}
pub fn validate(frame: &V, at: i64) -> Res<()> {
    let proof = &frame["proof"];
    let start = proof["started_ms"].as_i64().ok_or("FEED")?;
    let end = proof["observed_ms"].as_i64().ok_or("FEED")?;
    if start > end || end > at {
        return Err("FEED");
    }
    for k in KEYS.into_iter().chain(["soroban"]) {
        let src = &proof["sources"][k];
        let f = &src["freshness"];
        let obs = src["observed_ms"].as_i64().ok_or("FEED")?;
        if obs < start
            || obs > end
            || f["policy_id"] != POLICY
            || f["execution_authorized"] != false
            || f["observed_ms"] != obs
            || f["analyzed_ms"] != at
            || f["capture_age_ms"] != at - obs
        {
            return Err("FEED");
        }
        if k != "soroban" {
            let m = &frame["markets"][k];
            let reference = &DATA["frames"][3]["markets"][k];
            if m["base"] != reference["base"]
                || m["quote"] != reference["quote"]
                || m["pools"][0]["id"] != reference["pools"][0]["id"]
            {
                return Err("FEED");
            }
        }
    }
    Ok(())
}
pub fn recorded(v: &V) -> Res<Source<'_>> {
    fresh(v, now())?;
    let first = &v["frames"][0];
    let last = &v["frames"][1];
    let at = v["at"].as_i64().ok_or("FEED")?;
    validate(first, at)?;
    validate(last, at)?;
    if v["coverage"]["mode"] != "RECORDED"
        || v["coverage"]["stalled"] != false
        || v["coverage"]["last_slot"] != v["slot"]
        || last["proof"]["started_ms"].as_i64() < v["slot"].as_i64()
        || first["proof"]["observed_ms"].as_i64() >= last["proof"]["started_ms"].as_i64()
    {
        return Err("FEED");
    }
    Ok(Source {
        first,
        last,
        activity: &v["activity"],
        coverage: v["coverage"].clone(),
        at: &v["at"],
        dataset: "history",
        anchors: &v["anchors"],
    })
}

// Read the existing database in-process. Hosted requests never spawn helpers.
pub fn read(task: &str, arg: &str, days: i64) -> Res<V> {
    history::read(std::path::Path::new(recorder::DB), task, arg, days, now()).map_err(|_| "FEED")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_gap_future_and_wrong_evidence() {
        let mut v = json!({"at":600005,"slot":600000});
        assert!(fresh(&v, 900008).is_ok());
        assert!(fresh(&v, 1200000).is_err());
        assert!(fresh(&v, 600002).is_err());
        v["slot"] = 601000.into();
        assert!(fresh(&v, 601100).is_err());
        let mut frame = archive().last.clone();
        let at = DATA["at"].as_i64().unwrap();
        assert!(validate(&frame, at).is_ok());
        frame["proof"]["sources"]["xlm-usdc"]["freshness"]["execution_authorized"] = true.into();
        assert!(validate(&frame, at).is_err());
        assert!(read("timeline", "../", 1).is_err());
    }
}
