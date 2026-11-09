//! PROTOTYPE, throwaway. A real wgpu 3D view in the job view, built to settle how it looks and moves.
//!
//! Each variant is a preset of look, camera and edit behaviour. ←/→ or the floating bar switches variants, and Mix swaps any one axis.
//! `PROTOTYPE_3D=A|B|C` picks the variant at launch.

use std::f32::consts::PI;
use std::sync::OnceLock;

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Id, Key, Layout,
    Modifiers, Order, PointerButton, Pos2, Rect, RichText, Sense, Stroke, Ui, UiBuilder, pos2,
    vec2,
};
use eframe::egui_wgpu;
use eframe::wgpu;
use eframe::wgpu::util::DeviceExt as _;
use glam::{Mat4, Quat, Vec3};

use super::{
    Cab, Front, Hit, MM, Node, Selection, T, Top, extent, fronts, parts, positions, size_text,
    warning,
};
use crate::theme;

pub const DEPTH_BITS: u8 = 32;
pub const SAMPLES: u16 = 4;

/// Handed over at startup, so the job view needs no path to `Frame`.
pub static RENDER_STATE: OnceLock<egui_wgpu::RenderState> = OnceLock::new();

const FOV: f32 = 30.0 * PI / 180.0;
const LONG_LENS: f32 = 2.0 * PI / 180.0;
const ROOM_MARGIN: f32 = 14.0;
const FLOOR_DEPTH: f32 = 48.0;
const INSTANCE_FLOATS: usize = 15;

