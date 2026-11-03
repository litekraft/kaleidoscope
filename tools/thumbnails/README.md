# Job thumbnails

The job list shows each job as a line drawing of about as many base, wall, tall and vanity cabinets as the job has. The drawings are made ahead of time here and shipped as lossless WebP in `apps/kaleidoscope/assets/thumbnails/`. How the app picks one is in `apps/kaleidoscope/src/thumbnail.rs`.

- `generator.html` draws cabinets, runs and whole kitchens from a seed. Open it in a browser to explore the style. Its engine is the `<script id="engine">` block, which has no browser dependencies.
- `export.ts` runs that engine headless, counts the cabinets in each drawing, keeps a varied set that covers single cabinets up to large kitchens, and writes the images plus `apps/kaleidoscope/src/thumbnail/catalog.rs`, which embeds them with their counts.

## Regenerating
Needs [bun](https://bun.sh), `resvg` (`cargo install resvg`) and `cwebp` (libwebp). From anywhere in the repo:

```sh
bun tools/thumbnails/export.ts --dry-run   # how many thumbnails the set would have
bun tools/thumbnails/export.ts             # render them and rewrite the catalog
```

The output is the same on every run. Change the style, generators or how many are kept in the constants at the top of `export.ts`, then run it again; never edit the images or `catalog.rs` by hand.
