# Kaleidoscope

**Open-source design and CNC manufacturing software for cabinet and furniture makers, from room layout to G-code.**

Kaleidoscope is a native Rust app for cabinet and furniture makers, free to use, study and improve. The goal is to take a job from cabinet layout through cut lists, sheet nesting and CNC toolpaths.

> **Status: pre-alpha.** Start a job, add cabinets from nine Library templates, and edit cabinet dimensions and door and drawer openings. Preview the layout, fronts, and decorative pulls in 3D. The bottom ribbon opens panel and hardware lists for the selection or the whole job, with a copy button for pasting into a spreadsheet. See the [road to the MVP](https://github.com/litekraft/kaleidoscope/issues/16) for what’s next. Nesting, machine output and G-code aren’t available yet.

![Kaleidoscope in light mode showing a one-wall cabinet layout with 3D door and drawer pulls. The sink base is selected in lavender, with its dimensions and door opening shown in the inspector. The bottom ribbon shows panel and hardware counts.](docs/images/kitchen.webp)

*Cabinetry-only study inspired by [IKEA KNOXHULT](https://www.ikea.com/us/en/p/knoxhult-kitchen-white-s39581917/): a tall pantry, three bases, and three wall cabinets adapted to one continuous run. Not a complete kitchen or an installation plan.*

## What we are building

- **Design.** Lay out rooms and walls, place parametric cabinets, and see everything in 3D.
- **Engineer.** Every cabinet becomes exact parts, with materials, edge banding, hardware and machining.
- **Produce.** Get cut lists, labels, pricing, sheet nesting and G-code for your router through open post-processors.
- **Own your data.** Jobs live in an open, documented format, so nothing locks you in.
- **Automate.** Every action is a typed command, so an AI agent can drive the same engine as the UI.

See the [roadmap](ROADMAP.md) for the path from a single cabinet to a full shop workflow.

## Install

There are no published installers yet. Run from source using the steps below.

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

Contributions are welcome, whether you write code or specs, or simply know how a cabinet shop really works. See [CONTRIBUTING.md](CONTRIBUTING.md) for setup and security reporting.

Shop owners and CNC operators: issues that describe your workflow, your machines and your pain points are among the most valuable contributions we can get.

## License

[Apache-2.0](LICENSE). See [NOTICE](NOTICE) for the project copyright and [ATTRIBUTION.md](ATTRIBUTION.md) for bundled third-party assets.
