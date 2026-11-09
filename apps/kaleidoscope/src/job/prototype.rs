//! PROTOTYPE, throwaway. The job view in `docs/decisions.md`: the object tree over the inspector beside the 3D view, with a ribbon along the bottom.
//!
//! The job's name and status are real. The kitchen is stubbed in memory and follows the MVP decisions, in inches as `f32`.
//!
//! `PROTOTYPE_SHOTS=<dir>` captures each state and quits.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

use std::collections::{BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::Mutex;

use eframe::egui::{
    self, Align, Align2, Button, Color32, ComboBox, CornerRadius, CursorIcon, DragValue, FontId,
    Frame, Id, Key, Layout, Margin, Modifiers, Painter, Pos2, Rect, Response, RichText, ScrollArea,
    Sense, Shape, Stroke, StrokeKind, TextEdit, TextStyle, Ui, Vec2, ViewportCommand, pos2, vec2,
};
use kaleidoscope_model::Status;
use serde_json::json;

use super::OpenJob;
use crate::store::Store;
use crate::theme::{self, SPACE_1, SPACE_2, SPACE_3};

// ---- The stubbed kitchen ----------------------------------------------------------------------

const T: f32 = 0.75;
const R: f32 = 1.0 / 16.0;
const G: f32 = 1.0 / 8.0;
const GRID: f32 = 32.0;
const MM: f32 = 1.0 / 25.4;

#[derive(Clone, Copy, PartialEq)]
enum Top {
    Stretchers,
    Full,
}

impl Top {
    fn label(self) -> &'static str {
        match self {
            Top::Stretchers => "Stretchers",
            Top::Full => "Full top",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Drawer,
    Doors(u8),
}

#[derive(Clone)]
struct Opening {
    kind: Kind,
    /// `None` takes an equal share of what is left.
    height: Option<f32>,
}

#[derive(Clone)]
struct Cab {
    name: String,
    ty: String,
    w: f32,
    h: f32,
    d: f32,
    off_floor: f32,
    toe_h: f32,
    toe_s: f32,
    top: Top,
    shelves: u32,
    openings: Vec<Opening>,
}

fn drawer(height: Option<f32>) -> Opening {
    Opening {
        kind: Kind::Drawer,
        height,
    }
}

fn doors(count: u8) -> Opening {
    Opening {
        kind: Kind::Doors(count),
        height: None,
    }
}

fn template(
    name: &str,
    ty: &str,
    [w, h, d]: [f32; 3],
    shelves: u32,
    openings: Vec<Opening>,
) -> Cab {
    let wall = ty == "wall";
    Cab {
        name: name.to_owned(),
        ty: ty.to_owned(),
        w,
        h,
        d,
        off_floor: if wall { 54.0 } else { 0.0 },
        toe_h: if wall { 0.0 } else { 4.0 },
        toe_s: if wall { 0.0 } else { 3.0 },
        top: if ty == "base" || ty == "vanity" {
            Top::Stretchers
        } else {
            Top::Full
        },
        shelves,
        openings,
    }
}

fn templates() -> Vec<Cab> {
    vec![
        template(
            "Base, 1 door",
            "base",
            [24.0, 34.5, 24.0],
            1,
            vec![doors(1)],
        ),
        template(
            "Base, 2 doors",
            "base",
            [36.0, 34.5, 24.0],
            1,
            vec![doors(2)],
        ),
        template(
            "Base, drawer and door",
            "base",
            [21.0, 34.5, 24.0],
            1,
            vec![drawer(Some(6.0)), doors(1)],
        ),
        template(
            "Base, 3 drawers",
            "base",
            [18.0, 34.5, 24.0],
            0,
            vec![drawer(Some(6.0)), drawer(None), drawer(None)],
        ),
        template("Sink base", "base", [36.0, 34.5, 24.0], 0, vec![doors(2)]),
        template(
            "Wall, 1 door",
            "wall",
            [18.0, 30.0, 12.0],
            2,
            vec![doors(1)],
        ),
        template(
            "Wall, 2 doors",
            "wall",
            [30.0, 30.0, 12.0],
            2,
            vec![doors(2)],
        ),
        template("Tall pantry", "tall", [24.0, 84.0, 24.0], 4, vec![doors(2)]),
        template("Vanity", "vanity", [30.0, 31.5, 21.0], 0, vec![doors(2)]),
    ]
}

fn sample() -> Vec<Cab> {
    let all = templates();
    let pick = |name: &str| all.iter().find(|c| c.name == name).unwrap().clone();
    let mut wide = pick("Base, 1 door");
    wide.w = 30.0; // A door over 24" shows the cabinet warning, so its place in each layout is visible.
    vec![
        pick("Base, 3 drawers"),
        pick("Sink base"),
        wide,
        pick("Base, drawer and door"),
        pick("Tall pantry"),
        pick("Wall, 1 door"),
        pick("Wall, 2 doors"),
        pick("Wall, 2 doors"),
        pick("Wall, 1 door"),
    ]
}

struct Row {
    kind: Kind,
    y: f32,
    h: f32,
}

/// Each opening's height and height off the cabinet's bottom, top to bottom.
fn rows(c: &Cab) -> Vec<Row> {
    let n = c.openings.len();
    if n == 0 {
        return Vec::new();
    }
    let total = c.h - c.toe_h - 2.0 * R - (n as f32 - 1.0) * G;
    let fixed: f32 = c.openings.iter().filter_map(|o| o.height).sum();
    let blanks = c.openings.iter().filter(|o| o.height.is_none()).count();
    let left = (total - fixed).max(0.0);
    let each = if blanks > 0 {
        (left / blanks as f32 * GRID).floor() / GRID
    } else {
        0.0
    };
    let mut spare = ((left - each * blanks as f32) * GRID).round() as i32;
    let mut heights: Vec<f32> = c
        .openings
        .iter()
        .map(|o| o.height.unwrap_or(each))
        .collect();
    for j in (0..n).rev() {
        if spare > 0 && blanks > 0 && c.openings[j].height.is_none() {
            heights[j] += 1.0 / GRID;
            spare -= 1;
        }
    }
    let mut top = c.h - R;
    c.openings
        .iter()
        .zip(heights)
        .map(|(o, h)| {
            let y = top - h;
            top = y - G;
            Row { kind: o.kind, y, h }
        })
        .collect()
}

struct Front {
    /// The opening this front belongs to, top to bottom.
    row: usize,
    door: bool,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    /// Where the pull sits on a door: 1 at its right edge, -1 at its left, 0 for a drawer.
    side: f32,
}

fn fronts(c: &Cab) -> Vec<Front> {
    let mut out = Vec::new();
    for (row, r) in rows(c).iter().enumerate() {
        let full = c.w - 2.0 * R;
        match r.kind {
            Kind::Drawer => out.push(Front {
                row,
                door: false,
                x: R,
                y: r.y,
                w: full,
                h: r.h,
                side: 0.0,
            }),
            Kind::Doors(1) => out.push(Front {
                row,
                door: true,
                x: R,
                y: r.y,
                w: full,
                h: r.h,
                side: 1.0,
            }),
            Kind::Doors(_) => {
                let w = (full - G) / 2.0;
                for (x, side) in [(R, 1.0), (R + w + G, -1.0)] {
                    out.push(Front {
                        row,
                        door: true,
                        x,
                        y: r.y,
                        w,
                        h: r.h,
                        side,
                    });
                }
            }
        }
    }
    out
}

struct Part {
    name: &'static str,
    qty: u32,
    a: f32,
    b: f32,
    band: &'static str,
    grain: &'static str,
}

fn parts(c: &Cab) -> Vec<Part> {
    let wi = c.w - 2.0 * T;
    let di = c.d - T;
    let part = |name, qty, a, b, band, grain| Part {
        name,
        qty,
        a,
        b,
        band,
        grain,
    };
    let mut out = vec![
        part("Side", 2, di, c.h, "Front edge", "Up"),
        part("Bottom", 1, wi, di, "Front edge", "Across"),
    ];
    match c.top {
        Top::Stretchers => {
            out.push(part("Front stretcher", 1, wi, 4.0, "Front edge", "Across"));
            out.push(part("Rear stretcher", 1, wi, 4.0, "None", "Across"));
        }
        Top::Full => out.push(part("Top", 1, wi, di, "Front edge", "Across")),
    }
    out.push(part("Back", 1, c.w, c.h - c.toe_h, "None", "Up"));
    if c.toe_h > 0.0 {
        out.push(part("Toe kick", 1, wi, c.toe_h, "None", "Across"));
    }
    if c.shelves > 0 {
        out.push(part(
            "Shelf",
            c.shelves,
            wi - 1.0 / 16.0,
            di - 0.5,
            "Front edge",
            "Across",
        ));
    }
    for f in fronts(c) {
        let (name, grain) = if f.door {
            ("Door", "Up")
        } else {
            ("Drawer front", "Across")
        };
        if let Some(same) = out
            .iter_mut()
            .find(|p| p.name == name && p.a == f.w && p.b == f.h)
        {
            same.qty += 1;
        } else {
            out.push(part(name, 1, f.w, f.h, "All four", grain));
        }
    }
    out
}

struct Hw {
    item: &'static str,
    detail: String,
    qty: u32,
}

fn hardware(c: &Cab) -> Vec<Hw> {
    let mut out: Vec<Hw> = Vec::new();
    let mut add = |item: &'static str, detail: String, qty: u32| {
        if let Some(same) = out
            .iter_mut()
            .find(|h| h.item == item && h.detail == detail)
        {
            same.qty += qty;
        } else if qty > 0 {
            out.push(Hw { item, detail, qty });
        }
    };
    let wi = c.w - 2.0 * T;
    let di = c.d - T;
    let all_rows = rows(c);
    for (j, r) in all_rows.iter().enumerate() {
        if r.kind != Kind::Drawer {
            continue;
        }
        let upper = if j == 0 { c.h - T } else { r.y + r.h + G / 2.0 };
        let lower = if j + 1 == all_rows.len() {
            c.toe_h + T
        } else {
            r.y - G / 2.0
        };
        let Some(slide) = [21.0_f32, 18.0, 15.0, 12.0, 9.0]
            .into_iter()
            .find(|l| l + T <= di)
        else {
            continue;
        };
        let height = ((upper - lower - 21.0 * MM) * 2.0).floor() / 2.0;
        add("Undermount slide pair", inches(slide), 1);
        add("Locking device pair", inches(slide), 1);
        add(
            "Drawer box",
            format!(
                "{} × {} × {}",
                inches(wi - 13.0 / 32.0),
                inches(slide),
                inches(height)
            ),
            1,
        );
    }
    for f in fronts(c) {
        if f.door {
            let hinges = match f.h {
                h if h <= 36.0 => 2,
                h if h <= 64.0 => 3,
                h if h <= 87.0 => 4,
                _ => 5,
            };
            add("Hinge", "110° full overlay".to_owned(), hinges);
            add("Hinge plate", "0 mm".to_owned(), hinges);
            add("Bar pull", "128 mm".to_owned(), 1);
        } else {
            let spacing = [128.0_f32, 160.0, 192.0, 256.0, 320.0]
                .into_iter()
                .rfind(|s| s * MM <= f.w / 3.0)
                .unwrap_or(128.0);
            add("Bar pull", format!("{spacing:.0} mm"), 1);
        }
    }
    add("Shelf pin", "5 mm".to_owned(), c.shelves * 4);
    out
}

fn warning(c: &Cab) -> Option<&'static str> {
    if fronts(c).iter().any(|f| f.door && f.w > 24.0) {
        Some("Door wider than 24\"")
    } else if rows(c).iter().any(|r| r.h <= 0.0) {
        Some("Fronts do not fit")
    } else {
        None
    }
}

