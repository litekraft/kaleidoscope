# Contributing

Contributions are welcome. Read `AGENTS.md` for the working rules, and run `cargo xtask ci` before opening a pull request.

After cloning, run `git config core.hooksPath .githooks` once. The pre-commit hook gives new Library entries their `id`.

`cargo xtask ci` checks the database schema with the Diesel CLI. Install it once with `cargo install diesel_cli --locked --no-default-features --features sqlite-bundled`. A schema change is a new folder under `apps/kaleidoscope/migrations/` (`diesel migration generate <name>` in `apps/kaleidoscope`). Running `diesel migration run --database-url <scratch.db>` there regenerates `src/store/schema.rs`.

A pull request that changes what the app shows includes a screenshot. `cargo xtask shot` renders the app with no window: it clicks and types by label, in order, against a job database that lives only as long as the run, and writes each `--shot` as a PNG at 2×. `cargo xtask shot --help` lists every step. On Linux without a GPU it uses Mesa's software Vulkan driver (`mesa-vulkan-drivers` on Debian and Ubuntu).

```sh
cargo xtask shot --click 'New job' --type 'Smith kitchen' --key Enter \
  --click 'Add cabinet' --click 'Base cabinet' --shot job.png
```
