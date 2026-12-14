# Compact kitchens: one wall or an L? (#219)

**Proposal for [#219](https://github.com/litekraft/kaleidoscope/issues/219): aim for a compact L, and test the sink wall first.** The [2026 U.S. Houzz Kitchen Trends Study](https://st.hzcdn.com/static/econ/2026_Houzz_US_Kitchen_Trends_Report.pdf) (pp. 6, 66) found that among respondents changing their kitchen layout, 35% chose an L, 31% a U and 14% a galley. That makes the L a common choice, not a majority. The survey covers Houzz users renovating kitchens, not specifically small homes, condos or new construction.

**One wall is also a credible small-home layout.** It can test doors, drawers, uppers and a countertop interrupted by an appliance. An L adds a distinct test: two runs must meet at a corner without overlapping cabinets or leaving a gap in the worktop.

- **Canadian housing plan.** In CMHC’s [40 m² (430 ft²) accessory dwelling](https://www.housingcatalogue.cmhc-schl.gc.ca/designs/nor/accessory-dwelling-unit---tanked), the [main floor plan, area 4](https://assets.cmhc-schl.gc.ca/sites/housing%20catalog/detailspage/floor%20plans/north/accessory%20dwelling%20unit%20tanked/plan-hdc-north-adu-tanked-01-main_floor_40sm.jpg?rev=344441e9-b145-42e8-bf87-5229374d9225) puts the sink and two-burner cooktop along the bathroom partition, with no return or island. The area is for the dwelling; the plan does not dimension the cabinet run.
- **One wall, IKEA US.** [KNOXHULT 395.819.17](https://www.ikea.com/us/en/p/knoxhult-kitchen-white-s39581917/) lists a 117″ span, a 72″ door-and-drawer base, a 15″ drawer base and two 24″ × 12″ × 30″ uppers. The [drawing](https://www.ikea.com/us/en/images/products/knoxhult-kitchen-white__1553097_pe1023499_s5.jpg?f=xl) labels a 29¼″ opening between worktops. The nominal base widths leave 30″, so the two measurements are not interchangeable.
- **L, IKEA US.** [KNOXHULT 595.819.21](https://www.ikea.com/us/en/p/knoxhult-corner-kitchen-white-s59581921/) adds a corner base to the same four cabinets. The [drawing](https://www.ikea.com/us/en/images/products/knoxhult-corner-kitchen-white__1611431_pe1047069_s5.jpg?f=xl) shows 97⅞″ and 93″ legs, with the opening on the return. Both layouts show a 36″ work surface height and 22″ from worktop to uppers.

These are a design and two cabinet kits, not a survey of built condos. Neither kit includes appliances or a pantry. They illustrate proportions, not installation clearances or a typical cabinet count. The 9–11 cabinets in #219 are a test target, not a finding from these examples.

## Proposed reference job: 11 cabinets, no island

Keep the two short legs and range opening from the IKEA L. Extend the legs to fit a dishwasher, fridge, pantry and a clear 36″ prep counter beside the sink.

**Owner requirement:** build a real L-shaped corner base with usable storage on both legs. Use a two-leaf folding front like a traditional lazy Susan cabinet: one leaf hinges to the case, the other to the first leaf. Neither a dead corner nor a blind box with one access door qualifies. List one purchased lazy Susan kit for the base, without modeling the mechanism or generating shelves or pins for it. The [implementation ticket](https://github.com/litekraft/kaleidoscope/issues/243) includes the footprint and acceptance checks.

**Proposed layout:** pair the base with a smaller L-shaped corner upper. Each corner cabinet appears on both walls below but counts as one cabinet. The aim is to put groceries away, prep, cook and load the dishwasher without relying on an island.

Read each row **from the inside corner outward**, in inches. Both outer ends are open. Widths include the corner once along each axis; the two rows on a wall cover the same length.

| Wall | Floor | Above |
| --- | --- | --- |
| A · 144″ (12′) | 36 corner · 36 three drawers · 30 sink base · 24 dishwasher · 18 pantry | 24 corner · 24 + 24 prep uppers · 30 clear over sink · 24 dish upper · 18 pantry |
| B · 129″ (10′9″) | 36 corner · 15 door base · 30 range · 15 drawer over door · 33 fridge bay | 24 corner · 27 upper · 30 hood space · 15 clear · 33 clear above fridge |

- Five bases, five uppers, one tall pantry. Use folding fronts on both corners, paired doors on the sink and straight uppers, single doors on the remaining door bases and two stacked single doors on the pantry. No shelves under the sink or in the drawer bank; one per remaining straight base, two per upper, four in the pantry.
- Bases 34½″ high × 24″ deep with two stretchers; pantry 84″ × 24″. Use a 4″ toe recessed 3″. Uppers 30″ × 12″ starting 54″ off the floor. The corner base occupies 36″ along each wall with 24″-deep legs; the upper occupies 24″ each way with 12″-deep legs. Each leaves two nominal 12″ front spans before reveals and hinge allowances. Size the leaves against the selected hardware, not as a flat pair of doors.
- Counter 25½″ deep, finished at 36″ high. A: 0–126″, continuous over the dishwasher, with sink cutout. B: 0–51″ and 81–96″. Count the shared corner only once. The range has 15″ of landing space on each side beyond the corner allowance.
- These are design allowances, not installation dimensions. Verify appliance openings, ventilation, door swings, sink bowl and stretcher clearance, services, counter supports and fillers against selected products and the site before building. Appliance spaces are not cabinets or cut parts.

## How to know the job works

1. Start with the straight portion of A. Check the dishwasher space stays empty below the counter and the pantry occupies both levels. Add both corners and B for the full test. Check that the counter turns once, the range and fridge spaces stay clear, and both folding fronts open far enough to reach both legs without hitting neighboring pulls. Check adjacent drawers with the fronts closed. Each corner must own its shaped parts and both hinge types exactly once in the job and relevant lists. One wall alone cannot prove this.
2. Independently tally the 15″ door base and 24″ dish upper from the [construction and hardware rules](../decisions.md#2026-11-08-how-the-mvp-cabinet-is-built), not from exported rows. With the current example stock, the base has nine panels including two stretchers and a toe, the upper nine including two shelves and two doors. Expect two hinges, two plates, one pull and four pins below; four hinges, four plates, two pulls and eight pins above. Check three slide pairs in the prep bank and one beside the range. Use the prep bank bottom meeting its sides for the blind dado test; [#222](https://github.com/litekraft/kaleidoscope/issues/222) decides the joint dimensions.
3. Record baseline pieces. Remove one shelf from the 24″ dish upper: both outputs must lose exactly that shelf and the hardware list four pins. Undo, save, close and reopen. Capture the whole L with plain light fronts, simple pulls and the appliance spaces visible.
4. Generate both saw and CNC handoffs from that reopened job. Match every physical panel back to the baseline, including identical shelves and both sides of the dado joint. Reject missing, duplicate or stale pieces, unexplained size differences or lost machining. A good screenshot alone is not a pass.