/// Each cabinet's place along the wall, calculated from its run.
fn positions(cabs: &[Cab]) -> Vec<f32> {
    let mut out = vec![0.0; cabs.len()];
    let mut x = 0.0;
    for (i, c) in cabs.iter().enumerate() {
        if c.off_floor == 0.0 {
            out[i] = x;
            x += c.w;
        }
    }
    let mut x = 0.0;
    for (i, c) in cabs.iter().enumerate() {
        if c.off_floor == 0.0 {
            continue;
        }
        loop {
            let blocker = cabs.iter().enumerate().find(|(j, b)| {
                b.off_floor == 0.0 && b.h > c.off_floor && out[*j] < x + c.w && out[*j] + b.w > x
            });
            match blocker {
                Some((j, b)) => x = out[j] + b.w,
                None => break,
            }
        }
        out[i] = x;
        x += c.w;
    }
    out
}

fn extent(cabs: &[Cab], pos: &[f32]) -> f32 {
    cabs.iter()
        .zip(pos)
        .map(|(c, x)| x + c.w)
        .fold(96.0, f32::max)
}

/// Rounded to the nearest 1/32", reduced.
fn inches(v: f32) -> String {
    let t = (v * GRID).round() as i64;
    let (whole, mut num) = (t / 32, t % 32);
    let mut den = 32;
    while num != 0 && num % 2 == 0 {
        num /= 2;
        den /= 2;
    }
    match (whole, num) {
        (w, 0) => format!("{w}\""),
        (0, n) => format!("{n}/{den}\""),
        (w, n) => format!("{w} {n}/{den}\""),
    }
}

fn parse(s: &str) -> Option<f32> {
    let s = s.trim().trim_end_matches('"').trim();
    let mut total = 0.0;
    let mut any = false;
    for piece in s.split_whitespace() {
        total += match piece.split_once('/') {
            Some((n, d)) => n.parse::<f32>().ok()? / d.parse::<f32>().ok()?,
            None => piece.parse::<f32>().ok()?,
        };
        any = true;
    }
    any.then_some(total)
}

fn size_text(c: &Cab) -> String {
    format!("{} × {} × {}", inches(c.w), inches(c.h), inches(c.d))
}

// ---- Drawing and fields -----------------------------------------------------------------------

fn quad(p: &Painter, pts: [Pos2; 4], fill: Color32, stroke: Stroke) {
    p.add(Shape::convex_polygon(pts.to_vec(), fill, stroke));
}

fn inside(pts: &[Pos2; 4], q: Pos2) -> bool {
    let mut sign = 0.0_f32;
    for k in 0..4 {
        let (a, b) = (pts[k], pts[(k + 1) % 4]);
        let cross = (b - a).x * (q - a).y - (b - a).y * (q - a).x;
        if sign * cross < 0.0 {
            return false;
        }
        if cross != 0.0 {
            sign = cross;
        }
    }
    true
}

fn grey(ui: &Ui) -> Color32 {
    ui.visuals().widgets.inactive.weak_bg_fill
}

fn paint_fronts(
    p: &Painter,
    c: &Cab,
    map: impl Fn(f32, f32) -> Pos2,
    fill: Color32,
    stroke: Stroke,
    toe: Color32,
    focus: Option<(usize, Color32)>,
) {
    if c.toe_h > 0.0 {
        p.rect_filled(
            Rect::from_two_pos(map(0.0, 0.0), map(c.w, c.toe_h)),
            CornerRadius::ZERO,
            toe,
        );
    }
    for f in fronts(c) {
        let face = match focus {
            Some((row, color)) if row == f.row => color,
            _ => fill,
        };
        p.rect(
            Rect::from_two_pos(map(f.x, f.y), map(f.x + f.w, f.y + f.h)),
            CornerRadius::ZERO,
            face,
            stroke,
            StrokeKind::Middle,
        );
        let (a, b) = if f.door {
            let x = if f.side > 0.0 {
                f.x + f.w - 1.5
            } else {
                f.x + 1.5
            };
            let mid = f.y + f.h - 6.0;
            ((x, mid - 2.5), (x, mid + 2.5))
        } else {
            let mid = f.x + f.w / 2.0;
            let y = f.y + f.h / 2.0;
            ((mid - 2.5, y), (mid + 2.5, y))
        };
        p.line_segment([map(a.0, a.1), map(b.0, b.1)], stroke);
    }
}

fn fit(area: Rect, w: f32, h: f32) -> Rect {
    let s = (area.width() / w).min(area.height() / h);
    Rect::from_center_size(area.center(), vec2(w * s, h * s))
}

fn draw_front(p: &Painter, r: Rect, c: &Cab, fill: Color32, stroke: Stroke, toe: Color32) {
    p.rect(r, CornerRadius::ZERO, fill, stroke, StrokeKind::Middle);
    let (sx, sy) = (r.width() / c.w, r.height() / c.h);
    paint_fronts(
        p,
        c,
        |x, y| pos2(r.left() + x * sx, r.bottom() - y * sy),
        fill,
        stroke,
        toe,
        None,
    );
}

