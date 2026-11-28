use kaleidoscope_core::Length;
use kaleidoscope_model::{Band, Notch, Part, PartName};

use crate::{PanelLine, panel_lines};

fn inches(v: f64) -> Length {
    Length::from_inches_f64(v).unwrap()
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
        notch: None,
        band,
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
fn notches_are_separate_from_names_and_grouped_by_exact_size() {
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
                ..line("Side, notched", 4, 34.5, 23.25, "Front", &[1, 4])
            },
            PanelLine {
                notch: Some(deeper),
                ..line("Side, notched", 2, 34.5, 23.25, "Front", &[3])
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
