use std::collections::BTreeMap;

use kaleidoscope_core::Length;
use kaleidoscope_doc::EntityId;
use kaleidoscope_library::cabinet_templates;
use kaleidoscope_model::{
    Cabinet, Diagnostic, DiagnosticTarget, Opening, OpeningSpec, PartName, Position, layout,
};

const ID: EntityId = EntityId::from_u128(1);
const NM: Length = Length::from_nm(1);
const TOE_HEIGHT: Length = Length::from_nm(101_600_000); // 4″
const WITH_TOE_CONTACT: Length = Length::from_nm(139_700_000); // 5½″
const NO_TOE_CONTACT: Length = Length::from_nm(38_100_000); // 1½″

#[cfg(test)]
fn without_shelves() -> Cabinet {
    let template = cabinet_templates()
        .unwrap()
        .iter()
        .find(|template| template.name == "Base, 1 door")
        .unwrap();
    let mut cabinet = Cabinet::from_template(template);
    cabinet.spec.shelves = 0;
    cabinet
}

#[test]
fn the_bottom_may_touch_but_not_overlap_the_top_or_stretchers() {
    for (top, toe_height, contact, upper_members) in [
        (
            "stretchers",
            TOE_HEIGHT,
            WITH_TOE_CONTACT,
            &[PartName::FrontStretcher, PartName::RearStretcher][..],
        ),
        (
            "full top",
            TOE_HEIGHT,
            WITH_TOE_CONTACT,
            &[PartName::Top][..],
        ),
        (
            "full top",
            Length::ZERO,
            NO_TOE_CONTACT,
            &[PartName::Top][..],
        ),
    ] {
        let mut cabinets = BTreeMap::from([(ID, without_shelves())]);
        for gap in [-NM, Length::ZERO, NM] {
            let spec = &mut cabinets.get_mut(&ID).unwrap().spec;
            spec.top = top.into();
            spec.toe.height = toe_height;
            spec.size.height = contact + gap;

            let placed = layout(&cabinets, &BTreeMap::new(), Default::default()).remove(0);
            let part_box = |name| placed.part_boxes.iter().find(|b| b.part == name).unwrap();
            let bottom = part_box(PartName::Bottom);
            for &name in upper_members {
                assert_eq!(
                    part_box(name).min[1] - (bottom.min[1] + bottom.size[1]),
                    gap
                );
            }

            let expected = (gap < Length::ZERO).then_some((
                Diagnostic::CarcassHeightConflict { shortfall: -gap },
                Some(DiagnosticTarget::Property("size.height")),
            ));
            assert_eq!(
                placed
                    .diagnostics()
                    .map(|d| (d.clone(), d.target()))
                    .collect::<Vec<_>>(),
                expected.into_iter().collect::<Vec<_>>(),
                "{top}, toe {} nm, gap {} nm",
                toe_height.nm(),
                gap.nm(),
            );
        }
    }
}

#[test]
fn a_missing_panel_cannot_collide_with_another_panel() {
    let mut cabinet = without_shelves();
    cabinet.spec.size.height = WITH_TOE_CONTACT - NM;
    cabinet.spec.top = "open".into();
    let mut cabinets = BTreeMap::from([(ID, cabinet)]);
    let placed = layout(&cabinets, &BTreeMap::new(), Default::default()).remove(0);
    assert_eq!(
        placed.diagnostics().cloned().collect::<Vec<_>>(),
        [Diagnostic::UnknownTop("open".into())],
    );

    let spec = &mut cabinets.get_mut(&ID).unwrap().spec;
    spec.top = "full top".into();
    spec.size.width = Length::from_nm(38_100_000); // 1½″, no width between the sides
    let placed = layout(&cabinets, &BTreeMap::new(), Default::default()).remove(0);
    assert_eq!(
        placed
            .diagnostics()
            .map(Diagnostic::target)
            .collect::<Vec<_>>(),
        [PartName::Bottom, PartName::Top, PartName::ToeKick]
            .map(|part| Some(DiagnosticTarget::Part(part))),
    );
}

#[test]
fn a_height_conflict_does_not_hide_the_shelf_omission() {
    let mut cabinet = without_shelves();
    cabinet.spec.size.height = WITH_TOE_CONTACT - NM;
    cabinet.spec.shelves = 1;
    let cabinets = BTreeMap::from([(ID, cabinet)]);
    let placed = layout(&cabinets, &BTreeMap::new(), Default::default()).remove(0);
    assert_eq!(
        placed.diagnostics().cloned().collect::<Vec<_>>(),
        [
            Diagnostic::CarcassHeightConflict { shortfall: NM },
            Diagnostic::ShelfStackDoesNotFit,
        ],
    );
    assert!(
        !placed
            .parts()
            .iter()
            .any(|part| part.name == PartName::Shelf)
    );
}

#[test]
fn bundled_templates_with_default_openings_have_no_carcass_conflicts() {
    for template in cabinet_templates().unwrap() {
        let cabinets = BTreeMap::from([(ID, Cabinet::from_template(template))]);
        let mut position = Position::first();
        let openings = (2..)
            .map(EntityId::from_u128)
            .zip(&template.openings)
            .map(|(id, opening)| {
                let opening = Opening {
                    cabinet: ID,
                    position: position.clone(),
                    spec: OpeningSpec {
                        kind: opening.kind.clone(),
                        doors: opening.doors,
                        height: opening.height,
                    },
                };
                position = position.after();
                (id, opening)
            })
            .collect();
        let placed = layout(&cabinets, &openings, Default::default()).remove(0);
        let conflicts: Vec<_> = placed
            .diagnostics()
            .filter(|d| {
                matches!(
                    d,
                    Diagnostic::CarcassHeightConflict { .. }
                        | Diagnostic::StretcherDepthConflict { .. }
                        | Diagnostic::ToeReachesCabinetHeight
                        | Diagnostic::ToeSetbackTooDeep { .. }
                )
            })
            .collect();
        assert!(conflicts.is_empty(), "{}: {conflicts:?}", template.name);
    }
}
