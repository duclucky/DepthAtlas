use crate::{decimal::*, math::*, *};
use serde_json::{Value as V, json};
pub const EXITS: [i64; 6] = [0, 10, 25, 50, 75, 90];
pub const N: usize = 90;
pub struct Grid {
    ids: [V; 9],
    pub markets: [Market; 9],
    pub table: Vec<Vec<Add>>,
    pub args: Args,
}
pub fn markets(frame: &V) -> [Market; 9] {
    KEYS.map(|k| Market::read(&frame["markets"][k]))
}
pub fn loss(m: Market, a: Add, t: Args, pct: i64) -> D {
    let v = m.loss(a, t.trade, pct, 0);
    if t.robust {
        v.max(m.loss(a, t.trade, pct, -20))
            .max(m.loss(a, t.trade, pct, 20))
    } else {
        v
    }
}
impl Grid {
    pub fn new(frame: &V, args: Args) -> Self {
        let markets = markets(frame);
        let table = markets
            .iter()
            .map(|m| {
                (0..=N)
                    .map(|n| m.fund((args.budget * d(n as i64) / d(90)).down()))
                    .collect()
            })
            .collect();
        Self {
            ids: KEYS.map(|k| frame["markets"][k]["pools"][0]["id"].clone()),
            markets,
            table,
            args,
        }
    }
    pub fn plan(&self, pct: i64, scope: &[usize]) -> V {
        let mut options = Vec::new();
        let mut before = [d(0); 9];
        let mut equal = before;
        let mut needs = [None; 9];
        for &i in scope {
            let m = self.markets[i];
            let risk = |n: usize| loss(m, self.table[i][n], self.args, pct);
            before[i] = risk(0);
            equal[i] = risk(10);
            for n in 0..=N {
                let r = if n == 0 {
                    before[i]
                } else if n == 10 {
                    equal[i]
                } else {
                    risk(n)
                };
                if r <= self.args.target {
                    needs[i] = Some(n);
                    options.push((n, m.spend(self.table[i][n]), KEYS[i], i, r));
                    break;
                }
            }
        }
        options.sort();
        let mut used = 0;
        let mut spent = d(0);
        let mut counts = [0usize; 9];
        let mut after = before;
        for (n, c, _, i, r) in options {
            if used + n > N {
                break;
            }
            counts[i] = n;
            used += n;
            spent = spent + c;
            after[i] = r;
        }
        assert!(spent <= self.args.budget);
        let rows=scope.iter().map(|&i|{
 let n=counts[i];let a=self.table[i][n];
 let state=match needs[i]{Some(0)=>"INTACT",None=>"UNMET",_ if n>0=>"RESTORED",_=>"DEFERRED"};
 json!({"pair_id":KEYS[i],"pool_id":self.ids[i],
 "state":state,"before_bps":before[i].bps(),"equal_bps":equal[i].bps(),"after_bps":after[i].bps(),
 "units":n,"required_units":needs[i],"spent_usdc":self.markets[i].spend(a).fixed(),"base":a.x.fixed(),"quote":a.quote.fixed()})
 }).collect::<Vec<_>>();
        let count = |cost: &[D; 9]| {
            scope
                .iter()
                .filter(|&&i| cost[i] <= self.args.target)
                .count()
        };
        json!({"rows":rows,"spent_usdc":spent.fixed(),"remaining_usdc":(self.args.budget-spent).fixed(),
 "units":used,"covered":count(&after),"before":count(&before),"equal":count(&equal),"exit_pct":pct})
    }
    pub fn replay(&self, case: &V, later: &[Market; 9], pct: i64) -> V {
        let mut covered = 0;
        let mut equal = 0;
        let rows=arr(&case["rows"]).iter().enumerate().map(|(i,x)|{
 let eval=|n:usize|loss(later[i],later[i].carry(self.markets[i],self.table[i][n]),self.args,pct);
 let l=eval(x["units"].as_u64().unwrap() as usize);let e=eval(10);
 let ok=l<=self.args.target;let eq=e<=self.args.target;
 covered+=ok as usize;equal+=eq as usize;
 json!({"pair_id":KEYS[i],"selected_base":x["base"],"selected_quote":x["quote"],"units":x["units"],
 "met":ok,"equal_met":eq,"later_bps":l.bps(),"equal_bps":e.bps()})
 }).collect::<Vec<_>>();
        json!({"rows":rows,"exit_pct":pct,"entry_covered":case["covered"],"covered":covered,"equal":equal})
    }
}
pub const ALL: [usize; 9] = [0, 1, 2, 3, 4, 5, 6, 7, 8];
pub fn run(t: Args) -> V {
    run_for(t, &feed::archive())
}
pub fn run_for(t: Args, feed: &feed::Source) -> V {
    let first = Grid::new(feed.first, t);
    let last = Grid::new(feed.last, t);
    let cases = EXITS.map(|pct| last.plan(pct, &ALL));
    let replay = EXITS.map(|pct| first.replay(&first.plan(pct, &ALL), &last.markets, pct));
    json!({"method":"NATIVE_EXIT_V1","price_pct":if t.robust{vec![0,-20,20]}else{vec![0]},
 "budget_usdc":t.budget.fixed(),"state":"MODELED","slices":90,"cases":cases,
 "replay":{"entry":feed.first["proof"],"cases":replay}})
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn six() {
        let r = run(Args {
            budget: d(100000),
            trade: d(100),
            target: d(100),
            robust: false,
        });
        assert_eq!(
            arr(&r["cases"])
                .iter()
                .map(|x| x["covered"].as_u64().unwrap())
                .collect::<Vec<_>>(),
            [7, 7, 7, 6, 6, 5]
        );
        assert_eq!(r["cases"][3]["spent_usdc"], "72222.2222216");
    }
}
