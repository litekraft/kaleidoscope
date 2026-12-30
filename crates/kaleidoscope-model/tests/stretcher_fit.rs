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
                stock: Default::default(),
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
                joint_overrides: Default::default(),
            },
        },
    )])
}

/// A negative gap is a depth shortfall, zero is contact, and a positive gap is clearance.
fn assert_stretcher_gap(depth: Length, gap_nm: i64) -> Result<(), String> {
    let cabinets = base(depth, "stretchers");
    let placed = layout(&cabinets, &BTreeMap::new(), Default::default());
    let depth_text = depth.to_exact_string();
    let cabinet = placed
        .first()
        .ok_or_else(|| format!("No cabinet placed at depth {depth_text}"))?;
    let expected = (gap_nm < 0).then_some((
        Diagnostic::StretcherDepthConflict {
            shortfall: Length::from_nm(-gap_nm),
        },
        Some(DiagnosticTarget::Property("size.depth")),
    ));
    assert_eq!(
        cabinet
            .diagnostics()
            .map(|d| (d.clone(), d.target()))
            .collect::<Vec<_>>(),
        expected.into_iter().collect::<Vec<_>>(),
        "depth {depth_text}"
    );

    let stretcher_box = |name| {
        let part = cabinet
            .parts()
            .iter()
            .find(|part| part.name == name)
            .ok_or_else(|| format!("{name} missing from the cut list at {depth_text}"))?;
        assert_eq!(part.width, Length::from_nm(101_600_000)); // 4″
        cabinet
            .part_boxes
            .iter()
            .find(|part| part.part == name)
            .ok_or_else(|| format!("{name} missing from the geometry at {depth_text}"))
    };
    let front = stretcher_box(PartName::FrontStretcher)?;
    let rear = stretcher_box(PartName::RearStretcher)?;
    assert_eq!(
        front.min[2] - (rear.min[2] + rear.size[2]),
        Length::from_nm(gap_nm),
        "depth {depth_text}"
    );
    Ok(())
}

#[test]
fn overlapping_stretchers_report_the_exact_shortfall_at_inch_depths() {
    for (depth, gap_nm) in [
        ("5\"", -95_250_000),     // 3¾″ short
        ("6 1/2\"", -57_150_000), // 2¼″ short
        ("7 1/4\"", -38_100_000), // 1½″ short
        ("8\"", -19_050_000),     // ¾″ short
        ("8 1/2\"", -6_350_000),  // ¼″ short
        ("8 47/64\"", -396_875),  // 1/64″ short
    ] {
        assert_stretcher_gap(Length::parse_coordinate(depth).unwrap(), gap_nm).unwrap();
    }
}

#[test]
fn overlapping_stretchers_report_the_exact_shortfall_at_metric_depths() {
    for (depth_mm, gap_nm) in [
        (150, -72_250_000),
        (180, -42_250_000),
        (200, -22_250_000),
        (220, -2_250_000),
        (222, -250_000),
    ] {
        assert_stretcher_gap(Length::from_mm(depth_mm).unwrap(), gap_nm).unwrap();
    }
}

#[test]
fn stretcher_contact_is_allowed_without_rounding_away_a_nanometre_of_overlap() {
    for (depth_nm, gap_nm) in [(222_249_999, -1), (222_250_000, 0), (222_250_001, 1)] {
        assert_stretcher_gap(Length::from_nm(depth_nm), gap_nm).unwrap();
    }
}

#[test]
fn stretchers_with_clearance_do_not_warn() {
    for (depth, gap_nm) in [
        ("8 49/64\"", 396_875),
        ("223 mm", 750_000),
        ("9\"", 6_350_000),
        ("12\"", 82_550_000),
        ("24\"", 387_350_000),
    ] {
        assert_stretcher_gap(Length::parse_coordinate(depth).unwrap(), gap_nm).unwrap();
    }
}

#[test]
fn full_tops_do_not_warn_at_depths_that_would_make_stretchers_overlap() {
    for (depth, top_width_nm) in [
        ("5\"", 107_950_000),
        ("200 mm", 180_950_000),
        ("8\"", 184_150_000),
        ("222.249999 mm", 203_199_999),
    ] {
        let cabinets = base(Length::parse_coordinate(depth).unwrap(), "full top");
        let placed = layout(&cabinets, &BTreeMap::new(), Default::default());
        let cabinet = &placed[0];
        let diagnostics: Vec<_> = cabinet.diagnostics().collect();
        assert!(diagnostics.is_empty(), "depth {depth}: {diagnostics:?}");
        let tops: Vec<_> = cabinet
            .parts()
            .iter()
            .filter(|part| {
                matches!(
                    part.name,
                    PartName::Top | PartName::FrontStretcher | PartName::RearStretcher
                )
            })
            .map(|part| (part.name, part.width))
            .collect();
        assert_eq!(tops, [(PartName::Top, Length::from_nm(top_width_nm))]);
    }
}
