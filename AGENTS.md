# AGENTS.md

Entry point for contributors and AI agents. Read these before doing anything:
1. `docs/principles.md`: engineering rules.
2. `docs/architecture.md`: crate layers.

Each fact lives in exactly one file. Link to it rather than repeating it.

## Before you finish
- `cargo fmt --all`, then `cargo xtask ci` (fmt check, clippy, tests, layering, wasm build).
- Keep commits small and focused, with a clear subject line.
