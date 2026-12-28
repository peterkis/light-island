# Samewave Island · Windows prototype

Use synthetic data and read-only clinical sources. No hospital endpoints, clinical acknowledgements, treatment decisions or production delivery claims.

## Application boundaries

- `native-island/` builds `samewave-island.exe`. The Rust / Win32 island defaults to CPU and owns personal timers, shortcuts, notifications, source authorization and readers.
- `business-host/` builds `samewave-business.exe`. Only an explicit tool request starts this shared GPUI Kit host. Keep the Win32 fallback, independent tool sessions and immediate cleanup on close.
- `workbench/src-tauri/` builds `samewave-workbench.exe`. The Tauri 2 / React workbench owns simulation and an independent preview. Keep its state, connections and lifetime separate.
- The browser reference and optional WebView2 island support comparisons. Keep the Rust files and icons shared from `src-tauri/`. [Retired material](docs/ARCHIVE.md) describes prior versions.
- Preserve design inputs, historical evidence and unrelated work. Write results under a new `evidence/<task>-<date>/`. Publish, merge or delete only within the current authorization.

## Working in this repo

Install npm dependencies with `npm ci`. Run and repeat affected local synthetic checks without asking. Report failures, skips and device limits.

| Change | Guidance and verification |
| --- | --- |
| Guidance, planning or indexes | [Docs](docs/README.md) · [Direction](docs/ROADMAP.md) · `npm run instructions:check` |
| Protocol, state or reading | [Ownership and invalidation](docs/agents/architecture.md) · [App split](docs/APP-SPLIT-20261014.md) · checks for each affected client |
| Workbench or web reference | `npm run check` · isolated Chrome `npm run test:e2e` for interactions |
| Desktop, shortcuts or packaging | [Hybrid architecture](docs/RUST-HYBRID.md) · `npm run desktop:build` · affected Cargo checks and [owned native QA](docs/agents/validation.md) |
| Motion or input | [UI and native invariants](docs/agents/ui-native.md) · check effective motion mode, focus and hit testing on Windows |
| Publication or cleanup | [Review, ownership and receipts](docs/agents/publication-cleanup.md) |

## Code Review Rules

- Check every reader for stale content and late replies after revision, deletion, revocation, expiry or disconnect. An empty online catalog must stay empty. Keep personal timer deadlines independent of source activity.
- Flag preview state leaking into the desktop, eager business startup, reused sensitive views, focus theft, unstable HWNDs and unordered silhouette handoff. Keep one SVG animation owner in the web reference.
- Use [review standards](CODING_STANDARDS.md) for cross-file concerns. Browser timing alone cannot establish desktop continuity.
