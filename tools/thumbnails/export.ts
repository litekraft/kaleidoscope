// Renders the job thumbnails the app ships, using the engine in generator.html. See README.md.

import { mkdtempSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const ROOT = join(import.meta.dir, "../..");
const ASSETS = join(ROOT, "apps/kaleidoscope/assets/thumbnails");
const CATALOG = join(ROOT, "apps/kaleidoscope/src/thumbnail/catalog.rs");

/** `thumbnail::SIZE` in the app, in logical pixels, rendered at 2× for high-density screens. */
const SIZE = { W: 228, H: 140 };
const ZOOM = 2;
/** Ink and paper stay black and white: the app recolours the three colours to its theme. */
const STYLE = { sw: 2, r: 1.5, pad: 14, ink: "#000000", paper: "#ffffff", accent: "#b4a2f0", adaptive: true, transparent: false, ...SIZE };

/** The cabinet types a thumbnail's cabinets are counted as, in the catalog's order. */
const TYPES = ["base", "wall", "tall", "vanity"] as const;
/** Generators in the pool. Bathroom generators count their base units as vanities. */
const SOURCES: Record<string, { vanity?: boolean }> = {
  "base-single": {}, "base-run": {}, "corner-base": {},
  "wall-single": {}, "wall-run": {}, "wall-stacked": {},
  "tall-single": {}, "pantry-wall": {}, "fridge-tall": {},
  vanity: { vanity: true }, "bath-wall": { vanity: true }, "medicine-cabinet": {},
  kitchenette: {}, "kitchen-wall": {}, "kitchen-l": {}, "kitchen-u": {}, "kitchen-galley": {},
  "kitchen-island": {}, "kitchen-l-island": {}, "kitchen-peninsula": {}, island: {},
};
const SEEDS = 80;
/** Up to this many cabinets, every mix of types gets thumbnails of its own: ten for a single cabinet, where every job starts, three for the rest. */
const SMALL = 4;
/** A bigger mix is skipped when a commoner one already kept is within this many cabinets of it, so large kitchens share thumbnails. */
const reach = (total: number) => Math.floor(total / 5);
/** Faces of these ids are appliances, not cabinets. */
const APPLIANCE = /^(range|rpro|dw|washer|dryer|fr-)/;

const html = await Bun.file(join(import.meta.dir, "generator.html")).text();
const engine = html.match(/<script id="engine">([\s\S]*?)<\/script>/)?.[1];
if (!engine) throw new Error("generator.html has no <script id=\"engine\">");
const E = new Function(`${engine}\nreturn { GENS, Builder, RNG, renderSVG };`)();

const run = E.Builder.prototype.run;
E.Builder.prototype.run = function (units: any[], o: any) {
  for (const u of units) {
    if (u.gap || u.void) continue;
    for (const p of u.parts || [{ face: u.face }]) {
      if (!p.face) continue;
      if (APPLIANCE.test(p.face.id)) {
        this.appliances++;
        continue;
      }
      const pos = p.pos || u.pos;
      this.tally[pos === "base" && this.vanity ? "vanity" : pos]++;
    }
  }
  return run.call(this, units, o);
};

type Pick = { name: string; group: string; cabinets: number[]; svg: string };
const pool = new Map<string, Pick[]>();
const seen = new Set<string>();
for (const [id, { vanity }] of Object.entries(SOURCES)) {
  const gen = E.GENS.find((g: any) => g.id === id);
  if (!gen) throw new Error(`generator.html has no generator ${id}`);
  for (const view of gen.views) {
    for (let n = 0; n < SEEDS; n++) {
      const r = E.RNG(`${id}|${view}|${n}`);
      const style = { handle: "mixed", door: r.chance(0.5) ? "shaker" : "slab", bar: r.float(0.3, 0.5), r: STYLE.r, kick: true };
      const b = new E.Builder(r, view, style);
      b.tally = Object.fromEntries(TYPES.map((t) => [t, 0]));
      b.vanity = vanity;
      b.appliances = 0;
      gen.build(b, r);
      const sig = [id, view, style.door, ...b.sig].join(",");
      const cabinets = TYPES.map((t) => b.tally[t]);
      const count = cabinets.reduce((a, c) => a + c, 0);
      // A range and dishwasher around one sink base read as a kitchen, not as the one cabinet the job has.
      if (seen.has(sig) || count === 0 || 2 * b.appliances > count) continue;
      seen.add(sig);
      const key = cabinets.join("-");
      const pick = { name: `${id}-${view}-${n}`, group: `${id}-${view}`, cabinets, svg: E.renderSVG(b.items, view, STYLE) };
      pool.set(key, [...(pool.get(key) ?? []), pick]);
    }
  }
}

/** Takes one from each generator and view in turn, so a count's thumbnails differ from each other. */
function spread(picks: Pick[], n: number): Pick[] {
  const groups = Map.groupBy(picks, (p) => p.group);
  const queues = [...groups.keys()].sort().map((g) => groups.get(g)!);
  const out: Pick[] = [];
  while (out.length < n && queues.some((q) => q.length)) for (const q of queues) if (q.length && out.length < n) out.push(q.shift()!);
  return out;
}
const total = (key: string) => pool.get(key)![0].cabinets.reduce((a, b) => a + b, 0);
const apart = (a: string, b: string) => pool.get(a)![0].cabinets.reduce((s, c, i) => s + Math.abs(c - pool.get(b)![0].cabinets[i]), 0);
const keys = [...pool.keys()].sort();
const big: string[] = [];
for (const key of keys.filter((k) => total(k) > SMALL).sort((a, b) => pool.get(b)!.length - pool.get(a)!.length)) {
  if (big.every((k) => apart(k, key) > reach(total(key)))) big.push(key);
}
const chosen = [
  ...keys.filter((k) => total(k) <= SMALL).flatMap((k) => spread(pool.get(k)!, total(k) === 1 ? 10 : 3)),
  ...big.sort().flatMap((k) => spread(pool.get(k)!, 1)),
];
if (process.argv.includes("--dry-run")) {
  console.log(`${chosen.length} thumbnails for ${pool.size} cabinet counts`);
  process.exit();
}

const tmp = mkdtempSync(join(tmpdir(), "thumbnails-"));
for (const f of readdirSync(ASSETS, { withFileTypes: true })) if (f.name.endsWith(".webp")) rmSync(join(ASSETS, f.name));
async function sh(cmd: string[]) {
  const p = Bun.spawn(cmd, { stderr: "pipe" });
  if ((await p.exited) !== 0) throw new Error(`${cmd.join(" ")}: ${await new Response(p.stderr).text()}`);
}
for (let i = 0; i < chosen.length; i += 8) {
  await Promise.all(chosen.slice(i, i + 8).map(async ({ name, svg }) => {
    const [svgPath, png] = [join(tmp, `${name}.svg`), join(tmp, `${name}.png`)];
    await Bun.write(svgPath, svg);
    await sh(["resvg", "--zoom", String(ZOOM), svgPath, png]);
    await sh(["cwebp", "-quiet", "-lossless", "-z", "9", png, "-o", join(ASSETS, `${name}.webp`)]);
  }));
}
rmSync(tmp, { recursive: true });

const hex = (c: string) => [1, 3, 5].map((i) => `0x${c.slice(i, i + 2)}`).join(", ");
await Bun.write(CATALOG, `//! Generated by \`bun tools/thumbnails/export.ts\`. Change that script and run it again rather than editing this file.

use super::Thumbnail;

/// The cabinet types counted in [\`Thumbnail::cabinets\`], in order.
pub const TYPES: [&str; ${TYPES.length}] = [${TYPES.map((t) => `"${t}"`).join(", ")}];

/// Besides black ink on white paper, each thumbnail is drawn in this one accent colour.
pub const ACCENT: [u8; 3] = [${hex(STYLE.accent)}];

pub const THUMBNAILS: &[Thumbnail] = &[
${chosen.map((p) => `    Thumbnail { cabinets: [${p.cabinets.join(", ")}], webp: include_bytes!("../../assets/thumbnails/${p.name}.webp") },`).join("\n")}
];
`);
await sh(["rustfmt", "--edition", "2024", CATALOG]);
const bytes = chosen.reduce((s, p) => s + Bun.file(join(ASSETS, `${p.name}.webp`)).size, 0);
console.log(`${chosen.length} thumbnails for ${pool.size} cabinet counts, ${(bytes / 1024).toFixed(0)} KiB`);