// ---- The axes the prototype compares ----------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Look {
    Drawing,
    Plywood,
    Focus,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Scheme {
    Cad,
    Turntable,
    Trackpad,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Follow {
    Stay,
    Kitchen,
    Selection,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Edits {
    Snap,
    Glide,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum View {
    Home,
    Front,
    Top,
    Left,
    Right,
}

struct Variant {
    key: &'static str,
    name: &'static str,
    blurb: &'static str,
    look: Look,
    camera: Scheme,
    follow: Follow,
    edits: Edits,
    pulls: bool,
    numbers: bool,
    line: f32,
}

const VARIANTS: [Variant; 3] = [
    Variant {
        key: "A",
        name: "Shop drawing",
        blurb: "Ink on paper. Orbits what's under the cursor. Preset views. The camera stays put.",
        look: Look::Drawing,
        camera: Scheme::Cad,
        follow: Follow::Stay,
        edits: Edits::Snap,
        pulls: false,
        numbers: true,
        line: 1.0,
    },
    Variant {
        key: "B",
        name: "Plywood model",
        blurb: "Birch boxes and painted fronts. Turntable that can't go behind the wall. Keeps the kitchen framed.",
        look: Look::Plywood,
        camera: Scheme::Turntable,
        follow: Follow::Kitchen,
        edits: Edits::Glide,
        pulls: true,
        numbers: false,
        line: 0.5,
    },
    Variant {
        key: "C",
        name: "Focus",
        blurb: "Selecting isolates. The camera goes to it and the fronts turn to glass.",
        look: Look::Focus,
        camera: Scheme::Trackpad,
        follow: Follow::Selection,
        edits: Edits::Glide,
        pulls: false,
        numbers: false,
        line: 0.75,
    },
];

// ---- The camera ------------------------------------------------------------------------------

/// `size` is the height of world visible at the target. The lens can then change without the picture changing size.
#[derive(Clone, Copy, Debug)]
struct Cam {
    target: Vec3,
    yaw: f32,
    pitch: f32,
    size: f32,
    fov: f32,
}

impl Cam {
    fn back(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        Vec3::new(cp * sy, sp, cp * cy)
    }

    fn right(&self) -> Vec3 {
        Vec3::new(self.yaw.cos(), 0.0, -self.yaw.sin())
    }

    fn up(&self) -> Vec3 {
        self.back().cross(self.right())
    }

    fn dist(&self) -> f32 {
        self.size / (2.0 * (self.fov * 0.5).tan())
    }

    fn eye(&self) -> Vec3 {
        self.target + self.back() * self.dist()
    }

    fn view_proj(&self, aspect: f32, near: f32, far: f32) -> Mat4 {
        glam::camera::rh::proj::directx::perspective(self.fov, aspect, near, far)
            * glam::camera::rh::view::look_at_mat4(self.eye(), self.target, Vec3::Y)
    }

    fn lerp(a: &Cam, b: &Cam, t: f32) -> Cam {
        let mut dyaw = (b.yaw - a.yaw) % (2.0 * PI);
        if dyaw > PI {
            dyaw -= 2.0 * PI;
        } else if dyaw < -PI {
            dyaw += 2.0 * PI;
        }
        Cam {
            target: a.target.lerp(b.target, t),
            yaw: a.yaw + dyaw * t,
            pitch: a.pitch + (b.pitch - a.pitch) * t,
            size: (a.size.ln() + (b.size.ln() - a.size.ln()) * t).exp(),
            fov: a.fov + (b.fov - a.fov) * t,
        }
    }
}

struct Tween {
    from: Cam,
    to: Cam,
    t: f32,
}

type Bounds = (Vec3, Vec3);

fn corners((min, max): Bounds) -> [Vec3; 8] {
    std::array::from_fn(|i| {
        Vec3::new(
            if i & 1 == 0 { min.x } else { max.x },
            if i & 2 == 0 { min.y } else { max.y },
            if i & 4 == 0 { min.z } else { max.z },
        )
    })
}

/// Aims at the centre of `bounds` and finds the size that keeps every corner in frame, nearer corners looming larger.
fn fit(cam: Cam, bounds: Bounds, aspect: f32, pad: f32) -> Cam {
    let centre = (bounds.0 + bounds.1) * 0.5;
    let rel = corners(bounds).map(|c| {
        let c = c - centre;
        (c.dot(cam.right()), c.dot(cam.up()), c.dot(cam.back()))
    });
    let half_tan = (cam.fov * 0.5).tan();
    let mut size = (bounds.1 - bounds.0).length().max(1.0) * 2.0;
    for _ in 0..12 {
        let d = size / (2.0 * half_tan);
        size = rel.iter().fold(1.0_f32, |need, (x, y, z)| {
            let scale = d / (d - z).max(d * 0.05);
            need.max(y.abs() * 2.0 * scale)
                .max(x.abs() * 2.0 * scale / aspect)
        }) * pad;
    }
    Cam {
        target: centre,
        size,
        ..cam
    }
}

fn clip_range(cam: &Cam, bounds: Bounds) -> (f32, f32) {
    let eye = cam.eye();
    let forward = -cam.back();
    let (near, far) = corners(bounds)
        .iter()
        .map(|c| (*c - eye).dot(forward))
        .fold((f32::MAX, f32::MIN), |(a, b), d| (a.min(d), b.max(d)));
    let near = (near - 24.0).max(cam.dist() * 0.01).max(0.5);
    (near, (far + 24.0).max(near + 10.0))
}

fn ray(vp: Mat4, rect: Rect, pos: Pos2) -> Option<(Vec3, Vec3)> {
    let inverse = vp.try_inverse()?;
    let x = (pos.x - rect.min.x) / rect.width() * 2.0 - 1.0;
    let y = 1.0 - (pos.y - rect.min.y) / rect.height() * 2.0;
    let near = inverse.project_point3(Vec3::new(x, y, 0.0));
    let far = inverse.project_point3(Vec3::new(x, y, 1.0));
    Some((near, (far - near).normalize_or_zero()))
}

fn slab(origin: Vec3, dir: Vec3, (min, max): Bounds) -> Option<f32> {
    let inv = dir.recip();
    let a = (min - origin) * inv;
    let b = (max - origin) * inv;
    let near = a.min(b).max_element();
    let far = a.max(b).min_element();
    (far >= near.max(0.0)).then_some(near.max(0.0))
}

fn union(boxes: impl Iterator<Item = Bounds>) -> Option<Bounds> {
    boxes.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

fn room_size(cabs: &[Cab]) -> [f32; 2] {
    let pos = positions(cabs);
    let tallest = cabs.iter().map(|c| c.off_floor + c.h).fold(96.0, f32::max);
    [extent(cabs, &pos), tallest + 6.0]
}

fn room_bounds([len, height]: [f32; 2]) -> Bounds {
    (
        Vec3::new(-ROOM_MARGIN, -1.0, -1.0),
        Vec3::new(len + ROOM_MARGIN, height, FLOOR_DEPTH),
    )
}

fn cabinet_bounds(c: &Cab, x: f32) -> Bounds {
    (
        Vec3::new(x, c.off_floor, 0.0),
        Vec3::new(x + c.w, c.off_floor + c.h, c.d + T),
    )
}

// ---- Colours ----------------------------------------------------------------------------------

type Rgba = [f32; 4];

fn rgba(c: Color32) -> Rgba {
    [
        f32::from(c.r()) / 255.0,
        f32::from(c.g()) / 255.0,
        f32::from(c.b()) / 255.0,
        1.0,
    ]
}

fn hex(v: u32) -> Rgba {
    rgba(Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn with_alpha(mut c: Rgba, a: f32) -> Rgba {
    c[3] = a;
    c
}

const BLACK: Rgba = [0.0, 0.0, 0.0, 1.0];
const CLEAR: Rgba = [0.0, 0.0, 0.0, 0.0];

struct Pal {
    dark: bool,
    ink: Rgba,
    paper: Rgba,
    ground: Rgba,
    panel: Rgba,
    shade: Rgba,
    border: Rgba,
    muted: Rgba,
    accent: Rgba,
    strong: Rgba,
    weak: Rgba,
}

impl Pal {
    fn of(ui: &Ui) -> Self {
        let v = ui.visuals();
        let drawing = theme::drawing(ui);
        Self {
            dark: v.dark_mode,
            ink: rgba(drawing.ink),
            paper: rgba(v.extreme_bg_color),
            ground: rgba(v.extreme_bg_color),
            panel: rgba(v.panel_fill),
            shade: rgba(v.widgets.inactive.weak_bg_fill),
            border: rgba(v.widgets.noninteractive.bg_stroke.color),
            muted: rgba(v.weak_text_color()),
            accent: rgba(drawing.accent),
            strong: rgba(v.selection.stroke.color),
            weak: rgba(v.selection.bg_fill),
        }
    }
}

#[derive(Clone, Copy)]
enum Piece {
    Carcass(&'static str),
    Front(usize, &'static str),
    Pull,
}

struct Mark<'a> {
    selected: bool,
    /// The selection is this one cabinet.
    lone: bool,
    hover: bool,
    /// Something else is selected.
    dim: bool,
    row: Option<usize>,
    part: Option<&'a str>,
}

impl Mark<'_> {
    fn focused(&self, piece: Piece) -> bool {
        match piece {
            Piece::Front(row, name) => self.row == Some(row) || self.part == Some(name),
            Piece::Carcass(name) => self.part == Some(name),
            Piece::Pull => false,
        }
    }

    fn narrowed(&self) -> bool {
        self.row.is_some() || self.part.is_some()
    }

    /// A part deep in the box is selected, so the fronts stop hiding it.
    fn see_inside(&self) -> bool {
        self.part
            .is_some_and(|p| p != "Door" && p != "Drawer front")
    }
}

impl Look {
    fn shade(self) -> f32 {
        match self {
            Look::Drawing => 0.3,
            Look::Plywood => 1.0,
            Look::Focus => 0.75,
        }
    }

    fn background(self, pal: &Pal) -> Rgba {
        match self {
            Look::Plywood if !pal.dark => hex(0xf4f1ec),
            Look::Plywood => hex(0x1d1b19),
            _ => pal.ground,
        }
    }

    /// Wall face, floor face, the room's edge and how strong the floor's 12" grid is.
    fn room(self, pal: &Pal) -> (Rgba, Rgba, Rgba, f32) {
        match self {
            Look::Drawing => (pal.panel, pal.shade, pal.border, 1.0),
            Look::Plywood if !pal.dark => (hex(0xebe6dd), hex(0xc9bdac), CLEAR, 0.0),
            Look::Plywood => (hex(0x2b2825), hex(0x24211e), CLEAR, 0.0),
            Look::Focus => (pal.panel, pal.panel, CLEAR, 0.0),
        }
    }

    fn paint(self, pal: &Pal, piece: Piece, m: &Mark) -> (Rgba, Rgba) {
        let is_front = matches!(piece, Piece::Front(..));
        let is_pull = matches!(piece, Piece::Pull);
        let focused = m.focused(piece);
        let (mut face, mut edge) = match self {
            Look::Drawing => {
                let face = if focused || (m.selected && !m.narrowed()) {
                    pal.accent
                } else if m.selected {
                    pal.weak
                } else {
                    pal.paper
                };
                (face, if m.selected { pal.strong } else { pal.ink })
            }
            Look::Plywood => {
                let base = if is_pull {
                    if pal.dark {
                        hex(0x8f959b)
                    } else {
                        hex(0x9aa1a8)
                    }
                } else if is_front {
                    if pal.dark {
                        hex(0xc9c4b6)
                    } else {
                        hex(0xf2eee4)
                    }
                } else {
                    hex(0xdcc39a)
                };
                let amount = match (focused, m.selected, m.narrowed(), is_front) {
                    (true, ..) => 0.95,
                    (_, true, false, true) => 0.6,
                    (_, true, ..) => 0.3,
                    _ => 0.0,
                };
                let face = mix(base, pal.accent, amount);
                let edge = if m.selected {
                    pal.strong
                } else {
                    with_alpha(mix(face, BLACK, 0.5), 0.8)
                };
                (face, edge)
            }
            Look::Focus => {
                let clay = if pal.dark {
                    hex(0x4a4a4c)
                } else {
                    hex(0xe2e1dd)
                };
                if m.dim {
                    (
                        mix(pal.ground, clay, 0.45),
                        mix(pal.ground, pal.border, 0.7),
                    )
                } else if focused {
                    (pal.accent, pal.strong)
                } else if m.selected && m.lone && (is_front || is_pull) {
                    (with_alpha(pal.accent, 0.16), pal.strong)
                } else if m.selected && is_front {
                    (mix(clay, pal.accent, 0.75), pal.strong)
                } else if m.selected {
                    (clay, pal.ink)
                } else {
                    (clay, pal.muted)
                }
            }
        };
        if m.see_inside() && (is_front || is_pull) && !focused {
            face = with_alpha(face, 0.14);
            edge = with_alpha(edge, 0.5);
        }
        if m.hover && !m.selected {
            edge = pal.strong;
        }
        (face, edge)
    }
}

// ---- Turning the stub cabinets into boxes -----------------------------------------------------

struct Inst {
    min: Vec3,
    size: Vec3,
    face: Rgba,
    edge: Rgba,
    grid: f32,
    /// Lies flat on the room, drawn before anything else that blends.
    shadow: bool,
}

fn pull_spacing(f: &Front) -> f32 {
    if f.door {
        return 128.0 * MM;
    }
    [128.0_f32, 160.0, 192.0, 256.0, 320.0]
        .into_iter()
        .rfind(|s| s * MM <= f.w / 3.0)
        .unwrap_or(128.0)
        * MM
}

fn cabinet(out: &mut Vec<Inst>, c: &Cab, x: f32, look: Look, pal: &Pal, m: &Mark, pulls: bool) {
    let origin = Vec3::new(x, c.off_floor, 0.0);
    let (w, h, d, k, s) = (c.w, c.h, c.d, c.toe_h, c.toe_s);
    let mut add = |min: [f32; 3], max: [f32; 3], piece: Piece| {
        let (min, max) = (Vec3::from(min), Vec3::from(max));
        if (max - min).min_element() <= 0.001 {
            return;
        }
        let (face, edge) = look.paint(pal, piece, m);
        out.push(Inst {
            min: origin + min,
            size: max - min,
            face,
            edge,
            grid: 0.0,
            shadow: false,
        });
    };

    add([0.0, k, 0.0], [w, h, T], Piece::Carcass("Back"));
    for sx in [0.0, w - T] {
        add([sx, 0.0, T], [sx + T, k, d - s], Piece::Carcass("Side"));
        add([sx, k, T], [sx + T, h, d], Piece::Carcass("Side"));
    }
    add([T, k, T], [w - T, k + T, d], Piece::Carcass("Bottom"));
    match c.top {
        Top::Stretchers => {
            add(
                [T, h - T, d - 4.0],
                [w - T, h, d],
                Piece::Carcass("Front stretcher"),
            );
            add(
                [T, h - T, T],
                [w - T, h, T + 4.0],
                Piece::Carcass("Rear stretcher"),
            );
        }
        Top::Full => add([T, h - T, T], [w - T, h, d], Piece::Carcass("Top")),
    }
    add(
        [T, 0.0, d - s - T],
        [w - T, k, d - s],
        Piece::Carcass("Toe kick"),
    );

    let (low, high, n) = (k + T, h - T, c.shelves as f32);
    let gap = (high - low - n * T) / (n + 1.0);
    for i in 0..c.shelves {
        let y = low + gap * (i as f32 + 1.0) + T * i as f32;
        add(
            [T + 1.0 / 32.0, y, T],
            [w - T - 1.0 / 32.0, y + T, d - 0.5],
            Piece::Carcass("Shelf"),
        );
    }

    let face_z = d + T;
    let (bar, standoff, overhang) = (0.4, 1.25, 0.75);
    for f in fronts(c) {
        let name = if f.door { "Door" } else { "Drawer front" };
        add(
            [f.x, f.y, d],
            [f.x + f.w, f.y + f.h, face_z],
            Piece::Front(f.row, name),
        );
        if !pulls {
            continue;
        }
        let half = pull_spacing(&f) / 2.0;
        let (px, py) = if f.door {
            let px = if f.side > 0.0 {
                f.x + f.w - 1.5
            } else {
                f.x + 1.5
            };
            let low = f.y + 6.0;
            let high = f.y + f.h - 6.0;
            let py = if c.off_floor > 0.0 {
                low
            } else if c.h > 60.0 {
                36.0_f32.clamp(low.min(high), high.max(low))
            } else {
                high
            };
            (px, py)
        } else {
            (f.x + f.w / 2.0, f.y + f.h / 2.0)
        };
        let run = half + overhang;
        let (holes, bar_min, bar_max) = if f.door {
            (
                [(px, py - half), (px, py + half)],
                [px - bar / 2.0, py - run],
                [px + bar / 2.0, py + run],
            )
        } else {
            (
                [(px - half, py), (px + half, py)],
                [px - run, py - bar / 2.0],
                [px + run, py + bar / 2.0],
            )
        };
        add(
            [bar_min[0], bar_min[1], face_z + standoff - bar],
            [bar_max[0], bar_max[1], face_z + standoff],
            Piece::Pull,
        );
        for (hx, hy) in holes {
            let post = bar * 0.4;
            add(
                [hx - post, hy - post, face_z],
                [hx + post, hy + post, face_z + standoff - bar],
                Piece::Pull,
            );
        }
    }
}

/// Soft stacked rectangles standing in for contact shadows, one per group of cabinets standing side by side so joints never double up.
fn contact_shadows(out: &mut Vec<Inst>, shown: &[Cab], anim: &[[f32; 6]], dark: bool) {
    let colour = with_alpha(BLACK, if dark { 0.16 } else { 0.07 });
    for wall in [false, true] {
        let mut row: Vec<(f32, &Cab)> = shown
            .iter()
            .zip(anim)
            .filter(|(c, _)| (c.off_floor > 0.0) == wall)
            .map(|(c, a)| (a[0], c))
            .collect();
        row.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut i = 0;
        while i < row.len() {
            let (x0, first) = row[i];
            let (mut x1, mut depth, mut low, mut top) = (
                x0 + first.w,
                first.d,
                first.off_floor,
                first.off_floor + first.h,
            );
            i += 1;
            while i < row.len() && (row[i].0 - x1).abs() < 0.5 {
                let (x, c) = row[i];
                x1 = x + c.w;
                depth = depth.max(c.d);
                low = low.min(c.off_floor);
                top = top.max(c.off_floor + c.h);
                i += 1;
            }
            for step in 1..=5 {
                let e = step as f32 * 0.9;
                let (min, size) = if wall {
                    (
                        Vec3::new(x0 - e * 0.4, low - e * 1.6, 0.01),
                        Vec3::new(x1 - x0 + e * 0.8, top - low, 0.01),
                    )
                } else {
                    (
                        Vec3::new(x0 - e * 0.5, 0.01, 0.0),
                        Vec3::new(x1 - x0 + e, 0.01, depth + T + e),
                    )
                };
                out.push(Inst {
                    min,
                    size,
                    face: colour,
                    edge: CLEAR,
                    grid: 0.0,
                    shadow: true,
                });
            }
        }
    }
}

// ---- wgpu -------------------------------------------------------------------------------------

struct Gpu {
    faces: wgpu::RenderPipeline,
    ghosts: wgpu::RenderPipeline,
    edges: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    bind: wgpu::BindGroup,
    cube: wgpu::Buffer,
    cube_indices: wgpu::Buffer,
    lines: wgpu::Buffer,
    instances: wgpu::Buffer,
    capacity: u64,
}

fn cube_geometry() -> (Vec<f32>, Vec<u16>, Vec<f32>) {
    let mut verts = Vec::new();
    let mut indices = Vec::new();
    for n in [
        Vec3::X,
        Vec3::NEG_X,
        Vec3::Y,
        Vec3::NEG_Y,
        Vec3::Z,
        Vec3::NEG_Z,
    ] {
        let u = n.any_orthonormal_vector();
        let v = n.cross(u);
        let centre = Vec3::splat(0.5) + n * 0.5;
        let first = (verts.len() / 6) as u16;
        for (a, b) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
            let p = centre + u * a + v * b;
            verts.extend(p.to_array());
            verts.extend(n.to_array());
        }
        indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
    }
    let corner = |i: u8| {
        [
            f32::from(i & 1),
            f32::from((i >> 1) & 1),
            f32::from((i >> 2) & 1),
        ]
    };
    let mut lines = Vec::new();
    for a in 0..8u8 {
        for bit in [1u8, 2, 4] {
            if a & bit != 0 {
                continue;
            }
            for (along, side) in [
                (0.0, -1.0),
                (1.0, -1.0),
                (1.0, 1.0),
                (0.0, -1.0),
                (1.0, 1.0),
                (0.0, 1.0),
            ] {
                lines.extend(corner(a));
                lines.extend(corner(a | bit));
                lines.extend([along, side]);
            }
        }
    }
    (verts, indices, lines)
}

impl Gpu {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("proto3d"),
            source: wgpu::ShaderSource::Wgsl(include_str!("view3d.wgsl").into()),
        });
        let layout_bind = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("proto3d"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("proto3d"),
            bind_group_layouts: &[Some(&layout_bind)],
            immediate_size: 0,
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("proto3d uniforms"),
            size: 80,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("proto3d"),
            layout: &layout_bind,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            }],
        });

        let instance_attrs = wgpu::vertex_attr_array![2 => Float32x3, 3 => Float32x3, 4 => Float32x4, 5 => Float32x4, 6 => Float32];
        let instance_layout = wgpu::VertexBufferLayout {
            array_stride: (INSTANCE_FLOATS * 4) as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &instance_attrs,
        };
        let cube_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];
        let cube_layout = wgpu::VertexBufferLayout {
            array_stride: 24,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &cube_attrs,
        };
        let line_attrs =
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 7 => Float32, 8 => Float32];
        let line_layout = wgpu::VertexBufferLayout {
            array_stride: 32,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &line_attrs,
        };

        let pipeline = |label: &str,
                        vs: &str,
                        fs: &str,
                        vertex: &wgpu::VertexBufferLayout,
                        blend: wgpu::BlendState,
                        write: bool,
                        bias: wgpu::DepthBiasState,
                        cull: Option<wgpu::Face>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(vs),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[Some(vertex.clone()), Some(instance_layout.clone())],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: cull,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(write),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: wgpu::StencilState::default(),
                    bias,
                }),
                multisample: wgpu::MultisampleState {
                    count: u32::from(SAMPLES),
                    mask: !0,
                    alpha_to_coverage_enabled: false,
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fs),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let pushed = wgpu::DepthBiasState {
            constant: 4,
            slope_scale: 2.0,
            clamp: 0.0,
        };
        let faces = pipeline(
            "proto3d faces",
            "vs_face",
            "fs_face",
            &cube_layout,
            wgpu::BlendState::REPLACE,
            true,
            pushed,
            None,
        );
        let ghosts = pipeline(
            "proto3d ghosts",
            "vs_face",
            "fs_face",
            &cube_layout,
            wgpu::BlendState::ALPHA_BLENDING,
            false,
            wgpu::DepthBiasState::default(),
            Some(wgpu::Face::Back),
        );
        let edges = pipeline(
            "proto3d edges",
            "vs_edge",
            "fs_edge",
            &line_layout,
            wgpu::BlendState::ALPHA_BLENDING,
            false,
            wgpu::DepthBiasState::default(),
            None,
        );

        let (cube_verts, indices, line_verts) = cube_geometry();
        let vertex_buffer = |label, contents: &[u8]| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage: wgpu::BufferUsages::VERTEX,
            })
        };
        let cube = vertex_buffer("proto3d cube", bytemuck::cast_slice(&cube_verts));
        let lines = vertex_buffer("proto3d lines", bytemuck::cast_slice(&line_verts));
        let cube_indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("proto3d indices"),
            contents: bytemuck::cast_slice(&indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        let capacity = 4096;
        let instances = Self::instance_buffer(device, capacity);
        Self {
            faces,
            ghosts,
            edges,
            uniforms,
            bind,
            cube,
            cube_indices,
            lines,
            instances,
            capacity,
        }
    }

    fn instance_buffer(device: &wgpu::Device, size: u64) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("proto3d instances"),
            size,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }
}

