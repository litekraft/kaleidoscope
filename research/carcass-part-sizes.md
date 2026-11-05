# Frameless carcass part sizes and hardware counts

Research for #17. It turns a frameless cabinet's width, height and depth into parts and hardware, for a cabinet built entirely from 3/4" plywood. The construction ticket (#22) chooses among the variants, and the hardware ticket (#24) picks the items. Citations such as [ref 4] point to the Sources list at the end. Lengths are inches, with millimetres in square brackets.

## In brief

- A frameless box is two full-height sides that capture a bottom and either a full top or two stretchers. Every part between the sides is `W − 2T` long, and every part in front of an applied back is `D − T` deep.
- Full-overlay fronts cover the box face with a 1/16" [1.6] reveal at the cabinet's outer edges and a 1/8" [3.2] gap between fronts. A single door is `W − 1/8"` wide, and each door of a pair is `W/2 − 1/8"` [ref 7, 10].
- The overlay on each side is `T − R` = 11/16" [17.5]. A typical full-overlay concealed hinge on a 0 mm plate reaches it [ref 1].
- Hinge count follows door height and weight. Two hinges serve doors up to about 36" [≈ 920 mm] and under 15 lb [6.8 kg], three serve doors to about 64", four to about 87" and five to about 98" [ref 1]. Metric guidance assumes doors up to 600 mm wide and adds a hinge for doors up to 650 mm [ref 2].
- Slides come one pair per drawer. Undermount length is cabinet depth minus 3" (21" slides in a 24" box), and the box is as long as the slide [ref 4]. Side-mount slides come in 2" steps, with the longest one that fits in `inside depth − 1/2"` [ref 5, 6].
- Adjustable shelves use 5 mm pins on a 32 mm pitch, two rows per side, which makes four pins per shelf [ref 8]. A shelf is up to 1/8" narrower than the inside width [ref 7].
- With every part cut from 3/4" plywood, the back is 3/4" too (applied or captured), and drawer boxes, whose sides are 1/2"–5/8" thick [ref 4], fit best as a bought-in line.

## Notation and defaults

| Symbol | Meaning | Default | Common range |
|---|---|---|---|
| `W` | Cabinet width, outside of the sides | 24" [609.6] base, 30" [762] wall | |
| `H` | Floor (or box bottom on a wall unit) to top of box, countertop excluded | 34 1/2" [876.3] base, 30" [762] wall (Library templates) | 34 1/2" overall is the shared base target [ref 12], and a 1 1/2" countertop brings it to 36" |
| `D` | Back face of the back to the front edge of the sides, fronts excluded | 24" [609.6] base, 12" [304.8] wall | Some shops build a 23 1/4" box so the fronts land at 24" [ref 11] |
| `T` | Sheet thickness | 3/4" [19.05] | |
| `B` | Back thickness | `T` | 1/4"–3/4" where thinner stock exists [ref 14] |
| `K` | Toe kick height | 4" [101.6] | 3 1/2"–4 1/2" [ref 12, 16] |
| `S` | Toe kick setback | 3" [76.2] | 2 1/2"–3 1/2" [ref 16] |
| `Ws` | Stretcher width | 4" [101.6] | 3"–4 1/2" [ref 11] |
| `R` | Reveal at the cabinet's outer edges | 1/16" [1.6] | [ref 10] |
| `G` | Gap between neighbouring fronts | 1/8" [3.2] | 1/8" in all casework grades [ref 7]; 3 mm [ref 11] |
| `OL` | Overlay on each side, `T − R` | 11/16" [17.5] | |
| `c` | Total shelf width clearance | 1/16" [1.6] | At most 1/16" per end in custom and premium grades [ref 7] |
| `f` | Shelf depth setback from the front | 1/2" [12.7] | Shop practice; no primary source found |

Derived: inside width `Wi = W − 2T`, inside depth `Di = D − B` (applied back), and base interior height `Hi = H − K − 2T` (bottom plus stretchers).

