# Kaleidoscope

**Open-source design and CNC manufacturing software for cabinet and furniture makers, from room layout to G-code.**

Kaleidoscope is a shop partner for cabinet and furniture makers of every size, from a one-person garage shop to a production floor. Design a kitchen, vanity, closet, built-in or storage box, then go straight to cut lists, nested sheets and machine-ready toolpaths. It runs natively on macOS, Windows and Linux, is written in Rust, and is free to use, study and improve.

> **Status: pre-alpha.** Start a job, add cabinets from Library templates and see the kitchen in 3D, built from its real panels. Editing cabinets and the panels and hardware list are next on the [road to the MVP](https://github.com/litekraft/kaleidoscope/issues/16). Machines and G-code come after it, and generated G-code must not be run on a real machine.

![The Smith kitchen job: its name, status, template tiles and cabinet list beside a 3D view of five base cabinets under four wall cabinets between two tall cabinets, drawn as birch panels on a floor against a wall](docs/images/kitchen.webp)

## What we are building

- **Design.** Lay out rooms and walls, place parametric cabinets, and see everything in 3D.
- **Engineer.** Every cabinet becomes exact parts, with materials, edge banding, hardware and machining.
- **Produce.** Get cut lists, labels, pricing, sheet nesting and G-code for your router through open post-processors.
- **Own your data.** Jobs live in an open, documented format, so nothing locks you in.
- **Automate.** Every action is a typed command, so an AI agent can drive the same engine as the UI.

See the [roadmap](ROADMAP.md) for the path from a single cabinet to a full shop workflow.

## Install

Download the installer for your OS from [Releases](https://github.com/litekraft/kaleidoscope/releases): `.dmg` for macOS (Apple Silicon), setup `.exe` for Windows, `.AppImage` or `.deb` for Linux. Builds are not code-signed yet, so macOS asks you to right-click → Open the first time and Windows SmartScreen asks you to choose "Run anyway". The first release is still to come, so until then run it from source as below.

## Dev getting started

You need [Rust](https://rustup.rs) installed via rustup, which picks up the toolchain pinned in `rust-toolchain.toml`.

```sh
git clone https://github.com/litekraft/kaleidoscope.git
cd kaleidoscope
cargo run -p kaleidoscope      # run the app
cargo test --workspace         # run the tests
```

To build the installers for your OS into `target/packages/`, install the packager once with `cargo install cargo-packager --locked`, then run `cargo xtask package`.

## Repository layout

```
apps/kaleidoscope/      desktop app
crates/                 engine crates, layered from core upward
docs/principles.md      engineering rules
docs/architecture.md    crate layers and data flow
docs/decisions.md       architecture decision log
docs/agents/            config for agent engineering skills
library/                bundled Library data (see library/README.md)
xtask/                  workspace tooling (cargo xtask ci)
```

## Contributing

Contributions are welcome, whether you write code or specs, or simply know how a cabinet shop really works. Start with [`AGENTS.md`](AGENTS.md).

Shop owners and CNC operators: issues that describe your workflow, your machines and your pain points are among the most valuable contributions we can get.

## License

[Apache-2.0](LICENSE). See [`NOTICE`](NOTICE) for the safety notice.