struct Draw {
    uniforms: [f32; 20],
    instances: Vec<f32>,
    opaque: u32,
    blended: u32,
}

impl egui_wgpu::CallbackTrait for Draw {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &egui_wgpu::ScreenDescriptor,
        _encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(gpu) = resources.get_mut::<Gpu>() else {
            return Vec::new();
        };
        queue.write_buffer(&gpu.uniforms, 0, bytemuck::cast_slice(&self.uniforms));
        let bytes: &[u8] = bytemuck::cast_slice(&self.instances);
        if bytes.len() as u64 > gpu.capacity {
            gpu.capacity = (bytes.len() as u64).next_power_of_two();
            gpu.instances = Gpu::instance_buffer(device, gpu.capacity);
        }
        queue.write_buffer(&gpu.instances, 0, bytes);
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        let Some(gpu) = resources.get::<Gpu>() else {
            return;
        };
        let draw = |pass: &mut wgpu::RenderPass<'static>,
                    faces: &wgpu::RenderPipeline,
                    range: std::ops::Range<u32>| {
            pass.set_pipeline(faces);
            pass.set_vertex_buffer(0, gpu.cube.slice(..));
            pass.set_index_buffer(gpu.cube_indices.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..36, 0, range.clone());
            pass.set_pipeline(&gpu.edges);
            pass.set_vertex_buffer(0, gpu.lines.slice(..));
            pass.draw(0..72, range);
        };
        pass.set_bind_group(0, &gpu.bind, &[]);
        pass.set_vertex_buffer(1, gpu.instances.slice(..));
        draw(pass, &gpu.faces, 0..self.opaque);
        draw(pass, &gpu.ghosts, self.opaque..self.opaque + self.blended);
    }
}

