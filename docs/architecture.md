# Architecture

Decisions are recorded in `docs/decisions.md`.

## Crate layers
A crate may only depend on crates in lower layers. Enforced by `cargo xtask layers`.

| Layer | Crate | Responsibility |
|---|---|---|
| L0 | `kaleidoscope-core` | Units, 2D geometry primitives and shared types |
| L1 | `kaleidoscope-doc` | Document store: entities with stable IDs, invertible operations |
| L1 | `kaleidoscope-dxf`, `kaleidoscope-gcode` (planned) | Open-standard formats, built from the public specs; may depend only on `core` |
| L1 | `kaleidoscope-library` | Library types and their validation: materials, endmills, hinges, slides, shelf pins, pulls, cabinet types, machine profiles. Data lives in `library/` |
| L2 | `kaleidoscope-model` | Jobs, rooms and parametric cabinets, laid out along the wall and turned into parts and operations |
| L2 | `kaleidoscope-interop` (planned) | Import/export adapters for other tools' formats |
| L3 | `kaleidoscope-nest` (planned) | Rectangular, then true-shape nesting; remnants |
| L3 | `kaleidoscope-cam` (planned) | Toolpaths, post-processors, simulation |
| L3 | `kaleidoscope-report` | Cut lists, hardware lists, labels, pricing |
| L4 | `kaleidoscope-commands` | Command registry, undo/redo, job document |
| — | `apps/kaleidoscope`, `xtask` | Desktop GUI, editors and the SQLite store; workspace tooling. Exempt from layering, and the only crates allowed UI or filesystem dependencies |

## Data flow
```
Library ──▶ Room/Cabinet model ──▶ Parts + Operations ──▶ Nesting ──▶ Toolpaths ──▶ Post ──▶ G-code
                    │                       │
                    └──▶ 3D view            └──▶ Cut list / labels / pricing
```
