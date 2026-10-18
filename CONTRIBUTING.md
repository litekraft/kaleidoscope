# Contributing

Contributions are welcome. Read `AGENTS.md` for the working rules, and run `cargo xtask ci` before opening a pull request.

After cloning, run `git config core.hooksPath .githooks` once. The pre-commit hook gives new Library entries their `id`.

`cargo xtask ci` checks the database schema with the Diesel CLI. Install it once with `cargo install diesel_cli --locked --no-default-features --features sqlite-bundled`. A schema change is a new folder under `apps/kaleidoscope/migrations/` (`diesel migration generate <name>` in `apps/kaleidoscope`). Running `diesel migration run --database-url <scratch.db>` there regenerates `src/store/schema.rs`.
