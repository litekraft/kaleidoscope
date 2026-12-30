use kaleidoscope_core::Length;
use kaleidoscope_doc::EntityId;
use kaleidoscope_model::{Band, Cabinet, Diagnostic, Notch, Part, PartName, Thickness, layout};

use crate::{PanelBlock, PanelLine, panel_lines, panel_report};

fn inches(v: f64) -> Length {
    Length::from_inches_f64(v).unwrap()
}

fn base_cabinet() -> Cabinet {
    let template = kaleidoscope_library::cabinet_templates()
        .unwrap()
        .iter()
        .find(|t| t.id.to_string() == "01a14f98-58bf-75ce-a7b2-9ea3f4a14603")
        .unwrap();
    Cabinet::from_template(template)
}

#[test]
fn invalid_sizes_block_even_when_no_preview_rows_survive() {
    let mut base = base_cabinet();
    base.spec.size.width = inches(1.5);
    base.spec.shelves = 0;
    let mut tiny = base.clone();
    tiny.spec.size.depth = inches(0.5);
    tiny.spec.size.height = inches(0.5);
    for (cabinet, empty) in [(base, false), (tiny, true)] {
        let cabinets = [(EntityId::from_u128(1), cabinet)].into();
        let report = panel_report(&layout(&cabinets, &Default::default(), Default::default()));
        assert_eq!(report.preview().is_empty(), empty);
        assert_eq!(report.diagnostics()[0].diagnostic.code(), "part_too_small");
        assert_eq!(
            report.checked_lines(),
            Err(PanelBlock::Diagnostics(
                report.diagnostics().iter().collect()
            ))
        );
    }
}

#[test]
fn checked_panels_withhold_the_entire_selection_and_keep_each_reason() {
    let base = base_cabinet();
    let mut broken = base.clone();
    broken.spec.top = "unknown".into();
    broken.spec.toe.setback = inches(25.0);
    let mut short = base.clone();
    short.spec.size.height = inches(5.5) - Length::from_nm(1);
    short.spec.shelves = 0;
    let valid = EntityId::from_u128(1);
    let invalid = EntityId::from_u128(2);
    let low = EntityId::from_u128(3);
    let cabinets = [(valid, base), (invalid, broken), (low, short)].into();
    let placed = layout(&cabinets, &Default::default(), Default::default());
    let report = panel_report(&placed);
    assert!(
        report
            .preview()
            .contains(&line("Bottom", 3, 22.5, 23.25, "Front", &[1, 2, 3]))
    );
    let Err(PanelBlock::Diagnostics(reasons)) = report.checked_lines() else {
        panic!("expected panel blockers");
    };
    assert_eq!(
        reasons
            .iter()
            .map(|r| (r.cabinet, r.diagnostic.code()))
            .collect::<Vec<_>>(),
        [
            (invalid, "unknown_top"),
            (invalid, "toe_setback_too_deep"),
            (low, "carcass_height_conflict")
        ]
    );

    assert_eq!(report.exact_tsv(), Err(PanelBlock::Diagnostics(reasons)));

    let subset = panel_report(&placed[..1]);
    assert_eq!(subset.checked_lines(), Ok(subset.preview()));
    let empty = panel_report([]);
    assert_eq!(empty.checked_lines(), Err(PanelBlock::EmptySelection));
    assert_eq!(empty.exact_tsv(), Err(PanelBlock::EmptySelection));
}

#[test]
fn exact_tsv_keeps_distinct_notches_and_lists_every_cabinet() {
    let mut base = base_cabinet();
    base.spec.size.height = Length::from_mm(600).unwrap();
    base.spec.shelves = 0;
    let mut deeper = base.clone();
    deeper.spec.toe.setback = base.spec.toe.setback + Length::from_nm(1);
    let cabinets = [
        (EntityId::from_u128(1), base),
        (EntityId::from_u128(2), deeper),
    ]
    .into();
    let report = panel_report(&layout(&cabinets, &Default::default(), Default::default()));
    assert_eq!(
        report.exact_tsv().unwrap(),
        concat!(
            "part\tquantity\tfinished_length_mm (with grain)\tfinished_width_mm\tmaterial\tthickness_mm\tband\tnotch_height_mm\tnotch_depth_mm\tcabinets\n",
            "Side\t2\t600\t590.55\tPlywood\t19.05\tFront\t101.6\t76.2\t1\n",
            "Side\t2\t600\t590.55\tPlywood\t19.05\tFront\t101.6\t76.200001\t2\n",
            "Bottom\t2\t571.5\t590.55\tPlywood\t19.05\tFront\t\t\t1, 2\n",
            "Front stretcher\t2\t571.5\t101.6\tPlywood\t19.05\tFront\t\t\t1, 2\n",
            "Rear stretcher\t2\t571.5\t101.6\tPlywood\t19.05\t—\t\t\t1, 2\n",
            "Back\t2\t498.4\t609.6\tPlywood\t19.05\t—\t\t\t1, 2\n",
            "Toe kick\t2\t571.5\t101.6\tPlywood\t19.05\t—\t\t\t1, 2\n",
        )
    );
}

