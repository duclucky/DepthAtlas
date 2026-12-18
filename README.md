# DepthAtlas

**Which Stellar pools should receive liquidity first?** DepthAtlas helps token issuers, protocol teams and treasury reviewers test how many markets a limited budget can bring below a trading cost threshold.

[Open DepthAtlas](https://depthatlas.xyz/) · [90-second guided demo](https://depthatlas.xyz/demo#play) · [Compare strategies](https://depthatlas.xyz/performance) · [Two-page brief](submission/Full-Orbit/DepthAtlas-Judge-Brief.pdf)

![DepthAtlas showing nine Stellar markets and their exposure to a simulated liquidity withdrawal](submission/Full-Orbit/application/Video-cover.png)

## How to run

Install stable Rust with Cargo and a C toolchain for bundled SQLite. The project uses Rust 2024 and was tested with Rust 1.98. On Windows, use the MSVC toolchain with C++ Build Tools. On Ubuntu, install `build-essential` alongside Rust.

From the repository root, one command starts the local app.

```sh
cargo run --release --locked --manifest-path native/Cargo.toml
```

Open [the local guided demo](http://127.0.0.1:8788/demo#play), [allocation map](http://127.0.0.1:8788/atlas) or [research workspace](http://127.0.0.1:8788/workspace#decisions). Stop the server with Ctrl+C. If port 8788 is busy, append `-- --port 8792` and adjust the URL.

The first build downloads the locked crates. After that, Cargo can use `--offline` with a populated cache. The binary embeds the web UI and recorded Mainnet examples. No environment variables, API keys, database setup, Node.js, Python, wallet or account are required to run the demo.

The local app starts in archive mode. The hosted app reads newer observations collected every five minutes. Both label the data source and time. The guided tour uses a fixed example so reviewers can repeat it. The hosted history and the competition recording cover different time windows.

## Try a treasury decision

1. Select **AQUA** on the map. Orange links identify pools that exceed the cost ceiling before funding. The issuer workspace assigns the full budget to AQUA’s four native markets. Compare the plan with its own equal split, then run the issuer replay. The market list, PDF and JSON use the selected scope.
2. Choose **All markets** to reset the scope. Enter a budget of **100,000 USDC**, a **100 USDC** trade, a **1%** cost ceiling and a **50%** withdrawal. Select **Capital efficiency** and run the scenario across all nine markets.
3. Compare unfunded, equal-split and targeted coverage. Select **AQUA / USDC** to see both deposit amounts, the pool ID, issuer addresses and observed ledger. Download the allocation PDF.
4. Run the historical comparison. Check how many hourly intervals each strategy can use, then export the JSON. Repeat with a 90% withdrawal or the resilience objective.

## Choosing an allocation objective

The [allocation map](https://depthatlas.xyz/atlas) and [performance page](https://depthatlas.xyz/performance) use the same decision engine. A scope is either all nine markets, native XLM or an exact asset code and issuer. Select the asset on the map or in **Issuer workspace**. Each issuer scenario has a separate budget. Adding them together would count capital twice.

| Objective | Decision rule |
| --- | --- |
| Capital efficiency | Maximize the number of passing markets with the fewest of 90 slices. Leave the remainder idle. |
| Max coverage | Start with the same recoveries. Improve the weakest funded margin while another slice helps. |
| Resilience | Require each recovery to survive the largest recent decline in pool depth and price shocks of ±20%. Add one spare slice to each funded recovery where affordable and useful. |
| Demand | Choose the affordable subset with the highest combined activity score. An affordable priority pair goes first, including when volume is missing or below the floor. |

**Risk.** Depth is the geometric mean of the two reserves. The plan replays up to six recent hourly changes against today's reserves. Each market shows the root mean square change, largest drop and how many of those shocks breach the limit. Exposure counts each affected deposit once. These are small historical samples. The budget steps show the lowest slice count for each coverage level before demand filters and spare slices. The grid changes when the budget changes.

**Demand.** The score combines 80% of observed volume share, marked in Circle USDC, and 20% of the share of reported five-minute trade intervals over the prior six hours. Multiply by the smaller of 1 and the number of reported intervals divided by 12. This is an activity proxy. Missing bars can bias it. The default 1% floor compares observed volume with the first qualifying deposit. Missing volume, zero volume and below-floor markets receive no automatic demand funding. Volume coverage measures the share of observed volume in passing markets. The replay aggregates only hours with data for every scoped market and positive total volume. Overlapping windows reuse observations.

**Replay.** Each hourly decision uses only evidence available then. Recorded history loads up to six extra hours for depth estimates. The 12-hour archive starts with no prior depth changes. A gap skips both adjacent tests. All strategies use the same next-hour reserves and withdrawal without additional price or depth shocks at scoring time. Off-target capital is the simulated deposit in markets that miss the limit. It does not estimate financial loss.

Alongside equal, pool value and volume weights, **Nearest three** divides the cap among up to three failing markets closest to the threshold. **Buffered** adds one spare slice per recovery to capital efficiency when useful and affordable. On the separate 12-hour archive with the example above, capital efficiency passed **71/108**, equal split **36/108**, nearest three and buffered **72/108** each. Compare spend as well as passes. These results are specific to this window.

For reproducibility, export the plan and the historical comparison separately. The JSON includes the parameters, asset identifier, observation time, market keys and report hash. The Rust routes select the new model with `allocator=v2` in the JSON body of `POST /api/scanner` and `POST /api/performance`. Replay requires the same observation timestamp. A change of recording slot requires a refresh. The original research workspace, guided demo and dated competition files retain their earlier methodology.

## What the model found

On **18 December 2026 at 06:30 UTC**, the recorded scenario above put **6 of 9 markets** within the cost limit using 72,222.22 USDC of modeled deposits. Equal funding covered **3 of 9**. For AQUA / USDC, the modeled cost went from 1.75% before funding to 1.10% with equal funding and 0.98% with targeted funding.

We also tested earlier allocations at the next hourly observation. A pass means the modeled costs in **both directions** stayed within the ceiling for one market at one evaluation time.

| Comparison | Matched hours | Alternative passes | DepthAtlas passes |
| --- | ---: | ---: | ---: |
| Equal split | 22 | 66 / 198 | 131 / 198 |
| Pool value weights | 22 | 66 / 198 | 131 / 198 |
| Prior volume weights | 18 | 54 / 162 | 108 / 162 |

Two of 24 requested hours lacked eligible endpoints. The volume comparison required observations for every pair and used fewer hours. At 11:30 UTC on December 17, a funded SSLX / USDC position reached 1.0049%, just above the limit. These short, related observations measure simulated market coverage. They cannot establish future performance, investment returns or customer demand.

[Read the method](submission/Full-Orbit/evidence/Method.md) · [Inspect the allocation](submission/Full-Orbit/evidence/depthatlas-allocation.pdf) · [Compare six withdrawal levels](submission/Full-Orbit/evidence/sensitivity.csv) · [Inspect hourly outcomes](submission/Full-Orbit/evidence/hourly.csv)

## How it works

- **Observe.** The Rust recorder reads public Stellar Mainnet data. Asset codes and issuers are tracked together, including the two distinct USDC assets. The history layer records gaps and observation times. The web server can read this history separately from the recorder.
- **Stress.** A hypothetical withdrawal reduces existing reserves. The model prices a trade in both directions. The resilience objective also considers price changes of ±20%.
- **Allocate.** The planner divides a cap into 90 slices. For each market it finds the smallest proportional deposit on that grid that satisfies the cost limit. The default capital efficiency policy funds the least expensive recoveries first and leaves unused capital when the next recovery exceeds the remaining budget.
- **Replay.** The engine chooses allocations from earlier observations and carries the modeled position forward using the changed reserve ratio. It skips missing hourly endpoints and evaluates each alternative on matched hours.

The native-pool comparison excludes order books, split routes and Soroban pools. It assumes both assets are available for a proportional deposit. Acquisition costs, earned fees, arbitrage and realized execution are outside the simulation. DepthAtlas has no wallet connection, signer or transaction submission endpoint.

## Stellar evidence

Inspect the [AQUA / Circle USDC native pool](https://horizon.stellar.org/liquidity_pools/0b8aafefa1a40476e886929db7ad9ea038a5ade60584737c04045c6d018871f4), [ledger 66056813](https://horizon.stellar.org/ledgers/66056813) and [nine Horizon pool identities](submission/Full-Orbit/evidence/horizon-pools.json). Current reserves can change. A ledger reference alone does not reproduce the historical reserves.

The [Aquarius](https://stellar.expert/explorer/public/contract/CA6GAFOJCW4MGQQBUCQUSA3CLIH25G4SNKB2JHYKZCVWZTNW5VXMSC4O) and [Soroswap](https://stellar.expert/explorer/public/contract/CB3CBFWCLES4VUFXDYKH3KW6SO2XJEH3SJSPX36FHLV4I544M2CI4L63) references shown for this pair belong to third parties. DepthAtlas reads existing infrastructure. It has no project-owned contract or transaction to claim.

## Verification

Run the Rust suite and print the guided replay digest from the repository root.

```sh
cargo test --release --locked --manifest-path native/Cargo.toml
cargo run --release --locked --manifest-path native/Cargo.toml -- --check
```

The optional `frozen_readback` and `frozen_issuer_warmup_and_backtest` checks return early without a separate recorder database. That operational database is excluded from this repository. The embedded archive tests and the exported evidence below work without it.

With Node.js 22 or newer, run these independent checks without installing npm packages.

```sh
node --test tests/mainnet_web.cjs
node submission/Full-Orbit/evidence/check.cjs
```

The evidence checker recounts 4,536 strategy-market observations across six scenarios and checks nine pool identities. It verifies arithmetic and matching in the saved exports. It does not independently reprice historical reserves.

With the local server running on its default port, run the integration checks in a second terminal.

```sh
node native/tour_test.cjs
node native/workspace_test.cjs
```

## Source map

| Location | Contents |
| --- | --- |
| [native/src](native/src) | Rust HTTP server, public data recorder, SQLite history, pricing, allocation and replay |
| [web](web) | Embedded browser UI, guided demo, PDF generation and research tools |
| [native/tests](native/tests) and [tests](tests) | Rust integration tests, JavaScript tests and fixed inputs |
| [submission/Full-Orbit](submission/Full-Orbit) | Stellar Hacks Full Orbit brief and reproducible Mainnet evidence |

Some serialized policy IDs and internal strategy keys retain the earlier QuoteHive name for compatibility with archived reports. The application and public interface are DepthAtlas.
