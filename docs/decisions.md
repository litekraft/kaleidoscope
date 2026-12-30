# Decisions

Significant architecture decisions, newest last. Each entry covers context, decision and consequences. Any decision that may involve patents (e.g., nesting algorithms) must say so and cite the public literature it relies on.

## 2026-10-17: Record decisions in this file
- **Context:** Decisions need a record of why things were built the way they were, so later contributors can revisit them knowingly.
- **Decision:** Log significant decisions here, one section each.
- **Consequences:** Each significant decision comes with a short entry.

## 2026-10-18: Operation log, not snapshots, as the document's history
- **Context:** Snapshot-based undo (swap back to a stored copy of the document) is simple, but it cannot support multiple users. Undo would revert other people's edits, there is nothing small to send over the network, and concurrent edits can't be merged.
- **Decision:**
  - The document is a store of entities. Each entity has a stable, globally unique UUIDv7, so IDs never collide and never need coordination. The app supplies the ID source, so engine crates stay free of clock and randomness, and tests use a deterministic one.
  - Every change is a small, invertible operation (insert, delete, set property, reparent) that records enough to undo itself. A command produces one transaction of operations.
  - Applying an operation checks its preconditions (for example, a property still holds the old value). A stale undo or a conflicting remote edit fails cleanly instead of corrupting the document.
  - Undo applies the inverse of the session's *own* transactions. Remote operations go through a separate path and never enter the local undo stack.
  - Derived data (parts, nesting, toolpaths, G-code) is computed from the document, never stored in it, so sync carries only design inputs.
- **Consequences:**
  - Local undo, history, action recording, crash recovery and future sync all come from one operation log.
  - Networking, a server, presence and conflict policy are deferred. A central server ordering operations, with last-writer-wins per property, is the expected first model. A CRDT library (e.g., Automerge, Loro) stays an option if offline editing becomes important.
  - Siblings that need an order, such as the openings in a cabinet's front, keep it by fractional indexing.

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

