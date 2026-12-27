# GPUI D3D11 integration

This directory contains the Windows renderer package from Zed Industries' [GPUI 0.3.0 release source](https://github.com/zed-industries/gpui/tree/531fd5df2f7fb9c6f8406f885c5254dfa5755ba9/crates/gpui_renderer_d3d11). See [LICENSE-APACHE](LICENSE-APACHE). The registry archive `gpui_renderer_d3d11-0.3.0.crate` has SHA-256 `45d177a9bb51b2ce8ec40209b89bee463d9571e4cb6844546ee8455512e07447`. The main `gpui` package is unmodified and pinned in the parent manifest.

## Local changes

The Windows `draw_surfaces` method in this release skips surface draws. The island needs to draw additional effects on the GPUI back buffer without a CPU readback, to return a presentation error to its host on the same frame, and to retire a protected flip queue before lifting display affinity.

- `src/directx_renderer.rs` declares the local `interop` submodule. A comment labels the change.
- [interop.rs](src/directx_renderer/interop.rs) exposes the drawing device, a fallible resize and final draw callback, and explicit surface discard. GPUI continues to own the session, scene batching, DirectComposition target, flip queue and presentation.
- The registry manifest and shader sources are unchanged. The parent application supplies the effect shaders. No upstream workspace scripts or additional lockfile are required.

For upgrades, fetch and check the new published archive, review the backend's native surface support, and compare the integration against the new public API before applying the local module. Run both hardware readback tests and the scoped comparisons, then exercise the automatic fallback on an owned HWND.
