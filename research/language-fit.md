# Language fit: Rust for the whole of Kaleidoscope

Research for one question: is Rust the right language for Kaleidoscope as a whole, given how much 3D and geometry it needs and that it grows toward a full cabinet design-to-manufacturing suite? The MVP ships on macOS; the finished product runs on macOS, Windows and Linux. Facts are as of 2026-11-04. Versions come from `Cargo.lock` (eframe, egui and egui-wgpu 0.37.0 on wgpu 30.0.1) and from crates.io and GitHub on that date. The MVP 3D view is settled in [Drawing 3D with wgpu inside eframe 0.37][k-wgpu] (paint callback, instanced boxes with line edges, CPU ray picking); this file builds on it and does not repeat it.

## Answer

**Stay with Rust, and keep egui/eframe on wgpu through the MVP, M1 and M2. Change five specific choices:**

1. **Restate Principle 6 as "Rust first".** A C or C++ library may sit behind one safe wrapper crate when no Rust option exists and it clearly earns its place. SQLite already enters this way: it is compiled from C source ([decisions][k-decisions], "One SQLite database"), so "Pure Rust" does not describe the codebase as it stands. Keep "no Electron, Tauri or webviews" until the UI trigger in point 5 fires.
2. **Model parts as 2.5D panels, never as general solids.** A part is a thickness, a 2D outline with holes, and machining features (holes, dados, pockets) with depths. Display meshes come from extruding the outline and cutting the features; mesh booleans are a display fallback only. CAM and nesting read the same 2D outlines. This sidesteps the weakest part of the Rust stack (B-rep kernels) and is what panel machining needs anyway.
3. **Generate drawings and 3D scenes in engine crates as display lists.** 2D: lines, arcs, text, dimensions. 3D: instances and line sets. Snapping, picking and dimension placement are pure functions in engine crates. The UI only paints the lists and maps input; the report crate writes the same 2D lists to PDF. The UI layer then stays replaceable at the cost of the app crate alone.
4. **Plan output as PDF first.** Shop drawings, cut lists, quotes and labels render to PDF in Rust and go to the OS viewer, or straight to a printer through CUPS or winspool. This research found no cross-platform print dialog for Rust; PDF-first makes that irrelevant.
5. **Review the UI layer at a fixed trigger:** when the office facets (quotes, pricing, customers, catalog management, spreadsheet-style formula editing, report design) come up for design, or when a right-to-left locale or a screen-reader requirement is committed. The candidates then are egui with heavier table widgets, Slint, or a web UI in Electron calling the same JSON command registry.

**Why:**

- The engine facets that are hardest to build or buy favour Rust: nesting (jagua-rs and sparrow are Rust and the strongest open nesting code found), exact integer geometry, arc-preserving toolpath offsets (cavalier_contours), polygon booleans and Minkowski sums (i_overlay, clipper2-rust), never-crash safety for machine output, CRDT sync (Automerge and Loro have Rust cores), an official MCP SDK, and an agent feedback loop of compiler, clippy, egui_kittest and egui_mcp.
- 3D is roughly even across languages for this product. Rust lacks a production B-rep kernel (Fornjot is shut down, truck has had no crates.io release since 2024-09-20, opencascade-rs calls itself "a major work in progress"), but cabinet parts do not need one. Everything on the roadmap (boxes, exploded views, machined panels, toolpath preview, heightmap simulation) is instanced meshes, extrusions, line sets and heightfields, which wgpu draws and which the Rerun viewer ships on the same egui-wgpu stack.
- Rust is weakest at data-heavy office UI and printing. Those are UI-layer and output questions, not engine questions. The engine/UI split (Principle 4) and the command registry, whose commands take and return JSON, let the UI layer change later without touching the engine.
- C++ with Qt and OpenCascade wins only on B-rep and STEP, which the roadmap does not need, and loses on safety, agent productivity (C/C++ has the lowest resolve rate in SWE-bench Multilingual) and build complexity. C#/.NET wins on office UI and DXF/DWG, but this research found no free cross-platform 3D control for Avalonia (the free one is DirectX 11) and Avalonia has no core printing API. TypeScript wins on UI, printing and three.js, but has the thinnest geometry, CAM and nesting libraries, so the engine ends up in a second language or in wasm.
- The established cabinet suites are Windows-only applications built on C++, .NET and AutoCAD. Their stacks fit a Windows-only constraint Kaleidoscope does not share, so they are evidence of scope (what the job takes), not of the right language.

**Switching cost:** the code is small (2,394 lines of engine crates including tests, 2,711 in the app, 628 in xtask, 17 lines of SQL migrations), and most decisions in `docs/decisions.md` are language-neutral. Today is the cheapest point to switch, and the evidence still gives no reason to. After M2 the engine holds parts, nesting, toolpaths, posts and simulation, and a port would also have to re-prove machine output (Principle 2). A UI-layer change stays cheap for as long as point 3 holds.

**Top risks, by the milestone where they bite:**

| Risk | Bites at |
|---|---|
| egui and wgpu ship breaking releases (wgpu every three months, egui five times in the twelve months to October 2026); agents also write calls against stale APIs | MVP onward, every upgrade |
| egui needs hand-built tables, inline editing and keyboard flow for the cabinet, parts and library editors | M1 |
| No print dialog or print preview in the Rust UI stack; PDF and label output are built in-house | M2 (cut list export) |
| G-code simulation has no mature Rust crate; Principle 2 requires a simulation test for every G-code change | M2 (toolpaths) |
| Key geometry crates have one maintainer each (clipper2-rust, manifold-rust, cavalier_contours) | M2 |
| True-shape nesting builds on research-grade code (jagua-rs, sparrow); multi-sheet and remnant handling is Kaleidoscope's own work | After M2 |
| DXF crates are thin (dxf) or young (acadrust); .NET's ACadSharp is clearly ahead | M3 |
| Office UI (quotes, pricing, report design, spreadsheet-style formulas) is where a web or .NET UI is clearly better | After M3 |
| No turnkey photoreal renderer for an egui/wgpu app | Off roadmap |
| No production B-rep kernel in Rust, if STEP or freeform solids are ever required | Off roadmap |

## What a full suite does

