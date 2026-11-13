# AGENTS.md

Entry point for contributors and AI agents. Read these before doing anything:
1. `docs/principles.md`: engineering rules.
2. `docs/architecture.md`: crate layers.

Each fact lives in exactly one file. Link to it rather than repeating it.

## Before you finish
- `cargo fmt --all`, then `cargo xtask ci`, the command CI runs (`cargo xtask` lists its steps).
- Keep commits small and focused, with a clear subject line.

## Agent skills
### Issue tracker
GitHub Issues on litekraft/kaleidoscope, via the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels
Default vocabulary: needs-triage, needs-info, ready-for-agent, ready-for-human, wontfix. See `docs/agents/triage-labels.md`.

### Domain docs
Single-context: `GLOSSARY.md` at the root, decisions in `docs/decisions.md`. See `docs/agents/domain.md`.