/// A template with its front drawn on it. One click adds a cabinet.
fn tile(ui: &mut Ui, c: &Cab, size: Vec2) -> bool {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter_at(rect);
    let v = ui.visuals().clone();
    let ink = v.text_color();
    let outline = if resp.hovered() {
        v.selection.stroke.color
    } else {
        v.widgets.noninteractive.bg_stroke.color
    };
    p.rect(
        rect,
        CornerRadius::ZERO,
        v.extreme_bg_color,
        Stroke::new(1.0, outline),
        StrokeKind::Inside,
    );
    let art = Rect::from_min_size(
        rect.min + vec2(6.0, 6.0),
        vec2(size.x - 12.0, size.y - 42.0),
    );
    draw_front(
        &p,
        fit(art, c.w, c.h),
        c,
        v.extreme_bg_color,
        Stroke::new(1.0, ink),
        grey(ui),
    );
    let galley = p.layout(
        c.name.clone(),
        FontId::proportional(11.0),
        ink,
        size.x - 8.0,
    );
    p.galley(pos2(rect.left() + 4.0, rect.bottom() - 32.0), galley, ink);
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn length(ui: &mut Ui, key: (usize, &'static str, usize), value: &mut f32, width: f32) -> Response {
    let id = Id::unique(key);
    let mut text = ui
        .data(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| inches(*value));
    let size = vec2(width, ui.spacing().interact_size.y);
    let r = ui.add_sized(
        size,
        TextEdit::singleline(&mut text)
            .id(id)
            .font(TextStyle::Monospace)
            .desired_width(width),
    );
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text.clone()));
    }
    if r.lost_focus() {
        if let Some(v) = parse(&text) {
            *value = v;
        }
        ui.data_mut(|d| d.remove::<String>(id));
    }
    r
}

fn optional_length(
    ui: &mut Ui,
    key: (usize, &'static str, usize),
    value: &mut Option<f32>,
    width: f32,
) {
    let id = Id::unique(key);
    let mut text = ui
        .data(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| value.map(inches).unwrap_or_default());
    let size = vec2(width, ui.spacing().interact_size.y);
    let r = ui.add_sized(
        size,
        TextEdit::singleline(&mut text)
            .id(id)
            .hint_text("equal")
            .font(TextStyle::Monospace)
            .desired_width(width),
    );
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text.clone()));
    }
    if r.lost_focus() {
        *value = parse(&text);
        ui.data_mut(|d| d.remove::<String>(id));
    }
}

fn size_fields(ui: &mut Ui, i: usize, c: &mut Cab) {
    let width = ((ui.available_width() - 2.0 * SPACE_2) / 3.0).floor();
    ui.horizontal(|ui| {
        for (label, key, value) in [
            ("Width", "w", &mut c.w),
            ("Height", "h", &mut c.h),
            ("Depth", "d", &mut c.d),
        ] {
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.label(RichText::new(label).small().weak());
                length(ui, (i, key, 0), value, width);
            });
        }
    });
}

fn top_combo(ui: &mut Ui, i: usize, c: &mut Cab, width: f32) {
    ComboBox::from_id_salt(("top", i))
        .width(width)
        .selected_text(c.top.label())
        .show_ui(ui, |ui| {
            for top in [Top::Stretchers, Top::Full] {
                ui.selectable_value(&mut c.top, top, top.label());
            }
        });
}

fn front_rows(ui: &mut Ui, i: usize, c: &mut Cab) {
    let mut remove = None;
    egui::Grid::new(("fronts", i))
        .num_columns(4)
        .spacing([SPACE_2, SPACE_1])
        .show(ui, |ui| {
            for (j, o) in c.openings.iter_mut().enumerate() {
                let is_drawer = o.kind == Kind::Drawer;
                let count = match o.kind {
                    Kind::Doors(n) => n,
                    Kind::Drawer => 1,
                };
                ComboBox::from_id_salt(("kind", i, j))
                    .width(72.0)
                    .selected_text(if is_drawer { "Drawer" } else { "Doors" })
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(is_drawer, "Drawer").clicked() {
                            o.kind = Kind::Drawer;
                        }
                        if ui.selectable_label(!is_drawer, "Doors").clicked() {
                            o.kind = Kind::Doors(count);
                        }
                    });
                optional_length(ui, (i, "open", j), &mut o.height, 64.0);
                ui.weak(match o.kind {
                    Kind::Drawer => "",
                    Kind::Doors(1) => "1 door",
                    Kind::Doors(_) => "2 doors",
                });
                if ui.small_button("×").clicked() {
                    remove = Some(j);
                }
                ui.end_row();
            }
        });
    if let Some(j) = remove {
        c.openings.remove(j);
    }
    if ui.button("Add row").clicked() {
        c.openings.push(drawer(None));
    }
}

fn warning_line(ui: &mut Ui, c: &Cab) {
    if let Some(text) = warning(c) {
        ui.colored_label(ui.visuals().warn_fg_color, text);
    }
}

fn back(ui: &mut Ui, open: &mut bool) {
    if ui
        .add(Button::new("‹ Jobs").frame_when_inactive(false))
        .clicked()
    {
        *open = false;
    }
}

fn chrome(ui: &Ui, margin: f32) -> Frame {
    Frame::side_top_panel(ui.style()).inner_margin(margin as i8)
}

fn bar(ui: &Ui) -> Frame {
    Frame::side_top_panel(ui.style()).inner_margin(Margin::symmetric(SPACE_3 as i8, SPACE_2 as i8))
}

fn paper(ui: &Ui) -> Frame {
    Frame::central_panel(ui.style())
        .fill(ui.visuals().extreme_bg_color)
        .inner_margin(0)
}

fn opening_label(o: &Opening) -> String {
    let kind = match o.kind {
        Kind::Drawer => "Drawer".to_owned(),
        Kind::Doors(1) => "Door".to_owned(),
        Kind::Doors(n) => format!("Doors ({n})"),
    };
    o.height
        .map_or_else(|| kind.clone(), |h| format!("{kind} {}", inches(h)))
}

/// `true` once the row is deleted.
fn opening_inspector(ui: &mut Ui, i: usize, j: usize, c: &mut Cab) -> bool {
    let Some(opening) = c.openings.get_mut(j) else {
        return true;
    };
    ui.heading(opening_label(opening));
    ui.add_space(SPACE_2);
    egui::Grid::new(("opening", i, j))
        .num_columns(2)
        .spacing([SPACE_2, SPACE_1])
        .show(ui, |ui| {
            let is_drawer = opening.kind == Kind::Drawer;
            let count = match opening.kind {
                Kind::Doors(n) => n,
                Kind::Drawer => 1,
            };
            ui.label("Kind");
            ComboBox::from_id_salt(("node_kind", i, j))
                .width(88.0)
                .selected_text(if is_drawer { "Drawer" } else { "Doors" })
                .show_ui(ui, |ui| {
                    if ui.selectable_label(is_drawer, "Drawer").clicked() {
                        opening.kind = Kind::Drawer;
                    }
                    if ui.selectable_label(!is_drawer, "Doors").clicked() {
                        opening.kind = Kind::Doors(count);
                    }
                });
            ui.end_row();
            ui.label("Height");
            optional_length(ui, (i, "node_open", j), &mut opening.height, 96.0);
            ui.end_row();
        });
    ui.add_space(SPACE_3);
    for f in fronts(c).iter().filter(|f| f.row == j) {
        let name = if f.door { "Door" } else { "Drawer front" };
        ui.horizontal(|ui| {
            ui.weak(name);
            ui.monospace(format!("{} × {}", inches(f.w), inches(f.h)));
        });
    }
    ui.add_space(SPACE_3);
    if ui.button("Delete row").clicked() {
        c.openings.remove(j);
        return true;
    }
    false
}

