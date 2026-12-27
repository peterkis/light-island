# Samewave Island · Windows prototype

Use synthetic data and read-only clinical sources. No hospital endpoints, clinical acknowledgements, treatment decisions or production delivery claims.

## Application boundaries

- `samewave-island.exe` owns timers, native windows and source reads. It starts one shared `samewave-business.exe` on demand for AI Q&A and report search.
- `samewave-workbench.exe` owns simulation and independent preview. Keep its state, connections and lifetime separate. WebView2 belongs to the workbench and historical reference.
- Preserve design inputs, historical evidence and unrelated work. Write new results under a fresh `evidence/<task>-<date>/`. Publish, merge or delete only within the authorized scope.

## Working in this repo

Install with `npm ci`. Run and repeat the affected local synthetic checks without asking. Choose by impact and report failures, skips and device limits.

| Change | Guidance and verification |
| --- | --- |
| Guidance and indexes | [Docs](docs/README.md) · `npm run instructions:check` |
| Frontend or protocol | [Ownership and invalidation](docs/agents/architecture.md) · `npm run check` · isolated Chrome `npm run test:e2e` for interactions |
| Desktop or packaging | [App split](docs/APP-SPLIT-20261014.md) · [shortcuts and fallback](docs/RUST-HYBRID.md) · `npm run desktop:build` · affected Cargo checks and [owned native QA](docs/agents/validation.md) |
| Motion or input | [UI and native invariants](docs/agents/ui-native.md) · check effective motion mode, focus and hit testing on Windows |
| Publication or cleanup | [Review, ownership and receipts](docs/agents/publication-cleanup.md) |

## Code Review Rules

- Check every reader for stale content or late replies after revision, deletion, revocation or disconnect. Source updates must preserve personal timer deadlines.
- Flag preview state leaking into the desktop, notifications stealing focus, unstable HWNDs, competing silhouette owners or unordered handoff. Keep one SVG animation owner in the reference.
- Use [review standards](CODING_STANDARDS.md) for cross-file concerns. Browser timing alone cannot establish desktop continuity.
