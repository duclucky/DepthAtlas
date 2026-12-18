use crate::{Res, decimal::*, fields};
use serde_json::Value as V;
#[derive(Clone, Copy)]
pub struct Args {
    pub budget: D,
    pub trade: D,
    pub target: D,
    pub robust: bool,
}
impl Args {
    pub fn parse(p: &V, extra: &str) -> Res<Self> {
        fields(
            p,
            &format!("budget_usdc trade_usdc target_bps objective include_aquarius {extra}"),
        )?;
        if !p["include_aquarius"].is_boolean()
            || !matches!(p["objective"].as_str(), Some("capital" | "robust"))
        {
            return Err("SCOPE");
        }
        Ok(Self {
            budget: amount(&p["budget_usdc"], d(1), d(1000000000))?,
            trade: amount(&p["trade_usdc"], d(1), d(100000000))?,
            target: amount(&p["target_bps"], d(0), d(10000))?,
            robust: p["objective"] == "robust",
        })
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Pool {
    pub x: D,
    pub y: D,
    pub fee: D,
    pub aqua: bool,
}
impl Pool {
    pub fn read(p: &V) -> Self {
        Self {
            x: val(&p["x"]),
            y: val(&p["y"]),
            fee: val(&p["fee"]),
            aqua: p["venue"] == "aquarius",
        }
    }
    pub fn swap(self, a: D, buy: bool) -> D {
        let (x, y) = if buy {
            (self.y, self.x)
        } else {
            (self.x, self.y)
        };
        if self.aqua {
            let gross = (y * a / (x + a)).down();
            gross - (gross * self.fee / d(10000)).ceil()
        } else {
            let net = a * (d(10000) - self.fee);
            (y * net / (x * d(10000) + net)).down()
        }
    }
    pub fn fund(self, cap: D, rate: D) -> Add {
        let mut base = (cap / (rate + self.y / self.x)).down();
        let mut quote = (base * self.y / self.x).ceil();
        if base * rate + quote > cap {
            let prev = quote - dec("0.0000001");
            base = ((cap - quote) / rate)
                .down()
                .max((prev * self.x / self.y).down())
                .max(d(0));
            quote = (base * self.y / self.x).ceil();
        }
        // Resolve rounding at a reserve-ratio boundary on the Stellar unit grid.
        // A feasible zero deposit always exists for a nonnegative cap.
        if base * rate + quote > cap {
            let mut lo = d(0);
            let mut hi = base;
            while hi - lo > dec("0.0000001") {
                let mid = ((lo + hi) / d(2)).down();
                if mid * rate + (mid * self.y / self.x).ceil() <= cap {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            base = lo;
            quote = (base * self.y / self.x).ceil();
        }
        Add {
            x: base,
            y: base * self.y / self.x,
            quote,
        }
    }
    pub fn change(self, add: Add, retained: D, price: D) -> Self {
        let f = if price == d(1) { d(1) } else { price.sqrt() };
        Self {
            x: (self.x * retained + add.x) / f,
            y: (self.y * retained + add.y) * f,
            ..self
        }
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Add {
    pub x: D,
    pub y: D,
    pub quote: D,
}
#[derive(Clone, Copy, Debug)]
pub struct Market {
    pub pool: Pool,
    pub base: D,
    pub quote: D,
    pub price: D,
}
impl Market {
    pub fn read(m: &V) -> Self {
        Self {
            pool: Pool::read(&m["pools"][0]),
            base: val(&m["base_usdc"]),
            quote: val(&m["quote_usdc"]),
            price: val(&m["reference"]),
        }
    }
    pub fn fund(self, cap: D) -> Add {
        self.pool.fund(cap / self.quote, self.base / self.quote)
    }
    pub fn spend(self, a: Add) -> D {
        a.x * self.base + a.quote * self.quote
    }
    pub fn tvl(self) -> D {
        self.pool.x * self.base + self.pool.y * self.quote
    }
    pub fn carry(self, old: Self, a: Add) -> Add {
        let f = (self.price / old.price).sqrt();
        Add {
            x: a.x / f,
            y: a.y * f,
            quote: a.quote,
        }
    }
    pub fn loss(self, a: Add, trade: D, exit: i64, price: i64) -> D {
        let shock = d(100 + price) / d(100);
        let p = self.pool.change(a, d(100 - exit) / d(100), shock);
        cost(&[p], self.price * shock, trade / self.quote).0
    }
    pub fn risk(self, a: Add, trade: D, robust: bool) -> D {
        let mut v = self.loss(a, trade, 0, 0).max(self.loss(a, trade, 25, 0));
        for i in [-20, 20] {
            v = v.max(self.loss(a, trade, 0, i));
            if robust {
                v = v.max(self.loss(a, trade, 25, i))
            }
        }
        v
    }
}
pub fn route(pools: &[Pool], a: D, buy: bool) -> D {
    if pools.len() == 1 {
        return pools[0].swap(a, buy);
    }
    let reserve = |p: &Pool| if buy { p.y } else { p.x };
    let total: D = pools.iter().map(reserve).sum();
    let mut used = d(0);
    pools
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let share = if i + 1 == pools.len() {
                a - used
            } else {
                (a * reserve(p) / total).down()
            };
            used = used + share;
            p.swap(share, buy)
        })
        .sum()
}
pub fn cost(pools: &[Pool], price: D, trade: D) -> (D, D, D, D, D) {
    let q = trade.down();
    let a = (q / price).down();
    if a <= d(0) || q <= d(0) {
        return (d(10000), d(0), d(0), d(10000), d(10000));
    }
    let buy = route(pools, q, true);
    let sell = route(pools, a, false);
    let bc = (d(1) - buy * price / q).max(d(0)) * d(10000);
    let sc = (d(1) - sell / (a * price)).max(d(0)) * d(10000);
    (bc.max(sc), buy, sell, bc, sc)
}