fn read_only(ui: &mut Ui, salt: (&'static str, usize, usize), rows: &[(&str, String)]) {
    egui::Grid::new(salt)
        .num_columns(2)
        .spacing([SPACE_3, SPACE_1])
        .show(ui, |ui| {
            for (label, value) in rows {
                ui.weak(*label);
                ui.monospace(value);
                ui.end_row();
            }
        });
    ui.add_space(SPACE_3);
    ui.weak("Worked out from the cabinet. Change the cabinet to change this.");
}

/// `focus` picks one opening of the selected cabinet to fill, leaving the rest of its front plain.
fn scene(ui: &mut Ui, cabs: &[Cab], selected: &[usize], focus: Option<usize>, prompt: &str) -> Hit {
    const KX: f32 = 0.32;
    const KY: f32 = 0.26;
    const ZF: f32 = 40.0;
    const M: f32 = 14.0;
    const PAD: f32 = 28.0;

    let rect = ui.available_rect_before_wrap();
    let resp = ui.allocate_rect(rect, Sense::click());
    let p = ui.painter_at(rect);
    let v = ui.visuals().clone();
    let (ink, muted) = (v.text_color(), v.weak_text_color());
    let border = v.widgets.noninteractive.bg_stroke.color;
    let (paper, chrome, shade) = (v.extreme_bg_color, v.panel_fill, grey(ui));
    let (accent, accent_strong) = (v.selection.bg_fill, v.selection.stroke.color);

    let pos = positions(cabs);
    let one = cabs.len() == 1;
    let len = if one { cabs[0].w } else { extent(cabs, &pos) };
    let shortest_wall = if one { 0.0 } else { 96.0 };
    let height = cabs
        .iter()
        .map(|c| c.off_floor + c.h)
        .fold(shortest_wall, f32::max)
        + 6.0;
    let (min_x, max_x) = (-M, len + M + ZF * KX);
    let max_y = height + ZF * KY;
    let s = ((rect.width() - 2.0 * PAD) / (max_x - min_x))
        .min((rect.height() - 2.0 * PAD) / max_y)
        .min(7.0);
    let o = pos2(
        rect.center().x - s * (min_x + max_x) / 2.0,
        rect.center().y + s * max_y / 2.0,
    );
    let at = |x: f32, y: f32, z: f32| {
        let r = ZF - z;
        pos2(o.x + (x + r * KX) * s, o.y - (y + r * KY) * s)
    };

    let line = Stroke::new(1.0, border);
    quad(
        &p,
        [
            at(-M, 0.0, 0.0),
            at(len + M, 0.0, 0.0),
            at(len + M, height, 0.0),
            at(-M, height, 0.0),
        ],
        chrome,
        line,
    );
    quad(
        &p,
        [
            at(-M, 0.0, ZF),
            at(len + M, 0.0, ZF),
            at(len + M, 0.0, 0.0),
            at(-M, 0.0, 0.0),
        ],
        shade,
        line,
    );

    let mut order: Vec<usize> = (0..cabs.len()).collect();
    order.sort_by(|a, b| pos[*a].total_cmp(&pos[*b]));
    let mut faces = Vec::new();
    for &i in &order {
        let c = &cabs[i];
        let (x, y, w, h, d) = (pos[i], c.off_floor, c.w, c.h, c.d);
        let on = selected.contains(&i);
        let stroke = if on {
            Stroke::new(1.5, accent_strong)
        } else {
            Stroke::new(1.0, ink)
        };
        let top = [
            at(x, y + h, d),
            at(x + w, y + h, d),
            at(x + w, y + h, 0.0),
            at(x, y + h, 0.0),
        ];
        let side = [
            at(x + w, y, d),
            at(x + w, y, 0.0),
            at(x + w, y + h, 0.0),
            at(x + w, y + h, d),
        ];
        let front = [
            at(x, y, d),
            at(x + w, y, d),
            at(x + w, y + h, d),
            at(x, y + h, d),
        ];
        quad(&p, top, if on { accent } else { chrome }, stroke);
        quad(&p, side, if on { accent } else { shade }, stroke);
        let face = if on && focus.is_none() { accent } else { paper };
        quad(&p, front, face, stroke);
        paint_fronts(
            &p,
            c,
            |cx, cy| at(x + cx, y + cy, d),
            face,
            stroke,
            shade,
            focus.filter(|_| on).map(|row| (row, accent)),
        );
        if !one {
            p.text(
                at(x + 1.0, y + h - 1.0, d),
                Align2::LEFT_TOP,
                (i + 1).to_string(),
                FontId::monospace(11.0),
                ink,
            );
        }
        faces.push((i, front, top, side));
    }

    let at_point = |q: Pos2| {
        faces
            .iter()
            .rev()
            .find(|(_, a, b, c)| inside(a, q) || inside(b, q) || inside(c, q))
            .map(|f| f.0)
    };
    if cabs.is_empty() {
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            prompt,
            FontId::proportional(18.0),
            ink,
        );
    }
    p.text(
        rect.left_bottom() + vec2(12.0, -10.0),
        Align2::LEFT_BOTTOM,
        "Stand-in drawing for the 3D view",
        FontId::proportional(11.0),
        muted,
    );

    let mut hit = Hit::default();
    if let Some(i) = resp.hover_pos().and_then(at_point) {
        let text = format!("{}  {}", cabs[i].name, size_text(&cabs[i]));
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        resp.clone().on_hover_text(text);
    }
    if resp.clicked() {
        hit.click = Some(resp.interact_pointer_pos().and_then(at_point));
    }
    hit
}

// ---- The selection ----------------------------------------------------------------------------

/// What the tree has picked inside a cabinet.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Node {
    Cabinet,
    Front,
    Opening(usize),
    Box,
    Part(usize),
    Hardware,
    Item(usize),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Selection {
    Nothing,
    Kitchen,
    Run { wall: bool },
    Cabinet(usize, Node),
}

pub struct Prototype {
    cabs: Vec<Cab>,
    sel: Selection,
    /// Applied at the end of the frame, so a field losing focus commits to the selection it belongs to.
    pending: Option<Selection>,
    open_cabinets: BTreeSet<usize>,
    /// Groups flipped from their default: Front starts open, Box and Hardware start folded.
    toggled_groups: BTreeSet<(usize, u8)>,
    /// Scrolls the selected tree row into view once, after a selection made outside the tree.
    reveal: bool,
    /// The panels and hardware drawer, opened from the ribbon.
    drawer: bool,
    shots: Option<Shots>,
}

fn is_wall(c: &Cab) -> bool {
    c.off_floor > 0.0
}

fn run_name(wall: bool) -> &'static str {
    if wall { "Wall run" } else { "Base run" }
}

impl Default for Prototype {
    fn default() -> Self {
        Self {
            cabs: sample(),
            sel: Selection::Nothing,
            pending: None,
            open_cabinets: BTreeSet::new(),
            toggled_groups: BTreeSet::new(),
            reveal: false,
            drawer: false,
            shots: std::env::var_os("PROTOTYPE_SHOTS").map(|dir| Shots {
                dir: PathBuf::from(dir),
                step: 0,
                frame: 0,
            }),
        }
    }
}

impl Prototype {
    /// The cabinets the selection reaches.
    fn scope(&self) -> Vec<usize> {
        let n = self.cabs.len();
        match self.sel {
            Selection::Nothing => Vec::new(),
            Selection::Kitchen => (0..n).collect(),
            Selection::Run { wall } => (0..n).filter(|&i| is_wall(&self.cabs[i]) == wall).collect(),
            Selection::Cabinet(i, _) => vec![i],
        }
    }

    /// The cabinets the ribbon and lists cover: the selection, or the whole job with nothing selected.
    fn listed(&self) -> Vec<usize> {
        if self.sel == Selection::Nothing {
            (0..self.cabs.len()).collect()
        } else {
            self.scope()
        }
    }

    fn apply_pending(&mut self) {
        if let Some(sel) = self.pending.take() {
            self.sel = sel;
            if let Selection::Cabinet(i, Node::Cabinet) = sel {
                self.open_cabinets = BTreeSet::from([i]);
            }
        }
    }

    fn add(&mut self, c: Cab) {
        self.cabs.push(c);
        self.log();
    }

    fn delete(&mut self, i: usize) {
        self.cabs.remove(i);
        self.toggled_groups.clear();
        self.open_cabinets.clear();
        self.sel = Selection::Nothing;
        self.log();
    }

    fn step_selection(&mut self, forward: bool) {
        let n = self.cabs.len();
        if n == 0 {
            return;
        }
        let next = match (self.sel, forward) {
            (Selection::Cabinet(i, _), true) => (i + 1) % n,
            (Selection::Cabinet(i, _), false) => (i + n - 1) % n,
            (_, true) => 0,
            (_, false) => n - 1,
        };
        self.pending = Some(Selection::Cabinet(next, Node::Cabinet));
        self.reveal = true;
    }

