# Domain docs

How the engineering skills should consume this repo's domain documentation when exploring the codebase. This repo is single-context.

## Before exploring, read these
- **`GLOSSARY.md`** at the repo root.
- **`docs/decisions.md`**: the decision log. Read the entries that touch the area you're about to work in.

If `GLOSSARY.md` doesn't exist yet, **proceed silently**. Don't flag its absence or suggest creating it upfront. The `/domain-modeling` skill creates it lazily when terms actually get resolved.

## Where decisions go
This repo keeps a flat `docs/` folder with no numbered files. Record a decision as a new dated section at the end of `docs/decisions.md` (`## YYYY-MM-DD: <title>`, with context, decision and consequences). Never create `docs/adr/` or `NNNN-*.md` files.

## Use the glossary's vocabulary
When your output names a domain concept (in an issue title, a refactor proposal, a hypothesis, a test name), use the term as defined in `GLOSSARY.md`. Don't drift to synonyms the glossary explicitly avoids.

If the concept you need isn't in the glossary yet, that's a signal: either you're inventing language the project doesn't use (reconsider) or there's a real gap (note it for `/domain-modeling`).

## Flag decision conflicts
If your output contradicts an entry in `docs/decisions.md`, surface it explicitly rather than silently overriding:

> _Contradicts the 2026-10-18 decision (operation log, not snapshots), but worth reopening because…_
