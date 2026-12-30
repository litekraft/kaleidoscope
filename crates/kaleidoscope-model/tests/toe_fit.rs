use std::collections::BTreeMap;

use kaleidoscope_core::Length;
use kaleidoscope_doc::EntityId;
use kaleidoscope_library::Uuid;
use kaleidoscope_model::{
    Cabinet, CabinetPosition, Diagnostic, DiagnosticTarget, Notch, PartBox, PartName, Placed, Size,
    Spec, Toe, layout,
};

const ID: EntityId = EntityId::from_u128(1);
const NM: Length = Length::from_nm(1);
const CABINET_HEIGHT: Length = Length::from_nm(876_300_000); // 34½″
const TOE_HEIGHT: Length = Length::from_nm(101_600_000); // 4″
const TOE_SETBACK: Length = Length::from_nm(76_200_000); // 3″
const FLUSH_SETBACK: Length = Length::from_nm(590_550_000); // 23¼″

fn base() -> BTreeMap<EntityId, Cabinet> {
    BTreeMap::from([(
        ID,
        Cabinet {
            template_ref: Uuid::nil(),
            spec: Spec {
                stock: Default::default(),
                name: "Base".into(),
                cabinet_type: "base".into(),
                size: Size {
                    width: Length::from_nm(609_600_000), // 24″
                    height: CABINET_HEIGHT,
                    depth: Length::from_nm(609_600_000), // 24″
                },
                toe: Toe {
                    height: TOE_HEIGHT,
                    setback: TOE_SETBACK,
                },
                top: "stretchers".into(),
                shelves: 0,
                position: CabinetPosition::default(),
                joint_overrides: Default::default(),
            },
        },
    )])
}

fn place(cabinets: &BTreeMap<EntityId, Cabinet>) -> Placed<'_> {
    layout(cabinets, &BTreeMap::new(), Default::default()).remove(0)
}

fn kick(cabinet: &Placed<'_>) -> Option<PartBox> {
    cabinet
        .part_boxes
        .iter()
        .find(|b| b.part == PartName::ToeKick)
        .copied()
}

fn side_notch(cabinet: &Placed<'_>) -> Option<Notch> {
    cabinet
        .parts()
        .iter()
        .find(|p| p.name == PartName::Side)
        .and_then(|p| p.notch)
}

#[test]
fn the_toe_kick_may_be_flush_with_the_rear_but_must_not_protrude() {
    let mut cabinets = base();
    for (setback, kick_rear) in [
        (FLUSH_SETBACK + NM, -NM),
        (FLUSH_SETBACK, Length::ZERO),
        (TOE_SETBACK, Length::from_nm(514_350_000)), // 20¼″ from the rear
    ] {
        cabinets.get_mut(&ID).unwrap().spec.toe.setback = setback;
        let cabinet = place(&cabinets);
        let expected = (kick_rear < Length::ZERO).then_some((
            Diagnostic::ToeSetbackTooDeep { excess: -kick_rear },
            Some(DiagnosticTarget::Property("toe.setback")),
        ));
        assert_eq!(
            cabinet
                .diagnostics()
                .map(|d| (d.clone(), d.target()))
                .collect::<Vec<_>>(),
            expected.into_iter().collect::<Vec<_>>(),
            "setback {} nm",
            setback.nm(),
        );
        assert_eq!(
            kick(&cabinet).map(|b| b.min[2] - cabinet.bounds.min[2]),
            Some(kick_rear),
        );
        assert_eq!(
            side_notch(&cabinet),
            Some(Notch {
                height: TOE_HEIGHT,
                depth: setback,
            }),
        );
    }
}

#[test]
fn the_toe_must_be_shorter_than_the_cabinet() {
    let mut cabinets = base();
    for (height, reaches_cabinet_height) in [
        (CABINET_HEIGHT, true),
        (CABINET_HEIGHT + NM, true),
        (CABINET_HEIGHT - NM, false),
    ] {
        cabinets.get_mut(&ID).unwrap().spec.toe.height = height;
        let cabinet = place(&cabinets);
        assert_eq!(
            cabinet
                .diagnostics()
                .find(|d| matches!(d, Diagnostic::ToeReachesCabinetHeight))
                .map(Diagnostic::target),
            reaches_cabinet_height.then_some(Some(DiagnosticTarget::Property("toe.height"))),
            "toe height {} nm",
            height.nm(),
        );
        assert_eq!(kick(&cabinet).map(|b| b.size[1]), Some(height));
    }
}

#[test]
fn a_zero_height_toe_ignores_the_setback() {
    let mut cabinets = base();
    cabinets.get_mut(&ID).unwrap().spec.toe = Toe {
        height: Length::ZERO,
        setback: FLUSH_SETBACK + NM,
    };
    let cabinet = place(&cabinets);
    assert_eq!(cabinet.diagnostics().next(), None);
    assert_eq!(side_notch(&cabinet), None);
    assert!(!cabinet.parts().iter().any(|p| p.name == PartName::ToeKick));
}
