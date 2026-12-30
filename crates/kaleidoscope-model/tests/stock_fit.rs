use std::collections::BTreeMap;

use kaleidoscope_core::Length;
use kaleidoscope_doc::EntityId;
use kaleidoscope_library::Uuid;
use kaleidoscope_model::{
    Cabinet, Diagnostic, DrawerFit, Opening, OpeningSpec, Part, PartBox, PartName, Placed,
    Position, Size, Spec, Thickness, Toe, layout,
};

const ID: EntityId = EntityId::from_u128(1);
const fn nm(value: i64) -> Length {
    Length::from_nm(value)
}

fn thickness(value: i64) -> Result<Thickness, &'static str> {
    Thickness::try_from(nm(value))
}

fn mixed_base() -> BTreeMap<EntityId, Cabinet> {
    BTreeMap::from([(
        ID,
        Cabinet {
            template_ref: Uuid::nil(),
            spec: Spec {
                name: "Mixed base".into(),
                cabinet_type: "base".into(),
                size: Size {
                    width: nm(381_000_000),
                    height: nm(876_300_000),
                    depth: nm(609_600_000),
                },
                toe: Toe {
                    height: nm(101_600_000),
                    setback: nm(76_200_000),
                },
                top: "stretchers".into(),
                shelves: 1,
                position: Default::default(),
                stock: Default::default(),
                joint_overrides: Default::default(),
            },
        },
    )])
}

fn place(cabinets: &BTreeMap<EntityId, Cabinet>) -> Placed<'_> {
    let openings = [
        OpeningSpec {
            kind: "drawer".into(),
            doors: 1,
            height: Some(nm(152_400_000)),
        },
        OpeningSpec {
            kind: "doors".into(),
            doors: 1,
            height: None,
        },
    ];
    let openings = (2..)
        .zip(openings)
        .map(|(id, spec)| {
            (
                EntityId::from_u128(id),
                Opening {
                    cabinet: ID,
                    position: if id == 2 {
                        Position::first()
                    } else {
                        Position::first().after()
                    },
                    spec,
                },
            )
        })
        .collect();
    layout(cabinets, &openings, Default::default()).remove(0)
}

fn panel<'a>(cabinet: &'a Placed<'_>, name: PartName) -> Option<&'a Part> {
    cabinet.parts().iter().find(|p| p.name == name)
}

fn solid(cabinet: &Placed<'_>, name: PartName) -> Option<PartBox> {
    cabinet.part_boxes.iter().find(|p| p.part == name).copied()
}

#[test]
fn measured_stock_preserves_the_outside_box_and_derives_the_four_worked_cases() {
    use PartName::*;
    for (t, b, width, height, depth, front, drawer_width) in [
        (
            19_050_000,
            19_050_000,
            342_900_000,
            736_600_000,
            590_550_000,
            628_650_000,
            332_581_250,
        ),
        (
            15_875_000,
            15_875_000,
            349_250_000,
            742_950_000,
            593_725_000,
            625_475_000,
            338_931_250,
        ),
        (
            18_000_000,
            18_000_000,
            345_000_000,
            738_700_000,
            591_600_000,
            627_600_000,
            334_681_250,
        ),
        (
            18_000_000,
            12_700_000,
            345_000_000,
            738_700_000,
            596_900_000,
            627_600_000,
            334_681_250,
        ),
    ] {
        let mut cabinets = mixed_base();
        let stock = &mut cabinets.get_mut(&ID).unwrap().spec.stock;
        stock.carcass = thickness(t).unwrap();
        stock.back = thickness(b).unwrap();
        stock.shelf = stock.carcass;
        stock.front = stock.carcass;
        let cabinet = place(&cabinets);
        assert_eq!(
            cabinet.bounds.size,
            [nm(381_000_000), nm(876_300_000), nm(609_600_000)]
        );
        assert_eq!(cabinet.diagnostics().next(), None);
        let bottom = panel(&cabinet, Bottom).unwrap();
        assert_eq!(
            [bottom.length, bottom.width, bottom.thickness],
            [nm(width), nm(depth), nm(t)]
        );
        let bottom = solid(&cabinet, Bottom).unwrap();
        assert_eq!(
            solid(&cabinet, FrontStretcher).unwrap().min[1] - bottom.min[1] - bottom.size[1],
            nm(height)
        );
        assert_eq!(solid(&cabinet, RearStretcher).unwrap().min[2], nm(b));
        let back = solid(&cabinet, Back).unwrap();
        assert_eq!(back.min[2], Length::ZERO);
        assert_eq!(back.size[2], nm(b));
        let side_above_toe = cabinet
            .part_boxes
            .iter()
            .find(|p| p.part == Side && p.min[1] == nm(101_600_000))
            .unwrap();
        assert_eq!(side_above_toe.min[2], nm(b));
        assert_eq!(side_above_toe.size, [nm(t), nm(774_700_000), nm(depth)]);
        let shelf = solid(&cabinet, Shelf).unwrap();
        assert_eq!(shelf.min[2], nm(b));
        assert_eq!(
            shelf.size,
            [nm(width - 1_587_500), nm(t), nm(depth - 12_700_000)]
        );
        for front_box in &cabinet.front_boxes {
            assert_eq!(front_box.min[2], nm(609_600_000));
            assert_eq!(front_box.min[2] + front_box.size[2], nm(front));
        }
        assert_eq!(panel(&cabinet, Door).unwrap().thickness, nm(t));
        assert_eq!(panel(&cabinet, DrawerFront).unwrap().thickness, nm(t));
        assert!(
            matches!(cabinet.hardware().drawers.as_slice(), [DrawerFit::Slide { length, size: Some([w, _, _]) }] if *length == nm(533_400_000) && *w == nm(drawer_width))
        );
    }
}

