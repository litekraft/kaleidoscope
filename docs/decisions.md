# Decisions

Significant architecture decisions, newest last. Each entry covers context, decision and consequences. Any decision that may involve patents (e.g., nesting algorithms) must say so and cite the public literature it relies on.

## 2026-10-17: Record decisions in this file
- **Context:** Decisions need a record of why things were built the way they were, so later contributors can revisit them knowingly.
- **Decision:** Log significant decisions here, one section each.
- **Consequences:** Each significant decision comes with a short entry.

## 2026-10-18: Operation log, not snapshots, as the document's history
- **Context:** Snapshot-based undo (swap back to a stored copy of the document) is simple, but it cannot support multiple users. Undo would revert other people's edits, there is nothing small to send over the network, and concurrent edits can't be merged.
- **Decision:**
  - The document is a store of entities. Each entity has a stable, globally unique ID: a client ID plus a per-client counter, so IDs never collide and never need coordination.
  - Every change is a small, invertible operation (insert, delete, set property, reparent) that records enough to undo itself. A command produces one transaction of operations.
  - Applying an operation checks its preconditions (for example, a property still holds the old value). A stale undo or a conflicting remote edit fails cleanly instead of corrupting the document.
  - Undo applies the inverse of the session's *own* transactions. Remote operations go through a separate path and never enter the local undo stack.
  - Derived data (parts, nesting, toolpaths, G-code) is computed from the document, never stored in it, so sync carries only design inputs.
- **Consequences:**
  - Local undo, history, action recording, crash recovery and future sync all come from one operation log.
  - Networking, a server, presence and conflict policy are deferred. A central server ordering operations, with last-writer-wins per property, is the expected first model. A CRDT library (e.g., Automerge, Loro) stays an option if offline editing becomes important.
  - Child ordering (e.g., cabinets along a wall) will use fractional indexing when it is needed.

## 2026-10-18: Installers with cargo-packager, unsigned for now
- **Context:** Shops install desktop apps the way their OS expects: a `.dmg` on macOS, a setup `.exe` on Windows, an `.AppImage` or `.deb` on Linux. We want that from day one without per-OS build scripts.
- **Decision:**
  - `cargo-packager` builds every installer from one `[package.metadata.packager]` block in `apps/kaleidoscope/Cargo.toml`. `cargo xtask package` picks the formats for the host OS.
  - Windows uses an NSIS setup `.exe` rather than an MSI, since it needs no WiX toolchain and installs per user without admin rights.
  - The release workflow builds natively on each OS on a `v*` tag and attaches the installers to a draft GitHub release. No cross-compiling.
  - Builds are not code-signed or notarized yet.
- **Consequences:**
  - macOS Gatekeeper and Windows SmartScreen warn on first launch until signing lands, which needs an Apple Developer account and a Windows certificate.
  - The macOS build is Apple Silicon only until an Intel or universal target is added.
  - The macOS app icon must follow Apple's grid (rounded tile with transparent margin); macOS does not mask icons itself.
