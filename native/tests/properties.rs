//! Replayable offline fuzz cases. DEPTHATLAS_SEED accepts a decimal u64.
use depthatlas::{decimal::*, fire, math::*, *};
struct Inputs(u64);
impl Inputs {
    fn next(&mut self, n: u64) -> i64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 11) % n) as i64
    }
}
fn seed() -> u64 {
    std::env::var("DEPTHATLAS_SEED")
        .map(|x| x.parse().expect("decimal u64"))
        .unwrap_or(20261221)
}
#[test]
fn fuzz_reserves_and_deposits() {
    let mut rng = Inputs(seed());
    for i in 0..20_000 {
        let size = if i % 5 == 0 { 10 } else { 1_000_000_000_000 };
        let x = 1 + rng.next(size);
        let y = 1 + rng.next(size);
        let a = 1 + rng.next(size);
        let fee = rng.next(1000);
        let unit = d(10_000_000);
        let p = Pool {
            x: d(x) / unit,
            y: d(y) / unit,
            fee: d(fee),
            aqua: false,
        };
        let net = a as i128 * (10_000 - fee) as i128;
        let reference = net * y as i128 / (x as i128 * 10_000 + net);
        let out = p.swap(d(a) / unit, false);
        assert_eq!(out, d(reference as i64) / unit, "seed {} case {i}", seed());
        assert!(out >= d(0) && out < p.y);
        let cap = d(1 + rng.next(size)) / unit;
        let rate = d(1 + rng.next(100_000)) / d(100);
        let deposit = p.fund(cap, rate);
        assert!(deposit.x * rate + deposit.quote <= cap);
        assert!(deposit.x >= d(0) && deposit.y >= d(0) && deposit.quote >= deposit.y);
    }
}
#[test]
fn fuzz_allocator_against_budget() {
    let mut rng = Inputs(seed());
    for i in 0..96 {
        let args = Args {
            budget: d(1 + rng.next(900000)),
            trade: d(1 + rng.next(10000)),
            target: d(30 + rng.next(400)),
            robust: i % 2 == 0,
        };
        let g = fire::Grid::new(&DATA["frames"][3], args);
        let pct = fire::EXITS[rng.next(6) as usize];
        let plan = g.plan(pct, &[0, 1, 2, 3, 4, 5, 6, 7, 8]);
        assert!(plan["units"].as_u64().unwrap() <= fire::N as u64);
        assert!(val(&plan["spent_usdc"]) <= args.budget);
        assert!(plan["covered"].as_u64().unwrap() >= plan["before"].as_u64().unwrap());
        for (k, r) in arr(&plan["rows"]).iter().enumerate() {
            let n = r["units"].as_u64().unwrap() as usize;
            let ok = fire::loss(g.markets[k], g.table[k][n], args, pct) <= args.target;
            assert_eq!(ok, r["state"] == "RESTORED" || r["state"] == "INTACT");
        }
    }
}