// ---- The view ---------------------------------------------------------------------------------

enum GpuState {
    Pending,
    Ready,
    Failed(String),
}

pub struct View3d {
    variant: usize,
    look: Look,
    camera: Scheme,
    follow: Follow,
    edits: Edits,
    pub pulls: bool,
    numbers: bool,
    /// Edge width in points.
    line: f32,
    mix: bool,
    cam: Cam,
    tween: Option<Tween>,
    fov_goal: f32,
    framed: bool,
    /// The camera follows on its own until the user moves it.
    auto: bool,
    pivot: Option<Vec3>,
    last_goal: Option<[i32; 6]>,
    last_scope: Vec<usize>,
    anim: Vec<[f32; 6]>,
    room: [f32; 2],
    gpu: GpuState,
    pub request: Option<View>,
    action: String,
}

impl Default for View3d {
    fn default() -> Self {
        let variant = match std::env::var("PROTOTYPE_3D").as_deref() {
            Ok("B") => 1,
            Ok("C") => 2,
            _ => 0,
        };
        let mut view = Self {
            variant,
            look: Look::Drawing,
            camera: Scheme::Cad,
            follow: Follow::Stay,
            edits: Edits::Snap,
            pulls: false,
            numbers: true,
            line: 1.0,
            mix: false,
            cam: Cam {
                target: Vec3::ZERO,
                yaw: 0.0,
                pitch: 0.0,
                size: 100.0,
                fov: FOV,
            },
            tween: None,
            fov_goal: FOV,
            framed: false,
            auto: true,
            pivot: None,
            last_goal: None,
            last_scope: Vec::new(),
            anim: Vec::new(),
            room: [96.0, 102.0],
            gpu: GpuState::Pending,
            request: None,
            action: "opened".to_owned(),
        };
        view.apply_variant(variant);
        view
    }
}

