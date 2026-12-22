# Treasury decision • 21 December 2026, 23:45 UTC

[Interactive case](https://depthatlas.xyz/decision) · [Frozen input](../../native/decision.json.gz) · [Output](../../native/decision-result.json) · [Verifier](../../native/src/receipt.rs)

## Reproduce

Run from the repository root with Rust 1.98 and a C toolchain. The first build downloads Cargo dependencies. Append --offline before the double dash when cached.

```sh
cargo run --release --locked --manifest-path native/Cargo.toml -- --verify-decision
```

The command prints a JSON receipt and exits nonzero on changed input or a mismatch against the original route observations. The release test also compares the complete output against the web artifact. Open /decision for the precomputed result. No database or RPC is needed to run this case.

The gzip contains 31 hourly anchor positions including six warm-up hours, normalized reserves and issuer identities, observed activity and capture IDs, plus four matched order books and their venue context. Missing anchors stay null. The three entries end at 21 December 23:45 UTC and start one, six and 24 hours earlier. The collector's closed cycles were read via Rust from a verified SQLite backup. Context comes from the recorded book archive. No production database is shipped. The inputs begin after collector normalization. Reproduction verifies modeled quotes and deposits, not historical RPC authenticity.

For each window the verifier hashes a compact JSON array containing entry ID, exit ID, entry allocation rows, route result and buffered-native result. The three expected SHA-256 digests were calculated from the corresponding last windows of the earlier hosted exports. Entry and exit IDs bind capture IDs to the book and context. The first comparison fixes the old claims independently from the web output. The additional methods are evaluated on those same recordings. Verify deployment revision at /api/status and match a cached replay by its input ID, parameters and build.

## One decision, three earlier tests

The **current case** has a 100,000 USDC ceiling, 100 USDC independent tickets, a 100 bps limit versus the native reserve ratio and a simulated 50% native withdrawal. Five markets already pass. Capital efficiency models 85,555.56 USDC in deposits to reach eight. The extra markets represent only 16.15 USDC out of 109,858.63 of observed six-hour pair activity. The demand policy at a 1% minimum turnover proposes zero. The decision is **WITHHOLD**. Activity is a proxy and can include other venues. It cannot be counted as realized savings or unique incremental orders.

The separate replay asks how earlier decisions fared at this endpoint. Only one matched window per horizon is embedded. The live reader tests up to 12. More than one hourly window can share much of the same market history.

| Earlier entry | Best route at exit | Original venue and split still pass | Same best | Native with buffer | Thin margins | Flat buffer |
|---|---:|---:|---:|---:|---:|---:|
| 1 h | 8 | 8 | 5 | 6 | 8 | 8 |
| 6 h | 8 | 8 | 6 | 6 | 8 | 8 |
| 24 h | 6 | 6 | 3 | 7 | 8 | 8 |

Of nine markets, eight passed each route plan at entry. The 24 h plan spent 85,555.56 USDC and lost SSLX/USDC by 0.16691 bps and AQUA/LSP by 0.6118304 bps. Buffered native used 75,555.56 USDC. Both trial buffers used 87,777.78 USDC and selected identical deposits. The illustrative recovery is in-sample. No advantage over a simple buffer has been established.

- Thin margins tries one unused slice per passing funded market with less than 2 bps of headroom, smallest margin first. Retain a change only if its entry quote improves and no existing pass disappears. The flat policy assigns the same extra slice count in fixed market order. Distinct matched comparisons require different deposits and costs within 0.00001 USDC. No future price enters selection.
- Loss of external liquidity is evaluated again at exit. Screen status is separate from passing quotes. A gap is excluded, never scored as a failure or filled with nearby evidence. The count of non-overlapping windows helps expose dependence. No continuous guarantee between endpoints is implied.
- Missing checks or activity defer the decision. A hard risk hold withholds deposits. A zero plan or less than one percentage point of incremental activity withholds new capital. A priority without a stated basis cannot turn a below-threshold restoration into a funding recommendation. FUND means a candidate for review. It grants no execution authority.
- The on-screen vote stays in the page. It is not a user study. The [pilot worksheet](Validation.md) remains available. Collect separate prospective evidence on at least five new non-overlapping days and compare equal spending before considering any default change.

## Economic review and validity

The allocator proposes technically feasible deposits. The separate economic-v1 gate compares their additional six-hour activity with scoped activity, the nine-market total and capital proposed. Percentage points use the same numerator in both scopes. A missing denominator stays unknown. The capital metric expresses USDC of newly covered activity per 100 USDC modeled. It is neither P&L nor yield.

For each funded pair the review requires confirmation on both asset prices, 72 checked five-minute intervals and at least 12 active intervals. A valid empty Horizon response counts as an interval without a record. A missing fetch stays unknown. The frozen case predates interval counts, so unknown completeness stays visible. The ordinary rule requires at least one ticket of activity per funded pair, at least 1% turnover or the higher selected floor, and a one-point gain in scope. The same turnover floor applies to added activity across the ordinary plan. These are conservative product settings. No empirical optimality is claimed.

Market impact allows a priority for the simulation. An issuer launch or service commitment can waive demand thresholds for that restored pair and the overall gain test. Other funded markets retain their individual demand checks. Price uncertainty, sparse activity, missing data, risk holds and expired reviews cannot be waived. A public regression covers two USDx observations on 22 December at 01:45 and 01:50 UTC. Each had 0.0022284 USDC observed against 28,888.8888886 USDC proposed. Both now defer despite 100% local reach.

The scanner checks the deadline again after computation. Current status ends at the next five-minute boundary, including equality. This lifecycle is independent of freshness v2 for ingestion. The planner refreshes on return, polls pending evidence and recomputes before exporting. A changed input ID or decision requires another review. The dated JSON wraps an unchanged report and its hash. Historical reports and the frozen walkthrough cannot authorize an action.

## Seven daily observations

Select **7 daily checks** in Route funding. With the current scanner parameters and observed_ms, request /api/performance with hours 168 and route_horizon 24. Other route horizons use the existing 72-hour source. Daily observations use seven exact consecutive UTC intervals at 03:00 with a six-hour entry lookback. A skipped or unverifiable endpoint stays a gap. The manifest includes dated bounds, paired costs, entry and exit identifiers, comparison hashes and the method revision. Top-level hashes bind settings and source material.

The prospective period starts on 22 December 2026 at 03:00 UTC. Earlier checks remain retrospective. Five complete days can first exist on 27 December at 03:00 UTC. A difference of up to 0.00001 USDC counts as matched spend. Only different allocations with matched spend count toward the five paired days for review. Identical deposits provide no superiority evidence. Adjacent windows share a boundary. They cannot establish statistical independence. Download the JSON within the rolling seven-day window. No default changes automatically.

## Stellar trace

Ledger reference **66121063** accompanies the frozen frame. Inspect AQUA/Circle USDC in the Verify step. The two Aquarius identifiers below come from third-party quotes. Search each identifier on the public explorer and compare the recorded leg, asset issuer and direction in the JSON. A current state lookup alone cannot recreate a historical price.

- [Aquarius buy pool](https://stellar.expert/explorer/public/contract/CA6GAFOJCW4MGQQBUCQUSA3CLIH25G4SNKB2JHYKZCVWZTNW5VXMSC4O) carries 90% with native liquidity supplying 10%.
- [Aquarius sell pool](https://stellar.expert/explorer/public/contract/CCY2PXGMKNQHO7WNYXEWX76L2C5BH3JUW3RCATGUYKY7QQTRILBZIFWV) carries 90% with SDEX supplying 10%, followed by XLM conversion on SDEX.

These are read-only counterfactuals. A combined Classic and Soroban quote does not establish atomic execution, fill probability, fair value or return. Both assets and the modeled liquidity are assumed available.

## Provenance

The owner authorized MIT for original DepthAtlas software. Third-party data, trademarks, upstream packages, protocol contracts and media retain their respective rights. The repository retains compatibility names from earlier development. The public project history begins on 18 December 2026. The decision verifier, funding review, time comparisons and interactive case were added on 22 December. Earlier work and later revisions are distinguishable by commit. Commit dates cannot attest when every underlying asset originated. AI assisted implementation, testing and documentation. Earlier narrated video material remains separately dated.