## Carcass parts

Reference construction: sides run full height and capture the bottom and the stretchers or top between them, with butt joints (screws, dowels or assembly screws). The base has notched sides and a toe kick board, and a 3/4" back is applied to the rear. Butt joints with dowels or assembly screws leave part sizes unchanged [ref 7].

| Part | Qty | Base | Wall | Tall |
|---|---|---|---|---|
| Side | 2 | `(D − B) × H`, notch `K × S` at front bottom | `(D − B) × H` | `(D − B) × H`, notch `K × S` |
| Bottom | 1 | `Wi × (D − B)`, underside at `K` | `Wi × (D − B)` | `Wi × (D − B)` |
| Front stretcher | 1 | `Wi × Ws`, flat at top front | | |
| Rear stretcher | 1 | `Wi × Ws`, flat at top back or on edge as a hanging rail | | |
| Top | 1 | | `Wi × (D − B)` | `Wi × (D − B)` |
| Back | 1 | `W × (H − K)` | `W × H` | `W × (H − K)` |
| Toe kick | 1 | `Wi × K`, between the sides at the back of the notch | | `Wi × K` |
| Adjustable shelf | n | `(Wi − c) × (Di − f)` | same | same |

### Variants

- **Back, applied (plant-on):** the sizes in the table above. A plant-on back is at least 1/2" thick, screwed at 8" [200 mm] centres or closer, and needs no anchor strips [ref 7]. Its edge shows on a finished end, which custom and premium grades avoid [ref 7]. Squaring is automatic, but the back cannot be scribed to a wavy wall [ref 14].
- **Back, captured between the sides:** sides `D × H`, back `Wi × (H − K)` (base) or `Wi × H` (wall), with the bottom, top and stretchers stopping at its face (`D − B` deep). Its edge is hidden on finished ends [ref 7].
- **Back, thin in a groove:** a 1/4"–1/2" back sits in a groove set in from the rear by a nailer's thickness, with 3/4" nailers or hanging rails behind it, and backs under 1/2" need anchor strips [ref 7, 14]. It needs stock thinner than 3/4", so the MVP cannot build it.
- **Wall hanging:** casework standards say a wall cabinet's back does not carry the cabinet's hanging load. Hanging hardware or screws transfer the load to the case members [ref 7].
- **Top on a base, stretchers:** two stretchers 3"–4 1/2" wide replace a full top under a countertop [ref 11]. The front one usually lies flat. The rear one lies flat or stands on edge as a hanging rail.
- **Top on a base, full top:** `Wi × (D − B)`, for vanities or furniture without a countertop. Wall and tall cabinets always take a full top.
- **Toe kick, notched sides:** the sides run to the floor with a `K × S` notch, the bottom sits on the notch line, and a kick board spans between the sides.
- **Toe kick, separate base:** the box is `H − K` tall with rectangular sides, and it stands on a ladder of 3/4" plywood strips `K` tall [ref 13]. The base is `D − S` deep. Its front and back rails run the full width (or are inset 1/2"–1" on finished ends), and its rungs sit at each end and under each divider [ref 13]. The base can be fixed to the box in the shop or levelled on site first [ref 13].
- **Toe kick, levelling legs:** the box is `H − K` tall and stands on levelling legs instead of kick parts [ref 13], and a kick board fixes to the legs on site. The leg count is a hardware choice (#24).
- **Joinery:** casework joins sides to bottoms and tops with dowels, assembly screws, stop dados or interlocking fittings [ref 7]. A dado or groove of depth `d` adds `2d` to the length of every captured part (a 1/4" dado makes the bottom `Wi + 1/2"`).
- **Depth convention:** `D` either excludes the fronts (24" box, about 24 3/4" with doors) or includes them (23 1/4" box) [ref 11].
- **Edge banding:** the sizes here are finished sizes. When a shop deducts the band thickness, the cut size is the finished size minus the band on each banded edge, and hole setbacks shift by the same amount [ref 9].

## Fronts

Full overlay: the fronts together cover the whole box face, which is `W × (H − K)` on a base and `W × H` on a wall cabinet [ref 10].

- Front zone: width `W − 2R`, height `H − K − 2R` on a base and `H − 2R` on a wall cabinet.
- Single door: `(W − 2R) × (H − K − 2R)`, which is the case size minus 1/8" in each direction [ref 10].
- Pair of doors: each `(W − 2R − G)/2` wide, which is half the case width minus 1/8" [ref 10].
- A stack of `n` fronts (drawers, or a drawer over a door): the heights add up to `H − K − 2R − (n − 1)G`. Each front takes a fixed height or a share of the rest, matching the openings decision in `docs/decisions.md`.
- Concealed hinge overlay is `fixed distance + boring distance − plate height` [ref 1]. For a typical 110° full-overlay hinge on a 0 mm plate, boring distances of 3–7 mm give 14–18 mm of overlay, so the 17.5 mm target is within reach [ref 1]. Two 19 mm doors side by side need a gap of only about 1 mm to clear each other when opening [ref 1], well under `G`.
- Variant: a larger top reveal under the countertop, such as 1/4" from the top stretcher or 10 mm below the countertop [ref 11].
- Variant: in the 32 mm system, front heights are a multiple of 32 mm minus the gap, so fronts and hardware land on system holes [ref 8].

## Adjustable shelves

- Width `Wi − c`: at most 1/16" of gap at each end in custom and premium grades, and 1/8" in economy [ref 7].
- Depth `Di − f`: the setback is shop practice, and no primary source fixes it.
- Holes are 5 mm on a 32 mm pitch, with at least two vertical rows per side spaced a multiple of 32 mm apart, and the front row 37 mm from the front edge [ref 8, 9]. Hinge plates and slides use the same rows [ref 4, 9].
- Pins: a shelf rests on one pin in each of the two rows on each side [ref 8], so it takes four.
- Span: 3/4" plywood shelves sag beyond about 32"–36". Wider cabinets need a divider, a centre support or a stiffened edge [ref 15].

## Drawer boxes

A frameless drawer stack has no rails. This note defines a drawer's opening as the band of interior height behind its front, from the top of the bottom (`K + T`) to the underside of the stretcher (`H − T`), split at the middle of each gap between fronts. The opening width is `Wi`.

| | Undermount (concealed) slide | Side-mount ball-bearing slide |
|---|---|---|
| Outside width | `Wi − 10 mm` [13/32"] for 16 mm [5/8"] sides; 12 mm sides deduct 18 mm [ref 4]; about `Wi − 3/8"` [ref 6] | `Wi − 1"`, which is 1/2" [12.7] per side (+1/32" / −0) [ref 5]; a drawer box maker deducts 1 1/16" for standard duty and 1 9/16" for heavy duty [ref 6] |
| Inside width | `Wi − 42 mm` [1 21/32"], so the runners align [ref 4] | |
| Height | at most `opening − 21 mm` [13/16"] [ref 4]; at least 3/4" off the opening [ref 6] | at most `opening − 1/4"` [ref 6]; the slide is 1.80" [45.7] tall [ref 5] |
| Length | equal to the nominal slide length [ref 4, 6] | `Di − 1/2"`, or the slide length [ref 6] |
| Box details | sides 13–16 mm [1/2"–5/8"], bottom recessed 13 mm [1/2"], rear notch and hook bore [ref 4] | none |

## Hardware rules

### Hinges

- Height and weight bands, read from one maker's chart [ref 1]:

| Hinges | Door height up to about | Door weight |
|---|---|---|
| 2 | 36"–37" [≈ 920 mm] | under 15 lb [6.8 kg] |
| 3 | 64"–65" [≈ 1650 mm] | 15–30 lb |
| 4 | 87" [≈ 2200 mm] | 30–45 lb |
| 5 | 98" [≈ 2490 mm] | 45–60 lb |

- Take the larger count of the two bands. The distance between the top and bottom hinges must exceed the door width [ref 1].
- Metric guidance: 2 hinges for 4–6 kg doors and 3 for 6–12 kg doors, valid for doors up to 600 mm wide. A door up to 650 mm wide takes one more hinge, and tall narrow doors may take a third hinge for stability [ref 2].
- The count also depends on door material and on how the cup and plate are fixed. Published values assume 600 mm wide doors, and a trial fit settles doubtful cases [ref 3].
- Each door of a pair counts on its own. Each hinge takes one mounting plate.
- Weight estimate: 3/4" plywood weighs roughly 10–12 kg/m² (an estimate, not a sourced figure), so a 24" × 30" door weighs about 4.5–6 kg [10–13 lb].
- Geometry: the cup is 35 mm across, its screw holes are 45 mm apart and 9.5 mm back, and the boring distance from the door edge is 3–8 mm [ref 1]. Mounting plates sit on the 37 mm line [ref 9].

### Drawer slides

- One pair per drawer. Undermount slides also take a pair of front locking devices per drawer [ref 4].
- Undermount length: 9"–21" in 3" steps, and the length is the overall cabinet depth minus 3" (24" → 21", 21" → 18", 18" → 15") [ref 4]. A 21" runner is 548 mm long and sits 3 mm back from the front edge [ref 4], so it needs about 551 mm [21 11/16"] of inside depth. A 22 1/2" interior fits a 21" slide, and a 21 3/8" interior needs an 18" slide [ref 6]. A derived rule that fits both sources: use the longest `L` with `L + 3/4" ≤ Di`.
- Side-mount length: 12"–28" in 2" steps [ref 5]. Use the longest `L ≤ Di − 1/2"` (a 21 5/8" interior takes a 20" slide) [ref 6].
- Slides screw to the 37 mm row on the 32 mm pitch [ref 4].

### Shelf pins

- Four 5 mm pins per adjustable shelf, one in each row on each side [ref 8].

## What a face frame changes

- A frame of stiles and rails, glued to the front of the box, carries the fronts. Doors are sized from the frame opening plus the overlay, not from the box, and hinges are face-frame hinges or plates [ref 1].
- Slides take rear mounting brackets in a face-frame cabinet [ref 4], since the stile stands proud of the side. Drawer boxes are sized from the frame opening.
- The 1/8" gap rule for doors and drawers still applies [ref 7].

## Worked examples

Reference construction with the defaults above: notched sides, bottom and two flat 4" stretchers between the sides, a 3/4" applied back, butt joints, and `D` = 24" excluding the fronts. So `Wi = W − 1 1/2"`, `Di` = 23 1/4" [590.6], and `Hi` = 29" [736.6].

### 24" W × 34 1/2" H × 24" D base, one door, one adjustable shelf

| Part | Qty | Finished size |
|---|---|---|
| Side | 2 | 23 1/4" × 34 1/2" [590.6 × 876.3], toe notch 4" × 3" [101.6 × 76.2] |
| Bottom | 1 | 22 1/2" × 23 1/4" [571.5 × 590.6] |
| Front stretcher | 1 | 22 1/2" × 4" [571.5 × 101.6] |
| Rear stretcher | 1 | 22 1/2" × 4" [571.5 × 101.6] |
| Back | 1 | 24" × 30 1/2" [609.6 × 774.7] |
| Toe kick | 1 | 22 1/2" × 4" [571.5 × 101.6] |
| Adjustable shelf | 1 | 22 7/16" × 22 3/4" [569.9 × 577.9] |
| Door | 1 | 23 7/8" × 30 3/8" [606.4 × 771.5] |

| Hardware | Qty | Rule |
|---|---|---|
| Concealed hinge, full overlay 11/16" [17.5] | 2 | Door 30 3/8" tall and about 10–13 lb [ref 1] |
| Hinge mounting plate | 2 | One per hinge |
| Shelf pin, 5 mm | 4 | Four per shelf |

The door is 606 mm wide, just past the 600 mm the metric guidance assumes, which would add a third hinge [ref 2]. The height and weight chart gives two [ref 1].

### 18" W × 34 1/2" H × 24" D base, three drawers

Fronts: the stack has 30 1/2" − 1/8" − 2 × 1/8" = 30 1/8" [765.2] of height. The top front is a fixed 6", and the two lower fronts share the rest equally.

| Part | Qty | Finished size |
|---|---|---|
| Side | 2 | 23 1/4" × 34 1/2" [590.6 × 876.3], toe notch 4" × 3" [101.6 × 76.2] |
| Bottom | 1 | 16 1/2" × 23 1/4" [419.1 × 590.6] |
| Front stretcher | 1 | 16 1/2" × 4" [419.1 × 101.6] |
| Rear stretcher | 1 | 16 1/2" × 4" [419.1 × 101.6] |
| Back | 1 | 18" × 30 1/2" [457.2 × 774.7] |
| Toe kick | 1 | 16 1/2" × 4" [419.1 × 101.6] |
| Drawer front, top | 1 | 17 7/8" × 6" [454.0 × 152.4] |
| Drawer front, middle | 1 | 17 7/8" × 12 1/16" [454.0 × 306.4] |
| Drawer front, bottom | 1 | 17 7/8" × 12 1/16" [454.0 × 306.4] |

The fronts run from 4 1/16" to 16 1/8" (bottom), 16 1/4" to 28 5/16" (middle), and 28 7/16" to 34 7/16" (top), leaving the 1/16" reveal at the top.

| Drawer | Opening (from the interior band) | Max box height (opening − 21 mm) | Box rounded down to a 1/2" step |
|---|---|---|---|
| Bottom | 4 3/4" to 16 3/16" = 11 7/16" [290.5] | 269.5 mm [10.61"] | 10 1/2" [266.7] |
| Middle | 16 3/16" to 28 3/8" = 12 3/16" [309.6] | 288.6 mm [11.36"] | 11" [279.4] |
| Top | 28 3/8" to 33 3/4" = 5 3/8" [136.5] | 115.5 mm [4.55"] | 4 1/2" [114.3] |

