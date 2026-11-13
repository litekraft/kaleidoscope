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
Pure Rust, with a native egui/eframe UI on wgpu. No Electron, Tauri or webviews. Runs on macOS, Windows and Linux. Engine crates make no OS or filesystem calls.

## 7. Exact numbers
Lengths are `kaleidoscope_core::Length`, stored as integer nanometres, which is exact for metric lengths and for inch fractions down to 1/64". Never store dimensions as `f64`. Inches and millimetres exist only at the edges (UI, I/O).

## 8. Open data
- The native format is the app's SQLite schema: open, documented and versioned. Other tools' formats are import/export adapters, never the source of truth.
- Every bundled asset is listed in `ATTRIBUTION.md`.
- Test fixtures are synthetic.

## 9. Naming
The user-facing name is "Kaleidoscope". Crates and binaries are named `kaleidoscope-*`.

## 10. Fast to start, fast to test
- Startup does only what the first frame needs. Libraries, fonts and recent jobs load lazily or in the background, and nothing blocks the window from opening.
- Heavy work (nesting, toolpaths, simulation) runs off the UI thread.
- Pick sound data structures up front. Beyond that, optimise only with a benchmark showing the gain.
- Tests are performant. A slow unit test is a bug.
- Every dependency costs compile time, binary size and startup. Add one only when it clearly earns its place.

## 11. Works offline
Kaleidoscope never needs a network to start or run. It touches the network only for features the user starts or turns on (e.g., backing up to a shared drive), never silently at startup.

## 12. Tests that can fail
- Test behaviour through the public interface (a crate's API, the command registry), not private helpers.
- Every test must go red when the behaviour it covers breaks. Prove it once: break the code, watch the test fail, restore.
- Use the real engine. Engine crates are pure, so tests build real documents in memory. Never mock our own code; fake only true OS boundaries (clock, filesystem, network) in the app.
- UI tests run the whole app in memory with `egui_kittest`. They find widgets by label and click or type into them, never by screen coordinate, so every control carries a label or accessible name; the harness fails any frame where one lacks it.
- Assert exact results. Lengths are exact, so compare values rather than `is_ok()` or "something changed".
- Don't test what the compiler already proves: types, field assignment, derived traits. No tautologies such as `assert!(true)`, asserting a constant, or reading back a value with no code in between.
- No known-flaky test is committed. Code under test may search heuristically (nesting, toolpath ordering); its tests then assert what must hold on every run, such as no overlaps or every part placed. No sleeps, wall-clock time or dependence on test order.
- Randomised tests draw a fresh seed every run, so CI keeps exploring new cases, and every failure prints its seed with a command that reruns it. A failing seed is a real bug: fixing it comes before feature work, and its input joins the fixed tests as a regression test.

## 13. No shortcuts, little code
- Fix the root cause. No special cases to make a test pass, no hardcoded demo paths, and no silenced lints or ignored tests without a written reason.
- Rule of three: a third copy is a hard stop, so abstract before adding it. Abstracting at the second copy is fine when the shared shape is already clear. No traits, generics or config for a single caller.
- Prefer deep modules: a small interface hiding real work. Delete dead and commented-out code, and don't leave scaffolding "for later".
- New code looks like the code next to it. The next contributor, human or agent, will copy whatever is there.
- Code reads on its own, so comments are rare. A comment says only what the code can't: a reason, a constraint, a non-obvious consequence.
