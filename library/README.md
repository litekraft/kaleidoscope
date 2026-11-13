# Library

The data Kaleidoscope ships in its Library. Why it is built this way is in `docs/decisions.md`.

## Layout
```
library/
  materials/mdf-18mm.toml
  materials/mdf-18mm.webp
  endmills/compression-10mm.toml
  hinges/clip-top-blumotion-110.toml
  slides/tandem-563h.toml
  shelf-pins/shelf-pin-5mm.toml
  pulls/bar-pulls.toml
  cabinets/base-1-door.toml
  machines/<profile>.toml
  originals/materials/mdf-18mm.jpg
```
- One directory per entry type, matching one Rust type in `kaleidoscope-library`.
- One TOML file per entry. Its stem is lowercase kebab-case and unique across the whole Library.
- An entry has at most one image: a `.webp` with the same stem, beside it.
- Every entry has a fixed `id` (a UUIDv7). Jobs reference the `id`, so files can be renamed or moved freely. Leave it out of a new entry: the pre-commit hook runs `cargo xtask ids`, which adds one.
- Every entry has a `source`. Images also have a `license`, which may be `"unknown"`.
- Lengths are integer nanometres, like everywhere else in Kaleidoscope.
- A hardware entry keeps every number that changes a part in its `[fit]` table, and everything else at the top (see `docs/decisions.md`).
- Each file is listed in its type's module in `kaleidoscope-library`, which embeds it.

## Images
Add the full-resolution original under `originals/<type>/` and the shipped `.webp` beside its entry, in the same PR. Encode the `.webp` once, by hand. CI checks its pixel size and file size. Code never reads `originals/`.