    fn pick(&mut self, hit: &Hit) {
        if let Some(click) = hit.click {
            self.pending =
                Some(click.map_or(Selection::Nothing, |i| Selection::Cabinet(i, Node::Cabinet)));
            self.reveal = click.is_some();
        }
    }

    fn log(&self) {
        let list = |f: fn(&Cab) -> f32| -> Vec<String> {
            self.cabs.iter().map(|c| inches(f(c))).collect()
        };
        println!(
            "[prototype] {} cabinets, {:?}, open {:?}, drawer {}, widths {:?}, toe {:?}, off floor {:?}, first row {:?}",
            self.cabs.len(),
            self.sel,
            self.open_cabinets,
            self.drawer,
            list(|c| c.w),
            list(|c| c.toe_h),
            list(|c| c.off_floor),
            list(|c| c.openings.first().and_then(|o| o.height).unwrap_or(0.0)),
        );
    }

    /// Captures each step with `PROTOTYPE_SHOTS`, leaving frames for fonts and layout to settle.
    fn drive_shots(&mut self, ui: &Ui) {
        const APPLY: u32 = 3;
        const CAPTURE: u32 = 30;
        let Some(mut shots) = self.shots.take() else {
            return;
        };
        let ctx = ui.ctx().clone();
        ctx.request_repaint();
        shots.frame += 1;
        let current = STEPS.get(shots.step);
        if shots.frame == APPLY
            && let Some(s) = current
        {
            self.cabs = (s.kitchen)();
            self.sel = s.sel;
            self.pending = None;
            self.drawer = s.drawer;
            self.toggled_groups.clear();
            self.open_cabinets = match s.sel {
                Selection::Cabinet(i, _) => BTreeSet::from([i]),
                _ => BTreeSet::new(),
            };
            SCRIPTED.lock().unwrap().extend(events(s.script));
        }
        if shots.frame == CAPTURE {
            match current {
                Some(s) => {
                    println!("[shot] {}", s.name);
                    self.log();
                    let path = shots.dir.join(format!("{}.webp", s.name));
                    ctx.request_screenshot(move |image| {
                        let [w, h] = image.size;
                        let rgb: Vec<u8> = image
                            .pixels
                            .iter()
                            .flat_map(|c| [c.r(), c.g(), c.b()])
                            .collect();
                        let file = std::fs::File::create(&path).unwrap();
                        image_webp::WebPEncoder::new(std::io::BufWriter::new(file))
                            .encode(&rgb, w as u32, h as u32, image_webp::ColorType::Rgb8)
                            .unwrap();
                    });
                    shots.step += 1;
                    shots.frame = 0;
                }
                None => ctx.send_viewport_cmd(ViewportCommand::Close),
            }
        }
        self.shots = Some(shots);
    }
}

// ---- Capture script ---------------------------------------------------------------------------

struct Shots {
    dir: PathBuf,
    step: usize,
    frame: u32,
}

/// One thing the capture script does, in window points.
#[derive(Clone, Copy)]
enum Act {
    Click(f32, f32),
    SelectAll,
    Type(&'static str),
    Enter,
    Escape,
}

struct Step {
    name: &'static str,
    kitchen: fn() -> Vec<Cab>,
    sel: Selection,
    drawer: bool,
    script: &'static [Act],
}

/// Events the capture script sends, one a frame, so each press lands on a settled layout.
static SCRIPTED: Mutex<VecDeque<egui::Event>> = Mutex::new(VecDeque::new());

pub fn feed_scripted(raw: &mut egui::RawInput) {
    if let Some(event) = SCRIPTED.lock().unwrap().pop_front() {
        raw.events.push(event);
    }
}

fn events(script: &[Act]) -> Vec<egui::Event> {
    let key = |key, modifiers| {
        [true, false].map(|pressed| egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        })
    };
    let mut out = Vec::new();
    for act in script {
        match *act {
            Act::SelectAll => out.extend(key(Key::A, Modifiers::COMMAND)),
            Act::Enter => out.extend(key(Key::Enter, Modifiers::NONE)),
            Act::Escape => out.extend(key(Key::Escape, Modifiers::NONE)),
            Act::Type(text) => out.push(egui::Event::Text(text.to_owned())),
            Act::Click(x, y) => {
                let pos = pos2(x, y);
                out.push(egui::Event::PointerMoved(pos));
                out.extend([true, false].map(|pressed| egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }));
            }
        }
    }
    out
}

fn empty_kitchen() -> Vec<Cab> {
    Vec::new()
}

const BASE: Step = Step {
    name: "",
    kitchen: sample,
    sel: Selection::Nothing,
    drawer: false,
    script: &[],
};

const STEPS: [Step; 26] = [
    Step {
        name: "nothing-selected",
        ..BASE
    },
    Step {
        name: "kitchen-selected",
        sel: Selection::Kitchen,
        ..BASE
    },
    Step {
        name: "base-run",
        sel: Selection::Run { wall: false },
        ..BASE
    },
    Step {
        name: "wall-run",
        sel: Selection::Run { wall: true },
        ..BASE
    },
    Step {
        name: "cabinet",
        sel: Selection::Cabinet(1, Node::Cabinet),
        ..BASE
    },
    Step {
        name: "wall-cabinet",
        sel: Selection::Cabinet(6, Node::Cabinet),
        ..BASE
    },
    Step {
        name: "opening",
        sel: Selection::Cabinet(0, Node::Opening(0)),
        ..BASE
    },
    Step {
        name: "part",
        sel: Selection::Cabinet(1, Node::Part(0)),
        ..BASE
    },
    Step {
        name: "cabinet-lists",
        sel: Selection::Cabinet(1, Node::Cabinet),
        drawer: true,
        ..BASE
    },
    Step {
        name: "run-lists",
        sel: Selection::Run { wall: false },
        drawer: true,
        ..BASE
    },
    Step {
        name: "empty-kitchen",
        kitchen: empty_kitchen,
        ..BASE
    },
    Step {
        name: "t-kitchen-row-selects-all",
        script: &[Act::Click(59.0, 100.0)],
        ..BASE
    },
    Step {
        name: "t-base-run-row",
        script: &[Act::Click(77.0, 122.0)],
        ..BASE
    },
    Step {
        name: "t-wall-run-row",
        script: &[Act::Click(75.0, 254.0)],
        ..BASE
    },
    Step {
        name: "t-cabinet-row",
        script: &[Act::Click(109.0, 188.0)],
        ..BASE
    },
    Step {
        name: "t-arrow-opens-without-selecting",
        script: &[Act::Click(54.0, 144.0)],
        ..BASE
    },
    Step {
        name: "t-3d-selects-cabinet-3",
        script: &[Act::Click(826.0, 576.0)],
        ..BASE
    },
    Step {
        name: "t-empty-space-clears",
        sel: Selection::Cabinet(1, Node::Cabinet),
        script: &[Act::Click(397.0, 192.0)],
        ..BASE
    },
    Step {
        name: "t-escape-clears",
        sel: Selection::Cabinet(1, Node::Cabinet),
        script: &[Act::Escape],
        ..BASE
    },
    Step {
        name: "t-ribbon-next",
        sel: Selection::Cabinet(1, Node::Cabinet),
        script: &[Act::Click(110.0, 780.0)],
        ..BASE
    },
    Step {
        name: "t-ribbon-opens-lists",
        script: &[Act::Click(1191.0, 780.0)],
        ..BASE
    },
    Step {
        name: "t-tile-adds-keeps-nothing-selected",
        script: &[Act::Click(267.0, 704.0)],
        ..BASE
    },
    Step {
        name: "t-base-run-toe-5",
        sel: Selection::Run { wall: false },
        script: &[
            Act::Click(122.0, 518.0),
            Act::SelectAll,
            Act::Type("5"),
            Act::Enter,
        ],
        ..BASE
    },
    Step {
        name: "t-kitchen-top-drawer-7",
        sel: Selection::Kitchen,
        script: &[
            Act::Click(184.0, 610.0),
            Act::SelectAll,
            Act::Type("7"),
            Act::Enter,
        ],
        ..BASE
    },
    Step {
        name: "t-kitchen-off-floor-60",
        sel: Selection::Kitchen,
        script: &[
            Act::Click(123.0, 674.0),
            Act::SelectAll,
            Act::Type("60"),
            Act::Enter,
        ],
        ..BASE
    },
    Step {
        name: "t-width-commits-on-tree-click",
        sel: Selection::Cabinet(1, Node::Cabinet),
        script: &[
            Act::Click(64.0, 511.0),
            Act::SelectAll,
            Act::Type("40"),
            Act::Click(109.0, 276.0),
        ],
        ..BASE
    },
];