#[test]
fn shelf_and_front_edits_only_change_their_own_solids_and_leave_purchased_boxes_alone() {
    use PartName::*;
    let baseline = mixed_base();
    let original = place(&baseline);
    let mut edited = baseline.clone();
    let spec = &mut edited.get_mut(&ID).unwrap().spec;
    spec.stock.shelf = thickness(12_700_000).unwrap();
    spec.stock.front = thickness(18_000_000).unwrap();
    spec.stock.drawer_box = thickness(15_875_000).unwrap();
    spec.stock.drawer_bottom = thickness(19_050_000).unwrap();
    let updated = place(&edited);
    assert_eq!(updated.bounds, original.bounds);
    assert_eq!(updated.hardware(), original.hardware());
    assert_eq!(
        updated
            .part_boxes
            .iter()
            .filter(|p| p.part != Shelf)
            .collect::<Vec<_>>(),
        original
            .part_boxes
            .iter()
            .filter(|p| p.part != Shelf)
            .collect::<Vec<_>>()
    );
    let shelf = solid(&updated, Shelf).unwrap();
    assert_eq!(
        shelf.size,
        [nm(341_312_500), nm(12_700_000), nm(577_850_000)]
    );
    assert_eq!(
        shelf.min[1] - solid(&original, Shelf).unwrap().min[1],
        nm(3_175_000)
    );
    for (before, after) in original.front_boxes.iter().zip(&updated.front_boxes) {
        assert_eq!(before.min, after.min);
        assert_eq!(after.size, [before.size[0], before.size[1], nm(18_000_000)]);
    }
    assert_eq!(panel(&updated, Shelf).unwrap().thickness, nm(12_700_000));
    assert_eq!(panel(&updated, Door).unwrap().thickness, nm(18_000_000));
}

#[test]
fn back_depth_changes_slide_selection_at_the_exact_clearance_limit() {
    let mut cabinets = mixed_base();
    cabinets.get_mut(&ID).unwrap().spec.size.depth = nm(571_500_000);
    for (back, expected) in [(19_050_000, 533_400_000), (19_050_001, 457_200_000)] {
        cabinets.get_mut(&ID).unwrap().spec.stock.back = thickness(back).unwrap();
        assert!(
            matches!(place(&cabinets).hardware().drawers.as_slice(), [DrawerFit::Slide { length, .. }] if *length == nm(expected))
        );
    }
}

#[test]
fn oversized_shelf_stock_is_diagnosed_without_overflow() {
    let mut cabinets = mixed_base();
    let spec = &mut cabinets.get_mut(&ID).unwrap().spec;
    spec.shelves = 2;
    spec.stock.shelf = thickness(i64::MAX).unwrap();
    let placed = place(&cabinets);
    assert_eq!(
        placed.diagnostics().collect::<Vec<_>>(),
        [&Diagnostic::ShelfStackDoesNotFit]
    );
    assert_eq!(
        panel(&placed, PartName::Back).unwrap().thickness,
        nm(19_050_000)
    );
    assert!(!placed.parts().iter().any(|p| p.name == PartName::Shelf));
}