## 2026-10-18: One SQLite database for jobs and settings
- **Context:** Kaleidoscope needs to keep jobs, settings and the shop's machine setups between sessions with as little code as possible.
- **Decision:**
  - One SQLite database per installation holds settings, the shop's machines and every job.
  - It lives in a `store` module in the app, so engine crates stay free of filesystem calls.
  - Each kind of thing the shop works with has its own table (`job` first, then rooms, cabinets and openings), keyed by its UUIDv7 as `TEXT`. Its columns hold its links and what lists read without opening a job (a job's name and status); a cabinet's parameters live in a JSON spec (see the cabinet spec decision). Lengths are integer nanometres. Undo history lasts for the session.
  - Every committed transaction is written immediately. There is no Save button.
  - The store uses Diesel: queries are checked at compile time against `src/store/schema.rs`, and related tables (job, rooms, cabinets, openings) load by their parent's ID. It is synchronous, so the egui app needs no async runtime.
  - The database schema is the native format: the migrations in `apps/kaleidoscope/migrations/`, embedded in the app, run at startup and recorded in Diesel's `__diesel_schema_migrations` table. A released migration never changes.
  - Tables are `STRICT`. Diesel reads their `INTEGER` columns as `i32`, so `src/store/schema.patch` maps the 64-bit ones (timestamps) to `BigInt`.
  - Domain types (`Uuid`, `Status`, an opening's `Position`, the cabinet and opening specs) cross into SQL through wrappers in the store, so engine crates stay free of database code.
  - SQLite is bundled through `libsqlite3-sys`, compiled from SQLite's C source.
- **Consequences:**
  - A database recording a migration the app does not know, most likely from a newer Kaleidoscope, is reported and left untouched.
  - Contributors and CI need the Diesel CLI. `cargo xtask schema` fails when `schema.rs` no longer matches the migrations.
  - The operation log can be persisted later for undo across restarts and crash recovery without changing the model.
  - Saving a job writes its fields and only the cabinets and openings added, changed or deleted, in one transaction. A changed cabinet is updated in place, so rows in tables that reference cabinets stay until their cabinet is deleted.
  - Sharing a job between installations needs a per-job export, planned when shops ask for it.

## 2026-10-18: The Library is embedded data, one file per entry
- **Context:** The Library will hold many entries across several types, each with its own rules and often an image. It must ship inside the single installed app and change between versions without database migrations.
- **Decision:**
  - Entries are TOML files under `library/`, laid out as described in `library/README.md`.
  - Each type is a Rust type in `kaleidoscope-library` that validates its own data. CI loads the whole Library with the same code the app uses and checks that UUIDs are unique and references resolve.
  - The app embeds every entry and image in its binary and parses the entries together on first use, so an id is checked across every type. The Library is read-only and never copied into the database.
  - Jobs reference entries by UUID, live: a job sees the entry from the installed app version.
- **Consequences:**
  - A new app version replaces the Library with no migration.
  - CI and the app print Library load time and startup time on every run, so builds can be compared.
  - Shop-made entries come later as an overlay in the user's data directory.

## 2026-10-18: Built for one machine, ready for several; concrete types per machine family
- **Context:** Most shops using Kaleidoscope own one CNC router, and some own several. An endmill in a router slot and a drill in a boring machine have little in common beyond being called "tools".
- **Decision:**
  - The app is shaped around a single CNC router. A shop with one machine never sees a machine list or picker; they appear once a second machine is set up.
  - With one machine, all G-code targets it and jobs do not reference a machine.
  - A machine is set up the first time machine output is needed, from a machine profile in the Library or a generic set of questions. Its tool slots hold Library endmills.
  - Endmills carry their feeds and speeds, with an optional per-material override in the model.
  - Each machine family gets concrete types. There is no generic `Tool` or `Machine` abstraction until three families share a shape.
  - UI tools such as the handle editor are `Editor`s. They live in the app and change a job only through commands.
- **Consequences:**
  - A shop's second machine brings a machine list to the Machine view and a machine choice wherever G-code is made.
  - Panel saws, boring machines and edge banders arrive as new machine families.

## 2026-10-18: Cabinets copy their template
- **Context:** Templates are Library entries, and jobs reference Library entries live. A cabinet that followed its template live would change shape whenever a new app version adjusted that template, under work the shop has already quoted or cut.
- **Decision:**
  - Creating a cabinet copies every value from its template and records the template's UUID as `template_ref`. This is the one exception to live Library references.
  - Parts and everything after them are calculated from the cabinet, never stored (see the operation log decision).
  - Openings and inserts beyond a shelf count are their own entities under the cabinet, so one carcass can take different fronts and interiors.
- **Consequences:**
  - A cabinet builds the same way after a Library update, or with its template gone.
  - `template_ref` traces a cabinet back to its template, for comparing with it or re-applying it later.

## 2026-10-18: Choice properties are free text with suggestions
- **Context:** Many cabinet properties are picked from a list: cabinet type, construction, finish. Each shop has its own words for these, and a fixed list would reject the words it really uses.
- **Decision:** A choice property is stored as plain text. The model publishes suggested values for each choice property, the UI offers them, and any other text is accepted.
- **Consequences:**
  - The document needs no enum type, and suggestions grow without a schema change.
  - Code that acts on a choice (e.g. part calculation) matches the values it knows and handles any other text gracefully, never by crashing.

## 2026-10-18: Typed commands own their entity kinds
- **Context:** `entity.create` and `entity.set` edit any entity with any value. A cabinet's checks (a width is a positive length, `template_ref` is set) would hold only for `cabinet.*` commands if the generic ones could still reach cabinets.
- **Decision:** Once a kind has typed commands, the generic `entity.create` and `entity.set` refuse it. Cabinets are created and edited only through `cabinet.*`, and openings only through `opening.*`. `entity.delete` stays generic, and deleting a cabinet deletes its openings with it. A job and its room come and go with the job, so every generic command refuses them.
- **Consequences:**
  - A kind's checks live in its typed commands and the model, and hold for every local edit.
  - Each kind that gains typed commands joins the refused list in `entity.rs`. The generic commands remain for kinds without their own yet.

## 2026-10-18: A job is one document
- **Context:** A job needs a name and a place in the job list. Its edits must undo and save like any other, and engine crates stay free of filesystem calls.
- **Decision:**
  - One job is one document, edited through one session.
  - The job's own fields live on a single top-level entity of kind `job`, created with the session and outside its undo history. Its ID is the job's ID in the store. Its fields are `name` and `status`, and the store also records when the job was created and last changed.
  - `job.set` edits it. The generic entity commands refuse the `job` kind, and `entity.delete` refuses the job entity.
  - The model's `Job` value holds everything the document carries: the job's fields, its room, its cabinets and their openings. It turns into the document and back. The store loads it and saves its fields, cabinets and openings, and the open job saves it whenever it differs from the last one saved.
  - Creating, listing, opening and deleting jobs belong to the app's store, not the command registry: they touch the filesystem and are not undo steps.
- **Consequences:**
  - Renaming a job undoes, saves and syncs like any other edit.
  - The job list reads names from the store without loading whole documents.
  - An MCP server runs inside the app process, sharing its store and open session.
  - Customer and other job fields arrive as new `job` properties.
  - A new kind joins `Job` and the store, and the job view stays as it is.

## 2026-10-18: Job status is a fixed list
- **Context:** Shops track where each job stands. Unlike cabinet type or finish, the app itself acts on a job's stage: the job list shows it, and sorting, filtering and reports by stage need every job to use the same values.
- **Decision:**
  - A job's status is one of Quoting, Approved, Design, Build, On Hold and Completed, defined as `kaleidoscope_model::Status`. A new job starts as Quoting.
  - Each status has a stable key (`quoting`, `on_hold`, …) for storage and commands, separate from the label the UI shows. The `job` table's `CHECK` constraint accepts only these keys.
- **Consequences:**
  - A label can be reworded without a migration. A new status is a new key in `Status` plus a migration that widens the `CHECK`.
  - Code that reads a status from the database treats an unknown key as an error, never a crash.

## 2026-11-02: A cabinet's front is a stack of openings
- **Context:** A cabinet's front divides top to bottom into drawers, pairs of doors and false fronts. Each needs its own size and, later, its own part edits, and the stack must still add up when the cabinet is resized.
- **Decision:**
  - Each drawer, set of one or two doors, or false front is one `opening` entity under its cabinet, with a stable ID. Its `kind` is a choice property (drawer, doors, false front).
  - An opening stores intent: a fixed `height` or a `share`, a whole-number weight. Fixed heights come off first, and the shares split what is left on the 1/32" grid (see the lengths decision).
  - Openings are ordered top to bottom by fractional indexing (see the operation log decision). Each holds a `position` key of digits `0-9A-Za-z` that sorts as plain text, in the app and in SQL alike, and a new opening takes a key after the bottom one.
  - The `opening` table holds each opening's `cabinet_id`, its `position` and a JSON `spec` of the rest: `{"kind": …, "doors": …, "height": …}`, with `"share"` in place of `height`. The spec changes shape only by migration, as a cabinet's does (see the cabinet spec decision), and the store test `an_opening_is_stored_with_its_position_and_a_readable_json_spec` pins it.
- **Consequences:**
  - Resizing a cabinet re-splits its shares without rewriting any opening.
  - A drawer or door keeps its identity when openings are reordered, so part edits can key on it.
  - Part calculation reports a stack that no longer fits (a cabinet shrunk below its fixed heights) as a warning, never refusing the edit or crashing.
  - Templates list their openings, and creating a cabinet copies them with it.
  - Openings side by side (two drawers over a pair of doors, closet columns) arrive as an opening that holds its own stack, without reshaping stored openings.

## 2026-11-02: Changes across a job are one command over many cabinets
- **Context:** Shops change a door style or toe kick height across a whole kitchen at once.
- **Decision:** One command sets a property on every chosen cabinet as a single undo step. Each cabinet keeps its own value, with no job-wide defaults for cabinets to inherit.
- **Consequences:**
  - A cabinet builds from its own values alone, as the template copy decision requires.
  - A cabinet added later takes its template's value, not the kitchen's.
  - Job-wide defaults stay open if shops need new cabinets to follow the kitchen.

## 2026-11-02: Lengths are integer nanometres
- **Context:** Shops type lengths in millimetres and in inch fractions: sixteenths for edge banding and offsets, thirty-seconds and sixty-fourths now and then. A sixteenth is 1,587.5 µm, so micrometres would round it, and lengths that should add up or match would miss by a micrometre, forcing a tolerance into every fit check.
- **Decision:** `Length` stores integer nanometres. Every metric length to the nanometre and every inch fraction down to 1/64" (396,875 nm) is a whole number.
- **Consequences:**
  - Lengths a shop types add up and compare exactly, with no tolerance.
  - A 64-bit length still reaches about 9 million km, and stays an exact integer in JSON up to about 9,000 km.
  - Stored numbers are long: 1 mm is `1000000`. Readable units belong in the UI and exports.

## 2026-11-02: A cabinet's parameters are a JSON spec
- **Context:** A cabinet's parameters grow with every feature (construction, toe kick, finished ends, the legs of a corner cabinet), and many apply to only some cabinets. A column per parameter costs a schema change and several code changes each, and leaves most columns empty.
- **Decision:**
  - The `cabinet` table has columns for its links (`id`, `job_id`, `room_id`, `template_ref`) and one `spec` column: a JSON object holding everything else about the cabinet, nested by topic (`{"name": …, "type": …, "size": {"width": …, "height": …, "depth": …}}`).
  - Lengths in the spec are integer nanometres. SQLite checks that the spec is valid JSON, and the model checks its values on load and on every edit.
  - In the document, each leaf of the spec is its own property, keyed by its path (`size.width`), so every edit is still one small operation.
  - Openings and inserts beyond a shelf count are rows and entities of their own, never lists inside the spec.
  - The code knows only the spec's current shape, and a spec carries no version of its own. Every change to the shape ships with a migration that rewrites every saved spec in SQL: a new field gets its value written into each spec, a renamed or moved field is moved, and a field whose meaning changes keeps its name while its stored values are converted.
- **Consequences:**
  - A new parameter needs no new column, only a migration that writes its value into every spec. A default in code never stands in for that migration, so saved cabinets change only through migrations.
  - `cargo xtask schema` cannot see inside the spec. The store test `a_cabinet_spec_is_stored_as_readable_json` pins the stored JSON and fails on any shape change, which is the cue to write the migration.
  - Tools reading the database follow its migrations, since a field can change meaning under the same name.
  - Per-job exports and sharing jobs between installations need a version carried with each exported spec, designed when they arrive.
  - SQL reads a parameter with `json_extract`. A column that lists or sorts by one, such as the name, can be added later as a generated column without rebuilding the table.

## 2026-11-02: Job thumbnails are drawings picked by cabinet count
- **Context:** The job list shows a picture of each job. Drawing a job's own cabinets needs positions, openings and a 2D renderer the app does not have yet, and a picture that changes as cabinets are added already tells jobs apart.
- **Decision:**
  - Thumbnails are line drawings rendered ahead of time and embedded in the app, each tagged with how many base, wall, tall and vanity cabinets it shows. Their generator lives in git history.
  - A job shows a thumbnail closest to its own counts, read in the job list query. Its ID picks among the closest by rendezvous hashing, so jobs with the same cabinets look different and a job keeps its thumbnail while it remains among the closest. The pick is computed on display and never stored.
  - Images are lossless WebP, the smallest lossless format for flat line art, decoded by the pure-Rust `image-webp`. They are drawn in black ink, white paper and one accent colour, and the app recolours those three to the theme.
- **Consequences:**
  - The thumbnails add about 0.4 MB to the app. Regenerating them can change the thumbnail of existing jobs.
  - A cabinet type the drawings don't count shows as a base cabinet.
  - A drawing of the job's own cabinets in the same style can take their place once cabinets have positions and openings, reusing the generator's projections and face painters.

## 2026-11-04: A room lays its cabinets out along one wall
- **Context:** The MVP kitchen is one straight wall. Shops add cabinets from templates and edit them, and need to see the kitchen in 3D without placing each cabinet by hand.
- **Decision:**
  - A job has one room, created with it and named "Kitchen", and new cabinets go into it. The `room` table links each room to its job and each cabinet to its room.
  - Each cabinet stores its `elevation`, the height of its bottom off the floor, copied from its template: 0 for base, tall and vanity cabinets, 54" for wall cabinets. The UI labels it "Off floor".
  - Cabinets at elevation 0 form the base run and the rest form the wall run. Both start at the left end of the wall and fill left to right in creation order, which UUIDv7 IDs give. Every cabinet's back is against the wall.
  - A cabinet's place along the wall is calculated, never stored. The base run packs its cabinets side by side. The wall run does the same, moving each wall cabinet past any base-run cabinet that reaches above its bottom, such as a tall cabinet.
  - The 3D view draws a floor and the back wall, sized to fit the cabinets. A room stores no dimensions.
  - A migration gives every job a Kitchen, moves its cabinets into it, and writes each cabinet's elevation: 54" for type `wall`, 0 otherwise.
- **Consequences:**
  - Removing a cabinet closes its gap, and resizing one shifts the rest of its run, so edits never leave overlaps.
  - Free placement arrives as an optional stored position on a cabinet. A placed cabinet keeps it, and the runs pack around it the way the wall run passes a tall cabinet. Elevation stays the default height.
  - Reordering arrives with a fractional index, filled from ID order by a migration (see the operation log decision).
  - Several rooms per job need only UI, since rooms already have their own table.

## 2026-11-04: Lengths are typed as napkin math and shown to 1/32"
- **Context:** MVP shops work in inches: the templates, the 3/4" plywood, tapes and fences marked in sixteenths and thirty-seconds. They also read metric hardware specs and do quick sums while fitting cabinets to a wall. Lengths are stored exactly (see the nanometres decision), so a field can show a rounder number than it holds.
- **Decision:**
  - Lengths show as inches and a reduced fraction, rounded to the nearest 1/32": `34 1/2"`, `3/4"`, `96"`. Hovering one shows its exact value in decimal inches and millimetres. There is no unit setting.
  - A length field takes a forgiving expression, worked out once when the field commits. The exact result is stored, never the expression.
  - It reads whole and decimal numbers (`.` or `,`), fractions, mixed numbers (`34 1/2`, `34-1/2`, `½`) and feet and inches (`4'6"`, `4' 6 1/2"`, `4'-6"`), with `"`, `in`, `'`, `ft`, `mm`, `cm`, `m` and their usual spellings.
  - Operators are `+`, `-`, `*`, `/`, `x`, `×` and `÷`. × and ÷ come before + and −, with no parentheses. A dash between a whole number and a fraction with no spaces makes a mixed number; with spaces it subtracts.
  - A bare number is a count in × and ÷. In + and − it is a length, in the expression's unit when it uses exactly one, inches otherwise: `20mm + 20` is 40 mm, `3/4" / 3` is 1/4".
  - An expression that starts with an operator applies to the field's exact value: `+1/16"`, `/3`. Lengths are never negative, so a leading `-` subtracts.
  - Text that does not read as a positive length, or 0 where a field allows it, keeps the field red with a short hint and commits nothing. Esc puts the stored value back. A valid entry commits as one undo step and shows in display form.
  - Parsing and display live beside `Length` in `kaleidoscope-core`, shared by the app and the panels list. Commands take nanometres.
  - When the model divides a length into pieces (opening shares, a pair of doors, shelf spacing), each piece rounds down to 1/32". The leftover 1/32"s go one each to the last pieces, working back, and anything under 1/32" left over goes to the piece before them, which is the last piece when no whole 1/32" is left over.
- **Consequences:**
  - Typed lengths add up exactly: five cabinets entered as `36"/5` fill exactly 36".
  - Each calculated piece sits within 1/32" of its exact share, and the shown sizes add up to the total.
  - Shown sizes carry no rounding mark. Hovering is how a shop sees a value off the grid.
  - The 1/32" split grid belongs to the model, so parts never depend on a display preference. Millimetre display, its setting and a metric split grid are decided together when metric shops need them.
  - Parentheses and further math can join the parser without touching anything else.

## 2026-11-08: How the MVP cabinet is built
- **Context:** The panels list, the 3D view and the hardware counts all start from one set of part formulas. Stock and ready-to-assemble makers list a cabinet's depth as the box, with the door on top of it.
- **Decision:**
  - Cabinets are frameless and full overlay, with butt joints that leave part sizes unchanged.
  - The plywood back is applied over the rear of the box, and the sides stop in front of it.
  - Base and vanity cabinets get two flat 4" stretchers. Wall and tall cabinets get a full top.
  - Sides run to the floor with a notch at the front for the toe. Wall cabinets have no toe.
  - `W`, `H` and `D` are the cabinet's width, height and depth. `D` is the box including its back and excluding its fronts, so a 24" base measures about 24 3/4" with doors.
  - Each cabinet owns measured thicknesses for carcass (`T`, including the toe kick), applied back (`B`), shelves and decorative fronts. All four start at 3/4". `K` is the toe height and `S` the toe setback: 4" and 3" on base, tall and vanity cabinets, 0 on wall cabinets. `R` is the 1/16" reveal at the outer edges and `G` the 1/8" gap between fronts. `Wi` is `W − 2T` and `Di` is `D − B`.
  - The parts:
    - **Side**, two: `Di × H`, notched `K` high and `S` deep at the front bottom.
    - **Bottom**: `Wi × Di`, between the sides with its underside at `K`.
    - **Stretcher**, front and rear: `Wi × 4"`, flat between the sides, level with the top of the box. The front one is flush with the sides' front edges and the rear one sits against the back.
    - **Top**: `Wi × Di`, between the sides, level with the top of the box.
    - **Back**: `W × (H − K)`, behind the sides with its bottom edge at `K`.
    - **Toe kick**: `Wi × K`, between the sides with its face at the back of the notch. Cabinets with no toe have none.
    - **Shelf**: `(Wi − 1/16") × (Di − 1/2")`, centred, against the back, spaced evenly between the bottom and the top of the interior.
    - **Door**: `(W − 2R) × (H − K − 2R)`. Each door of a pair is `(W − 2R − G) / 2` wide.
    - **Drawer front**: `W − 2R` wide. In a stack of `n` fronts, the heights add up to `H − K − 2R − (n − 1)G`.
    - Fronts use their own thickness, on the face of the box, starting `R` above `K`.
  - Edge banding goes on the front edges of sides, bottoms, tops, front stretchers and shelves, and all four edges of doors and drawer fronts. Backs, rear stretchers and toe kicks have none. Listed sizes are finished sizes, with no deduction for band thickness.
  - Grain runs up the cabinet on sides, backs and doors, and left to right on every other part.
  - Drawer boxes are bought in, never cut from plywood.
  - Formulas read each cabinet's own toe and top values and never its type, so a shop's own type name builds the same way.
  - A part that works out to zero or less stays off the list and the cabinet shows a warning. The edit still goes through.
  - If the shelves' combined thickness exceeds the inside height, the cabinet warns and omits the whole shelf stack from the model and lists, including its pins. A stack that fits gets no minimum-clearance warning.
  - With default stock, a 24" × 34 1/2" × 24" base with one door and one shelf has sides 23 1/4" × 34 1/2", bottom 22 1/2" × 23 1/4", two stretchers 22 1/2" × 4", back 24" × 30 1/2", toe kick 22 1/2" × 4", shelf 22 7/16" × 22 3/4" and door 23 7/8" × 30 3/8".
- **Consequences:**
  - The notch is the one non-rectangular cut, and the 3D view draws a side as two boxes.
  - Wall cabinets hang by screws through the back. Whether those screws alone meet the rule that hanging loads go to the case members is unconfirmed, and a hanging rail is the answer if they do not.
  - All construction types are planned. Ladder bases, levelling legs, captured backs, dados and blind dados each arrive as a construction option with its own formulas, including the option of thin grooved backs.
  - The edge of the back shows on the exposed end of a run until end panels arrive.
  - Cut sizes that deduct band thickness build on these finished sizes.

## 2026-11-08: What a shop sets on an MVP cabinet
- **Superseded in part by [#245](https://github.com/litekraft/kaleidoscope/issues/245):** Vanity is no longer a bundled template or suggested type. Saved vanities keep their own spec and original template reference; cabinet types remain free text.
- **Context:** The MVP keeps options few: doors, drawers and shelves with a handful of choices. A new cabinet lands at the end of its run and placed cabinets stay where they are, so a cabinet's front has to change without replacing the cabinet.
- **Decision:**
  - Beyond its name, type, size and `elevation`, a cabinet's spec holds `toe.height`, `toe.setback`, `top` and `shelves`, each editable. `top` is a choice property (stretchers, full top). `shelves` is a whole number from 0 to 20 for the whole cabinet.
  - Everything else in how the MVP cabinet is built stays fixed.
  - `elevation`, `toe.height` and `toe.setback` accept 0. Every other length is above zero.
  - The inspector lists a cabinet's openings top to bottom, and each row's kind (drawer or doors) and height can be edited. Add puts a row at the bottom and any row can be deleted. Rows don't reorder, since editing kinds and heights reaches any stack.
  - A typed height is a fixed front height. A blank height takes an equal share of what is left, so `share` is 1 on every MVP opening.
  - A doors opening holds one or two doors, copied from its template. Resizing a cabinet leaves the count alone. A door wider than 24" shows the cabinet warning, since hinge guidance stops near there.
  - Nine templates ship, one size each. Toe and top follow how the MVP cabinet is built, and `elevation` follows the room layout decision. Sizes are width × height × depth:
    - **Base, 1 door:** 24" × 34 1/2" × 24", one door, 1 shelf.
    - **Base, 2 doors:** 36" × 34 1/2" × 24", two doors, 1 shelf.
    - **Base, drawer and door:** 21" × 34 1/2" × 24", a 6" drawer over one door, 1 shelf.
    - **Base, 3 drawers:** 18" × 34 1/2" × 24", a 6" drawer over two equal drawers, no shelves.
    - **Sink base:** 36" × 34 1/2" × 24", two doors, no shelves.
    - **Wall, 1 door:** 18" × 30" × 12", one door, 2 shelves.
    - **Wall, 2 doors:** 30" × 30" × 12", two doors, 2 shelves.
    - **Tall pantry:** 24" × 84" × 24", two doors, 4 shelves.
    - **Vanity:** 30" × 31 1/2" × 21", two doors, no shelves.
  - Base 1 door, Wall 2 doors, Tall pantry and Vanity hold the IDs saved cabinets reference.
  - A migration writes each saved cabinet's toe and top by its type, 0 shelves and no openings.
- **Consequences:**
  - A cabinet keeps its ID through every front edit, and so its place in the run. Swapping it to another template can keep both.
  - The opening table references cabinets, and a cabinet's openings stay through every edit to it (see the SQLite decision).
  - Hinge side arrives with hinge boring. Until then it would change no part and no hardware count, and a single door's pull stays at its right edge in 3D.
  - False fronts, share weights and reordering openings build on the stored openings without reshaping them.
  - Insert entities arrive by migration with the second kind of insert.
  - A shelf can land behind a drawer on paper. Shelves sit on pins, so the shop sets them at the bench.

## 2026-11-08: What hardware an MVP cabinet lists
- **Context:** The hardware list tells a shop what to order for each cabinet and the whole job. The Library will grow to cover the hardware shops buy, and it starts with one popular product of each kind. The MVP has no machining, so hardware changes no part.
- **Decision:**
  - The Library ships one product of each kind, and every cabinet uses it with nothing to choose: a 110° full-overlay concealed hinge on a 0 mm plate, an undermount slide for 5/8" drawer box sides, a 5 mm shelf pin and a stainless bar pull.
  - Each kind is a typed Library entry named for the real product:
    - **Hinge** (`hinges/`): name and plate name; its fit holds the door height bands.
    - **Slide** (`slides/`): name and locking device name; its fit holds the lengths, depth clearance, and box width and height deductions.
    - **Shelf pin** (`shelf-pins/`): name; its fit holds the pins per shelf.
    - **Pull** (`pulls/`): name and finishes; its fit holds the hole spacings.
  - A drawer box has no entry. Its size comes from its opening and the slide entry.
  - The list, in the terms of how the MVP cabinet is built:
    - **Hinge and plate:** each door counts on its own, by height: 2 up to 36", 3 up to 64", 4 up to 87", 5 up to 98". One plate per hinge.
    - **Slide pair and locking device pair:** one of each per drawer. The slide is the longest of 9", 12", 15", 18" or 21" where `L + 3/4" ≤ Di`.
    - **Drawer box:** one bought-in box per drawer. Width is `Wi − 13/32"`, length is the slide's, and height is the drawer's opening minus 21 mm, rounded down to a 1/2" step.
    - **Shelf pin:** four per shelf.
    - **Pull:** one per door and one per drawer. Doors take 128 mm hole spacing. A drawer takes the longest spacing no more than a third of its front's width, and never less than the smallest spacing.
  - A drawer's opening is the interior height behind its front, from the top of the bottom (`K + T`) to the underside of the stretcher or top (`H − T`), split at the middle of each gap between fronts.
  - A slide or box that does not fit stays off the list and the cabinet shows a warning, as parts do. A door over 98" lists 5 hinges and shows the warning.
  - Legs and screws stay off the list.
  - Base, 3 drawers lists 3 pairs of 21" slides, 3 pairs of locking devices, 3 boxes 16 3/32" wide and 21" long at 4 1/2", 11" and 10 1/2" tall, and 3 pulls at 128 mm. Base, 1 door lists 2 hinges, 2 plates, 4 shelf pins and 1 pull at 128 mm.
- **Consequences:**
  - The list reads the Library live (see the Library decision), so a new app version can change a saved job's hardware.
  - A second product of a kind brings a reference in the cabinet spec, written into saved specs by a migration.
  - Door height alone sets the hinge count, since a plywood door up to 24" wide and 36" tall stays under the 15 lb band. Wider doors and heavier materials bring weight into the count.
  - Knobs, other drill patterns and pull offsets arrive with the handle editor and its drilling.
  - Part numbers for each length and finish join the entries when ordering or pricing needs them.

## 2026-11-08: The job view is an object tree and inspector beside the 3D view
- **Context:** A shop adds cabinets from templates, edits one cabinet or many, watches the kitchen in 3D and reads the panels and hardware for a cabinet or the whole job. The 3D view deserves most of the window. Some changes belong on one cabinet and some across a run or the kitchen.
- **Decision:**
  - The job view has two panels and a ribbon along the bottom. The 3D view fills the right panel. The left panel holds a link back to Jobs, the object tree on top and the inspector under it.
  - The tree reads Kitchen, then Base run and Wall run, then each cabinet numbered in creation order, then its Front, Box and Hardware down to each opening, part and hardware item. Selecting a cabinet opens it and closes the others, and an arrow folds a node without selecting it. A cabinet with a warning is marked in the tree.
  - The selection is one tree node, and the inspector follows it:
    - **Nothing:** the job's name and status and the template tiles. A job opens this way, and clicking empty space in the 3D view or pressing Esc returns to it. A tile adds a cabinet to the end of its run and keeps nothing selected, so several can go in one after another.
    - **Kitchen:** every cabinet, with the properties that reach across cabinets.
    - **A run:** that run's cabinets, with the same properties.
    - **A cabinet:** everything in what a shop sets on an MVP cabinet. A cabinet is selected from the tree, the 3D view or the ribbon. Toe fields hide only on a cabinet that is off the floor with no toe.
    - **An opening:** its kind and height, and the fronts they give.
    - **A part or hardware item:** its values, read only.
  - The properties that reach across cabinets, each with the cabinets it fits:
    - **Toe height and setback:** cabinets with a toe.
    - **Top drawer height:** cabinets whose top opening is a drawer with a fixed height.
    - **Off floor:** cabinets off the floor.
  - A property shows only while a selected cabinet fits it, along with how many it reaches. Values that differ show as Mixed. An edit reaches only the cabinets it fits, as one undo step (see the decision on changes across a job), and must be above zero, so it never empties its own section.
  - The ribbon sums up the selection: which cabinet or how many, panel and hardware totals, and any warning. Its arrows step through cabinets one at a time. It opens upward over the 3D view into the selection's panels and hardware, and with nothing selected it lists the whole job.
  - An empty kitchen shows the floor and wall with a prompt to pick a template, and the tree shows only Kitchen.
- **Consequences:**
  - Which properties reach across cabinets is a judgement kept by hand. Each new property decides whether it belongs on the kitchen, a run or only a cabinet.
  - Picking several cabinets by hand builds on the same selection.
  - Part edits arrive as an inspector for a part, on nodes the tree already has.
  - Plan, elevation and split views can share the right panel.
  - Undo and redo stay on the keyboard until buttons earn a place.

## 2026-11-08: How the MVP 3D view looks and moves
- **Context:** The 3D view is where a shop watches a kitchen take shape and shows it to the customer. Straight cabinet parts can be drawn as boxes without needing detailed models or textures.
- **Decision:**
  - The view draws each part as a box at its real size and place, from how the MVP cabinet is built. A notched side is two boxes.
  - Carcass parts are birch and fronts are painted warm white, on every cabinet. Fronts and pulls darken a little in the dark theme. The floor and wall are plain warm tones that follow the theme.
  - Shading is soft, from fixed lights that stay put as the camera moves. A soft shadow lies on the floor under each group of cabinets standing side by side, and on the wall under each group of wall cabinets.
  - Each box has edge lines one physical pixel wide, in a darker shade of its own colour.
  - Pulls are drawn as a bar on two posts, running 3/4" past each hole and standing 1 1/4" off the front. A fixed rule places them:
    - **Door:** upright, 1 1/2" in from the right edge of a single door and from the meeting edges of a pair. Its middle is 6" below the top of the door on base and vanity cabinets, 6" above the bottom on wall cabinets, and 36" off the floor on cabinets taller than 60".
    - **Drawer:** level, centred on its front.
  - A selection takes the accent colour: strongly on its fronts, lightly on its carcass, with every part's edges in the strong accent. A cabinet, a run and the Kitchen all look this way.
  - A selected opening takes nearly the full accent on its fronts while the rest of its cabinet keeps the light tint. A selected part does the same, and a part inside the box turns its cabinet's fronts and pulls see-through so it shows.
  - Hovering a cabinet outlines it in the strong accent and shows its name and size.
  - The view is in perspective through a 30° lens. It opens 28° to the right of straight on and 16° up, with the floor and wall in frame.
  - Drag orbits around the middle of the view, up to 85° to either side and from level to 75° up, so the wall stays behind the cabinets and the floor below them.
  - Right-drag, middle-drag, Shift-drag and two-finger scroll pan. The mouse wheel and pinch zoom on the middle of the view, with no zoom buttons.
  - Reset view, at the top right of the view, and the Home key return to the opening view. `F` frames the selection, and double-clicking a cabinet frames it.
  - The camera keeps the floor and wall in frame as the kitchen grows or shrinks, easing over about a third of a second. Dragging, panning or zooming hands the camera to the shop until Reset view. Selecting never moves it.
  - Cabinets glide to a new size and place over about a quarter of a second, taking the rest of their run with them. A new cabinet opens out from its left edge. Only the picture glides: the model holds the new value at once, and adding or removing a front shows at once.
  - The view draws into its own texture, with a 32-bit depth buffer and 4× MSAA, and egui shows the texture as an image. Parts are instanced boxes, and a click picks with a ray against each cabinet's box.
- **Consequences:**
  - Birch and warm white stand for every cabinet until materials and finishes arrive, which bring each cabinet its own colours.
  - A pull's place is only for the picture and changes no part. Stored offsets replace the rule with the handle editor and its drilling (see what hardware an MVP cabinet lists).
  - Hinge side moves a single door's pull when it arrives (see what a shop sets on an MVP cabinet).
  - The orbit limits suit one straight wall. Islands and L- and U-shaped layouts bring views from every side.
  - The view's texture, depth buffer and 4× MSAA take about 36 bytes per physical pixel of the view, and the window itself needs no depth buffer or MSAA. Whatever draws the app draws the view as well, such as `cargo xtask shot` and UI tests that render.

## 2026-11-09: What the MVP panels and hardware list shows
- **Context:** The list is what a shop carries from the screen to the saw and to its suppliers. The MVP has no nesting or labels. Selecting a cabinet shows that cabinet alone, so a list across cabinets earns its place with totals: how many of each panel to cut and which cabinets they go to.
- **Decision:**
  - The ribbon opens into two tables side by side, panels and hardware, for the selection. Kitchen or nothing selected lists the whole job, a run lists its cabinets, and a cabinet or anything below it lists that cabinet. The ribbon's totals add up the Qty columns.
  - The panels table reads Part, Qty, Length, Width, Band and Cabinets. Cabinets gives the numbers from the tree and hides when the list covers one cabinet.
  - Length is always the dimension along the grain and Width the one across it, so Length can be the shorter side. The heading includes the uniform default thickness when applicable; otherwise the preview shows each row's exact thickness in millimetres.
  - Panels with the same name, exact size (including thickness), notch and band share a line with a count, at every level of selection. Stretchers list as Front stretcher and Rear stretcher.
  - The panels table does not show notch details. A notched side is named `Side`, just like a plain side.
  - Band reads `Front` for one front edge, `All 4` for doors and drawer fronts, and `—` for none.
  - The hardware table reads Item, Qty and Spec, merged across the selection by product and spec. Item is the Library entry's name. Slides and locking devices count in pairs. A drawer box's spec reads `16 3/32" W × 21" L × 4 1/2" H`.
  - Both tables keep a fixed order, the one in how the MVP cabinet is built and what hardware an MVP cabinet lists, with the largest first within a part or item.
  - Rows are read only, and the heading repeats the ribbon's warnings.
  - `Copy preview` copies both tables as tab-separated text, panels then hardware, with rounded sizes as shown and no notch details. It stays available when panels are missing.
  - `Copy exact panels` copies only the selected panels as tab-separated text, with exact finished sizes in millimetres (not cutting blanks), notch dimensions and cabinet numbers. An empty selection or a panel blocker disables it. The overlay names the affected cabinet and reason; hardware fit warnings alone do not block it.
- **Consequences:**
  - Two lines can read the same when only their notches differ or when their exact sizes differ by less than 1/32". Hovering over a size shows its exact value.
  - CSV files and printing arrive with cut list export and read the same lines.
  - Sheet counts arrive with nesting, and a total edge banding length when ordering needs it.
  - Clicking a line to find its panels in 3D can build on the cabinets each line already carries.

## 2026-11-12: Hardware entries split fit from look
- **Context:** Hardware comes in far more looks than geometries, and the reverse holds too. Pulls of different styles and finishes often drill alike, two holes at 96 mm. Undermount slides that leave a drawer looking the same need different boxes: 21 mm or 1" less height, a 6 or 7 mm rear hole, a 35 mm or 2 1/2" rear notch. Concealed hinges that look alike on a door drill 45/9.5, 48/6 or 52/5.5. Shelf pins need 5 mm or 1/4" holes, larger with sleeves, and locking pins add a hole in the shelf.
- **Decision:**
  - Every hardware entry has a fit and a look. The fit holds every number that can change a part, a hole or a size. The look holds the rest: name, style, finishes, 3D shape, features such as soft-close, and the items ordered with it, such as a hinge's plate.
  - Each kind's fit is its own type. Parts and machining read only the fit; the 3D view and the hardware list read the look.
  - Fits compare by value. Products with equal fits build the same cabinet, so swapping one for the other changes the 3D view and the hardware list, never a part.
  - An entry is a product line: one file holds its sizes and finishes.
  - No rule infers a fit from a kind or a look. Every number comes from the chosen product's fit.
- **Consequences:**
  - A cabinet references hardware by product id and finish once a second product of a kind arrives.
  - Swapping to a product with another fit rebuilds the cabinet's parts, even when its look stays the same.
  - A fit holds only the numbers the app reads. Drilling patterns, notches and rear holes join it with machining.
  - The Library is read live, so a change to a product's fit changes saved jobs' parts. Whether a job pins its fits is decided with machining.

## 2026-12-04: A cabinet keeps its room position
- **Context:** The 2026-11-04 room layout packed cabinets on every edit, closing gaps that shops may have left for a reason. Placement rules were agreed in #174.
- **Decision:** A cabinet spec requires `position: {x, y, z}` for the box's left/bottom/back corner, in room-space integer nanometres. `position.y` replaces `elevation` and is the value **Off floor** edits. The wall guides alignment, but is not a transform parent. A Kitchen still has no measured wall.
- **Consequences:**
  - The base run is at Y = 0 and the wall run is above it. Quick add starts at the rightmost end of its run (or X = 0 for an empty run); a new wall cabinet can pass a tall one. A new cabinet or an edit must fit without moving neighbours. Boxes may touch, but their interiors may not overlap.
  - Cabinet numbering follows creation order, and cuts and hardware depend on construction rather than position.
  - This pre-alpha format change does not backfill positions. Its migration refuses databases with old cabinet specs without changing them; keep a copy and start with a fresh database. The schema version marks the spec change, not a per-row version.

## 2026-12-04: The Kitchen checks the exact destination of a move
- **Context:** Exact entry and the future Move handle need the same fit decision for one cabinet's new X (see #174 and #176). An optional measurement supersedes the no-dimensions rule in the [2026-11-04 one-wall layout decision](#2026-11-04-a-room-lays-its-cabinets-out-along-one-wall).
- **Decision:** X = 0 remains the left wall end. A new Kitchen still defaults to unmeasured: `room.wall_length` is NULL and the drawn right end does not limit placement. When set, `room.wall_length` is the measured right end in nanometres. Each reservation is a separate `reservation` row owned by its room, with its own ID, run and start and end X in nanometres. Preview and commit both check the proposed box, not the path. A commit checks the current room and writes only the cabinet's X as one operation.
- **Consequences:** A blocked destination names a cabinet, reservation or wall end. A box can fit flush with an end or reservation. Quick add still tries its existing append position; it does not fill gaps when that position is blocked. No editor for the wall measurement or reservations is needed to load them from a fixture.

## 2026-12-29: Kitchen joint defaults and cabinet overrides in SQLite
- **Context:** A cabinet can inherit the Kitchen's construction choice or keep its own (#298).
- **Decision:** `room.joint_defaults` and `cabinet.spec.joint_overrides` are JSON objects with `bottom` and `full_top` fields. Room defaults are `"butt"` or `"stopped"`; an override may also be `null` to inherit. An explicit override remains stored even when it equals the default.
- **Consequences:** The migration gives existing Kitchens two `"butt"` defaults and sets both overrides to `null` in every existing cabinet.