// ---- Hit testing and lists --------------------------------------------------------------------

#[derive(Default)]
struct Hit {
    /// `Some(None)` is a click on empty space.
    click: Option<Option<usize>>,
}

fn panels_table(ui: &mut Ui, cabs: &[Cab], scope: &[usize]) {
    ScrollArea::vertical()
        .id_salt("panels")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for &i in scope {
                let c = &cabs[i];
                if scope.len() > 1 {
                    ui.horizontal(|ui| {
                        ui.strong(format!("{}  {}", i + 1, c.name));
                        ui.weak(RichText::new(size_text(c)).monospace());
                    });
                }
                egui::Grid::new(("panels", i))
                    .num_columns(5)
                    .min_col_width(36.0)
                    .spacing([12.0, SPACE_1])
                    .striped(true)
                    .show(ui, |ui| {
                        for head in ["Part", "Qty", "Size", "Band", "Grain"] {
                            ui.weak(head);
                        }
                        ui.end_row();
                        for part in parts(c) {
                            ui.label(part.name);
                            ui.monospace(part.qty.to_string());
                            ui.monospace(format!("{} × {}", inches(part.a), inches(part.b)));
                            ui.label(part.band);
                            ui.label(part.grain);
                            ui.end_row();
                        }
                    });
                ui.add_space(SPACE_3);
            }
            if scope.is_empty() {
                ui.weak("No cabinets yet");
            }
        });
}

fn hardware_table(ui: &mut Ui, cabs: &[Cab], scope: &[usize]) {
    let mut merged: Vec<Hw> = Vec::new();
    for &i in scope {
        for h in hardware(&cabs[i]) {
            if let Some(same) = merged
                .iter_mut()
                .find(|m| m.item == h.item && m.detail == h.detail)
            {
                same.qty += h.qty;
            } else {
                merged.push(h);
            }
        }
    }
    merged.sort_by(|a, b| (a.item, &a.detail).cmp(&(b.item, &b.detail)));
    ScrollArea::vertical()
        .id_salt("hardware")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new("hardware_grid")
                .num_columns(3)
                .min_col_width(40.0)
                .spacing([SPACE_3, SPACE_1])
                .striped(true)
                .show(ui, |ui| {
                    for head in ["Item", "Qty", "Spec"] {
                        ui.weak(head);
                    }
                    ui.end_row();
                    for h in &merged {
                        ui.label(h.item);
                        ui.monospace(h.qty.to_string());
                        ui.monospace(&h.detail);
                        ui.end_row();
                    }
                });
            if merged.is_empty() {
                ui.weak("No hardware yet");
            }
        });
}

// ---- The object tree --------------------------------------------------------------------------

const FRONT_GROUP: u8 = 1;
const BOX_GROUP: u8 = 2;
const HARDWARE_GROUP: u8 = 3;

#[derive(Clone, Copy)]
enum Fold {
    Cabinet(usize),
    Group(usize, u8),
}

struct TreeRow {
    depth: usize,
    label: String,
    target: Selection,
    fold: Option<(Fold, bool)>,
    note: String,
    warn: bool,
}

fn plain_row(
    depth: usize,
    label: impl Into<String>,
    target: Selection,
    fold: Option<(Fold, bool)>,
) -> TreeRow {
    TreeRow {
        depth,
        label: label.into(),
        target,
        fold,
        note: String::new(),
        warn: false,
    }
}

fn tree_rows(p: &Prototype) -> Vec<TreeRow> {
    let mut out = vec![plain_row(0, "Kitchen", Selection::Kitchen, None)];
    for wall in [false, true] {
        let run: Vec<usize> = (0..p.cabs.len())
            .filter(|&i| is_wall(&p.cabs[i]) == wall)
            .collect();
        if run.is_empty() {
            continue;
        }
        out.push(TreeRow {
            note: run.len().to_string(),
            ..plain_row(1, run_name(wall), Selection::Run { wall }, None)
        });
        for i in run {
            let c = &p.cabs[i];
            let open = p.open_cabinets.contains(&i);
            out.push(TreeRow {
                note: inches(c.w),
                warn: warning(c).is_some(),
                ..plain_row(
                    2,
                    format!("{}  {}", i + 1, c.name),
                    Selection::Cabinet(i, Node::Cabinet),
                    Some((Fold::Cabinet(i), open)),
                )
            });
            if !open {
                continue;
            }
            let group = |out: &mut Vec<TreeRow>, title: &str, node, id| {
                let shown = (id == FRONT_GROUP) != p.toggled_groups.contains(&(i, id));
                out.push(plain_row(
                    3,
                    title,
                    Selection::Cabinet(i, node),
                    Some((Fold::Group(i, id), shown)),
                ));
                shown
            };
            if group(&mut out, "Front", Node::Front, FRONT_GROUP) {
                for (j, o) in c.openings.iter().enumerate() {
                    let target = Selection::Cabinet(i, Node::Opening(j));
                    out.push(plain_row(4, opening_label(o), target, None));
                }
            }
            if group(&mut out, "Box", Node::Box, BOX_GROUP) {
                for (k, part) in parts(c).iter().enumerate() {
                    let label = format!("{} ×{}", part.name, part.qty);
                    let target = Selection::Cabinet(i, Node::Part(k));
                    out.push(plain_row(4, label, target, None));
                }
            }
            if group(&mut out, "Hardware", Node::Hardware, HARDWARE_GROUP) {
                for (k, h) in hardware(c).iter().enumerate() {
                    let label = format!("{} ×{}", h.item, h.qty);
                    let target = Selection::Cabinet(i, Node::Item(k));
                    out.push(plain_row(4, label, target, None));
                }
            }
        }
    }
    out
}

fn tree_panel(ui: &mut Ui, p: &mut Prototype) {
    let rows = tree_rows(p);
    ScrollArea::vertical()
        .id_salt("tree")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for row in &rows {
                draw_tree_row(ui, row, p);
            }
            if p.cabs.is_empty() {
                ui.add_space(SPACE_2);
                ui.weak("Cabinets you add appear here, in run order.");
            }
        });
}

fn draw_tree_row(ui: &mut Ui, row: &TreeRow, p: &mut Prototype) {
    const HEIGHT: f32 = 22.0;
    const INDENT: f32 = 14.0;
    const ARROW: f32 = 14.0;

    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::click());
    let painter = ui.painter_at(rect);
    let v = ui.visuals().clone();
    let selected = p.sel == row.target;
    if selected {
        painter.rect(
            rect,
            CornerRadius::ZERO,
            v.selection.bg_fill,
            Stroke::new(1.0, v.selection.stroke.color),
            StrokeKind::Inside,
        );
        if p.reveal {
            resp.scroll_to_me(Some(Align::Center));
            p.reveal = false;
        }
    } else if resp.hovered() {
        painter.rect_filled(rect, CornerRadius::ZERO, grey(ui));
    }
    let x = rect.left() + row.depth as f32 * INDENT + SPACE_1;
    let y = rect.center().y;
    if let Some((_, open)) = row.fold {
        let points = if open {
            vec![
                pos2(x + 2.0, y - 3.0),
                pos2(x + 10.0, y - 3.0),
                pos2(x + 6.0, y + 3.0),
            ]
        } else {
            vec![
                pos2(x + 3.0, y - 5.0),
                pos2(x + 9.0, y),
                pos2(x + 3.0, y + 5.0),
            ]
        };
        painter.add(Shape::convex_polygon(
            points,
            v.weak_text_color(),
            Stroke::NONE,
        ));
    }
    painter.text(
        pos2(x + ARROW + 2.0, y),
        Align2::LEFT_CENTER,
        &row.label,
        FontId::proportional(13.0),
        v.text_color(),
    );
    let mut right = rect.right() - SPACE_2;
    if !row.note.is_empty() {
        let shown = painter.text(
            pos2(right, y),
            Align2::RIGHT_CENTER,
            &row.note,
            FontId::monospace(11.0),
            v.weak_text_color(),
        );
        right = shown.left() - SPACE_2;
    }
    if row.warn {
        painter.text(
            pos2(right, y),
            Align2::RIGHT_CENTER,
            "!",
            FontId::proportional(15.0),
            v.warn_fg_color,
        );
    }
    if !resp.clicked() {
        return;
    }
    let on_arrow = resp
        .interact_pointer_pos()
        .is_some_and(|pos| pos.x < x + ARROW);
    match row.fold {
        Some((Fold::Cabinet(i), _)) if on_arrow => {
            if !p.open_cabinets.remove(&i) {
                p.open_cabinets.insert(i);
            }
        }
        Some((Fold::Group(i, id), _)) if on_arrow => {
            if !p.toggled_groups.remove(&(i, id)) {
                p.toggled_groups.insert((i, id));
            }
        }
        _ => p.pending = Some(row.target),
    }
}

