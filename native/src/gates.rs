//! Decision gates apply to simulated funding only. Missing evidence stays explicit.
use crate::{decimal::*, *};

pub(crate) struct Gates {
    pub hold: bool,
    pub no_factory: bool,
    pub withdrawn: std::collections::BTreeSet<String>,
    pub report: V,
}
impl Gates {
    pub fn read(frame: &V, extra: &V, slot: i64, prices: &V) -> Self {
        let src = &frame["proof"]["sources"]["xlm-usdc"];
        let timely = |v: &V| {
            if routes::timely(v, slot, src) {
                v.clone()
            } else {
                V::Null
            }
        };
        Self::assess(
            &timely(&extra["proof"]["registry"]),
            &timely(&extra["activity"]),
            prices,
        )
    }
    fn assess(reg: &V, events: &V, prices: &V) -> Self {
        let state = |name: &str| {
            reg["rows"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|x| x["project"] == name)
                .and_then(|x| x["state"].as_str())
                .unwrap_or("UNAVAILABLE")
        };
        let no_factory = state("soroswap") == "MISMATCH";
        let mut hold = state("circle") == "MISMATCH";
        let mut flags = Vec::new();
        if hold {
            flags.push("CIRCLE_MISMATCH")
        }
        if no_factory {
            flags.push("FACTORY_EXCLUDED")
        }
        if state("soroswap") == "UNAVAILABLE" || state("circle") == "UNAVAILABLE" {
            flags.push("REGISTRY_INCOMPLETE")
        }
        let mut withdrawn = std::collections::BTreeSet::new();
        if events["state"] == "COMPLETE" {
            for (id, c) in events["counts"].as_object().into_iter().flatten() {
                if c["withdraw"].as_u64().unwrap_or_default()
                    > c["deposit"].as_u64().unwrap_or_default()
                {
                    withdrawn.insert(id.clone());
                }
            }
        } else {
            flags.push("EVENTS_UNAVAILABLE")
        }
        if !withdrawn.is_empty() {
            flags.push("WITHDRAWALS_EXCEED_DEPOSITS")
        }
        let circle = scan::name(&DATA["pairs"][0]["quote"]);
        let mut marks = 0;
        let mut usd = None;
        for a in prices["assets"].as_array().into_iter().flatten() {
            if a["asset"] != circle && a["asset"] != "native" {
                continue;
            }
            if a["state"] == "DIVERGENT" {
                flags.push("ORACLE_DIVERGENCE");
                hold = true
            }
            if a["state"] == "AGREED" {
                marks += 1;
                if a["asset"] == circle {
                    usd = a["price_usd"].as_str().map(dec);
                    if a["depeg_alert"] == true {
                        flags.push("USDC_PEG_ALERT");
                        hold = true
                    }
                }
            }
        }
        if marks < 2 {
            flags.push("PRICE_CHECK_INCOMPLETE")
        }
        let status = if hold {
            "HOLD"
        } else if flags.is_empty() {
            "SCREENED"
        } else {
            "REVIEW"
        };
        let report = json!({"state":status,"reasons":flags,"usdc_mark":usd.map(|x|x.full()),"excluded_activity_ids":withdrawn,"factory_excluded":no_factory});
        Self {
            hold,
            no_factory,
            withdrawn,
            report,
        }
    }
}
#[test]
fn registry_events_and_dual_peg_change_the_policy() {
    let mut reg = json!({"rows":[{"project":"soroswap","state":"MISMATCH"},{"project":"circle","state":"MATCH"}]});
    let events = json!({"state":"COMPLETE","counts":{"A":{"withdraw":2,"deposit":1},"B":{"withdraw":1,"deposit":1}}});
    let g = Gates::assess(&reg, &events, &V::Null);
    assert!(g.no_factory && !g.hold && g.withdrawn.contains("A") && !g.withdrawn.contains("B"));
    reg["rows"][0]["state"] = "MATCH".into();
    let a = json!({"assets":[{"asset":scan::name(&DATA["pairs"][0]["quote"]),"state":"AGREED","price_usd":"0.95","depeg_alert":true}]});
    assert!(Gates::assess(&reg, &events, &a).hold);
    assert!(
        Gates::assess(
            &reg,
            &events,
            &json!({"assets":[{"asset":"native","state":"DIVERGENT"}]})
        )
        .hold
    );
    reg["rows"][1]["state"] = "MISMATCH".into();
    assert!(Gates::assess(&reg, &events, &V::Null).hold);
    assert_eq!(
        Gates::assess(&V::Null, &V::Null, &V::Null).report["state"],
        "REVIEW"
    );
}