Undermount boxes with 16 mm [5/8"] sides are 16 3/32" [408.8] outside, 14 27/32" [377] inside, and 21" [533.4] long. The 23 1/4" inside depth clears the 21" runner's 551 mm [21 11/16"] need [ref 4].

| Hardware | Qty | Rule |
|---|---|---|
| Undermount slide pair, 21" [533] | 3 | One pair per drawer; 24" − 3" [ref 4] |
| Front locking device pair | 3 | One pair per drawer [ref 4] |
| Drawer box, 16 3/32" × {10 1/2", 11", 4 1/2"} × 21" | 3 | Bought in, sized from the opening and slide |

With side-mount slides instead: three pairs of 22" [559] slides (22" ≤ 23 1/4" − 1/2"), and boxes 15 1/2" [393.7] wide (15 7/16" [392.1] at the 1 1/16" deduction), at most `opening − 1/4"` tall, and 22" long [ref 5, 6].

## Open questions

- **Depth convention:** whether `D` includes the fronts. The Library templates use 24", and shops build both ways [ref 11].
- **Hinges on wide doors:** whether a single door just over 600 mm (any 24" cabinet) takes a third hinge [ref 2], or two as the height chart gives [ref 1]. A pair of doors on cabinets wider than 24" keeps every leaf inside the 600 mm the guidance assumes.
- **Hinge chart readings:** the height thresholds come from reading a chart graphic, so they are approximate (±1"). The metric bands of 900 / 1600 / 2000 / 2400 mm that circulate widely appear in no primary source this research found.
- **Shelf depth setback** (`f`): no primary source; 0–1" is common shop practice.
- **Drawer opening in a railless stack:** the interior-band definition above is this note's own model. Whether box heights snap to the stock sizes of a bought-in line is a hardware decision (#24).
- **Wall hanging with a 3/4" applied back:** whether screws through the back meet the rule that hanging loads go to the case members [ref 7], or a rail is needed.
- **Hinge placement** (distance from the door ends) is not covered, beyond the 37 mm plate line and the rule that the hinges spread wider than the door [ref 1, 9].

## Sources

1. [Concealed hinges catalog, US edition (hinge manufacturer)](https://s3.amazonaws.com/s3-absupply-net/pdf/blum_hinge_catalog.pdf): hinges-per-door chart, overlay formula, overlay and minimum-reveal tables, cup geometry, face-frame rows.
2. [Number of hinges per door (hinge manufacturer)](https://ea.blum.com/en/number-of-hinges/): weight bands and the 600 / 650 mm width rule.
3. [Movement systems catalog, number of hinges (hinge manufacturer)](https://www.grass.eu/katalog/movement-systeme-2021-22/100/): the factors behind the count, 600 mm reference width, trial fitting.
4. [Undermount runner specifications, 9"–21" (slide manufacturer)](https://cdn.shopify.com/s/files/1/0709/8495/8225/files/Blum-Tandem-Plus-563H-Specs.pdf): drawer width, height and length rules, cabinet depth to slide length, face-frame rear brackets.
5. [Full-extension side-mount slide datasheet (slide manufacturer)](https://static.datasheets.com/doc/3076314-accuride-3832-c14tr-ds.pdf): 1/2" side space, lengths 12"–28", slide height.
6. [Drawer slide influence on drawer box dimensions (drawer box maker)](https://quikdrawers.com/Drawer-Slide-Influence-On-Drawer-Box-Dimensions): box width, height and depth by slide type.
7. [Casework grade technical comparison, based on the Architectural Woodwork Standards](https://legacy.bjc.org/Portals/0/102%20114%20Casework%20Grade%20-%20Technical%20Comparison%20Construction.pdf): back construction, 1/8" front gaps, shelf end gaps, joinery, wall hanging.
8. [The 32 mm system](https://davelers.com/32mm): 5 mm holes on a 32 mm pitch, the 37 mm front row, front heights.
9. [Doing the front-end math (WOODWEB knowledge base)](https://woodweb.com/knowledge_base/Doing_the_FrontEnd_Math.html): the 37 mm setback, inset setbacks, edge band adjustment.
10. [Frameless cabinets with a traditional look (Fine Homebuilding)](https://finehomebuilding.com/1995/05/01/frameless-cabinets-with-a-traditional-look): 1/16" reveals, door and pair sizes.
11. [Proper depth for frameless cabinets (WOODWEB knowledge base)](https://woodweb.com/knowledge_base/Proper_Depth_for_Frameless_Cabinets.html): box depth conventions, stretcher widths, top reveals.
12. [Base cabinet and toe kick heights (WOODWEB knowledge base)](https://woodweb.com/knowledge_base/Base_Cabinet_and_Toe_Kick_Heights.html): 34 1/2" overall, 4"–4 1/2" kicks.
13. [Building separate kicks (WOODWEB knowledge base)](https://woodweb.com/knowledge_base/Building_Separate_Kicks.html): ladder bases, insets, levelling legs.
14. [Cabinet backs: dadoed versus plant-on (WOODWEB knowledge base)](https://woodweb.com/knowledge_base/Cabinet_Backs_Dadoed_Versus_PlantOn.html): back variants and nailers.
15. [Span limits for plywood shelving (WOODWEB knowledge base)](https://woodweb.com/knowledge_base/Span_Limits_for_Plywood_Shelving.html): 3/4" plywood shelf spans and remedies.
16. [Toe kick height and depth (Fine Woodworking forum)](https://finewoodworking.com/forum/toe-kick): 4" × 3" as the common kitchen kick, with the range shops use.
