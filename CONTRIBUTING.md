# Contributing

Read [AGENTS.md](AGENTS.md) for the working rules.

Report vulnerabilities privately through [GitHub Security Advisories](https://github.com/litekraft/kaleidoscope/security/advisories), not in public issues.

After cloning, run `git config core.hooksPath .githooks` once. The pre-commit hook gives new Library entries their `id`.

`cargo xtask ci` checks the database schema with the Diesel CLI. Install it once with `cargo install diesel_cli --locked --no-default-features --features sqlite-bundled`. A schema change is a new folder under `apps/kaleidoscope/migrations/` (`diesel migration generate <name>` in `apps/kaleidoscope`). Running `diesel migration run --database-url <scratch.db>` there regenerates `src/store/schema.rs`.

For visual changes, render a screenshot under `target/` with `cargo xtask shot` and upload it with `gh pr create --attach` or `gh pr edit --attach`. Don't commit PR screenshots. The renderer clicks and types by label against a temporary job database. `cargo xtask shot --help` lists every step, with an example. On Linux without a GPU it uses Mesa's software Vulkan driver (`mesa-vulkan-drivers` on Debian and Ubuntu).

To check the [offscreen 3D view](docs/decisions.md#2026-11-08-how-the-mvp-3d-view-looks-and-moves), run the `shot --help` example and record the adapter and backend printed by `shot`. Open the PNG and check for both a base cabinet and a wall cabinet. A successful exit only confirms the screenshot was saved: a wgpu validation error can appear inside the image instead of the scene.
