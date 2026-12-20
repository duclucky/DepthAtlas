//! Hypothetical issuance. All capital includes BOTH sides. No contract or asset is created.
use crate::{decimal::*, math::Market, recorder::check, *};
#[derive(Clone, Copy, PartialEq)]
enum Design {
    Classic,
    ViaXlm,
    Stable,
}
struct Plan {
    price: D,
    supply: D,
    exit: D,
    target: D,
    trade: D,
    budget: i64,
}
impl Plan {
    fn read(p: &V) -> Res<Self> {
        fields(
            p,
            "model dataset hours code price_usdc supply budget_usdc trade_usdc target_bps withdrawal_pct depeg_pct",
        )?;
        let code = p["code"].as_str().ok_or("NAME")?;
        check(
            (1..=12).contains(&code.len())
                && code.bytes().all(|c| c.is_ascii_alphanumeric())
                && !code.eq_ignore_ascii_case("XLM")
                && p["model"] == "issuer-v1",
        )?;
        let budget = p["budget_usdc"].as_i64().ok_or("BUDGET")?;
        check((1..=1000000000).contains(&budget))?;
        Ok(Self {
            budget,
            price: amount(&p["price_usdc"], dec("0.001"), d(10000))?,
            supply: amount(&p["supply"], d(1), d(100000000000))?,
            trade: amount(&p["trade_usdc"], d(1), d(10000000))?,
            exit: amount(&p["withdrawal_pct"], d(0), d(95))?,
            target: amount(&p["target_bps"], d(1), d(5000))?,
        })
    }
    fn cap(&self) -> i64 {
        (self.supply * self.price * d(2)).min(d(1000000000)).int()
    }
    // Balanced pools in normalized USDC value. StableSwap solves the two-coin invariant
    // with Ann=200, fixed four-bp output fee and a conservative one-stroop allowance.
    fn quote(&self, design: Design, m: Market, cap: i64, trade: D, shock: i64) -> (D, D) {
        let value = d(cap) * (d(100) - self.exit) / d(200);
        let stressed = self.price * d(100 - shock) / d(100);
        let factor = (stressed / self.price).sqrt();
        let r = value * factor;
        if r <= d(0) || trade <= d(0) {
            return (d(10000), d(10000));
        }
        let convert = |input: D, unit: D| {
            let out = if design == Design::Stable {
                let inv = d(2) * r;
                let x = r + input;
                let c = inv * inv * inv / (d(800) * x);
                let b = x + inv / d(200) - inv;
                (r - ((b * b + d(4) * c).sqrt() - b) / d(2)) * dec("0.9996")
            } else {
                let net = input * dec("0.997");
                r * net / (r + net)
            };
            ((out / unit).down() - dec("0.0000001")).max(d(0))
        };
        let tokens = (trade / self.price).down();
        if tokens <= d(0) {
            return (d(10000), d(10000));
        }
        let (bought, paid) = if design == Design::ViaXlm {
            let bridge = m
                .pool
                .change(Default::default(), (d(100) - self.exit) / d(100), d(1));
            let xlm = bridge.swap(trade, true);
            let sold = convert(tokens * stressed, m.price);
            (convert(xlm * m.price, stressed), bridge.swap(sold, false))
        } else {
            (convert(trade, stressed), convert(tokens * stressed, d(1)))
        };
        (
            venues::bps(bought, trade / self.price),
            venues::bps(paid, tokens * self.price),
        )
    }
    fn result(&self, design: Design, name: &str, m: Market, shock: i64, samples: &[Market]) -> V {
        let ceiling = self.cap();
        let cap = self.budget.min(ceiling);
        let passes = |cost: (D, D)| cost.0.max(cost.1) <= self.target;
        let min = |loss| {
            first(ceiling, |x| {
                passes(self.quote(design, m, x, self.trade, loss))
            })
        };
        let required = min(0);
        let stress_required = min(shock);
        let (buy, sell) = self.quote(design, m, cap, self.trade, shock);
        let (nom_buy, nom_sell) = self.quote(design, m, cap, self.trade, 0);
        let mut lo = 0;
        let mut hi = 10000001;
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            if passes(self.quote(design, m, cap, d(mid), shock)) {
                lo = mid
            } else {
                hi = mid
            }
        }
        let tests = samples
            .iter()
            .filter(|&&mark| passes(self.quote(design, mark, cap, self.trade, shock)))
            .count();
        let stress = [0, 1, 3, 5, 10, 20].map(|s| {
            let (b, a) = self.quote(design, m, cap, self.trade, s);
            json!({"depeg_pct":s,"buy_bps":b.bps(),"sell_bps":a.bps(),"pass":passes((b,a))})
        });
        let unit = if design == Design::ViaXlm {
            m.price
        } else {
            d(1)
        };
        json!({"design":name,"capital_usdc":cap,"idle_usdc":self.budget-cap,"issue_tokens":(d(cap)/d(2)/self.price).down().fixed(),
    "counter_units":(d(cap)/d(2)/unit).down().fixed(),"counter":if design==Design::ViaXlm{"XLM"}else{"Circle USDC"},
    "needed_usdc":required,"stress_needed_usdc":stress_required,"shortfall_usdc":stress_required.map(|x|(x-self.budget).max(0)),
    "nominal_buy_bps":nom_buy.bps(),"nominal_sell_bps":nom_sell.bps(),"buy_bps":buy.bps(),"sell_bps":sell.bps(),"stress":stress,"ready":passes((buy,sell)),
    "max_trade_usdc":lo,"passed_samples":if design==Design::ViaXlm{Some(tests)}else{None}})
    }
}
fn first(max: i64, pass: impl Fn(i64) -> bool) -> Option<i64> {
    if max < 1 || !pass(max) {
        return None;
    }
    let (mut lo, mut hi) = (0, max);
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if pass(mid) { hi = mid } else { lo = mid }
    }
    Some(hi)
}
pub fn run(p: &V, hosted: bool) -> Res<V> {
    let mut params = p.clone();
    let include = params
        .as_object_mut()
        .ok_or("SCOPE")?
        .remove("include_recovery");
    if let Some(x) = &include {
        check(*x == true && hosted && p["dataset"] == "history")?;
    }
    let plan = Plan::read(&params)?;
    let shock = p["depeg_pct"].as_i64().ok_or("SHOCK")?;
    check([0, 1, 3, 5, 10, 20].contains(&shock))?;
    let h = p["hours"].as_u64().ok_or("HOURS")? as usize;
    let input;
    let enriched;
    let (frames, at) = if p["dataset"] == "bundle" && h == 12 {
        (
            arr(&benchmark::RECORDING["frames"]),
            &benchmark::RECORDING["at"],
        )
    } else if hosted && p["dataset"] == "history" && matches!(h, 24 | 72 | 168) {
        input = allocation::inputs(h)?;
        let source = feed::recorded(&input)?;
        check(source.last["proof"] == input["anchors"]["frames"][h + 6]["proof"])?;
        if include.is_some() {
            enriched = recovery::replay(&input)?;
            (arr(&enriched["frames"]), &input["at"])
        } else {
            (arr(&input["anchors"]["frames"]), &input["at"])
        }
    } else {
        return Err("SCOPE");
    };
    let last = frames.last().ok_or("FRAME")?;
    check(!last.is_null() && frames.len() > h)?;
    let end_slot = last["proof"]["started_ms"].as_i64().ok_or("FEED")? / recorder::STEP;
    let mut evidence = vec![];
    for (i, f) in frames[frames.len() - h - 1..].iter().enumerate() {
        if f.is_null() {
            continue;
        }
        let clock = at.as_i64().ok_or("FEED")?;
        if include.is_some() {
            recovery::validate(f, clock)?
        } else {
            feed::validate(f, clock)?
        }
        let proof = &f["proof"];
        check(
            proof["started_ms"].as_i64().ok_or("FEED")? / recorder::STEP + 12 * (h - i) as i64
                == end_slot,
        )?;
        evidence.push(json!({"retrospective":proof["retrospective"]==true,"retrieved_ms":proof["retrieved_ms"],"observed_ms":proof["observed_ms"],"capture_id":proof["sources"]["xlm-usdc"]["capture_id"]}));
    }
    let samples = frames[frames.len() - h - 1..]
        .iter()
        .filter(|f| !f.is_null())
        .map(|f| Market::read(&f["markets"]["xlm-usdc"]))
        .collect::<Vec<_>>();
    let m = *samples.last().ok_or("FRAME")?;
    let mut rows = vec![
        plan.result(Design::Classic, "Native · USDC", m, shock, &samples),
        plan.result(Design::ViaXlm, "Native · XLM → USDC", m, shock, &samples),
    ];
    if plan.price == d(1) {
        rows.push(plan.result(Design::Stable, "StableSwap · USDC", m, shock, &samples))
    }
    let best = rows
        .iter()
        .filter(|r| r["ready"] == true)
        .min_by_key(|r| r["stress_needed_usdc"].as_i64().unwrap_or(i64::MAX))
        .map(|r| &r["design"]);
    let mut out = report_at(
        at,
        "ISSUER_LAUNCH",
        p,
        json!({"hypothetical":true,"bridge_evidence":evidence,"reconstructed_samples":evidence.iter().filter(|s|s["retrospective"]==true).count(),"source_ms":last["proof"]["observed_ms"],"xlm_usdc":m.price.full(),"samples":samples.len(),"requested_samples":h+1,"recommended":best,"rows":rows,"supply_cap_usdc":plan.cap(),"model":"BALANCED_V1","signing_available":false,"submission_available":false}),
    );
    out.as_object_mut().unwrap().remove("step_pct");
    out.as_object_mut().unwrap().remove("report_id");
    out["mode"] = if p["dataset"] == "bundle" {
        "ARCHIVE_SIMULATION"
    } else if include.is_some() {
        "RETROSPECTIVE_SIMULATION"
    } else {
        "RECORDED_SIMULATION"
    }
    .into();
    Ok(seal(out))
}
#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> V {
        json!({"model":"issuer-v1","dataset":"bundle","hours":12,"code":"USDQ","supply":"10000000","price_usdc":"1","budget_usdc":250000,"trade_usdc":"5000","withdrawal_pct":"40","target_bps":"50","depeg_pct":0})
    }
    #[test]
    fn stable_and_depeg() {
        let mut p = sample();
        let a = run(&p, false).unwrap();
        assert_eq!(a["samples"], 13);
        assert_eq!(arr(&a["bridge_evidence"]).len(), 13);
        let mut raw = a.clone();
        let report = raw.as_object_mut().unwrap().remove("report_id").unwrap();
        assert_eq!(report, hash(&raw));
        assert_eq!(a["rows"][2]["ready"], true);
        assert!(val(&a["rows"][2]["sell_bps"]) < val(&a["rows"][0]["sell_bps"]));
        p["depeg_pct"] = json!(5);
        let b = run(&p, false).unwrap();
        assert!(b["recommended"].is_null());
        assert!(b["rows"][2]["stress_needed_usdc"].is_null());
        assert_eq!(b["execution_authorized"], false);
        p["price_usdc"] = json!("1.1");
        assert_eq!(arr(&run(&p, false).unwrap()["rows"]).len(), 2);
        p["supply"] = json!("2");
        assert_eq!(run(&p, false).unwrap()["rows"][0]["capital_usdc"], 4);
    }
    #[test]
    fn enforce_limits() {
        let mut p = sample();
        p["budget_usdc"] = json!(1000000000);
        p["price_usdc"] = json!("0.001");
        p["withdrawal_pct"] = json!("95");
        assert!(run(&p, false).is_ok());
        for (k, bad) in [
            ("code", json!("XLM")),
            ("supply", json!("NaN")),
            ("depeg_pct", json!(6)),
            ("withdrawal_pct", json!("100")),
            ("dataset", json!("history")),
            ("secret", json!("x")),
        ] {
            let mut p = sample();
            p[k] = bad;
            assert!(run(&p, false).is_err())
        }
        assert_eq!(first(50, |x| x >= 25), Some(25));
        assert_eq!(first(20, |x| x >= 25), None);
    }
}