fn pose(view: View) -> (f32, f32, f32) {
    let deg = |d: f32| d * PI / 180.0;
    match view {
        View::Home => (deg(28.0), deg(16.0), FOV),
        View::Front => (0.0, 0.0, LONG_LENS),
        View::Top => (0.0, deg(89.5), LONG_LENS),
        View::Left => (deg(-90.0), 0.0, LONG_LENS),
        View::Right => (deg(90.0), 0.0, LONG_LENS),
    }
}

impl View3d {
    pub fn apply_variant(&mut self, variant: usize) {
        let v = &VARIANTS[variant];
        self.variant = variant;
        self.look = v.look;
        self.camera = v.camera;
        self.follow = v.follow;
        self.edits = v.edits;
        self.pulls = v.pulls;
        self.numbers = v.numbers;
        self.line = v.line;
        self.framed = false;
        self.tween = None;
        self.last_goal = None;
        self.auto = true;
        self.fov_goal = FOV;
        self.action = format!("variant {}", v.key);
        println!(
            "[prototype 3d] variant {} {}: look {:?}, camera {:?}, follow {:?}, edits {:?}, pulls {}, numbers {}, line {}pt",
            v.key, v.name, v.look, v.camera, v.follow, v.edits, v.pulls, v.numbers, v.line
        );
    }

    /// Keeps the other cabinets' animation when one is deleted, so the run closes its gap.
    pub fn removed(&mut self, i: usize) {
        if i < self.anim.len() {
            self.anim.remove(i);
        }
    }

    fn install(&mut self) {
        let Some(rs) = RENDER_STATE.get() else {
            self.gpu = GpuState::Failed("wgpu is not running".to_owned());
            return;
        };
        let scope = rs.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let gpu = Gpu::new(&rs.device, rs.target_format);
        self.gpu = match pollster::block_on(scope.pop()) {
            Some(error) => GpuState::Failed(error.to_string()),
            None => {
                rs.renderer.write().callback_resources.insert(gpu);
                GpuState::Ready
            }
        };
    }

    fn tween_to(&mut self, to: Cam) {
        self.fov_goal = to.fov;
        self.tween = Some(Tween {
            from: self.cam,
            to,
            t: 0.0,
        });
    }

    fn moved(&mut self, action: &str) {
        self.tween = None;
        self.auto = false;
        self.fov_goal = FOV;
        if self.action != action {
            self.action = action.to_owned();
        }
    }

    fn step_layout(&mut self, ui: &Ui, cabs: &[Cab], dt: f32) {
        let pos = positions(cabs);
        let targets: Vec<[f32; 6]> = cabs
            .iter()
            .zip(&pos)
            .map(|(c, x)| [*x, c.w, c.h, c.d, c.off_floor, c.toe_h])
            .collect();
        let glide = self.edits == Edits::Glide && !self.anim.is_empty();
        self.anim.truncate(cabs.len());
        while self.anim.len() < cabs.len() {
            let mut a = targets[self.anim.len()];
            if glide {
                a[1] = 0.01;
            }
            self.anim.push(a);
        }
        let alpha = if self.edits == Edits::Glide {
            1.0 - (-16.0 * dt).exp()
        } else {
            1.0
        };
        let mut moving = false;
        let mut approach = |value: &mut f32, target: f32| {
            let delta = target - *value;
            if delta.abs() < 0.01 {
                *value = target;
            } else {
                *value += delta * alpha;
                moving = true;
            }
        };
        for (a, t) in self.anim.iter_mut().zip(&targets) {
            for k in 0..6 {
                approach(&mut a[k], t[k]);
            }
        }
        let room = room_size(cabs);
        for k in 0..2 {
            approach(&mut self.room[k], room[k]);
        }
        if moving {
            ui.ctx().request_repaint();
        }
    }

    fn step_camera(&mut self, ui: &Ui, dt: f32) {
        if let Some(tween) = &mut self.tween {
            tween.t = (tween.t + dt / 0.35).min(1.0);
            let eased = 1.0 - (1.0 - tween.t).powi(3);
            self.cam = Cam::lerp(&tween.from, &tween.to, eased);
            let done = tween.t >= 1.0;
            if done {
                self.tween = None;
            }
            ui.ctx().request_repaint();
        } else if (self.cam.fov - self.fov_goal).abs() > 0.0005 {
            self.cam.fov += (self.fov_goal - self.cam.fov) * (1.0 - (-14.0 * dt).exp());
            ui.ctx().request_repaint();
        } else {
            self.cam.fov = self.fov_goal;
        }
    }

    fn follow_goal(&mut self, cabs: &[Cab], scope: &[usize], aspect: f32) {
        let pos = positions(cabs);
        let kitchen = room_bounds(room_size(cabs));
        if self.last_scope != scope {
            self.last_scope = scope.to_vec();
            if self.follow == Follow::Selection {
                self.auto = true;
            }
        }
        let goal = match self.follow {
            Follow::Stay => None,
            Follow::Kitchen => self.auto.then_some((kitchen, 1.08)),
            Follow::Selection => self.auto.then(|| {
                union(scope.iter().map(|&i| cabinet_bounds(&cabs[i], pos[i])))
                    .map_or((kitchen, 1.08), |b| (b, 1.6))
            }),
        };
        let Some(((min, max), pad)) = goal else {
            self.last_goal = None;
            return;
        };
        let key = [min.x, min.y, min.z, max.x, max.y, max.z].map(|v| (v * 8.0) as i32);
        if self.last_goal != Some(key) {
            self.last_goal = Some(key);
            let aim = self.tween.as_ref().map_or(self.cam, |t| t.to);
            self.tween_to(fit(aim, (min, max), aspect, pad));
        }
    }