#[test]
fn exact_tsv_preserves_off_grid_widths() {
    let cabinets = [
        inches(24.0),
        inches(24.0) + Length::from_nm(1),
        inches(24.0 + 1.0 / 64.0),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, width)| {
        let mut base = base_cabinet();
        base.spec.size.width = width;
        (EntityId::from_u128(i as u128 + 1), base)
    })
    .collect();
    let report = panel_report(&layout(&cabinets, &Default::default(), Default::default()));
    let text = report.exact_tsv().unwrap();
    let widths: Vec<_> = text
        .lines()
        .filter(|row| row.starts_with("Back\t"))
        .map(|row| row.split('\t').nth(3).unwrap())
        .collect();
    assert_eq!(widths, ["609.996875", "609.600001", "609.6"]);
}

#[test]
fn exact_tsv_keeps_same_size_shelves_of_different_stock_separate() {
    let base = base_cabinet();
    let mut thicker = base.clone();
    thicker.spec.stock.shelf = Thickness::try_from(inches(0.75) + Length::from_nm(1)).unwrap();
    let cabinets = [
        (EntityId::from_u128(1), base),
        (EntityId::from_u128(2), thicker),
    ]
    .into();
    let report = panel_report(&layout(&cabinets, &Default::default(), Default::default()));
    let text = report.exact_tsv().unwrap();
    assert_eq!(
        text.lines()
            .filter(|row| row.starts_with("Shelf\t"))
            .collect::<Vec<_>>(),
        [
            "Shelf\t1\t569.9125\t577.85\tPlywood\t19.05\tFront\t\t\t1",
            "Shelf\t1\t569.9125\t577.85\tPlywood\t19.050001\tFront\t\t\t2",
        ]
    );
}

#[test]
fn checked_panels_block_a_notch_past_the_side_even_when_the_kick_fits() {
    let mut base = base_cabinet();
    base.spec.stock.carcass = Thickness::try_from(inches(0.5)).unwrap();
    let flush = inches(23.25);
    for excess in [Length::ZERO, Length::from_nm(1)] {
        base.spec.toe.setback = flush + excess;
        let cabinets = [(EntityId::from_u128(1), base.clone())].into();
        let report = panel_report(&layout(&cabinets, &Default::default(), Default::default()));
        if excess == Length::ZERO {
            assert!(report.exact_tsv().unwrap().contains("\t101.6\t590.55\t1\n"));
        } else {
            let Err(PanelBlock::Diagnostics(reasons)) = report.exact_tsv() else {
                panic!("expected an overcut notch to block handoff");
            };
            assert_eq!(reasons.len(), 1);
            assert_eq!(
                reasons[0].diagnostic,
                Diagnostic::ToeSetbackTooDeep { excess }
            );
        }
    }
}

/// Length and width in inches.
fn part(name: PartName, count: u32, length: f64, width: f64, band: Band) -> Part {
    Part {
        name,
        count,
        length: inches(length),
        width: inches(width),
        band,
        notch: None,
        thickness: inches(0.75),
    }
}

fn line(
    part: &str,
    qty: u32,
    length: f64,
    width: f64,
    band: &'static str,
    cabinets: &[u32],
) -> PanelLine {
    PanelLine {
        part: part.into(),
        qty,
        length: inches(length),
        width: inches(width),
        band,
        notch: None,
        thickness: inches(0.75),
        cabinets: cabinets.to_vec(),
    }
}

#[test]
fn panels_with_the_same_name_size_and_band_share_a_line_with_a_count() {
    let first = [part(PartName::Shelf, 1, 22.4375, 22.75, Band::Front)];
    let second = [part(PartName::Shelf, 2, 22.4375, 22.75, Band::Front)];
    assert_eq!(
        panel_lines([(1, &first[..]), (2, &second[..])]),
        [line("Shelf", 3, 22.4375, 22.75, "Front", &[1, 2])]
    );
}

#[test]
fn grouped_lines_keep_exact_notches_and_plain_sides_stay_plain() {
    let notch = Notch {
        height: inches(4.0),
        depth: inches(3.0),
    };
    let deeper = Notch {
        depth: notch.depth + Length::from_nm(1),
        ..notch
    };
    let plain = part(PartName::Side, 2, 34.5, 23.25, Band::Front);
    let notched = |notch| Part {
        notch: Some(notch),
        ..plain.clone()
    };
    assert_eq!(
        panel_lines([
            (1, &[notched(notch)][..]),
            (2, &[plain.clone()][..]),
            (3, &[notched(deeper)][..]),
            (4, &[notched(notch)][..]),
        ]),
        [
            line("Side", 2, 34.5, 23.25, "Front", &[2]),
            PanelLine {
                notch: Some(notch),
                ..line("Side", 4, 34.5, 23.25, "Front", &[1, 4])
            },
            PanelLine {
                notch: Some(deeper),
                ..line("Side", 2, 34.5, 23.25, "Front", &[3])
            },
        ]
    );
}