// ---- The inspector ----------------------------------------------------------------------------

struct AcrossField {
    label: &'static str,
    get: fn(&Cab) -> f32,
    set: fn(&mut Cab, f32),
}

/// Properties that reach across cabinets. Kept by hand: each one decides which cabinets it fits.
struct AcrossSection {
    title: &'static str,
    fits: fn(&Cab) -> bool,
    fields: &'static [AcrossField],
}

const ACROSS: [AcrossSection; 3] = [
    AcrossSection {
        title: "Toe kick",
        fits: |c| c.toe_h > 0.0,
        fields: &[
            AcrossField {
                label: "Height",
                get: |c| c.toe_h,
                set: |c, v| c.toe_h = v,
            },
            AcrossField {
                label: "Setback",
                get: |c| c.toe_s,
                set: |c, v| c.toe_s = v,
            },
        ],
    },
    AcrossSection {
        title: "Drawers",
        fits: |c| {
            c.openings
                .first()
                .is_some_and(|o| o.kind == Kind::Drawer && o.height.is_some())
        },
        fields: &[AcrossField {
            label: "Top drawer height",
            get: |c| c.openings.first().and_then(|o| o.height).unwrap_or(0.0),
            set: |c, v| {
                if let Some(o) = c.openings.first_mut() {
                    o.height = Some(v);
                }
            },
        }],
    },
    AcrossSection {
        title: "Wall cabinets",
        fits: |c| c.off_floor > 0.0,
        fields: &[AcrossField {
            label: "Off floor",
            get: |c| c.off_floor,
            set: |c, v| c.off_floor = v,
        }],
    },
];

fn across_field(
    ui: &mut Ui,
    section: &AcrossSection,
    field: &AcrossField,
    cabs: &mut [Cab],
    fitting: &[usize],
) {
    let id = Id::unique(("across", field.label));
    let values: Vec<f32> = fitting.iter().map(|&i| (field.get)(&cabs[i])).collect();
    let common = values
        .first()
        .copied()
        .filter(|v| values.iter().all(|x| x == v));
    let mut text = ui
        .data(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| common.map(inches).unwrap_or_default());
    let size = vec2(96.0, ui.spacing().interact_size.y);
    let r = ui.add_sized(
        size,
        TextEdit::singleline(&mut text)
            .id(id)
            .hint_text("Mixed")
            .font(TextStyle::Monospace)
            .desired_width(96.0),
    );
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text.clone()));
    }
    if r.lost_focus() {
        if let Some(v) = parse(&text).filter(|v| *v > 0.0) {
            for &i in fitting {
                if (section.fits)(&cabs[i]) {
                    (field.set)(&mut cabs[i], v);
                }
            }
        }
        ui.data_mut(|d| d.remove::<String>(id));
    }
}

fn across_inspector(ui: &mut Ui, p: &mut Prototype) {
    let scope = p.scope();
    ui.heading(p.title());
    let noun = if scope.len() == 1 {
        "cabinet"
    } else {
        "cabinets"
    };
    ui.weak(RichText::new(format!("{} {noun}", scope.len())).small());
    for section in &ACROSS {
        let fitting: Vec<usize> = scope
            .iter()
            .copied()
            .filter(|&i| (section.fits)(&p.cabs[i]))
            .collect();
        if fitting.is_empty() {
            continue;
        }
        ui.add_space(SPACE_2);
        ui.horizontal(|ui| {
            ui.label(section.title);
            let noun = if fitting.len() == 1 {
                "cabinet"
            } else {
                "cabinets"
            };
            ui.weak(RichText::new(format!("{} {noun}", fitting.len())).small());
        });
        egui::Grid::new(("across", section.title))
            .num_columns(2)
            .spacing([SPACE_2, SPACE_1])
            .show(ui, |ui| {
                for field in section.fields {
                    ui.label(field.label);
                    across_field(ui, section, field, &mut p.cabs, &fitting);
                    ui.end_row();
                }
            });
    }
}

fn box_fields(ui: &mut Ui, i: usize, c: &mut Cab) {
    egui::Grid::new(("box", i))
        .num_columns(2)
        .spacing([SPACE_2, SPACE_1])
        .show(ui, |ui| {
            ui.label("Type");
            ui.add_sized(vec2(96.0, 24.0), TextEdit::singleline(&mut c.ty));
            ui.end_row();
            ui.label("Off floor");
            length(ui, (i, "off", 0), &mut c.off_floor, 96.0);
            ui.end_row();
            if c.off_floor <= 0.0 || c.toe_h > 0.0 {
                ui.label("Toe height");
                length(ui, (i, "toe_h", 0), &mut c.toe_h, 96.0);
                ui.end_row();
                ui.label("Toe setback");
                length(ui, (i, "toe_s", 0), &mut c.toe_s, 96.0);
                ui.end_row();
            }
            ui.label("Top");
            top_combo(ui, i, c, 88.0);
            ui.end_row();
            ui.label("Shelves");
            ui.add(DragValue::new(&mut c.shelves).range(0..=20));
            ui.end_row();
        });
}

fn cabinet_inspector(ui: &mut Ui, p: &mut Prototype, i: usize) {
    let pos = positions(&p.cabs);
    let c = &mut p.cabs[i];
    ui.add(
        TextEdit::singleline(&mut c.name)
            .font(TextStyle::Heading)
            .desired_width(f32::INFINITY),
    );
    let run = run_name(is_wall(c));
    ui.weak(RichText::new(format!("{run}, {} from the left", inches(pos[i]))).small());
    warning_line(ui, c);
    ui.add_space(SPACE_2);
    size_fields(ui, i, c);
    ui.add_space(SPACE_2);
    ui.separator();
    ui.strong("Box");
    ui.add_space(SPACE_1);
    box_fields(ui, i, c);
    ui.add_space(SPACE_2);
    ui.separator();
    ui.strong("Front");
    ui.add_space(SPACE_1);
    front_rows(ui, i, c);
    ui.add_space(SPACE_3);
    if ui.button("Delete cabinet").clicked() {
        p.delete(i);
    }
}

/// The inspector for anything below a cabinet. Openings edit; parts and hardware read only.
fn node_inspector(ui: &mut Ui, p: &mut Prototype, i: usize, node: Node) {
    let c = &mut p.cabs[i];
    match node {
        Node::Cabinet => {}
        Node::Front => {
            ui.heading("Front");
            ui.add_space(SPACE_2);
            front_rows(ui, i, c);
        }
        Node::Box => {
            ui.heading("Box");
            ui.add_space(SPACE_2);
            box_fields(ui, i, c);
        }
        Node::Opening(j) => {
            if opening_inspector(ui, i, j, c) {
                p.pending = Some(Selection::Cabinet(i, Node::Front));
            }
        }
        Node::Part(k) => {
            let list = parts(c);
            if let Some(part) = list.get(k) {
                ui.heading(part.name);
                ui.add_space(SPACE_2);
                read_only(
                    ui,
                    ("part", i, k),
                    &[
                        ("Qty", part.qty.to_string()),
                        ("Size", format!("{} × {}", inches(part.a), inches(part.b))),
                        ("Band", part.band.to_owned()),
                        ("Grain", part.grain.to_owned()),
                    ],
                );
            }
        }
        Node::Hardware => {
            ui.heading("Hardware");
            ui.add_space(SPACE_2);
            egui::Grid::new(("hardware_node", i))
                .num_columns(3)
                .spacing([SPACE_3, SPACE_1])
                .show(ui, |ui| {
                    for h in hardware(c) {
                        ui.label(h.item);
                        ui.monospace(h.qty.to_string());
                        ui.monospace(h.detail);
                        ui.end_row();
                    }
                });
        }
        Node::Item(k) => {
            let list = hardware(c);
            if let Some(h) = list.get(k) {
                ui.heading(h.item);
                ui.add_space(SPACE_2);
                read_only(
                    ui,
                    ("item", i, k),
                    &[("Qty", h.qty.to_string()), ("Spec", h.detail.clone())],
                );
            }
        }
    }
}

