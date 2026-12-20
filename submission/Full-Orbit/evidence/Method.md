# Evidence guide

## December 21 walkthrough

**OBSERVED** · [The two-minute walkthrough](../DepthAtlas-2026-12-21.mp4) contains two Chrome tab screencasts from the hosted Rust app with synthetic English narration and selectable [subtitles](../DepthAtlas-2026-12-21.en.srt). The first 90 seconds show the interactive archive with five chapters. The last 35 seconds show the live proposal, the review trigger, PDF download and the first-hour replay in its initial waiting state. The stream was captured at 1600 by 900 and encoded at 1920 by 1080, 30 frames per second. Only the application tab was recorded. The original December 18 video and its numbers remain separate.

**OBSERVED** · The final tour chapter uses [route-snapshot.json](route-snapshot.json), recorded at 23:25 UTC on 20 December. The first four chapters and this separate market observation have different clocks. The live portion uses the 23:40 UTC capture. [policy-comparison.json](policy-comparison.json) contains three later reports at 23:45 UTC for the same scenario, with matching books, registry and events across objectives. Run `node submission/Full-Orbit/evidence/check.cjs` from the project root. The script recomputes exported hashes and checks quote legs, selection, volumes and totals. In the tour export the three displayed deposit marks add up to 0.0000002 USDC less than their aggregate. Displayed spend and reserve add up to 0.0000001 USDC less than the cap. Each value is independently truncated at seven decimals.

**ASSUMED** · The simulations price both directions independently. The reported activity includes trading on a pair and may span multiple venues. It cannot demonstrate willingness to pay, adoption or new orders created by funding. No participant responses were collected.

## December 18 recording

**OBSERVED** · Browser recording on 18 December 2026 at 06:33 UTC. Recorded Mainnet frame at 06:30:16.590 UTC. Last eligible check at the same endpoint. The earliest eligible entry was 17 December at 08:30:27 UTC.

## Verify locally

After extraction, run `node evidence/check.cjs` with Node.js 18 or later. No packages or network are required. Expect 4,536 strategy and market rows across six scenarios and nine matched Horizon pool identities. These rows share the same underlying history. The number of distinct eligible hourly windows is 22.

The checker reconstructs valid adjacent hourly pairs from the anchors, checks decision ordering, counts costs within the ceiling, and compares wins, ties, losses and sample sizes with each report. It checks budget caps, the six snapshot comparisons and the nine pool identities. Each monetary output truncates separately to seven decimals, so the sum of k displayed deposits may differ from the displayed total by up to k minus one units of 0.0000001 USDC. The checker tests that precise bound. It does not recalculate pool prices from raw reserves or attest historical chain state.

## Files and provenance

| Artifact | Meaning |
| --- | --- |
| request.json, scanner.json | Inputs and parsed output of the recorded scenario at https://depthatlas.xyz/api/scanner. The six withdrawal cases are under fire_drill.cases. |
| depthatlas-allocation.pdf | Original PDF downloaded in the film. Its scan identifier matches scanner.json. |
| depthatlas-performance.json | Original 50% comparison downloaded in the film. The report ID starts with e255f97a. |
| replay-*.json | Additional read-only comparisons at the same observed timestamp, objective, trade size, budget and time horizon for the other five withdrawal levels. |
| sensitivity.csv, hourly.csv, allocations.csv | Tabular versions of the six comparison summaries, hourly outcomes and recorded 50% allocation. |
| horizon-pools.json | Pool identities and issuers checked against nine Horizon URLs after recording. Each row has its own check time. |
| ledger.json, pool.json | Selected Horizon fields for the example ledger and AQUA / USDC pool. The later pool read reflects ledger 66056858. Only identity and fee are compared. Reserve amounts can change. |
| take.json | Browser recording clock and click times. The MP4 trims the initial capture setup. |
| check.cjs | Independent arithmetic checks over the exported values. |

To inspect current results, open [the app](https://depthatlas.xyz/), enter the same inputs and choose Run comparison for the last 24 hours. The API uses read-only calculations via POST. The performance request includes the scanner parameters, observed_ms, exit_pct and hours. Data rolls forward. Freshness metadata includes analysis time, so even a repeated request on the same frame can have a different report ID. Use the exported artifacts to reproduce the counts exactly.

## Decision rule and outcomes

**ASSUMED** · Remove 50% of existing reserves, trade 100 USDC equivalent, cap the modeled cost at 100 basis points and set a 100,000 USDC maximum. Capital efficiency prioritizes the fewest slices needed for each additional passing market. Each proposed deposit uses both assets at the modeled reserve ratio. Units indicate maximum capital per slice. Actual marked amounts may be slightly smaller.

**OBSERVED** · At the December 18 snapshot, three markets already pass. Targeting USDx, SSLX and AQUA against Circle USDC restores three more. AQUA / LSP, AQUA / BLND and the pool pairing differently issued USDC assets are deferred. The budget remaining after the three modeled deposits is 27,777.78 USDC. It is unallocated capacity, with no realized financial saving.

Each historical decision uses information available before evaluation. The hypothetical position moves with the pool ratio into the next hour. A market passes if the modeled cost stays within the limit in both directions. The volume strategy needs a prior observation of trade activity per pair within its lookback of up to six hours. It has fewer eligible intervals. All wins count hours with strictly more passing markets, independent of the size of the difference.

**OBSERVED** · The film’s 50% case adds 65 passing market checks over equal weighting. The gain is 32.83 percentage points. All six preconfigured withdrawal levels show higher pooled pass counts than equal weighting in this sample. The scenarios reuse the same short series and cannot support a general statistical claim. At 11:30 UTC on December 17, the funded SSLX / USDC cost reached 100.48972 basis points, above the target.

**UNKNOWN** · Future coverage, customer uptake, actual trading costs, earned yield and inventory availability. The benchmark excludes SDEX order books, Soroban routes and transaction execution. The common observation ledger does not imply an atomic read. A ledger link establishes the network reference, without reproducing historical reserves by itself.

## Stellar references

- [Ledger 66056813](https://horizon.stellar.org/ledgers/66056813) closed on December 18 at 06:30:09 UTC. The Horizon hash is in ledger.json.
- [Native AQUA / USDC](https://horizon.stellar.org/liquidity_pools/0b8aafefa1a40476e886929db7ad9ea038a5ade60584737c04045c6d018871f4) is a constant product pool with a 30 basis point fee. The asset code and issuing account together identify each credit asset.
- The inspection panel also lists [Aquarius](https://stellar.expert/explorer/public/contract/CA6GAFOJCW4MGQQBUCQUSA3CLIH25G4SNKB2JHYKZCVWZTNW5VXMSC4O) and [Soroswap](https://stellar.expert/explorer/public/contract/CB3CBFWCLES4VUFXDYKH3KW6SO2XJEH3SJSPX36FHLV4I544M2CI4L63) for this pair. These external references are excluded from the model. No contract deployment or transaction is attributed to DepthAtlas.