    fn go(&mut self, view: View, cabs: &[Cab], aspect: f32) {
        let (yaw, pitch, fov) = pose(view);
        let aim = Cam {
            yaw,
            pitch,
            fov,
            ..self.cam
        };
        self.tween_to(fit(aim, room_bounds(room_size(cabs)), aspect, 1.08));
        self.auto = true;
        self.last_goal = None;
        self.action = format!("{view:?} view");
        println!("[prototype 3d] {}", self.action);
    }

    fn frame_selection(&mut self, cabs: &[Cab], scope: &[usize], aspect: f32) {
        let pos = positions(cabs);
        let bounds = union(scope.iter().map(|&i| cabinet_bounds(&cabs[i], pos[i])))
            .unwrap_or_else(|| room_bounds(room_size(cabs)));
        self.tween_to(fit(self.cam, bounds, aspect, 1.6));
        self.action = "frame selection".to_owned();
    }

    fn orbit(&mut self, dyaw: f32, dpitch: f32) {
        let old = self.cam;
        let deg = |d: f32| d * PI / 180.0;
        let (yaw, pitch) = match self.camera {
            Scheme::Cad => (
                old.yaw + dyaw,
                (old.pitch + dpitch).clamp(deg(-89.5), deg(89.5)),
            ),
            Scheme::Turntable => (
                (old.yaw + dyaw).clamp(deg(-85.0), deg(85.0)),
                (old.pitch + dpitch).clamp(deg(0.0), deg(75.0)),
            ),
            Scheme::Trackpad => (
                old.yaw + dyaw,
                (old.pitch + dpitch).clamp(deg(-10.0), deg(89.5)),
            ),
        };
        self.cam.yaw = yaw;
        self.cam.pitch = pitch;
        if let Some(p) = self.pivot {
            let turn = Quat::from_rotation_y(yaw - old.yaw)
                * Quat::from_axis_angle(old.right(), old.pitch - pitch);
            self.cam.target = p + turn * (old.target - p);
        }
    }

    fn pan(&mut self, delta: egui::Vec2, world_per_point: f32) {
        self.cam.target += (self.cam.up() * delta.y - self.cam.right() * delta.x) * world_per_point;
    }

    fn zoom(&mut self, factor: f32, toward: Option<Vec3>) {
        let old = self.cam.size;
        let size = (old * factor).clamp(6.0, 4000.0);
        if let Some(p) = toward {
            self.cam.target += (p - self.cam.target) * (1.0 - size / old);
        }
        self.cam.size = size;
    }

    /// The point on the plane through the target under the cursor, which zooming keeps still.
    fn cursor_on_plane(&self, vp: Mat4, rect: Rect, pos: Pos2) -> Option<Vec3> {
        let (origin, dir) = ray(vp, rect, pos)?;
        let n = self.cam.back();
        let denom = dir.dot(n);
        (denom.abs() > 1e-5).then(|| origin + dir * (self.cam.target - origin).dot(n) / denom)
    }

