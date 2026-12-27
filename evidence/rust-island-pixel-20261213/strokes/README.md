# Rust vector stroke probe, 2026-12-13

**PARTIAL.** The probe compares individually composited vector controls over their solid backgrounds at 96 DPI. It is a diagnostic for the stroke layer. Whole-frame equality still requires the project parity run.

| Measure | QA7 | Isolated Rust brush |
|---|---:|---:|
| RGBA absolute error, summed | 104,668 | 12,034 |
| Pixels with any unequal byte | 2,173 | 1,558 |
| Exact regions out of 19 | 0 | 4 |
| Compared pixels | 9,934 | 9,934 |

[Per-region measurements](measured.json) identify the track, frame, primitive and region as `[x,y,width,height]`, in viewport pixels. The exact regions were the timer ellipsis, pause, square and activity chevron-down. No tolerance was applied. The 36-pixel reader countdown excludes pixel centers within 11 px of the center to isolate the ring from text. QA7 is the original integrated result, including layout and compositing. The new probe uses device-aligned SVG boxes and opaque solid backgrounds. The 0178 compact timer still has a fractional entrance transform and opacity in the original. Its measurement includes those effects, which the standalone probe does not simulate. Other residuals include the ends of short diagonals, curved joins and partial arc coverage.

## Inputs and checks

- Original and QA7 images from `evidence/rust-island-20261213/parity/seek/temp`, run `run-2026-12-12T17-45-22-858Z`. QA7 executable SHA256 `3dfbc459946ace8b2e828f3acea51843bd7e7bd1e9bb52423f537ddbecebbaec`.
- Probe source `native-island/src/strokes.rs` SHA256 `57c21dc3bb5a4ab1994c6b76f0313d5df10f77a0c26b7a5752c808f9ce9da2ed`. Lucide paths use the project's `icons.json` and `draw.rs` parser. The probe draws each primitive before loading either reference image. No fixture pixels or image masks enter the renderer.
- Compiled a standalone probe using rustc edition 2021 with panic abort, opt level 2, and existing release rlibs for tiny-skia, serde_json and svgtypes. Local probe and iterations are under the ignored `temp/` directory. The measured run exited 0. It exercises icon and ring rendering, leaving line and outline unused in this binary.
- Standalone `rustc --test` with opt level 1 passed 3 tests. Standalone `clippy-driver -D warnings -D clippy::perf --test --emit metadata` passed. No workspace Cargo invocation or desktop launch was performed for this probe.
- The recorded 36 px countdown sample uses a full circular foreground. A follow-up with the authored 94.2-unit foreground dash at radius 15 reduced that region's absolute error from 2,304 to 2,151 with 187 changed pixels. These trial measurements remain separate from the integrated result.

## Geometry references

The Rust rasterizer models [Skia circle and rounded-rectangle primitives](https://github.com/google/skia/blob/main/src/gpu/ganesh/ops/GrOvalOpFactory.cpp), [hairline coverage](https://github.com/google/skia/blob/main/src/gpu/ganesh/ops/AAHairLinePathRenderer.cpp), and [quadratic subdivision](https://github.com/google/skia/blob/main/src/core/SkAnalyticEdge.cpp). It uses an independent winding-span integrator for paths and progress arcs. No third-party raster runtime was added.
