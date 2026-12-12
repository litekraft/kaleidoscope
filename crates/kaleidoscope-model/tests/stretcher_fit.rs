use std::collections::BTreeMap;

use kaleidoscope_core::Length;
use kaleidoscope_doc::EntityId;
use kaleidoscope_library::Uuid;
use kaleidoscope_model::{
    Cabinet, CabinetPosition, Diagnostic, DiagnosticTarget, PartName, Size, Spec, Toe, layout,
};

fn base(depth: Length, top: &str) -> BTreeMap<EntityId, Cabinet> {
    BTreeMap::from([(
        EntityId::from_u128(1),
        Cabinet {
            template_ref: Uuid::nil(),
            spec: Spec {
                name: "Base".into(),
                cabinet_type: "base".into(),
                size: Size {
                    width: Length::from_nm(609_600_000),  // 24″
                    height: Length::from_nm(876_300_000), // 34½″
                    depth,
                },
                toe: Toe {
                    height: Length::from_nm(101_600_000), // 4″
                    setback: Length::from_nm(76_200_000), // 3″
                },
                top: top.into(),
                shelves: 1,
                position: CabinetPosition::default(),
            },
        },
    )])
}

#[test]
fn stretchers_need_exactly_eight_and_three_quarter_inches_of_depth() {
    for (depth, gap) in [
        (203_200_000, -19_050_000), // 8″, short by ¾″
        (222_249_999, -1),
        (222_250_000, 0), // 8¾″, touching
        (222_250_001, 1),
    ] {
        let cabinets = base(Length::from_nm(depth), "stretchers");
        let placed = layout(&cabinets, &BTreeMap::new());
        let cabinet = &placed[0];
        let expected = (gap < 0).then_some(Diagnostic::StretcherDepthConflict {
            shortfall: Length::from_nm(-gap),
        });
        assert_eq!(
            cabinet.diagnostics().collect::<Vec<_>>(),
            expected.iter().collect::<Vec<_>>(),
            "depth {depth} nm"
        );
        for diagnostic in cabinet.diagnostics() {
            assert_eq!(
                diagnostic.target(),
                Some(DiagnosticTarget::Property("size.depth"))
            );
        }
        for name in [PartName::FrontStretcher, PartName::RearStretcher] {
            let part = cabinet
                .parts()
                .iter()
                .find(|part| part.name == name)
                .unwrap();
            assert_eq!(part.width, Length::from_nm(101_600_000));
        }
        let front = cabinet
            .part_boxes
            .iter()
            .find(|part| part.part == PartName::FrontStretcher)
            .unwrap();
        let rear = cabinet
            .part_boxes
            .iter()
            .find(|part| part.part == PartName::RearStretcher)
            .unwrap();
        assert_eq!(
            front.min[2] - (rear.min[2] + rear.size[2]),
            Length::from_nm(gap)
        );
    }
}

#[test]
fn a_shallow_base_with_a_full_top_has_no_stretcher_conflict() {
    let cabinets = base(Length::from_nm(203_200_000), "full top");
    let placed = layout(&cabinets, &BTreeMap::new());
    let cabinet = &placed[0];
    assert_eq!(cabinet.diagnostics().count(), 0);
    let top = cabinet
        .parts()
        .iter()
        .find(|part| part.name == PartName::Top)
        .unwrap();
    assert_eq!(top.width, Length::from_nm(184_150_000)); // 7¼″
}
