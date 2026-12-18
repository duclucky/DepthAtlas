//! Matched counterfactuals. One independent quote in each direction per market.
//! Never multiply hypothetical cost savings by observed market turnover.
use crate::{
    decimal::*,
    math::{Add, Market, cost},
    *,
};

pub fn quote_cost(m: Market, a: Add, trade: D, exit: i64) -> D {
    let pool = m.pool.change(a, d(100 - exit) / d(100), d(1));
    let q = trade / m.quote;
    let (_, _, _, buy, sell) = cost(&[pool], m.price, q);
    (buy * q.down() + sell * (q.down() / m.price).down() * m.price) * m.quote / d(10000)
}

#[derive(Default)]
pub struct Comparison {
    n: i64,
    extra: i64,
    deployed: D,
    equal: D,
    saved: D,
    volume: D,
    added: D,
    complete: i64,
}
impl Comparison {
    pub fn observe(&mut self, plan: &V, idle: &V, equal: &V) {
        self.n += 1;
        self.extra += plan["covered"].as_i64().unwrap() - idle["covered"].as_i64().unwrap();
        self.deployed = self.deployed + val(&plan["spent_usdc"]);
        self.equal = self.equal + val(&equal["spent_usdc"]);
        self.saved = self.saved + val(&idle["probe_cost_usdc"]) - val(&plan["probe_cost_usdc"]);
        if !plan["volume_coverage_pct"].is_null() && !idle["volume_coverage_pct"].is_null() {
            self.complete += 1;
            self.volume = self.volume + val(&idle["observed_usdc"]);
            self.added = self.added + val(&plan["covered_usdc"]) - val(&idle["covered_usdc"]);
        }
    }
    pub fn report(&self) -> V {
        let avg = |x: D| (self.n > 0).then(|| (x / d(self.n)).text());
        let ratio = |x: D, y: D| (y > d(0)).then(|| (x / y).text());
        json!({
            "extra_passes":self.extra,"volume_hours":self.complete,
            "incremental_coverage_pp":ratio(d(100)*self.added,self.volume),
            "mean_capital_saved_vs_equal_usdc":avg(self.equal-self.deployed),
            "capital_per_extra_pass_usdc":ratio(self.deployed,d(self.extra)),
            "mean_probe_savings_usdc":avg(self.saved),
            "probe_savings_per_1000_usdc":ratio(self.saved*d(1000),self.deployed)
        })
    }
}
