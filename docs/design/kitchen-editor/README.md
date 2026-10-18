# Kitchen editor wireframes

A snapshot of layout ideas for the room editor a job opens into after it is created. This branch holds the ideas for reference and stays unmerged.

Live canvas with every mock side by side: https://claude.ai/artifact/5fDaLjAJNFf2W8d7fW27yP

All mocks use the Kaleidoscope design system (https://claude.ai/artifact/SmHVCHPviPhvrG2K1ebizJ): grey chrome, square corners, lavender for selection and the one primary action, Inter for words and Source Code Pro for numbers.

## The scene

Every mock shows the same job, Henderson kitchen: a 168 × 150 in room with an L-shaped run on the north and west walls, a T30 oven tower and a 72 in island. The SB36 sink base on the north wall is selected. Sizes are in inches and all stock is 3/4 in plywood.

## Explored layouts

- **A, inspector** (`mocks/Main.dc.html`): room tree on the left, large 3D view in the centre, a property inspector with tabs on the right.
- **B, stages** (`mocks/Stages.dc.html`): a workflow rail (Room, Layout, Cabinets, Parts, Nest, Export), 3D view over an editable wall elevation, properties in sections that fold open and closed.
- **C, drill-down** (`mocks/Drilldown.dc.html`): a zoom scale from job to part, with plan and 3D context on the left, an exploded cabinet bench in the centre and a part inspector on the right.
- **D, command and quad** (`mocks/Command.dc.html`): command palette, four views (3D, plan, elevation, sheets), batch editing of several cabinets and an export bar.

## Chosen direction: A2

A2 keeps A's large interactive view and folds in the best parts of B and C.

- **Room view** (`mocks/Refined.dc.html`) and **cabinet open** (`mocks/RefinedCabinet.dc.html`).
- The left side is a wide workflow rail in B's style: Room, Cabinets, Parts, Nest, Export, each with a short count, and Library at the bottom. The workflow ends at nesting and export.
- The centre view gets most of the screen. A dropdown picks 3D, Plan, Elevation or Split.
- **Add cabinet** is the primary action on the canvas, with **Edit room** beside it, both top right.
- The canvas keeps its edges clear: a hint to double-click a cabinet and a small zoom control.
- Double-clicking a cabinet opens it in the same centre view, like C's bench: exploded, assembled or flat parts, a part picker along the bottom, **← Kitchen** to return and **Add insert** as the primary action.
- Properties follow B and C: the key sizes in one row at the top, then sections that fold open and closed, each showing a one-line summary while closed. The panel follows the selection from cabinet down to a single part (material, edge banding, machining, nesting).
- Cabinets are reached by clicking them in the view or through the breadcrumb. A cabinet list can come back as a dropdown on the Cabinets step if needed.

## Set aside

- A's top-right view toggles (dimensions, section, fit) and its bottom tool strip add clutter for little gain.
- A's single long list of fields reads poorly; grouped sections with summaries scan better.
- D tries to do everything at once and has no focus. Its command palette and batch editing remain good later additions.

## Files

- `mocks/`: the canvas index and each screen as a `.dc.html` design component. They load the design canvas runtime (`support.js`), so they open properly only on the live canvas; the markup and layout read fine as source.
- `drawings/`: the SVG drawings the mocks show (3D kitchen, plan, exploded SB36, sheet nest) and the Python scripts that compute their isometric geometry.
