# DepthAtlas

**Which Stellar pools should receive liquidity first?** DepthAtlas helps token issuers, protocol teams and treasury reviewers test how many markets a limited budget can bring below a trading cost threshold.

[Try the decision](https://depthatlas.xyz/decision) · [Watch the 90-second recording](https://github.com/duclucky/DepthAtlas/raw/refs/heads/main/submission/Full-Orbit/DepthAtlas-2026-12-22.mp4) · [English subtitles](submission/Full-Orbit/DepthAtlas-2026-12-22.en.srt) · [Two-page brief](submission/Full-Orbit/DepthAtlas-Judge-Brief.pdf) · [Mainnet planner](https://depthatlas.xyz/atlas) · [Compare strategies](https://depthatlas.xyz/performance)

![DepthAtlas showing nine Stellar markets and their exposure to a simulated liquidity withdrawal](submission/Full-Orbit/application/Video-cover.png)

## Should the issuer fund three more markets?

At 21 December 2026 23:45 UTC, the model moves from five passing pairs to eight with 85,555.56 USDC. Those three markets add only 0.0147 percentage points of observed activity. **Withhold** is the review outcome. The hosted planner compares four policies and no funding on one recording. The JSON includes the decision reason, funding alternatives, headroom, expiry and evidence fingerprint.

[Recompute the case and inspect the 24-hour loss](submission/Full-Orbit/Decision.md). With locked dependencies already downloaded, verify offline in one command.

```sh
cargo run --offline --release --locked --manifest-path native/Cargo.toml -- --verify-decision
```

The original paths, reoptimized quotes, removal of external venues and matched-spend buffer tests answer different questions. The experimental buffer ties a simple alternative on the fixed case. It remains a comparison.

The 22 December browser recording uses the frozen Rust case and synthesized English narration. The [previous video](https://youtu.be/c-vaCk8wiBU) and [earlier interactive study](https://depthatlas.xyz/demo#archive) show an older dated scenario. The original guided link now opens the treasury decision.

### Review an issuer without losing context

Select an issuer in the planner. The review shows both local and nine-market reach, activity per 100 USDC proposed, missing intervals and price checks. A priority can change the simulation. Funding review also requires a documented basis and sufficient evidence. Use the dated export for an old frame. A current export recomputes the decision and pauses if evidence changes.

Under Route funding choose **7 daily checks** for disjoint 24-hour intervals. Gaps, identical plans and distinct matched-cost tests are reported separately. Five prospective days cannot finish before 27 December 2026 at 03:00 UTC. [Review the policy and replay protocol](submission/Full-Orbit/Decision.md#economic-review-and-validity).

## When is zero funding a useful answer?

[Compare three complete reports](submission/Full-Orbit/evidence/policy-comparison.json) from the same 20 December 2026 23:45 UTC observation. Each uses a 100,000 USDC cap, 100 USDC trade, 100 bps limit and a 50% native withdrawal. Five of nine markets pass without new capital. These are independent simulations.

| Route objective | Proposed USDC | Passing pairs | Direct native stress passes | Added volume coverage |
| --- | ---: | ---: | ---: | ---: |
| Capital efficiency | 85,555.56 | 8 | 3 | 0.06092 pp |
| Market impact | 0.00 | 5 | 3 | 0.00000 pp |
| Resilience | 85,555.56 | 6 | 6 | 0.04921 pp |

The three extra markets under capital efficiency accounted for 116.38 USDC out of 191,034.44 USDC in reported six-hour activity. With no priority override, none of the candidate recoveries met the 1% turnover floor. Market impact therefore kept all capital idle. Resilience chose a different set of deposits to withstand the disappearance of external venues. The table measures the change in the share of activity covered, in percentage points. It cannot predict new demand.

At 23:45 the capital plan included AQUA / LSP and left AQUA / BLND unresolved. The earlier 23:25 example below chose the opposite pair. Both policies used the same scenario settings. Quotes and reserve marks can change which deposit fits the budget. These are two decisions on different recordings, separate from a walk-forward test of a fixed plan.

## Test a route before funding it

The [recorded case](submission/Full-Orbit/evidence/route-snapshot.json) comes from the hosted capital policy on 20 December 2026 at 23:25 UTC. With a 100,000 USDC budget, a 100 USDC order, 100 bps ceiling and 50% native withdrawal, five markets passed before route funding and eight after 85,555.56 USDC of modeled deposits. The AQUA purchase used Aquarius. The sale split between Aquarius and the native pool before converting XLM to Circle USDC on SDEX. AQUA / USDC needed no new capital, while AQUA / LSP still missed the limit. Chapter five of the demo uses this dated export independently of its first four chapters. It predates the new risk screen.

### Route history

Open [Route funding](https://depthatlas.xyz/atlas#capital-network) and choose **After 1h**, **After 6h** or **After 24h**. The Rust collector keeps the original five-minute SDEX books and context including AXIS depth, Aquarius probes, price evidence and Horizon quotes for 30 days. Mainnet pool snapshots in SQLite supply Soroswap and Aquarius reserves. The UI regenerates order-size-specific quotes and routes from those recorded inputs through Rust. It does not assume historical fills. The separate native replay retains the original methodology.

Each run checks 12 hourly end slots aligned to the current recording. A match needs the exact earlier and later native frames, nine validated order books and both matching context files. Individual external venues can still be missing and are screened at each endpoint. Missing periods are shown explicitly. The first valid 24-hour comparison requires at least 24 hours of new history. Restored reserves never recreate a missing book. The local archive has no matched route series.

At entry Rust selects the route plan, native policy, equal split, buffered native plan and zero budget. It also tests thin-margin and flat buffers. It carries deposits forward at the later reserve ratio, applies the same native withdrawal and reprices all seven on the same later graph. Retained coverage counts initially passing pairs still inside the limit. **Same best** also requires matching assets, venue descriptions and splits in both directions. A better competing quote can change the winner even when the original path survives. Windows can overlap. Download JSON to inspect entry and exit IDs, funding, individual legs and costs.

The read-only request uses the scanner parameters with `allocator=v2`, `dataset=history`, `hours=72`, the matching `observed_ms` and one `route_horizon` of 1, 6 or 24 at `POST /api/performance`. The larger input window provides lookback. The report uses only the 12 requested endpoints. Combining this option with retrospective reconstruction is rejected.

### Treasury route proposal

Choose **Capital efficiency** to fund inexpensive shortfalls, **Market impact** to weight observed activity or **Resilience** to require funded markets to survive loss of all external depth, recent native reserve stress and ±20% price shocks. **Max coverage** also tries to improve direct margins with spare slices. All plans report nominal pass counts separately from stress. The JSON uses the original objective codes.

A Circle Registry mismatch, an alert on the Circle USDC mark or divergence of the two USD sources for XLM or Circle USDC puts new route funding on hold. The agreed USDC mark revalues simulated spend in dollars. A Soroswap factory mismatch excludes its quotes. Aquarius contracts with more sampled withdrawal than deposit events are excluded from routing while the signal applies. Counts do not measure net flows. Missing checks trigger review. The stablecoin comparison remains separate from the funding universe.

The **Route proposal PDF** and Plan JSON show marginal coverage by reported six-hour activity, fallback exposure, per-pair decisions and the next scheduled review. A gain below one percentage point invites a demand review. Missing volume stays unknown. A small gain can still matter for a launch, but requires a separate justification. Recheck the live plan after a new recording or loss of a venue.

For an independent evaluation use the [treasury validation exercise](submission/Full-Orbit/Validation.md). No customer adoption or realized return is claimed.

## How to run

Install stable Rust with Cargo and a C toolchain for bundled SQLite. The project uses Rust 2024 and was tested with Rust 1.98. On Windows, use the MSVC toolchain with C++ Build Tools. On Ubuntu, install `build-essential` alongside Rust.

From the repository root, one command starts the local app.

```sh
cargo run --release --locked --manifest-path native/Cargo.toml
```

Open [the local treasury case](http://127.0.0.1:8788/decision), [the earlier guided demo](http://127.0.0.1:8788/demo#archive), [allocation map](http://127.0.0.1:8788/atlas) or [research workspace](http://127.0.0.1:8788/workspace#decisions). Stop the server with Ctrl+C. If port 8788 is busy, append `-- --port 8792` and adjust the URL.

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
| Market impact | Choose the affordable subset with the highest combined activity score. An affordable priority pair goes first, including when volume is missing or below the floor. |

**Risk.** Depth is the geometric mean of the two reserves. The plan replays up to six recent hourly changes against today's reserves. Each market shows the root mean square change, largest drop and how many of those shocks breach the limit. Exposure counts each affected deposit once. These are small historical samples. The budget steps show the lowest slice count for each coverage level before demand filters and spare slices. The grid changes when the budget changes.

**Market impact.** The score combines 80% of observed volume share, marked in Circle USDC, and 20% of the share of reported five-minute trade intervals over the prior six hours. Multiply by the smaller of 1 and the number of reported intervals divided by 12. This is an activity proxy. Missing bars can bias it. The default 1% floor compares observed volume with the first qualifying deposit. Missing volume, zero volume and below-floor markets receive no automatic demand funding. Volume coverage measures the share of observed volume in passing markets. The replay aggregates only hours with data for every scoped market and positive total volume. Overlapping windows reuse observations.

**Replay.** With **Recorded only** selected, each hourly decision uses only evidence available then. The separate retrospective option below identifies any reconstructed endpoints. Recorded history loads up to six extra hours for depth estimates. The 12-hour archive starts with no prior depth changes. A gap skips both adjacent tests. All strategies use the same next-hour reserves and withdrawal without additional price or depth shocks at scoring time. Off-target capital is the simulated deposit in markets that miss the limit. It does not estimate financial loss.

Alongside equal, pool value and volume weights, **Nearest three** divides the cap among up to three failing markets closest to the threshold. **Buffered** adds one spare slice per recovery to capital efficiency when useful and affordable. On the separate 12-hour archive with the example above, capital efficiency passed **71/108**, equal split **36/108**, nearest three and buffered **72/108** each. Compare spend as well as passes. These results are specific to this window.

For reproducibility, export the plan and the historical comparison separately. The JSON includes the parameters, asset identifier, observation time, market keys and report hash. The Rust routes select the new model with `allocator=v2` in the JSON body of `POST /api/scanner` and `POST /api/performance`. Replay requires the same observation timestamp. A change of recording slot requires a refresh. The original research workspace, guided demo and dated competition files retain their earlier methodology.

## Measuring the value of new capital

Open **Treasury decisions** after running a scenario. Choose a policy to apply it. Each row uses the same market scope and budget. Nominal and stress columns show the same two tests for every policy. Stress combines the selected withdrawal, the worst observed hourly depth drop in the lookback and price moves of ±20%. Volume in this table uses nominal costs. Demand defaults to a 1% floor and no priority unless you selected custom demand settings.

**No funding** is an explicit zero-deposit strategy. Each historical comparison matches its own eligible hours with that baseline. One pass represents one market meeting the cost ceiling in both directions at one observation.

| Measure | Meaning |
| --- | --- |
| Extra passes | Passing checks above the unfunded count |
| Volume gain | Additional observed volume in passing markets divided by total observed volume, in percentage points, on complete samples only |
| Capital saved vs equal | Mean difference in simulated deposits compared with an equal split |
| Capital per extra pass | Sum of hourly deployed amounts divided by additional passes. Undefined without additional passes |
| Modeled cost reduction | Unfunded cost minus funded cost for one independent buy and sell per market at the chosen size and nominal prices. Historical reports show the mean per tested hour |
| Savings per 1,000 USDC | Total modeled cost reduction scaled to 1,000 USDC of simulated deposits |

The cost probes are hypothetical. No compounding, fee income or executed volume is assumed. [Horizon trade aggregations](https://developers.stellar.org/docs/data/apis/horizon/api-reference/list-trade-aggregations) measure activity for an asset pair. Activity cannot be attributed to a particular pool from these bars. For the archived default scenario, 71 passing checks versus 36 unfunded means 35 additional passes.

## Comparing venues before a deposit

**Check venues** compares the unfunded native pool with alternatives using the same two trade sizes and native reference price. It selects a single venue for each direction, floors adverse costs at zero and requires a complete quote. Only the native pool is shocked. Review capital counts funded markets once where the native quote misses the nominal limit and the alternative combination passes. It flags deposits for review without changing the native plan or adding the saving to the impact estimate. No split or multi-hop routing, execution or network fees are modeled.

- **Stellar order book.** A separate Rust collector reads up to 50 [Horizon levels](https://developers.stellar.org/docs/data/apis/horizon/api-reference/aggregations/order-books/object) per side every five minutes. The reader checks the asset and issuer, ledger bounds, hash, level order, amount units and the exact recording slot. It rejects skew over 120 seconds or 30 ledgers relative to the native source. Orders can disappear. A missing side never fills a trade. The local archive contains no matched order books.
- **Soroswap.** New recordings query all nine factory mappings. Older recordings retain their original three-pair scope. Missing or unmatched pools contribute no quote. A pair can compete only after token, factory, reserve and live contract checks and a match to the [published Mainnet pair hash](https://github.com/soroswap/core/blob/2adfed2e30cdc37a9d783509be3f89c84b7a1186/public/mainnet.contracts.json). The published optimized pair artifact hashes to `18051456816b66f12e773a56f77c5794fac1b1fb7ab6e22d4fad5a412770f73e`. Following the [pair](https://github.com/soroswap/core/blob/2adfed2e30cdc37a9d783509be3f89c84b7a1186/contracts/pair/src/lib.rs) and [quote library](https://github.com/soroswap/core/blob/2adfed2e30cdc37a9d783509be3f89c84b7a1186/contracts/library/src/quotes.rs), the model rounds the 30 bps input fee up to a stroop and constant-product output down. This is a published binary match and a modeled quote. No independent source rebuild or contract invocation is claimed.
- **Aquarius.** The recorder checks on-chain token order, reserves, decimals and fee against the catalog. Constant-product examples display two fee conventions. The single-venue panel keeps both illustrative and excludes them from its ranking. The separate route model below admits selected constant-product pools after independent probes. Discovery is limited to the first catalog page.

The venue panel is a current observation, separate from historical scoring. Missing book data stays missing. Network observations are not atomic. The Rust collector publishes a three-slot cache with atomic file replacement and retains immutable versions for route replay. Hosted analysis reads it through a read-only mount.

### Paths and asset risk

Open [Paths](https://depthatlas.xyz/atlas#paths) and select a market to inspect both directions. The Rust model searches simple paths of up to three hops in the nine-market graph. Each hop considers one source or a pair of sources in 10% increments. It carries the best output forward and never revisits an asset. This is a bounded search. The withdrawal applies to every native pool. Other depth stays fixed. Quotes are independent, with no assumption that all users can consume the same liquidity. Review amounts overlap the single-venue panel. Never sum them or treat them as realized savings.

- The graph checks native reserves, SDEX, binary-matched Soroswap, [AXIS depth](https://axis.markets/docs/developers/api/rest/) and selected Aquarius pools. AXIS uses aggregate levels with full-depth, price-order, timestamp and crossed-book checks. Settlement and network costs are excluded.
- An Aquarius candidate must match WASM SHA-256 `ba2e2579b70bb3bf1df0ce47908b4c490bb17a926d3836fd5fc033e598b556b5`, fee, ledger bounds and four independent `estimate_swap` results. Each direction tests 1 and 100.0000001 units with an input fee rounded up and output rounded down. This is empirical agreement for sampled inputs. Stable pools and unmatched binaries stay out.
- [Curve references](https://depthatlas.xyz/atlas#curve) sample four pinned pools from the [Curve Stellar pool catalog](https://api2.curve.finance/get_pools/1500). The collector verifies factory, coin order, contract IDs, seven decimals and balances before requesting unsigned `get_dy` simulations for 1 and 100 units in each direction. Every accepted output has a ledger. Imbalanced pools can reject a direction or size. Missing outputs stay unavailable. These stablecoin markets have different assets from the nine allocation pairs. They supply comparisons only and never enter a funding decision.
- Separately, Horizon strict-send probes use **100 source units** in each direction before stress. They are references for that recording, independent of the form amount. Links request new quotes. Exact asset identities include the issuer.
- The sidecar checks the same five-minute slot, up to 120 seconds and 30 ledgers from the matching native source. Missing or late context does not block native analysis. **Plan JSON** carries route legs, probe evidence, flags and price timestamps. The standard historical comparison scores native pools. Route history runs separately.
- The independent USD check uses [Stellar oracle providers](https://developers.stellar.org/docs/data/oracles/oracle-providers) Reflector (external symbol) and RedStone (Stellar asset) for XLM and Circle USDC. An external symbol is a reference, without issuer attestation. The local screening policy rejects future prices, prices older than 15 and 60 minutes respectively, or disagreement over 1% of the mean. These are app limits, not provider SLAs. A 1% gap triggers review when exceeded for the USDC peg or a comparable market. The [Reflector DEX feed](https://orchestrator.reflector.network/config) is a separate [SEP-40](https://reflector.network/docs/interface) source. The reader checks the base, supported assets, precision and exact Stellar contract. It can provide AQUA and SSLX prices in Circle USDC. A dollar conversion requires the paired Circle USD check. Separately, each asset can show a two-sided SDEX midpoint against an already priced asset. The reader rejects crossed books, does not chain midpoint conversions and flags spreads above 500 bps. Neither a single DEX feed nor a midpoint counts as two independent USD prices. Uncovered assets stay unknown. Issuer controls come from matched Horizon asset records. Flags describe powers, never proof of exercise or a safety rating.

### Route funding and market checks

[Route funding](https://depthatlas.xyz/atlas#capital-network) recomputes a second budget for the selected markets. It answers a specific question. Which native deposits are still needed to pass **both** buy and sell tests when other liquidity is available?

1. Quote the selected trade in each direction after the native withdrawal. A passing direction can already use a direct, split or indirect path.
2. Sweep 0–90 equal budget slices per market. Reprice the funded native pool, including splits with eligible sources. Cache the external part of each split. Keep the first deposit size that clears both directions.
3. For capital efficiency, fund the lowest slice requirements first, with exact modeled spend then catalog index as tie breakers. Keep unused capital. Reprice the whole graph with all selected deposits and report actual post-plan passes, legs and intermediate asset usage.

The capital efficiency policy maximizes the number of individually affordable thresholds on that grid. Joint effects across pools can change the final count. No global optimum over shared paths, concurrent fills or adversarial withdrawals is claimed. Each direction consumes depth independently. Scores reflect nominal coverage, even when the native comparison uses resilience or demand. The alternative and its evidence are in `venue_review.paths.allocation` in Plan JSON. Route replay reads retained observations separately from the rotating cache.

[Network checks](https://depthatlas.xyz/atlas#network-evidence) use the same five-minute observation boundary. Missing or stale context is excluded. The checks never unlock signing or execution.

- **Contract activity.** Request [queryEvents](https://developers.stellar.org/docs/data/apis/rpc/api-reference/methods/queryEvents) for four pinned Curve contracts and up to five Aquarius candidates with four matched probes. The beta scan uses ledger checkpoints and cursors. Only a method-not-found response at startup enables [getEvents](https://developers.stellar.org/docs/data/apis/rpc/api-reference/methods/getEvents) on the same RPC. It reads a bounded window of 360 ledgers ending two ledgers behind the sampled Horizon head, subject to provider retention. Batches contain up to five contracts with at most six pages of 80 records each. Duplicate IDs, invalid XDR, a missing checkpoint, a truncated scan or an out-of-range response invalidate the result. Identified swap, deposit and withdrawal topics are counted by contract. Other topics are separate. This is a rolling sample, so successive windows can overlap. Never sum them or treat event counts as token volume.
- **Bell.** Decode the [Protocol 30](https://stellar.org/blog/developers/bell-protocol-30-upgrade-guide) ledger header, recompute its SHA-256, match sequence, version and Horizon timestamp, and require the millisecond extension to agree with its whole seconds when present. If absent the display declares second precision. This checks consistency within the response, without independently validating consensus.
- **Stellar Registry.** Use the [Mainnet root](https://github.com/stellar-registry/ui/blob/main/app/lib/network.ts) and unsigned `fetch_contract_id` reads to resolve two [registered names](https://github.com/stellar-registry/contracts/blob/main/contracts/registry/mainnet/README.md) through their subregistries. Match Circle USDC to the Stellar asset executable and Soroswap Factory to its [published address and WASM hash](https://github.com/soroswap/core/blob/2adfed2e30cdc37a9d783509be3f89c84b7a1186/public/mainnet.contracts.json). The [0.0.2 source package](https://github.com/soroswap/core/blob/2adfed2e30cdc37a9d783509be3f89c84b7a1186/contracts/factory/Cargo.toml) identifies the pinned repository revision. A hash match does not prove a reproducible build. A failed resolution never substitutes a new address.

[Stablecoin comparison](https://depthatlas.xyz/atlas#curve) separates USDC, USDT0 and PYUSD from EURC and EURQ. Compare 16 directed size checks across the two currency groups. The highest available output wins for a given input amount and direction. A reverse quote is a separate equal-size check. Reserve weights assume equal unit values. The output depeg slider discounts the fixed quote by 0, 1, 3, 5, 10 or 20 percent. Signed loss in bps is 10,000 times one minus discounted output divided by input. A negative value is a premium. This scenario does not predict pool repricing, imply redemption at par or route a hypothetical new token through a live stablecoin pool.

### Issuer launch lab

Try [the launch lab](https://depthatlas.xyz/atlas#launch) with USDQ, a 250,000 USDC budget, 5,000 USDC trade, 40% withdrawal and 50 bps limit. Compare the default result with a 5% price loss. Download the PDF or JSON. A price loss affects the hypothetical asset relative to the original target. It is independent of current oracle readings.

Both sides count toward the budget. The model tests a balanced 30 bps constant-product pool against Circle USDC, a 30 bps pool using the recorded XLM/USDC bridge, and (at a target of 1) an illustrative two-coin StableSwap invariant with Ann 200 and a 4 bps output fee. The last case is a model only. No deployment, live Curve quote, supply issuance or redemption is implied. After proportional withdrawal the model scales each normalized side by the square root of the remaining price fraction, reprices at the stressed mark and reserves one output stroop for rounding. This is a stylized price shock, not a simulation of arbitrage or actual stable-pool imbalances.

Both directions must clear the limit against the original price. Whole-USDC binary searches cap capital at the lesser of 1 billion and twice available inventory value, and trade size at 10 million. Rounding can affect boundary estimates. The preferred design uses the lowest estimated stressed capital among current passes. Only the XLM bridge varies with observations. Its pass count resets the hypothetical pool at each available hourly observation. The 12-hour archive has 13 endpoints. Hosted runs request 24, 72 or 168 hours and skip missing endpoints. The report lists the capture IDs used.

### Recording and recovery

The single SQLite writer and the separate book collector run outside the async HTTP runtime. A 185-second job deadline exits the isolated service on a stalled worker. The host restart policy recreates the process and the writer lock fences previous attempts. The collector publishes books before optional context. Public RPC calls are limited to network and ledger reads and unsigned simulations of `decimals`, `lastprice`, `assets`, `base`, `estimate_swap`, `config`, `get_balances`, `fetch_contract_id` and `get_dy`. Optional readers space simulation requests by 850 ms per process. Simulation results requesting authorization or restoration are excluded. No transaction is signed or submitted.

If recorded data is unavailable on first load, the dashboard labels a fixed archive and offers **Retry Mainnet**. A later failure pauses the active analysis. The archive never fills historical gaps. **Observed incident, December 18–20, 2026 UTC.** The old recorder twice stalled on its 129th five-minute cycle. The loop ran blocking clients inside a Tokio main future that never yielded. Each startup consumed a unit of the cooperative budget through a oneshot receive. At 128 units the next ready startup signal stayed pending. The client startup wait has no deadline, so the HTTP timeout could not stop it. This reproduced offline with the locked [reqwest client](https://docs.rs/reqwest/0.12.28/src/reqwest/blocking/client.rs.html) and [Tokio scheduler](https://docs.rs/tokio/1.54.1/src/tokio/task/coop/mod.rs.html). The release regression `collector_survives_cooperative_budget` exercises the exhausted budget and 160 worker starts without network traffic. Both periodic collectors and the single tick now use synchronous entry points. A missing upstream candle can still produce a closed partial cycle. After two transport or server failures a candle request gets at most one extra attempt with a 25-second timeout, only when at least 27 seconds remain before slot + 120 seconds. Rate limits and invalid data do not trigger that retry. Logs identify the source index, slot and error class. A closed partial cycle stays partial. Readiness remains strict.

**Retrospective reconstruction.** The two bounded gaps span 482 five-minute slots. For each pool, ordered Horizon effects must agree with both stored boundary captures, including reserve amounts and total shares. The December recovery read 708 pages, matched 26,221 pool effects and reconstructed 4,338 pool states using the last change at or before each slot. A separate query recovered 2,791 five-minute trade aggregates, including missing bars in partial cycles. Intervals without evidence remain empty. This cannot recreate historical order books, oracle reads or original receipt timestamps.

The history charts display these observations separately. In Performance or the launch lab, choose **Include reconstructed** for a retrospective comparison. Reports distinguish the historical time from retrieval time. Recovered candles never supply volume weights. Recorded cycles retain their original status. No replacement is allowed for the current frame, live pricing or readiness. The 168-hour view may still predate the first recording.

To reproduce against a **read-only recorder snapshot** containing the original boundaries, run the following commands in a private working directory. The first two require public Mainnet reads and fresh output paths. Rerun with the same paths after a rate limit to reuse completed pages and batches. Verification is offline.

```sh
depthatlas --recover history-v1.sqlite3 recovered-v1.json
depthatlas --recover-bars history-v1.sqlite3 recovered-bars-v1.json
depthatlas --verify-recovery history-v1.sqlite3 recovered-v1.json recovered-bars-v1.json
```

Mount the verified files under `/books` read-only for the hosted server and restart that server to load a new archive. Files include integrity hashes, not third-party signatures. `GET /api/status` reports `historical_recovery`. Only historical allocator v2 performance and issuer v1 launch requests accept `include_recovery: true`. Omit the field for recorded-only results.

## Reviewing a treasury decision

**Saved scenarios** stores up to 12 snapshots locally in the current browser. Reopen one to apply its scope, settings and data source. Changes in cost, coverage and deposit size are shown only for matching inputs and markets. Saved snapshots are editable browser data and are not authenticated reports. The review queue compares adjacent hourly native observations. A new breach takes precedence over a depth drop of at least 5%, then a nominal unfunded cost increase of at least 10 bps. Missing endpoints display no comparison. Flags are computed on refresh. No notifications are sent.

Download the **Native PDF** for the four-policy comparison, review queue and incremental benefit. The **Plan JSON** includes the input parameters, individual quotes, excluded venues, evidence identifiers and alert values. **Export JSON** under Performance contains the hourly counterfactuals and strategy summaries. The original guided tour and competition evidence remain fixed historical examples.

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

The native funding replay excludes order books, split routes and Soroban pools. The separate venue review checks alternatives at the current observation. It assumes both assets are available for a proportional deposit. Acquisition costs, earned fees, arbitrage and realized execution are outside the simulation. DepthAtlas has no wallet connection, signer or transaction submission endpoint.

## Stellar evidence

Inspect the [AQUA / Circle USDC native pool](https://horizon.stellar.org/liquidity_pools/0b8aafefa1a40476e886929db7ad9ea038a5ade60584737c04045c6d018871f4), [ledger 66056813](https://horizon.stellar.org/ledgers/66056813) and [nine Horizon pool identities](submission/Full-Orbit/evidence/horizon-pools.json). Current reserves can change. A ledger reference alone does not reproduce the historical reserves.

The [Aquarius](https://stellar.expert/explorer/public/contract/CA6GAFOJCW4MGQQBUCQUSA3CLIH25G4SNKB2JHYKZCVWZTNW5VXMSC4O) and [Soroswap](https://stellar.expert/explorer/public/contract/CB3CBFWCLES4VUFXDYKH3KW6SO2XJEH3SJSPX36FHLV4I544M2CI4L63) references shown for this pair belong to third parties. DepthAtlas reads existing infrastructure. It has no project-owned contract or transaction to claim.

## Verification

Run the Rust suite and print the guided replay digest from the repository root.

```sh
cargo test --release --locked --manifest-path native/Cargo.toml
cargo run --release --locked --manifest-path native/Cargo.toml -- --check
```

[CI](.github/workflows/verify.yml) runs locked release tests, formatting, client checks, evidence verification and a local app smoke test on Ubuntu. No wallet, live RPC, operational history or deployment credentials are needed. Offline randomized tests generate 20,000 AMM and deposit cases against integer arithmetic, 96 allocation scenarios, 2,048 sets of nine thresholds checked against every subset, and 4,096 mutated RPC event records. This is seeded fuzzing and property testing. It does not measure coverage. To reproduce the variable arithmetic cases, set `DEPTHATLAS_SEED` to the decimal Actions run ID and run `cargo test --release --locked --manifest-path native/Cargo.toml --test properties`.

The optional `frozen_readback` and `frozen_issuer_warmup_and_backtest` checks return early without a separate recorder database. That operational database is excluded from this repository. The embedded archive tests and the exported evidence below work without it.

With Node.js 22 or newer, run these independent checks without installing npm packages.

```sh
node --test tests/mainnet_web.cjs
node submission/Full-Orbit/evidence/check.cjs
```

The evidence checker verifies the route export and three policy hashes, reconciles deposits at seven decimal places, and recomputes the change in activity coverage. It also recounts 4,536 strategy-market observations across six scenarios and checks nine pool identities. It verifies arithmetic and matching in the saved exports. It does not independently reprice historical reserves.

With the local server running on its default port, run the integration checks in a second terminal.

```sh
node native/tour_test.cjs
node native/workspace_test.cjs
node native/intelligence_test.cjs
```

The intelligence check runs the served JavaScript against the running Rust app in a Node VM. It covers the initial archive fallback, route scope, asset coverage, launch report, PDF structure and depeg case. To explicitly test public read-only sources, run `cargo test --release --locked --manifest-path native/Cargo.toml --lib venues::probes -- --ignored --nocapture`. Run the same command with `soroban::stable_references` for Curve and price feeds. Run all four public probes sequentially with `cargo test --release --locked --manifest-path native/Cargo.toml --lib -- --ignored --test-threads=1` to include the registry, header and event checks. These opt-in probes depend on network and third-party availability.

The optional `node native/atlas_test.cjs 8788` browser suite requires Puppeteer and Edge. Set `EDGE_EXE` to your browser executable outside Windows. It uses an isolated browser profile to check issuer scope, local scenario storage, venue review, mobile widths, PDF generation and the replay.

## Source map

| Location | Contents |
| --- | --- |
| [native/src](native/src) | Rust HTTP server, public data recorder, SQLite history, pricing, allocation and replay |
| [web](web) | Embedded browser UI, guided demo, PDF generation and research tools |
| [native/tests](native/tests) and [tests](tests) | Rust integration tests, JavaScript tests and fixed inputs |
| [submission/Full-Orbit](submission/Full-Orbit) | Stellar Hacks Full Orbit brief and reproducible Mainnet evidence |

Some serialized policy IDs and internal strategy keys retain the earlier QuoteHive name for compatibility with archived reports. The application and public interface are DepthAtlas.

## License

Original software is available under the [MIT License](LICENSE). Third-party data, media and dependencies retain their own rights. See [evidence and provenance](submission/Full-Orbit/Decision.md).
