# Engineering principles

## 1. "Done" means it works end to end
A menu item or a stubbed command is not a feature. A feature is done when an end-to-end test proves it works: a cabinet becomes parts, the parts are nested, and the G-code simulates cleanly.

## 2. Machines are unforgiving
Our output drives spinning cutters. Any change to G-code output needs a simulation test, explicit safe-Z and feed limits, and the output always carries a "verify before you run" warning.

## 3. Never crash
- No `unwrap`, `expect`, `panic!`, `todo!` or `unimplemented!` outside tests, and `unsafe_code = "forbid"`. Workspace clippy lints enforce both. Return `Result` and propagate with `?`.
- Treat every imported file as hostile: bounds-check, cap allocations, limit recursion.
- Every crash fix comes with a regression test that crashed before the fix.

## 4. Engine and UI are separate
All behaviour lives in the engine as typed commands in a single registry. The desktop UI only dispatches commands and holds view state, so engine and UI work proceed in parallel. Further front ends (e.g., an MCP server for AI agents) plug into the same registry without engine changes.

## 5. Layered crates
Crates belong to the layers listed in `docs/architecture.md`. A crate depends only on lower layers. Format crates depend only on `core`. `cargo xtask layers` enforces this from the table in `xtask/src/layers.rs`, where every new crate must be registered.

## 6. Native and portable
Pure Rust, with a native egui/eframe UI on wgpu. No Electron, Tauri or webviews. Runs on macOS, Windows and Linux. Engine crates make no OS or filesystem calls, so they also build for wasm32.

## 7. Exact numbers
Lengths are `kaleidoscope_core::Length`, stored as integer micrometres. Never store dimensions as `f64`. Inches and millimetres exist only at the edges (UI, I/O).

## 8. Open data
- The native job format is open, documented and versioned. Other tools' formats are import/export adapters, never the source of truth.
- Every bundled asset is listed in `ATTRIBUTION.md`.
- Test fixtures are synthetic.

## 9. Naming
The user-facing name is "Kaleidoscope". Crates and binaries are named `kaleidoscope-*`.
