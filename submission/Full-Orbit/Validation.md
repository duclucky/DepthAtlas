# Treasury decision exercise

**PROPOSED** · A reproducible usability test for issuer treasury and liquidity teams. The project has no participant results on file. The application collects no responses.

## Decision

Which native deposits would you request if half the native reserves left? Use a combined budget of 100,000 Circle USDC, a 100 USDC trade and a 1% limit in both directions. Assume access to both assets. No funds move.

1. Record the time and the proposed markets with the team's usual process. Identify the issuer of each USDC. Set aside unresolved markets.
2. Repeat using [DepthAtlas](https://depthatlas.xyz/atlas). Review both native and route proposals, then compare Market impact and Resilience. Record time to a defensible decision.
3. Give a second reviewer the route PDF and matching Plan JSON. Ask them to identify one deposit they would skip, one dependency they would recheck and the consequences of losing external liquidity.
4. Use the [fixed case](evidence/route-snapshot.json) to control for changing markets. For multiple participants alternate which method comes first. Keep the starting time, assumptions and unresolved questions with each answer.

## Scoring worksheet

| Measure | Existing process | DepthAtlas |
| --- | --- | --- |
| Time to first proposal | — | — |
| Correct issuer and both directions checked | — | — |
| Budget and reserve reconcile | — | — |
| Incremental demand considered | — | — |
| Reviewer reconstructs a decision without help | — | — |
| Missing sources identified | — | — |
| Funding decision changed and why | — | — |

Store only voluntary, anonymized results with permission. Report the sample size, failures and individual outcomes. A simulated market check does not establish customer demand.

## Fixed case answer key

**OBSERVED** · Ledger 66103545 accompanies the 20 December 2026 23:25 UTC recording. The three funded pairs were SSLX / USDC, USDC / USDx and AQUA / BLND. AQUA / USDC passed without a deposit via Aquarius and a split path through XLM. AQUA / LSP remained outside the limit. Five market checks passed before funding and eight afterwards.

**ASSUMED** · All orders are priced independently. The modeled spend was 85,555.56 USDC with 14,444.44 remaining. On a later capture both labels and numbers may change.