    #[allow(clippy::too_many_arguments)]
    fn input(
        &mut self,
        ui: &Ui,
        resp: &egui::Response,
        rect: Rect,
        vp: Mat4,
        shown: &[Cab],
        cabs: &[Cab],
        scope: &[usize],
        aspect: f32,
    ) {
        let at_cursor = self.camera != Scheme::Turntable;
        let hover_pos = resp.hover_pos();
        let toward = hover_pos
            .filter(|_| at_cursor)
            .and_then(|p| self.cursor_on_plane(vp, rect, p));

        let (mut lines, mut points) = (0.0_f32, egui::Vec2::ZERO);
        let pinch = ui.input(|i| {
            for event in &i.events {
                if let egui::Event::MouseWheel {
                    unit,
                    delta,
                    source,
                    modifiers,
                    ..
                } = event
                {
                    if modifiers.ctrl || modifiers.command {
                        continue;
                    }
                    match (source, unit) {
                        (egui::MouseWheelSource::Wheel, egui::MouseWheelUnit::Point) => {
                            lines += delta.y / 40.0;
                        }
                        (_, egui::MouseWheelUnit::Point) => points += *delta,
                        _ => lines += delta.y,
                    }
                }
            }
            i.zoom_delta()
        });
        let world_per_point = self.cam.size / rect.height();
        if resp.contains_pointer() {
            if lines != 0.0 {
                self.moved("wheel zoom");
                self.zoom(0.88_f32.powf(lines), toward);
            }
            if points != egui::Vec2::ZERO {
                let shift = ui.input(|i| i.modifiers.shift);
                match (self.camera, shift) {
                    (Scheme::Cad, _) => {
                        self.moved("scroll zoom");
                        self.zoom((-points.y * 0.004).exp(), toward);
                    }
                    (Scheme::Turntable, _) | (Scheme::Trackpad, true) => {
                        self.moved("scroll pan");
                        self.pan(points, world_per_point);
                    }
                    (Scheme::Trackpad, false) => {
                        self.moved("scroll orbit");
                        self.pivot = None;
                        self.orbit(-points.x * 0.006, points.y * 0.006);
                    }
                }
            }
            if (pinch - 1.0).abs() > 1e-4 {
                self.moved("pinch zoom");
                self.zoom(1.0 / pinch, toward);
            }
        }

        if resp.drag_started() {
            let press = ui.input(|i| i.pointer.press_origin());
            self.pivot = None;
            if self.camera == Scheme::Cad
                && let Some(pos) = press
                && let Some((origin, dir)) = ray(vp, rect, pos)
            {
                let nearest = shown
                    .iter()
                    .zip(&self.anim)
                    .filter_map(|(c, a)| slab(origin, dir, cabinet_bounds(c, a[0])))
                    .chain(slab(origin, dir, room_bounds(self.room)))
                    .fold(f32::MAX, f32::min);
                if nearest < f32::MAX {
                    self.pivot = Some(origin + dir * nearest);
                }
            }
        }
        let delta = resp.drag_delta();
        let shift = ui.input(|i| i.modifiers.shift);
        let panning = resp.dragged_by(PointerButton::Secondary)
            || resp.dragged_by(PointerButton::Middle)
            || (resp.dragged_by(PointerButton::Primary) && shift);
        if panning {
            self.moved("drag pan");
            self.pan(delta, world_per_point);
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else if resp.dragged_by(PointerButton::Primary) {
            self.moved("drag orbit");
            self.orbit(-delta.x * 0.008, delta.y * 0.008);
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        }

        if ui.memory(|m| m.focused().is_none()) {
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F)) {
                self.frame_selection(cabs, scope, aspect);
            }
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Home)) {
                self.go(View::Home, cabs, aspect);
            }
        }
    }

    /// The opaque boxes first, then blended ones with shadows lowest and the rest back to front.
    fn scene_data(
        &self,
        pal: &Pal,
        shown: &[Cab],
        scope: &[usize],
        sel: Selection,
        hovered: Option<usize>,
        cabs: &[Cab],
    ) -> (Vec<f32>, u32, u32, usize) {
        let mut all = Vec::with_capacity(shown.len() * 24 + 2);
        let eye = self.cam.eye();
        let (lo, hi) = room_bounds(self.room);
        let (wall, floor, line, grid) = self.look.room(pal);
        if eye.z > 0.0 {
            all.push(Inst {
                min: Vec3::new(lo.x, 0.0, -1.0),
                size: Vec3::new(hi.x - lo.x, hi.y, 1.0),
                face: wall,
                edge: line,
                grid: 0.0,
                shadow: false,
            });
        }
        if eye.y > 0.0 {
            all.push(Inst {
                min: Vec3::new(lo.x, -1.0, -1.0),
                size: Vec3::new(hi.x - lo.x, 1.0, hi.z + 1.0),
                face: floor,
                edge: line,
                grid,
                shadow: false,
            });
        }
        let (row, part_of) = match sel {
            Selection::Cabinet(i, Node::Opening(j)) => (Some(j), Some(i)),
            Selection::Cabinet(i, Node::Part(_)) => (None, Some(i)),
            _ => (None, None),
        };
        let part_name = match sel {
            Selection::Cabinet(i, Node::Part(k)) => {
                cabs.get(i).and_then(|c| parts(c).get(k).map(|p| p.name))
            }
            _ => None,
        };
        if self.look == Look::Plywood {
            contact_shadows(&mut all, shown, &self.anim, pal.dark);
        }
        let lone = scope.len() == 1;
        for (i, (c, a)) in shown.iter().zip(&self.anim).enumerate() {
            let selected = scope.contains(&i);
            let narrowed = part_of == Some(i);
            let mark = Mark {
                selected,
                lone,
                hover: hovered == Some(i),
                dim: !scope.is_empty() && !selected,
                row: if narrowed { row } else { None },
                part: if narrowed { part_name } else { None },
            };
            cabinet(&mut all, c, a[0], self.look, pal, &mark, self.pulls);
        }
        let boxes = all.len();
        let (opaque, mut blended): (Vec<&Inst>, Vec<&Inst>) =
            all.iter().partition(|inst| inst.face[3] >= 1.0);
        blended.sort_by(|a, b| {
            let key = |inst: &Inst| (inst.min + inst.size * 0.5 - eye).length_squared();
            b.shadow
                .cmp(&a.shadow)
                .then_with(|| key(b).total_cmp(&key(a)))
        });
        let mut data = Vec::with_capacity(boxes * INSTANCE_FLOATS);
        for inst in opaque.iter().chain(&blended) {
            data.extend(inst.min.to_array());
            data.extend(inst.size.to_array());
            data.extend(inst.face);
            data.extend(inst.edge);
            data.push(inst.grid);
        }
        (data, opaque.len() as u32, blended.len() as u32, boxes)
    }

    pub(super) fn ui(
        &mut self,
        ui: &mut Ui,
        cabs: &[Cab],
        scope: &[usize],
        sel: Selection,
        prompt: &str,
    ) -> Hit {
        let rect = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(rect, Sense::click_and_drag());
        let mut hit = Hit::default();
        if rect.width() < 2.0 || rect.height() < 2.0 {
            return hit;
        }
        if matches!(self.gpu, GpuState::Pending) {
            self.install();
        }
        if let GpuState::Failed(error) = &self.gpu {
            ui.painter_at(rect).text(
                rect.center(),
                Align2::CENTER_CENTER,
                format!("3D view could not start: {error}"),
                FontId::proportional(14.0),
                ui.visuals().error_fg_color,
            );
            return hit;
        }

        let dt = ui.input(|i| i.stable_dt).min(0.05);
        let aspect = rect.width() / rect.height();
        if !self.framed {
            let (yaw, pitch, fov) = pose(View::Home);
            let aim = Cam {
                yaw,
                pitch,
                fov,
                ..self.cam
            };
            self.cam = fit(aim, room_bounds(room_size(cabs)), aspect, 1.08);
            self.fov_goal = fov;
            self.framed = true;
        }
        if let Some(view) = self.request.take() {
            self.go(view, cabs, aspect);
        }
        self.step_layout(ui, cabs, dt);
        self.follow_goal(cabs, scope, aspect);
        self.step_camera(ui, dt);

        let shown: Vec<Cab> = cabs
            .iter()
            .zip(&self.anim)
            .map(|(c, a)| {
                let mut c = c.clone();
                (c.w, c.h, c.d, c.off_floor, c.toe_h) = (a[1], a[2], a[3], a[4], a[5]);
                c
            })
            .collect();
        let scene_bounds = union(
            shown
                .iter()
                .zip(&self.anim)
                .map(|(c, a)| {
                    let (min, max) = cabinet_bounds(c, a[0]);
                    (min, max + Vec3::Z * 4.0)
                })
                .chain([room_bounds(self.room)]),
        )
        .unwrap_or(room_bounds(self.room));
        let (near, far) = clip_range(&self.cam, scene_bounds);
        let vp = self.cam.view_proj(aspect, near, far);

        self.input(ui, &resp, rect, vp, &shown, cabs, scope, aspect);
        let (near, far) = clip_range(&self.cam, scene_bounds);
        let vp = self.cam.view_proj(aspect, near, far);

        let anim = self.anim.clone();
        let pick = |pos: Pos2| -> Option<usize> {
            let (origin, dir) = ray(vp, rect, pos)?;
            shown
                .iter()
                .zip(&anim)
                .enumerate()
                .filter_map(|(i, (c, a))| {
                    slab(origin, dir, cabinet_bounds(c, a[0])).map(|t| (t, i))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, i)| i)
        };
        let hovered = if resp.dragged() {
            None
        } else {
            resp.hover_pos().and_then(pick)
        };

        let pal = Pal::of(ui);
        let (instances, opaque, blended, boxes) =
            self.scene_data(&pal, &shown, scope, sel, hovered, cabs);
        let ppp = ui.ctx().pixels_per_point();
        let mut uniforms = [0.0_f32; 20];
        uniforms[..16].copy_from_slice(&vp.to_cols_array());
        uniforms[16] = rect.width() * ppp;
        uniforms[17] = rect.height() * ppp;
        uniforms[18] = (self.line * ppp).max(1.0);
        uniforms[19] = self.look.shade();

        let [r, g, b, _] = self.look.background(&pal).map(|v| (v * 255.0) as u8);
        ui.painter_at(rect)
            .rect_filled(rect, CornerRadius::ZERO, Color32::from_rgb(r, g, b));
        ui.painter_at(rect)
            .add(egui_wgpu::Callback::new_paint_callback(
                rect,
                Draw {
                    uniforms,
                    instances,
                    opaque,
                    blended,
                },
            ));

        self.overlays(ui, rect, vp, &shown, scope, cabs, prompt, boxes, aspect);

        if let Some(i) = hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            resp.clone()
                .on_hover_text(format!("{}  {}", cabs[i].name, size_text(&cabs[i])));
        }
        if resp.clicked() {
            hit.click = Some(resp.interact_pointer_pos().and_then(pick));
        }
        if resp.double_clicked()
            && let Some(i) = resp.interact_pointer_pos().and_then(pick)
        {
            self.frame_selection(cabs, &[i], aspect);
        }
        hit
    }

    #[allow(clippy::too_many_arguments)]
    fn overlays(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        vp: Mat4,
        shown: &[Cab],
        scope: &[usize],
        cabs: &[Cab],
        prompt: &str,
        boxes: usize,
        aspect: f32,
    ) {
        let painter = ui.painter_at(rect);
        let v = ui.visuals().clone();
        if self.numbers && self.cam.eye().z > 0.0 {
            for (i, (c, a)) in shown.iter().zip(&self.anim).enumerate() {
                let world = Vec3::new(a[0] + 1.0, c.off_floor + c.h - 1.0, c.d + T);
                let clip = vp * world.extend(1.0);
                if clip.w <= 0.0 {
                    continue;
                }
                let at = pos2(
                    rect.min.x + (clip.x / clip.w * 0.5 + 0.5) * rect.width(),
                    rect.min.y + (0.5 - clip.y / clip.w * 0.5) * rect.height(),
                );
                let caution = warning(&cabs[i]).is_some();
                let ink = if caution {
                    v.warn_fg_color
                } else {
                    v.text_color()
                };
                let chosen = scope.contains(&i);
                let galley =
                    painter.layout_no_wrap((i + 1).to_string(), FontId::monospace(11.0), ink);
                let tag = Rect::from_min_size(at, galley.size()).expand2(vec2(3.0, 1.0));
                painter.rect_filled(
                    tag,
                    CornerRadius::same(2),
                    if chosen {
                        v.selection.bg_fill
                    } else {
                        v.extreme_bg_color
                    },
                );
                painter.galley(at, galley, ink);
            }
        }
        if cabs.is_empty() {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                prompt,
                FontId::proportional(18.0),
                v.text_color(),
            );
        }
        painter.text(
            rect.left_bottom() + vec2(12.0, -10.0),
            Align2::LEFT_BOTTOM,
            format!(
                "yaw {:.0}° · pitch {:.0}° · shows {:.0}\" · lens {:.0}° · {boxes} boxes · {}",
                self.cam.yaw.to_degrees(),
                self.cam.pitch.to_degrees(),
                self.cam.size,
                self.cam.fov.to_degrees(),
                self.action,
            ),
            FontId::proportional(11.0),
            v.weak_text_color(),
        );

        let corner = Rect::from_min_size(rect.right_top() + vec2(-470.0, 10.0), vec2(460.0, 26.0));
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(corner)
                .layout(Layout::right_to_left(Align::Min)),
            |ui| {
                let views: &[(View, &str)] = match self.camera {
                    Scheme::Cad => &[
                        (View::Right, "Right"),
                        (View::Left, "Left"),
                        (View::Top, "Top"),
                        (View::Front, "Front"),
                        (View::Home, "Home"),
                    ],
                    Scheme::Turntable => &[(View::Home, "Reset view")],
                    Scheme::Trackpad => &[(View::Front, "Front"), (View::Home, "Kitchen")],
                };
                for (view, label) in views {
                    if ui.button(*label).clicked() {
                        self.go(*view, cabs, aspect);
                    }
                }
                if self.camera == Scheme::Cad && ui.button("Fit selection").clicked() {
                    self.frame_selection(cabs, scope, aspect);
                }
            },
        );
        self.switcher(ui, rect);
    }

    fn step_variant(&mut self, forward: bool) {
        let n = VARIANTS.len();
        self.apply_variant((self.variant + if forward { 1 } else { n - 1 }) % n);
    }

    fn switcher(&mut self, ui: &Ui, rect: Rect) {
        if ui.memory(|m| m.focused().is_none()) {
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowLeft)) {
                self.step_variant(false);
            }
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowRight)) {
                self.step_variant(true);
            }
        }
        let strong = ui.visuals().selection.stroke.color;
        let fill = ui.visuals().extreme_bg_color;
        egui::Area::new(Id::unique("proto3d_bar"))
            .order(Order::Foreground)
            .fixed_pos(rect.center_bottom() - vec2(0.0, 28.0))
            .pivot(Align2::CENTER_BOTTOM)
            .show(ui.ctx(), |ui| {
                Frame::new()
                    .fill(fill)
                    .stroke(Stroke::new(1.5, strong))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(8)
                    .show(ui, |ui| self.switcher_body(ui));
            });
    }

    fn switcher_body(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if ui.button("◀").clicked() {
                self.step_variant(false);
            }
            let v = &VARIANTS[self.variant];
            ui.label(RichText::new(format!("{}  {}", v.key, v.name)).strong());
            if ui.button("▶").clicked() {
                self.step_variant(true);
            }
            ui.weak(v.blurb);
            if ui.selectable_label(self.mix, "Mix").clicked() {
                self.mix = !self.mix;
            }
        });
        if !self.mix {
            return;
        }
        let before = (self.look, self.camera, self.follow, self.edits);
        ui.horizontal(|ui| {
            chips(
                ui,
                "Look",
                &mut self.look,
                &[
                    (Look::Drawing, "Drawing"),
                    (Look::Plywood, "Plywood"),
                    (Look::Focus, "Focus"),
                ],
            );
            ui.separator();
            chips(
                ui,
                "Camera",
                &mut self.camera,
                &[
                    (Scheme::Cad, "CAD"),
                    (Scheme::Turntable, "Turntable"),
                    (Scheme::Trackpad, "Trackpad"),
                ],
            );
        });
        ui.horizontal(|ui| {
            chips(
                ui,
                "Camera follows",
                &mut self.follow,
                &[
                    (Follow::Stay, "Nothing"),
                    (Follow::Kitchen, "Kitchen"),
                    (Follow::Selection, "Selection"),
                ],
            );
            ui.separator();
            chips(
                ui,
                "Edits",
                &mut self.edits,
                &[(Edits::Snap, "Snap"), (Edits::Glide, "Glide")],
            );
        });
        ui.horizontal(|ui| {
            chips(
                ui,
                "Pulls",
                &mut self.pulls,
                &[(false, "Off"), (true, "On")],
            );
            ui.separator();
            chips(
                ui,
                "Numbers",
                &mut self.numbers,
                &[(false, "Off"), (true, "On")],
            );
            ui.separator();
            chips(
                ui,
                "Edges",
                &mut self.line,
                &[
                    (0.5, "½ pt"),
                    (0.75, "¾ pt"),
                    (1.0, "1 pt"),
                    (1.5, "1½ pt"),
                    (2.0, "2 pt"),
                ],
            );
        });
        if before != (self.look, self.camera, self.follow, self.edits) {
            self.auto = true;
            self.last_goal = None;
            println!(
                "[prototype 3d] mix: look {:?}, camera {:?}, follow {:?}, edits {:?}",
                self.look, self.camera, self.follow, self.edits
            );
        }
    }
}

fn chips<T: Copy + PartialEq>(ui: &mut Ui, label: &str, value: &mut T, options: &[(T, &str)]) {
    ui.weak(label);
    for (option, name) in options {
        if ui.selectable_label(*value == *option, *name).clicked() {
            *value = *option;
        }
    }
}
