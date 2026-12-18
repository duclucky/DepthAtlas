//! Matched hourly comparisons. The demo uses its independent, fixed replay.
use crate::{benchmark, feed, fire, math::Args, *};
use std::sync::Mutex;

fn scope(p: &V, recorded: bool) -> Res<(Args, i64, i64)> {
    let a = Args::parse(p, "dataset exit_pct observed_ms hours")?;
    let h = p["hours"].as_i64().ok_or("HOURS")?;
    let pct = p["exit_pct"].as_i64().ok_or("EXIT")?;
    if !fire::EXITS.contains(&pct)
        || p["include_aquarius"] != false
        || a.target > decimal::d(5000)
        || if recorded {
            p["dataset"] != "history" || !matches!(h, 24 | 72 | 168)
        } else {
            p["dataset"] != "bundle" || h != 12
        }
    {
        return Err("SCOPE");
    }
    Ok((a, h, pct))
}
fn calculate(p: &V, source: &feed::Source) -> Res<V> {
    let recorded = source.dataset == "history";
    let (a, h, pct) = scope(p, recorded)?;
    if p["observed_ms"] != source.last["proof"]["observed_ms"] {
        return Err("FEED");
    }
    let data = if recorded {
        source.anchors
    } else {
        &benchmark::RECORDING
    };
    if arr(&data["frames"]).len() != h as usize + 1 {
        return Err("WINDOW");
    }
    let mut w = benchmark::windows(data, a, pct);
    let mut summary = benchmark::summary(&w, &fire::ALL);
    for entry in summary.as_array_mut().unwrap() {
        if entry["method"] == "quotehive" {
            entry["method"] = "depthatlas".into()
        }
        if let Some(n) = entry.as_object_mut().unwrap().remove("qh_matched_pct") {
            entry["matched_pct"] = n
        }
    }
    for row in &mut w {
        let results = row["results"].as_object_mut().ok_or("RESULT")?;
        let old = results.remove("quotehive").ok_or("RESULT")?;
        results.insert("depthatlas".into(), old);
    }
    let anchors: Vec<_> = arr(&data["frames"]).iter().map(|f| &f["proof"]).collect();
    let mut result = report_at(
        source.at,
        "PERFORMANCE",
        p,
        json!({
          "scope":"NATIVE_ONLY","method":"MATCHED_WALK_FORWARD_V1","requested_hours":h,
          "eligible_hours":w.len(),"missed_hours":h-w.len() as i64,"frame":source.last["proof"],
          "replay":if recorded{"RECORDED"}else{"SEPARATE_ARCHIVE"},
          "anchors":anchors,"summary":summary,"windows":w
        }),
    );
    result["budget_slices"] = 90.into();
    result.as_object_mut().unwrap().remove("step_pct");
    result.as_object_mut().unwrap().remove("report_id");
    Ok(seal(result))
}
struct Cached {
    slot: i64,
    key: String,
    data: V,
}
static CACHE: Mutex<Option<Cached>> = Mutex::new(None);
fn current() -> Res<i64> {
    let s = feed::read("status", "native", 1)?;
    if s["ready"] != true {
        return Err("FEED");
    }
    s["slot"].as_i64().ok_or("FEED")
}
pub fn run(p: &V, hosted: bool) -> Res<V> {
    if p["dataset"] == "bundle" {
        return calculate(p, &feed::archive());
    }
    if !hosted {
        return Err("SCOPE");
    }
    let (_, h, _) = scope(p, true)?;
    let slot = current()?;
    let key = hash(p);
    if let Some(c) = CACHE.lock().map_err(|_| "CACHE")?.as_ref()
        && c.slot == slot
        && c.key == key
    {
        return Ok(c.data.clone());
    }
    let data = feed::read("performance", "native", h / 24)?;
    let result = calculate(p, &feed::recorded(&data)?)?;
    feed::fresh(&data, feed::now())?;
    if current()? != slot || data["slot"] != slot {
        return Err("FEED");
    }
    *CACHE.lock().map_err(|_| "CACHE")? = Some(Cached {
        slot,
        key,
        data: result.clone(),
    });
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn archive_is_independent_and_denominators_match() {
        let mut p = json!({"budget_usdc":"100000","trade_usdc":"100","target_bps":"100","objective":"capital","dataset":"bundle","include_aquarius":false,"observed_ms":DATA["frames"][3]["proof"]["observed_ms"],"exit_pct":50,"hours":12});
        let r = run(&p, false).unwrap();
        assert_eq!(r["eligible_hours"], 12);
        assert_eq!(r["summary"][0]["pass_pct"], "65.7407407");
        assert_eq!(r["summary"][3]["windows"], 9);
        assert_eq!(r["summary"][3]["matched_pct"], "66.6666667");
        assert_eq!(r["execution_authorized"], false);
        assert_ne!(r["frame"]["observed_ms"], r["anchors"][12]["observed_ms"]);
        p["hours"] = 24.into();
        assert!(run(&p, false).is_err());
        p["dataset"] = "history".into();
        assert!(run(&p, false).is_err());
        for h in [24, 72, 168] {
            p["hours"] = h.into();
            assert!(scope(&p, true).is_ok())
        }
        p["hours"] = 48.into();
        assert!(scope(&p, true).is_err());
    }
    #[test]
    fn gap_skips_both_sides() {
        let mut inputs = benchmark::RECORDING.clone();
        inputs["frames"][4] = V::Null;
        let x = benchmark::windows(
            &inputs,
            Args {
                budget: decimal::d(100000),
                trade: decimal::d(100),
                target: decimal::d(100),
                robust: false,
            },
            50,
        );
        assert_eq!(x.len(), 10);
    }
}