#[test]
fn lines_keep_the_decisions_order_with_the_largest_area_first_within_a_part() {
    use PartName::*;
    let (front, none) = (Band::Front, Band::None);
    let wall = [
        part(Shelf, 2, 28.4375, 10.75, front),
        part(Back, 1, 30.0, 30.0, none),
        part(Top, 1, 28.5, 11.25, front),
        part(Bottom, 1, 28.5, 11.25, front),
        part(Side, 2, 30.0, 11.25, front),
    ];
    let base = [
        part(Side, 2, 34.5, 23.25, front),
        part(Bottom, 1, 22.5, 23.25, front),
        part(FrontStretcher, 1, 22.5, 4.0, front),
        part(RearStretcher, 1, 22.5, 4.0, none),
        part(Back, 1, 30.5, 24.0, none),
        part(ToeKick, 1, 22.5, 4.0, none),
        part(Shelf, 1, 22.4375, 22.75, front),
    ];
    assert_eq!(
        panel_lines([(1, &wall[..]), (2, &base[..])]),
        [
            line("Side", 2, 34.5, 23.25, "Front", &[2]),
            line("Side", 2, 30.0, 11.25, "Front", &[1]),
            line("Bottom", 1, 22.5, 23.25, "Front", &[2]),
            line("Bottom", 1, 28.5, 11.25, "Front", &[1]),
            line("Front stretcher", 1, 22.5, 4.0, "Front", &[2]),
            line("Rear stretcher", 1, 22.5, 4.0, "—", &[2]),
            line("Top", 1, 28.5, 11.25, "Front", &[1]),
            line("Back", 1, 30.0, 30.0, "—", &[1]),
            line("Back", 1, 30.5, 24.0, "—", &[2]),
            line("Toe kick", 1, 22.5, 4.0, "—", &[2]),
            line("Shelf", 1, 22.4375, 22.75, "Front", &[2]),
            line("Shelf", 2, 28.4375, 10.75, "Front", &[1]),
        ]
    );
}

#[test]
fn panels_of_equal_area_list_the_longer_first() {
    let shelves = [
        part(PartName::Shelf, 1, 10.0, 20.0, Band::Front),
        part(PartName::Shelf, 1, 20.0, 10.0, Band::Front),
    ];
    assert_eq!(
        panel_lines([(1, &shelves[..])]),
        [
            line("Shelf", 1, 20.0, 10.0, "Front", &[1]),
            line("Shelf", 1, 10.0, 20.0, "Front", &[1]),
        ]
    );
}

#[test]
fn different_parts_of_the_same_size_and_band_keep_their_own_lines() {
    let wall = [
        part(PartName::Bottom, 1, 28.5, 11.25, Band::Front),
        part(PartName::Top, 1, 28.5, 11.25, Band::Front),
    ];
    let unbanded_stretchers = [
        part(PartName::FrontStretcher, 1, 22.5, 4.0, Band::None),
        part(PartName::RearStretcher, 1, 22.5, 4.0, Band::None),
    ];
    assert_eq!(
        panel_lines([(1, &wall[..]), (2, &unbanded_stretchers[..])]),
        [
            line("Bottom", 1, 28.5, 11.25, "Front", &[1]),
            line("Front stretcher", 1, 22.5, 4.0, "—", &[2]),
            line("Rear stretcher", 1, 22.5, 4.0, "—", &[2]),
            line("Top", 1, 28.5, 11.25, "Front", &[1]),
        ]
    );
}

#[test]
fn sizes_less_than_a_32nd_apart_keep_their_own_lines() {
    let exact = part(PartName::Bottom, 1, 22.5, 23.25, Band::Front);
    let nm = Length::from_nm(1);
    let longer = Part {
        length: exact.length + nm,
        ..exact.clone()
    };
    let wider = Part {
        width: exact.width + nm,
        ..exact.clone()
    };
    let lines = panel_lines([
        (1, &[exact.clone()][..]),
        (2, &[wider.clone(), longer.clone()][..]),
    ]);
    let sizes: Vec<_> = lines
        .iter()
        .map(|l| (l.length, l.width, l.cabinets.clone()))
        .collect();
    assert_eq!(
        sizes,
        [
            (longer.length, longer.width, vec![2]),
            (wider.length, wider.width, vec![2]),
            (exact.length, exact.width, vec![1]),
        ]
    );
}

#[test]
fn band_reads_front_all_4_or_a_dash() {
    let parts = [
        part(PartName::Shelf, 1, 22.4375, 22.75, Band::Front),
        part(PartName::Shelf, 1, 20.0, 20.0, Band::All),
        part(PartName::Shelf, 1, 10.0, 10.0, Band::None),
    ];
    let bands: Vec<_> = panel_lines([(1, &parts[..])])
        .into_iter()
        .map(|l| l.band)
        .collect();
    assert_eq!(bands, ["Front", "All 4", "—"]);
}

#[test]
fn cabinets_lists_each_number_once_in_order() {
    let side = [part(PartName::Side, 2, 30.0, 11.25, Band::Front)];
    assert_eq!(
        panel_lines([(3, &side[..]), (1, &side[..]), (2, &[][..])]),
        [line("Side", 4, 30.0, 11.25, "Front", &[1, 3])]
    );
}