Microvellum publishes its module list, which is the clearest public picture of what a full cabinet design-to-manufacturing suite covers ([Microvellum modules][mv-modules]): 2D and 3D drawing; block (rectangular) and true-shape nesting, with grain matching, tabbing, common-line cutting and stay-down nesting; CNC machine code, horizontal boring machine code and an integrated post processor; part, product and CNC auto-labeling, plus on-demand label printing at shop-floor stations; DXF generation and custom CSV parts import; saw optimisation and saw code generation; scrap management; project costing and estimating reports; a Report Designer for reports and labels; a Spreadsheet Editor "for editing the parametric formula logic of products"; a single part editor; solid modeling tools and a solid model analyzer; work orders; material-handler connectivity.

What the established suites run on, from their own requirement pages:

- **Microvellum** "runs as an AutoCAD-based application and requires a licensed version of AutoCAD to operate" ([Microvellum][mv-autocad]), or ships on an OEM edition of AutoCAD ([Microvellum OEM vs AutoCAD][mv-oem]).
- **Cabinet Vision** requires "Professional levels of Microsoft Windows 10 and Windows 11 64bit", ships a bundled SQL Server, runs on Windows Server and Terminal Services, and warns that AMD graphics cards "have recently been causing issues" ([Cabinet Vision requirements][cv-req]; the page blocks automated fetches, so this is its text as indexed by search).
- **2020 Design** (version 14) requires 64-bit Windows 10 or 11 and a dedicated graphics card such as an NVIDIA RTX 3050, and warns that virtual machines such as Parallels hurt rendering ([2020 Design requirements][2020-req], read through the search index; the page redirects to its parent company's site).
- **Mozaik** requires Windows 10 or 11 and .NET Framework 4.5 or higher, with no macOS support ([Mozaik requirements][mozaik-req], read through the search index).
- **Implementation language:** a Cyncly posting for its kitchen-space design software asks for engineers "Extremely proficient and current in C++" with "C# Development exposure" and OpenGL ([Cyncly job][cyncly-job]). None of the other vendors publishes its language.

What this means for the language question:

- Most of the breadth is data, output and office work (labels, reports, costing, work orders, saw and machine files), not 3D. The language choice is mostly a choice about those facets plus nesting and CAM.
- Custom parts in the full suites lean on a solid modeler (Microvellum's solid modeling tools sit on AutoCAD). Kaleidoscope's 2.5D panel model covers cabinet parts without one; freeform custom parts are the case where a kernel would come back (see triggers).
- Photoreal rendering drives the GPU requirements of the design-side suites, so it matters to the people selling kitchens. It is off the roadmap here.
- None of these suites is cross-platform. Their stacks show what works on Windows, not what works on three operating systems.

## The Rust 3D and geometry stack

| Crate | Role for Kaleidoscope | State on 2026-11-04 | Shipped with it | Verdict |
|---|---|---|---|---|
| wgpu 30.0.1 | All GPU drawing | Released 2026-08-22; "we release a breaking version every three months" ([wgpu README][wgpu-readme]); 28.0.0 on 2025-12-18, 29.0.0 on 2026-03-19, 30.0.0 on 2026-07-01 ([releases][wgpu-releases]) | Rerun viewer (through re_renderer), egui-wgpu | Solid. Churn is the cost. |
| egui, eframe, egui-wgpu 0.37.0 | UI; 3D through a paint callback | Released 2026-10-15; "New releases will have breaking changes" ([egui README][egui-readme]); 0.33.0 2025-10-09, 0.34.0 2026-03-26, 0.35.0 2026-06-25, 0.36.0 2026-08-05 ([changelog][egui-changelog]) | Rerun viewer | Solid for the viewport. See the UI section for office screens. |
| re_renderer 0.42.0 | Reference for lines, points, picking on wgpu | "A custom wgpu based renderer tailored towards re_viewer's needs. Nevertheless, it can be used standalone" ([re_renderer][re-renderer]) | Rerun viewer | Read it as reference code; its API follows Rerun's needs. |
| three-d 0.19.0 | None | OpenGL 3.3 and WebGL2; on macOS "it still works, but it might not perform optimally"; "expect regular breaking changes until a 1.0.0 release" ([three-d][three-d]) | None found | Poor fit: a second, OpenGL renderer beside egui on wgpu. |
| Bevy 0.20.1 | None | "A new version of Bevy containing breaking changes to the API is released approximately once every 3 months" ([Bevy][bevy]); bevy_egui embeds egui inside a Bevy app, and Bevy-into-egui is a render-to-texture example inside a Bevy app ([bevy_egui][bevy-egui]) | Games | Poor fit: the app would become a Bevy app. |
| rend3 0.3.0 | None | Archived 2025-06-07, described as "MAINTENCE MODE" ([rend3][rend3]) | None | Do not use. |
| kiss3d 0.47.0 | None | "not designed to be feature-complete or fast" ([kiss3d][kiss3d]) | None | Prototypes only. |
| parry3d 0.31.1 | Ray casts and BVH for picking | Released 2026-09-18; 2D and 3D collision detection ([parry][parry]) | About 1 million downloads in 90 days | Use when picking outgrows a slab test. |
| lyon_tessellation 1.0.23 | Fill and stroke tessellation for 2D plans | 1.0 series, released 2026-10-20 ([lyon][lyon]) | About 3.8 million downloads in 90 days | Use for 2D plan fills if egui's painter falls short. |
| i_overlay 9.1.0 | 2D booleans, buffering | Boolean ops, four fill rules, buffering; "iOverlay powers polygon boolean operations in geo" ([iOverlay][i-overlay]) | geo | Use for region booleans. |
| cavalier_contours 0.9.0 | Profile and pocket offsets | Arcs kept as arcs, offsets of open, closed and self-intersecting polylines, multi-polyline offsets with islands; "Only rounded joins are supported for parallel offsets" ([cavalier_contours][cavalier]) | None found | Use for toolpaths: true arcs map to G2/G3. |
| clipper2-rust 1.2.0 | Offsets, booleans, Minkowski sums for nesting | "a complete, pure Rust port of the Clipper2 C++ library", claims exact behavioural match over 463 tests, `#![forbid(unsafe_code)]`, built by MatterHackers using Claude and maintained in spare time ([clipper2-rust][clipper2-rust]); upstream Clipper2 is archived and its successor repository is to be C++-only ([Clipper2][clipper2]) | None found | Use behind Kaleidoscope's own geometry module; one maintainer. |
| manifold-rust 0.19.2 | Mesh booleans for machining display | Pure Rust port of Manifold 3.5.4 that "passes Manifold's full test suite with identical results", per Manifold's own README ([Manifold][manifold], [manifold-rust][manifold-rust]) | Manifold (C++) is used by OpenSCAD and Blender | Fallback if 2.5D extrusion falls short. |
| manifold-csg 0.4.1 | Same, through C++ bindings | Safe bindings to manifold3d ([manifold-csg][manifold-csg]) | None found | Second fallback; adds a C++ build. |
| csgrs 0.20.1, boolmesh 0.2.2 | None | csgrs's README targets a 0.23.0 API while crates.io has 0.20.1 ([csgrs][csgrs]); boolmesh is new ([boolmesh][boolmesh]) | None found | Skip. |
| truck | B-rep, STEP | Active repository with fillets in progress, no crates.io release since 2024-09-20 ([truck changelog][truck-changelog], [truck-modeling][truck-crate]) | CADmium, which is inactive ([CADmium][cadmium]) | Watch. Not needed for panels. |
| Fornjot | None | "This project has been shut down", archived 2026-06-19 ([Fornjot][fornjot]) | None | Do not use. |
| opencascade-rs 0.3.0 | OCCT bindings | "The code is currently a major work in progress", API "still in flux", builds OCCT from source with CMake by default ([opencascade-rs][opencascade-rs]) | None found | The route to OCCT if STEP or B-rep is ever needed. |
| dxf 0.6.2 | DXF read and write | Released 2026-10-03; integration tests run only on Windows with the ODA File Converter ([dxf-rs][dxf-rs], [dxf][dxf-crate]) | None found | Use for M3 DXF part import. |
| acadrust 0.6.8 | DXF and DWG | Created 2026-02-07; claims R12 to R2018 read and write for both formats ([acadrust][acadrust]) | None found | Watch. |
| jagua-rs 1.1.0 | Collision engine for nesting | MPL-2.0; strip and bin packing; "Holes and inferior quality zones in containers"; continuous rotation; knapsack is "todo"; its bundled heuristic "should not be used as an optimization algorithm for any real-world use case" ([jagua-rs][jagua]) | sparrow | Base for true-shape nesting. |
| sparrow 0.3.0 | Nesting optimiser | MIT; "state-of-the-art nesting heuristic for 2D irregular strip packing"; strip packing only; rejects item holes; research code that stays faithful to its paper ([sparrow][sparrow]) | sparrowstudio.app | Reference algorithm. Sheets and remnants are Kaleidoscope's work. |
| G-code simulation | Material removal | Only small 2026 crates (chipbreaker, cutrail, gsim-rs), each under 120 downloads in 90 days ([crates.io search][crates-cam]) | None | Build a heightmap in-house. |

### When the gaps bite

- **MVP and M1:** nothing blocks. The kitchen view is the paint callback from the prior research. An exploded view is a per-part offset on the same instances. Machining in the parts editor is 2.5D: outlines with holes extrude directly, and pockets and dados cut a heightfield; manifold-rust covers anything that does not.
- **M2:** profile, drill and pocket toolpaths use cavalier_contours for arc-preserving offsets and clipper2-rust or i_overlay for region work. G-code simulation is in-house: a heightmap over the sheet is enough for 2.5D panel work. Rectangular nesting is in-house too (guillotine or skyline heuristics are small).
- **After M2:** true-shape nesting builds an optimiser on jagua-rs, which already models irregular sheets, holes and lower-quality zones, so remnants fit as containers. The patent note required by `docs/decisions.md` applies; sparrow's paper is the literature to cite.
- **M3:** DXF part import uses the dxf crate; mapping CNC layer-name conventions is app logic in any language.
- **Off roadmap:** STEP or freeform solids go through opencascade-rs or a thin cxx bridge to OCCT, not a language switch. Photoreal rendering has no turnkey path inside an egui app; exporting glTF to an external renderer is the cheap route, and an embedded path tracer is its own project.

## Facet by facet

| Facet | Rust strength | Rust weakness | Clearly better elsewhere? |
|---|---|---|---|
| 1. Job management, quotes, pricing, office reports | SQLite through Diesel is in place; typed models; PDF through krilla ([krilla][krilla]) or templated documents through typst, whose `World` trait and `compile` function embed it ([typst][typst]); Excel files through rust_xlsxwriter and calamine | No report designer; forms and grids are hand-built in egui | Yes for the UI: web data grids and report tooling, and .NET grids, are far ahead. The data side is even. |
| 2. Library and catalog | TOML through serde, embedded; vendor spreadsheets read by calamine 0.38 ([calamine][calamine]) | Catalog editing screens (tables with images) are hand-built | Only on the UI side (as facet 9). |
| 3. Parametric engine, shop formulas | Exact `Length`, typed commands; rhai 1.27 for sandboxed embedded scripting ([rhai][rhai]); mlua for Lua or Luau ([mlua][mlua]) | A spreadsheet-style formula editor (the kind Microvellum ships) needs a grid editor | No. JavaScript's built-in eval and C#'s Roslyn scripting are comparable, not better. |
| 4. Room design: 2D plan, elevations, 3D, dimensions, snapping | egui painter and `Scene` container for 2D ([egui changelog][egui-changelog], 0.31.0); wgpu paint callback for 3D ([prior research][k-wgpu]); parry for picking; lyon and kurbo for 2D geometry | No CAD-grade canvas widget; wgpu lines are one pixel wide, so thick edges need screen-space quads ([prior research][k-wgpu]); dimensioning and snapping are hand-written | No. three.js starts faster for 3D, and OCCT's viewer has dimensions built in, but dimension and snap logic is custom in every stack. |
| 5. Shop drawings, printing, labels | PDF writers (krilla, printpdf, svg2pdf); barcodes through rxing, a ZXing port ([rxing][rxing]); printing to CUPS and winspool through the printers crate ([printers][printers]); raw label jobs over the network are language-neutral | No print dialog or preview; typst's library API is not documented as stable | Yes: Qt Print Support (`QPrintDialog`, `QPrintPreviewDialog`, LGPLv3) ([Qt Print Support][qt-print]) and Electron's `webContents.print` and `printToPDF` ([Electron][electron-wc]) give dialogs and previews. PDF-first closes most of the gap. |
| 6. Nesting and optimisation | jagua-rs and sparrow (above); Minkowski sums in clipper2-rust | Research-grade; multi-sheet, grain and remnant logic are in-house | No. Rust is ahead: the JavaScript reference, SVGnest, has had no push since 2024-02 ([SVGnest][svgnest]). |
| 7. CAM: toolpaths, posts, simulation | cavalier_contours, clipper2-rust, i_overlay; exact integers; never-crash lints for machine output | No mature simulation crate; posts are text templates in any language | No. C++ has OpenCAMLib for 3D surfacing ([OpenCAMLib][opencamlib]) and CAMotics for simulation ([CAMotics][camotics]), neither needed for 2.5D panels. |
| 8. Interop: DXF and others | dxf 0.6.2; acadrust for DXF and DWG | Thin and young | Yes: .NET's ACadSharp (MIT, DXF and DWG, released 2026-10-28) ([ACadSharp][acadsharp]). |
| 9. Data-heavy UI | egui_table handles millions of rows ([egui_table][egui-table]); AccessKit; IME work in 0.35; system fonts and non-Latin scripts in 0.37 | Tables are "batteries not included"; no built-in i18n; no right-to-left layout; layout is egui's stated main weakness | Yes: a web UI is clearly better; Qt and .NET are better. See the next section. |
| 10. Storage, sync, backups, licensing, auto-update | SQLite bundled; Automerge and Loro have Rust cores ([Automerge][automerge], [Loro][loro]); keyring for licence keys; updates through cargo-packager-updater or Velopack, whose core is Rust and which supports Rust apps with delta updates ([Velopack][velopack]) | cargo-packager's last release is 2025-11-27 and its README does not cover signing or notarisation ([cargo-packager][cargo-packager]) | No. Electron's installer and update tooling is more mature, but Velopack serves Rust too. |
| 11. In-process MCP server | Official Rust SDK rmcp 3.8.0, 2026-10-26 ([rust-sdk][rmcp]); the command registry already takes and returns JSON with stable ids; egui_mcp drives live egui apps ([egui changelog][egui-changelog], 0.35.0) | None found | No. The TypeScript SDK is the reference ([typescript-sdk][mcp-ts]) and C# has an official one ([csharp-sdk][mcp-cs]); Rust's is at parity for a server. |
| 12. Installers, OS integration | cargo-packager builds DMG, app bundle, NSIS, MSI, deb, AppImage and pacman packages ([cargo-packager][cargo-packager]); muda for native menus, rfd for file dialogs, tray-icon ([muda][muda], [rfd][rfd]) | egui draws its menus inside the window, so a native macOS menu bar needs muda wired in | No. Electron and Qt have more mature deploy tooling, but nothing here blocks. |
| 13. AI-agent productivity | SWE-bench Multilingual: Rust has the highest resolution rate (58.14%) and C/C++ the lowest (28.57%), with JavaScript/TypeScript at 34.88% ([SWE-bench Multilingual][swebench-ml]); Multi-SWE-bench: Rust 15.90%, C++ 14.73%, TypeScript 2.23%, Java 21.88% ([Multi-SWE-bench][multi-swe]); deny-level lints; egui_kittest tests UI through AccessKit ([egui_kittest][egui-kittest]) | Compile times; egui, wgpu and glam churn means agents write stale calls (egui 0.34 deprecates `App::update` in favour of `App::ui`; glam 0.34 keeps projections only in a `camera` module, so `Mat4::perspective_rh` calls fail to compile) | No. Both benchmarks use Claude 3.7 Sonnet on other projects' issues, and neither measures C#, so they show direction, not size. |

## Is egui right for a data-heavy office app?

What the sources say:

- egui's README: "The main disadvantage of immediate mode is it makes layout more difficult"; "If you want a GUI that looks native, egui is not for you"; "New releases will have breaking changes" ([egui README][egui-readme]).
- Accessibility: egui "includes optional support for AccessKit, which currently implements the native accessibility APIs on Windows and macOS" ([egui README][egui-readme]). AccessKit itself ships Windows, macOS and Unix (AT-SPI) adapters that "don't yet support all types of UI elements" and "don't yet support rich text" ([AccessKit][accesskit]). From 0.37, egui_kittest fails a test when an input widget has no accessible name ([egui changelog][egui-changelog]).
- Text: from 0.34 egui renders glyphs with skrifa and vello_cpu, with hinting; harfrust shapes kerning and ligatures; 0.35 overhauled IME composition; 0.37 renders any system glyph, including colour emoji and non-Latin scripts ([egui changelog][egui-changelog]). The changelog has a fix for `TextEdit` in right-to-left layouts (0.32) and describes parley as a future step, so bidirectional layout is not part of egui today.
- Tables: egui_table offers auto-sized and resizable columns, hierarchical headers, sticky columns and header, expanding rows and "Support for millions of rows", with a "batteries not included" design ([egui_table][egui-table]). Sorting, filtering, inline editing, multi-cell selection and clipboard are the app's work.
- Production use: the Rerun viewer, a data-heavy tool, ships on egui 0.37 with egui_table, egui_tiles, egui_plot and egui_mcp ([Rerun Cargo.toml][rerun-cargo]).
- Localisation: egui has none built in; fluent-rs (last release 2025-05-23) is the usual Rust choice ([fluent-rs][fluent]).
- Agents: egui 0.35 adds an inspection protocol and egui_mcp, "a mcp server that allows your agent to see and use egui apps", for reproducing bugs and verifying changes ([egui changelog][egui-changelog]).

Judgement: egui suits the MVP and M1 editors (cabinet and part inspectors, library browsing, job list): forms and lists of tens to hundreds of rows, immediate-mode code with no widget state to keep in sync, and a test and inspection loop agents can drive. It turns into a cost centre for spreadsheet-style editing, report design, print preview and right-to-left locales, which arrive with the office facets.

Other Rust UI layers:

- **Slint 1.18.1:** declarative `.slint` language; `@tr` translations through gettext ([Slint translations][slint-tr]); AccessKit accessibility on by default. Its royalty-free licence covers desktop apps on condition of showing the AboutSlint widget or a public attribution badge ([Slint royalty-free licence][slint-rf]). wgpu textures import behind a separate `unstable-wgpu-NN` feature per wgpu major version, which Slint's docs say can change in any minor release ([Slint wgpu][slint-wgpu]). Better than egui on accessibility and translation; riskier for the 3D view.
- **iced 0.14.0:** "Iced is currently experimental software" ([iced][iced]); last release 2025-12-07.
- **gpui-kit:** components for Zed's GPUI ([gpui-kit][gpui-kit]). This research found no documented way to embed a wgpu 3D view in it.

A web UI over the Rust engine:

- **Tauri** uses each OS's webview; on Linux that is WebKitGTK, whose version depends on the distribution's package ([Tauri webviews][tauri-webviews]). Tauri's own Linux guide says WebKitGTK and the driver can "disagree" (most often on NVIDIA) from blank windows to crashes, that "WebGL2 context creation succeeds even when the result is backed by a software rasterizer", that WebKitGTK "masks the WebGL renderer string", and advises "a non WebGL fallback on Linux" for WebGL-heavy apps ([Tauri Linux graphics][tauri-linux]). The WebGPU status page lists Safari 26 on macOS and does not list WebKitGTK ([WebGPU status][webgpu-status]). That rules Tauri out for a 3D-first app on Linux.
- **Electron** is built on Chromium and Node.js and ships them with the app ([Electron][electron]), so every OS runs the same WebGL2 implementation; WebGPU on Linux ships only on Intel Gen12+ (Chrome 144) and NVIDIA under Wayland (Chrome 147) ([WebGPU status][webgpu-status]). The Rust engine plugs in as a Node add-on through napi-rs ([napi-rs][napi-rs]) or as wasm. Printing and PDF come built in ([Electron][electron-wc]).
- **Shipped examples:** Zoo Design Studio is Electron with React and its Rust language tooling (KCL) compiled to wasm, and "The 3D view in Design Studio is just a video stream from our hosted geometry engine" ([Zoo][zoo]). Graphite's desktop app renders its web UI through CEF "to an offscreen texture, which is then drawn to the same window as the native viewport render" ([Graphite desktop][graphite-desktop]).
- **Costs:** a second language and toolchain, a serialisation boundary on every command (the registry already speaks JSON, so the boundary exists in shape), a larger download, slower start than Principle 10 wants, and a split between web-side and Rust-side 3D unless the viewport stays native as Graphite does.

Verdict: a web UI is the right hedge for the office facets later, not a reason to change the MVP. The trigger is in the Answer.

## Alternatives, judged

| Option | 3D and CAD tooling | Office UI, printing | Nesting, CAM, DXF libraries | Cross-platform desktop, packaging | Agent productivity | Fit |
|---|---|---|---|---|---|---|
| Rust, egui on wgpu (current) | wgpu solid; no B-rep kernel | Weakest of the options | Strongest for nesting and offsets; thin DXF | Native on all three; cargo-packager | Highest measured resolve rate | Best overall for this product |
| C++, Qt, OCCT or VTK | Strongest: OCCT 8.0.1 ([OCCT][occt]), VTK ([VTK][vtk]) | Strong: print dialogs and preview ([Qt Print Support][qt-print]) and mature widgets | OCCT data exchange; OpenCAMLib; Clipper2 upstream is C++ | Mature but heavy (CMake, deploy tools, OCCT builds) | Lowest measured resolve rate; manual memory management | Only if B-rep and STEP become core |
| C#/.NET, Avalonia 12 | Weak cross-platform: Helix Toolkit's Avalonia control is SharpDX (DirectX 11) ([Helix Toolkit][helix]); Ab4d.SharpEngine is commercial ([Ab4d][ab4d]) | Strong grids and forms; no core printing API ([Avalonia discussion][avalonia-print]) | ACadSharp for DXF and DWG; netDxf archived ([netDxf][netdxf]); Clipper2's successor is to be C++-only | Good; Velopack | Not measured by either benchmark | Strong for an office suite on Windows, weak for 3D on three OSes |
| TypeScript, three.js, Electron | three.js r187 ([three.js][threejs]); manifold-3d in wasm ([Manifold][manifold]); opencascade.js unpushed since 2023-08 ([opencascade.js][opencascade-js]) | Strongest | Weakest; heavy work goes to wasm or native add-ons | Electron mature; Tauri fails the Linux 3D test | Lowest TypeScript resolve rate in Multi-SWE-bench | Best UI, weakest engine |
| Rust engine, web UI in Electron | Native or three.js viewport | Strongest | Rust's | Electron's | Two languages | The hedge for the office facets |

Notes on each:

- **C++ with Qt and OpenCascade, VTK or OSG.** OCCT is LGPL-2.1 with an exception that lets object code using its headers ship "under terms of your choice" with a notice ([OCCT exception][occt-exception]). Qt Quick 3D is "available under the commercial license from The Qt Company" and "under the GNU General Public License, version 3", with no LGPL option ([Qt Quick 3D][qt-quick3d]), and Qt 3D is deprecated from Qt 6.8 ([Qt development list][qt3d]), so a permissively licensed app draws 3D through OCCT's viewer, VTK or OpenSceneGraph inside Qt Widgets. OpenSceneGraph's repository has had no push since 2024-08 ([OpenSceneGraph][osg]). Dune 3D's author calls OpenCascade "the only viable choice if we want to have STEP import/export and fillets/chamfers" and also "not a nice library to work with" ([Dune 3D][dune3d]). Never-crash (Principle 3) has no compiler enforcement in C++.
- **C#/.NET with Avalonia.** Avalonia 12.1.5 is MIT and active ([Avalonia][avalonia]). The office facets are its strength; the established Windows suites lean on .NET and C++. The gap is 3D on macOS and Linux: the free Helix Toolkit control is DirectX 11, so the options are a commercial Vulkan engine or an own renderer on an OpenGL control. Macad|3D, an active OCCT-based modeler, is "mainly based on the technologies .Net, C#, C++/CLI and OpenCASCADE Technology", and C++/CLI ties it to Windows ([Macad|3D][macad]).
- **TypeScript with three.js in Tauri or Electron.** three.js gives the fastest start for the viewport and the web gives the best office UI. Geometry, CAM and nesting would be written fresh or borrowed from wasm builds of C++ or Rust libraries (manifold-3d, sparrow's browser app), which puts the engine in a second language anyway. JavaScript numbers are doubles, so nanometre lengths stay exact only up to 2^53 (about 9,000 km, as `docs/decisions.md` notes for JSON), which is enough, but every arithmetic path must stay integral by convention rather than by type.
- **Rust engine with a web UI.** Keeps every engine advantage and gains the web's office UI, at the costs listed in the previous section. It is the most credible alternative and the one the UI trigger points to.
- **Anything else.** Godot with godot-rust bindings (gdext, release 0.5.5 on 2026-08-09) ships 3D, UI and desktop exports in one engine ([gdext][gdext]); it raises the same "the app becomes a game engine" question as Bevy and is not evaluated further here.

## Comparable apps and their stacks

| App | Kind | Stack | Source |
|---|---|---|---|
| Microvellum | Cabinet design to CNC | AutoCAD-based application or AutoCAD OEM edition | [Microvellum][mv-autocad], [OEM][mv-oem] |
| Cabinet Vision | Cabinet design to CNC | Windows 10/11 64-bit, bundled SQL Server | [requirements][cv-req] |
| 2020 Design | Kitchen design and rendering | Windows 10/11 64-bit, dedicated GPU; its parent company hires C++ engineers (with C# and OpenGL) for kitchen-space design software | [requirements][2020-req], [job][cyncly-job] |
| Mozaik | Cabinet design to CNC | Windows 10/11, .NET Framework 4.5+ | [requirements][mozaik-req] |
| OpenCutList | Woodworking cut lists, cutting diagrams, labels (SketchUp extension) | Ruby, with JavaScript and Twig dialogs and a C++ component | [OpenCutList][opencutlist] |
| FreeCAD | Parametric CAD | C++, Qt, OpenCASCADE, Coin3D, Python | [FreeCAD][freecad] |
| Dune 3D | Parametric 3D CAD | C and C++ (meson), GTK 4, OpenCascade, SolveSpace solver | [Dune 3D][dune3d] |
| CAMotics | 3-axis NC simulation | C++, Qt 5, OpenGL | [CAMotics][camotics] |
| Cura | 3D-printing slicer | Python and QML on the Uranium framework, CuraEngine in C++ | [Cura][cura], [CuraEngine][curaengine] |
| Plasticity (open-source repository) | CAD modeling | Electron 17, TypeScript, Preact, three.js 0.140 (`package.json`), C3D kernel vendored under `lib/c3d` | [Plasticity][plasticity] |
| Zoo Design Studio | Code-driven CAD | Electron, React, Rust KCL tooling compiled to wasm, hosted geometry engine streaming video | [Zoo][zoo] |
| Graphite | 2D graphics editor | Rust engine, web UI through CEF over a native wgpu viewport | [Graphite desktop][graphite-desktop] |
| Rerun viewer | Data visualisation with 3D | Rust, egui 0.37, egui-wgpu, re_renderer on wgpu | [Rerun Cargo.toml][rerun-cargo] |
| CADmium | Browser CAD on truck | Rust compiled to wasm, browser UI, Tauri for native builds; inactive | [CADmium][cadmium] |

Patterns: every B-rep kernel behind the apps in this table is C++ (OCCT in FreeCAD and Dune 3D, C3D in Plasticity), and the Rust B-rep efforts (Fornjot, CADmium on truck) are shut down or inactive. The web-UI CAD apps keep heavy geometry native or remote. The Rust app shipping 3D at scale (Rerun) uses exactly Kaleidoscope's UI stack.

## Cost of switching, today and later

- **Today:** 2,394 lines of engine crates (including tests), 2,711 in the app, 628 in xtask, 17 lines of SQL, 66 commits on `main`. The SQLite schema, the Library TOML, `GLOSSARY.md` and almost every decision in `docs/decisions.md` carry over to any language; the thumbnail generator is already TypeScript. By estimate, an agent port is days of work plus re-deciding the Rust-specific choices (Diesel, cargo-packager, the egui theme, the layering check in xtask).
- **After M2:** the engine adds parts, rectangular nesting, toolpaths, posts and simulation, each with exact-result tests. A port then means re-proving machine output under Principle 2, which is the most expensive thing in the codebase to get wrong.
- **UI layer only, at any time:** costs the app crate, provided editors keep their logic in engine crates (Answer, point 3). The JSON command registry already serves any front end.

## Risks and triggers

| Risk | Bites at | Mitigation | Trigger that changes the answer |
|---|---|---|---|
| egui and wgpu breaking releases; agents write stale API calls | MVP onward | Upgrade on each egui release in one focused change; keep wgpu reached only through `eframe::wgpu`; pin APIs in research notes | egui stalls on an old wgpu, or upgrades start costing more than a day each |
| Hand-built tables and forms in egui | M1 | egui_table plus a small set of shared editing widgets; follow the rule of three | Spreadsheet-style editing, report design or print preview become required |
| No print dialog or preview | M2 | PDF-first output; OS viewer for printing; printers crate for silent jobs | Shops require in-app print preview |
| In-house G-code simulation | M2 | Heightmap over the sheet, tested against exact expected depths | 3D (non-panel) machining enters scope, which needs dexels or a mesh-based approach |
| Single-maintainer geometry crates | M2 | One geometry module in `kaleidoscope-core` owns every call into them; vendor if abandoned | A crate goes unmaintained with a correctness bug |
| Research-grade nesting | After M2 | Own optimiser over jagua-rs; tests assert no overlaps and every part placed (Principle 12) | jagua-rs changes licence or stalls |
| Thin DXF support | M3 | dxf crate for parts import, fixtures from the public spec | DWG import becomes a requirement |
| Office facets in egui | After M3 | Keep the UI thin; JSON registry ready for another front end | The UI review trigger in the Answer |
| Photoreal rendering | Off roadmap | glTF export to an external renderer | Sales requires in-app photoreal renders |
| B-rep or STEP | Off roadmap | 2.5D panels | Freeform custom parts or STEP exchange become requirements: add OCCT through opencascade-rs or a cxx bridge, not a new language |
| Linux GPU variety | Cross-platform milestone (M0 item "App opens on macOS, Windows and Linux") | wgpu's Vulkan and GL backends; CI on all three | A target shop's machines fail wgpu on every backend |

## Open questions

- Will shops need STEP exchange or freeform solids (hardware models, curved countertops)? If yes, OCCT enters through a wrapper crate.
- Which locales must ship? A right-to-left language moves the UI answer.
- Are in-app photoreal renders a sales requirement? The design-side suites' GPU requirements suggest designers use them.
- Should shop-written formulas look like spreadsheet formulas? Microvellum's Spreadsheet Editor suggests shops expect that, which needs a grid editor.
- Does label printing go through printer drivers or raw printer languages over the network?

## Sources

1. [Kaleidoscope engineering principles][k-principles]
2. [Kaleidoscope decisions][k-decisions]
3. [Kaleidoscope roadmap][k-roadmap]
4. [Research: drawing 3D with wgpu inside eframe 0.37][k-wgpu]
5. [Road to MVP, litekraft/kaleidoscope#16][k-mvp]
6. [Microvellum product and module definitions][mv-modules]
7. [Microvellum: AutoCAD-based software for cabinet manufacturing][mv-autocad]
8. [Microvellum OEM vs standard AutoCAD][mv-oem]
9. [Cabinet Vision minimum system requirements][cv-req]
10. [2020 Design system requirements][2020-req]
11. [Mozaik system requirements][mozaik-req]
12. [Cyncly software engineer posting, kitchen-space design software][cyncly-job]
13. [wgpu README][wgpu-readme] and [releases][wgpu-releases]
14. [egui README][egui-readme] and [egui 0.37.0 changelog][egui-changelog]
15. [re_renderer README][re-renderer]
16. [Rerun workspace Cargo.toml][rerun-cargo]
17. [egui_table README][egui-table]
18. [egui_kittest][egui-kittest]
19. [three-d][three-d]
20. [Bevy][bevy] and [bevy_egui][bevy-egui]
21. [rend3][rend3]
22. [kiss3d][kiss3d]
23. [parry][parry]
24. [lyon_tessellation][lyon]
25. [iOverlay][i-overlay]
26. [cavalier_contours][cavalier]
27. [Clipper2][clipper2] and [clipper2-rust][clipper2-rust]
28. [Manifold][manifold], [manifold-rust][manifold-rust], [manifold-csg][manifold-csg]
29. [csgrs][csgrs], [boolmesh][boolmesh]
30. [truck changelog][truck-changelog], [truck-modeling on crates.io][truck-crate]
31. [Fornjot][fornjot]
32. [CADmium][cadmium]
33. [opencascade-rs][opencascade-rs]
34. [dxf-rs][dxf-rs], [dxf on crates.io][dxf-crate], [acadrust][acadrust]
35. [jagua-rs][jagua], [sparrow][sparrow]
36. [crates.io search for CNC simulation][crates-cam]
37. [krilla][krilla], [typst crate docs][typst], [printers][printers], [rxing][rxing]
38. [rhai][rhai], [mlua][mlua], [calamine][calamine]
39. [MCP Rust SDK][rmcp], [MCP TypeScript SDK][mcp-ts], [MCP C# SDK][mcp-cs]
40. [Automerge][automerge], [Loro][loro]
41. [cargo-packager][cargo-packager], [Velopack][velopack], [muda][muda], [rfd][rfd]
42. [AccessKit][accesskit], [fluent-rs][fluent]
43. [Slint royalty-free licence][slint-rf], [Slint translations][slint-tr], [Slint wgpu module][slint-wgpu]
44. [iced][iced], [gpui-kit][gpui-kit]
45. [Tauri webview versions][tauri-webviews], [Tauri Linux graphics issues][tauri-linux]
46. [WebGPU implementation status][webgpu-status]
47. [Electron][electron], [Electron webContents][electron-wc], [napi-rs][napi-rs]
48. [Zoo Design Studio][zoo], [Graphite desktop tracking issue][graphite-desktop], [Plasticity][plasticity]
49. [OCCT][occt], [OCCT LGPL exception][occt-exception], [VTK][vtk], [OpenSceneGraph][osg]
50. [Qt Quick 3D licences][qt-quick3d], [Qt 3D leaves releases from 6.8][qt3d], [Qt Print Support][qt-print]
51. [Dune 3D][dune3d], [FreeCAD][freecad], [CAMotics][camotics], [Cura][cura], [CuraEngine][curaengine], [OpenCutList][opencutlist], [OpenCAMLib][opencamlib]
52. [Avalonia][avalonia], [Avalonia printing discussion][avalonia-print], [Helix Toolkit][helix], [Ab4d.SharpEngine][ab4d], [ACadSharp][acadsharp], [netDxf][netdxf], [Macad|3D][macad]
53. [three.js][threejs], [opencascade.js][opencascade-js], [SVGnest][svgnest]
54. [godot-rust gdext][gdext]
55. [SWE-bench Multilingual][swebench-ml], [Multi-SWE-bench][multi-swe]

[k-principles]: ../docs/principles.md
[k-decisions]: ../docs/decisions.md
[k-roadmap]: ../ROADMAP.md
[k-wgpu]: https://github.com/litekraft/kaleidoscope/blob/research/wgpu-3d-in-eframe/research/wgpu-3d-in-eframe.md
[k-mvp]: https://github.com/litekraft/kaleidoscope/issues/16
[mv-modules]: https://community.microvellum.com/portal/en/kb/articles/products-module-definitions
[mv-autocad]: https://microvellum.com/kitchen-cabinet-software-for-autocad-users
[mv-oem]: https://community.microvellum.com/portal/en/kb/articles/microvellum-oem-vs-standard-autocad
[cv-req]: https://hexagon.com/products/product-groups/computer-aided-manufacturing-cad-cam-software/cabinet-vision/system-requirements
[2020-req]: https://2020spaces.com/2020products/2020design/system-requirements
[mozaik-req]: https://mozaik.support.cyncly.com/hc/en-us/articles/41772504899601
[cyncly-job]: https://builtin.com/job/software-engineer/9658038
[wgpu-readme]: https://github.com/gfx-rs/wgpu/blob/trunk/README.md
[wgpu-releases]: https://github.com/gfx-rs/wgpu/releases
[egui-readme]: https://github.com/emilk/egui/blob/main/README.md
[egui-changelog]: https://github.com/emilk/egui/blob/0.37.0/CHANGELOG.md
[re-renderer]: https://github.com/rerun-io/rerun/blob/main/crates/ui_tools/re_renderer/README.md
[rerun-cargo]: https://github.com/rerun-io/rerun/blob/main/Cargo.toml
[egui-table]: https://github.com/rerun-io/egui_crates/blob/main/crates/egui_table/README.md
[egui-kittest]: https://crates.io/crates/egui_kittest
[three-d]: https://github.com/asny/three-d
[bevy]: https://github.com/bevyengine/bevy
[bevy-egui]: https://github.com/vladbat00/bevy_egui
[rend3]: https://github.com/BVE-Reborn/rend3
[kiss3d]: https://github.com/dimforge/kiss3d
[parry]: https://github.com/dimforge/parry
[lyon]: https://crates.io/crates/lyon_tessellation
[i-overlay]: https://github.com/iShape-Rust/iOverlay
[cavalier]: https://github.com/jbuckmccready/cavalier_contours
[clipper2]: https://github.com/AngusJohnson/Clipper2
[clipper2-rust]: https://github.com/larsbrubaker/clipper2-rust
[manifold]: https://github.com/elalish/manifold
[manifold-rust]: https://github.com/larsbrubaker/manifold-rust
[manifold-csg]: https://crates.io/crates/manifold-csg
[csgrs]: https://github.com/timschmidt/csgrs
[boolmesh]: https://crates.io/crates/boolmesh
[truck-changelog]: https://github.com/ricosjp/truck/blob/master/CHANGELOG.md
[truck-crate]: https://crates.io/crates/truck-modeling
[fornjot]: https://github.com/hannobraun/fornjot
[cadmium]: https://github.com/CADmium-Co/CADmium
[opencascade-rs]: https://github.com/bschwind/opencascade-rs
[dxf-rs]: https://github.com/ixmilia/dxf-rs
[dxf-crate]: https://crates.io/crates/dxf
[acadrust]: https://github.com/hakanaktt/acadrust
[jagua]: https://github.com/JeroenGar/jagua-rs
[sparrow]: https://github.com/JeroenGar/sparrow
[crates-cam]: https://crates.io/search?q=cnc%20simulation
[krilla]: https://crates.io/crates/krilla
[typst]: https://docs.rs/typst/latest/typst/
[printers]: https://github.com/talesluna/rust-printers
[rxing]: https://crates.io/crates/rxing
[rhai]: https://github.com/rhaiscript/rhai
[mlua]: https://crates.io/crates/mlua
[calamine]: https://crates.io/crates/calamine
[rmcp]: https://github.com/modelcontextprotocol/rust-sdk
[mcp-ts]: https://github.com/modelcontextprotocol/typescript-sdk
[mcp-cs]: https://github.com/modelcontextprotocol/csharp-sdk
[automerge]: https://github.com/automerge/automerge
[loro]: https://github.com/loro-dev/loro
[cargo-packager]: https://github.com/crabnebula-dev/cargo-packager
[velopack]: https://github.com/velopack/velopack
[muda]: https://crates.io/crates/muda
[rfd]: https://crates.io/crates/rfd
[accesskit]: https://github.com/AccessKit/accesskit
[fluent]: https://github.com/projectfluent/fluent-rs
[slint-rf]: https://github.com/slint-ui/slint/blob/master/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md
[slint-tr]: https://docs.slint.dev/latest/docs/slint/guide/development/translations/
[slint-wgpu]: https://docs.slint.dev/latest/docs/rust/slint/wgpu_29/
[iced]: https://github.com/iced-rs/iced
[gpui-kit]: https://github.com/longbridge/gpui-kit
[tauri-webviews]: https://v2.tauri.app/reference/webview-versions/
[tauri-linux]: https://v2.tauri.app/develop/debug/linux-graphics/
[webgpu-status]: https://github.com/gpuweb/gpuweb/wiki/Implementation-Status
[electron]: https://github.com/electron/electron
[electron-wc]: https://www.electronjs.org/docs/latest/api/web-contents
[napi-rs]: https://github.com/napi-rs/napi-rs
[zoo]: https://github.com/KittyCAD/modeling-app
[graphite-desktop]: https://github.com/GraphiteEditor/Graphite/issues/2535
[plasticity]: https://github.com/nkallen/plasticity
[occt]: https://github.com/Open-Cascade-SAS/OCCT
[occt-exception]: https://github.com/Open-Cascade-SAS/OCCT/blob/master/OCCT_LGPL_EXCEPTION.txt
[vtk]: https://github.com/Kitware/VTK
[osg]: https://github.com/openscenegraph/OpenSceneGraph
[qt-quick3d]: https://doc.qt.io/qt-6/qtquick3d-index.html
[qt3d]: https://lists.qt-project.org/pipermail/development/2024-March/045127.html
[qt-print]: https://doc.qt.io/qt-6/qtprintsupport-index.html
[dune3d]: https://github.com/dune3d/dune3d
[freecad]: https://github.com/FreeCAD/FreeCAD
[camotics]: https://github.com/CauldronDevelopmentLLC/CAMotics
[cura]: https://github.com/Ultimaker/Cura
[curaengine]: https://github.com/Ultimaker/CuraEngine
[opencutlist]: https://github.com/lairdubois/lairdubois-opencutlist-sketchup-extension
[opencamlib]: https://github.com/aewallin/opencamlib
[avalonia]: https://github.com/AvaloniaUI/Avalonia
[avalonia-print]: https://github.com/AvaloniaUI/Avalonia/discussions/22480
[helix]: https://github.com/helix-toolkit/helix-toolkit
[ab4d]: https://ab4d.com/SharpEngine.aspx
[acadsharp]: https://github.com/DomCR/ACadSharp
[netdxf]: https://github.com/haplokuon/netDxf
[macad]: https://github.com/Macad3D/Macad3D
[threejs]: https://github.com/mrdoob/three.js
[opencascade-js]: https://github.com/donalffons/opencascade.js
[svgnest]: https://github.com/Jack000/SVGnest
[gdext]: https://github.com/godot-rust/gdext
[swebench-ml]: https://www.swebench.com/multilingual.html
[multi-swe]: https://arxiv.org/abs/2504.02605