// ---- The ribbon -------------------------------------------------------------------------------

impl Prototype {
    fn title(&self) -> String {
        match self.sel {
            Selection::Nothing | Selection::Kitchen => "Kitchen".to_owned(),
            Selection::Run { wall } => run_name(wall).to_owned(),
            Selection::Cabinet(i, _) => self.cabs[i].name.clone(),
        }
    }
}

fn ribbon(ui: &mut Ui, p: &mut Prototype) {
    let n = p.cabs.len();
    let listed = p.listed();
    let panels: u32 = listed
        .iter()
        .flat_map(|&i| parts(&p.cabs[i]))
        .map(|x| x.qty)
        .sum();
    let fittings: u32 = listed
        .iter()
        .flat_map(|&i| hardware(&p.cabs[i]))
        .map(|x| x.qty)
        .sum();
    let alert = match p.sel {
        Selection::Cabinet(i, _) => warning(&p.cabs[i]).map(str::to_owned),
        _ => {
            let count = listed
                .iter()
                .filter(|&&i| warning(&p.cabs[i]).is_some())
                .count();
            (count > 0).then(|| format!("{count} with a warning"))
        }
    };
    let title = p.title();
    let place = match p.sel {
        Selection::Cabinet(i, _) => format!("{} of {n}", i + 1),
        _ => format!("{} cabinets", listed.len()),
    };
    ui.horizontal(|ui| {
        if ui
            .add_enabled(n > 0, Button::new("‹").frame_when_inactive(false))
            .clicked()
        {
            p.step_selection(false);
        }
        ui.monospace(place);
        if ui
            .add_enabled(n > 0, Button::new("›").frame_when_inactive(false))
            .clicked()
        {
            p.step_selection(true);
        }
        ui.separator();
        ui.strong(title);
        if let Selection::Cabinet(i, _) = p.sel {
            let c = &p.cabs[i];
            ui.weak(RichText::new(size_text(c)).monospace());
            let x = positions(&p.cabs)[i];
            ui.weak(format!(
                "{}, {} from the left",
                run_name(is_wall(c)),
                inches(x)
            ));
        }
        ui.separator();
        ui.monospace(format!("{panels} panels"));
        ui.monospace(format!("{fittings} hardware"));
        if let Some(text) = alert {
            ui.separator();
            ui.colored_label(ui.visuals().warn_fg_color, text);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let button = theme::select(ui, Button::new("Panels and hardware"), p.drawer);
            if ui.add(button).clicked() {
                p.drawer = !p.drawer;
            }
        });
    });
}

// ---- The job view -----------------------------------------------------------------------------

impl OpenJob {
    pub(super) fn prototype_ui(&mut self, ui: &mut Ui, store: &mut Store) -> bool {
        let mut open = true;
        self.job_view(ui, store, &mut open);
        self.proto.drive_shots(ui);
        self.shortcuts(ui, store);
        open
    }

    fn job_view(&mut self, ui: &mut Ui, store: &mut Store, open: &mut bool) {
        if ui.memory(|m| m.focused().is_none())
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            self.proto.pending = Some(Selection::Nothing);
        }
        let frame = bar(ui);
        egui::Panel::bottom("ribbon")
            .frame(frame)
            .show(ui, |ui| ribbon(ui, &mut self.proto));

        let frame = chrome(ui, SPACE_3);
        egui::Panel::left("job_left")
            .frame(frame)
            .resizable(true)
            .default_size(340.0)
            .size_range(300.0..=560.0)
            .show(ui, |ui| {
                back(ui, open);
                ui.add_space(SPACE_1);
                egui::Panel::top("job_tree")
                    .frame(Frame::new())
                    .resizable(true)
                    .default_size(330.0)
                    .size_range(120.0..=560.0)
                    .show(ui, |ui| tree_panel(ui, &mut self.proto));
                let frame = Frame::new().inner_margin(Margin {
                    left: 0,
                    right: 0,
                    top: SPACE_2 as i8,
                    bottom: 0,
                });
                egui::CentralPanel::default()
                    .frame(frame)
                    .show(ui, |ui| self.inspector(ui, store));
            });

        let p = &mut self.proto;
        if p.drawer {
            let frame = chrome(ui, SPACE_3);
            egui::Panel::bottom("job_lists")
                .frame(frame)
                .resizable(true)
                .default_size(300.0)
                .size_range(140.0..=560.0)
                .show(ui, |ui| {
                    let scope = p.listed();
                    ui.strong(match p.sel {
                        Selection::Nothing | Selection::Kitchen => "Whole job".to_owned(),
                        _ => p.title(),
                    });
                    ui.add_space(SPACE_1);
                    let frame = Frame::new().inner_margin(Margin {
                        left: SPACE_3 as i8,
                        right: 0,
                        top: 0,
                        bottom: 0,
                    });
                    egui::Panel::right("job_hardware")
                        .frame(frame)
                        .resizable(false)
                        .exact_size(424.0)
                        .show(ui, |ui| hardware_table(ui, &p.cabs, &scope));
                    egui::CentralPanel::default()
                        .frame(Frame::new())
                        .show(ui, |ui| panels_table(ui, &p.cabs, &scope));
                });
        }
        let frame = paper(ui);
        egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            let focus = match p.sel {
                Selection::Cabinet(_, Node::Opening(j)) => Some(j),
                _ => None,
            };
            let prompt = "Pick a template to add your first cabinet";
            let hit = scene(ui, &p.cabs, &p.scope(), focus, prompt);
            p.pick(&hit);
        });
        self.proto.apply_pending();
    }

    fn inspector(&mut self, ui: &mut Ui, store: &mut Store) {
        ScrollArea::vertical()
            .id_salt("inspector")
            .auto_shrink([false, false])
            .show(ui, |ui| match self.proto.sel {
                Selection::Nothing => self.job_inspector(ui, store),
                Selection::Kitchen | Selection::Run { .. } => {
                    across_inspector(ui, &mut self.proto);
                }
                Selection::Cabinet(i, Node::Cabinet) => {
                    cabinet_inspector(ui, &mut self.proto, i);
                }
                Selection::Cabinet(i, node) => node_inspector(ui, &mut self.proto, i, node),
            });
    }

    /// With nothing selected: the job and adding cabinets, one after another.
    fn job_inspector(&mut self, ui: &mut Ui, store: &mut Store) {
        ui.horizontal(|ui| {
            let width = ui.available_width() - 124.0;
            self.name_field(ui, store, width);
            self.status_combo(ui, store, 96.0);
        });
        ui.add_space(SPACE_2);
        ui.strong("Add a cabinet");
        ui.add_space(SPACE_1);
        ui.horizontal_wrapped(|ui| {
            for t in templates() {
                if tile(ui, &t, vec2(94.0, 84.0)) {
                    self.proto.add(t);
                }
            }
        });
    }

    fn name_field(&mut self, ui: &mut Ui, store: &mut Store, width: f32) {
        let field = ui.add(TextEdit::singleline(&mut self.name).desired_width(width));
        if field.lost_focus() {
            let name = self.name.clone();
            self.run(store, "job.set", json!({ "name": name }));
        }
    }

    fn status_combo(&mut self, ui: &mut Ui, store: &mut Store, width: f32) {
        let current = self.job().status;
        let mut picked = current;
        ComboBox::from_id_salt("prototype_status")
            .width(width)
            .selected_text(current.label())
            .show_ui(ui, |ui| {
                for status in Status::ALL {
                    ui.selectable_value(&mut picked, status, status.label());
                }
            });
        if picked != current {
            self.run(store, "job.set", json!({ "status": picked.key() }));
        }
    }
}
