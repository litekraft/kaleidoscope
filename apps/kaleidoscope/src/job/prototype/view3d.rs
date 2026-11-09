//! PROTOTYPE, throwaway. A real wgpu 3D view in the job view, built to settle how it looks and moves.

use std::f32::consts::PI;
use std::sync::OnceLock;

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Key, Layout, Modifiers,
    PointerButton, Pos2, Rect, Sense, Ui, UiBuilder, vec2,
};
use eframe::egui_wgpu;
use eframe::wgpu;
use eframe::wgpu::util::DeviceExt as _;
use glam::{Mat4, Vec3};

use super::{
    Cab, Front, Hit, MM, Node, Selection, T, Top, extent, fronts, parts, positions, size_text,
};

pub const DEPTH_BITS: u8 = 32;
pub const SAMPLES: u16 = 4;

/// Handed over at startup, so the job view needs no path to `Frame`.
pub static RENDER_STATE: OnceLock<egui_wgpu::RenderState> = OnceLock::new();

const FOV: f32 = 30.0 * PI / 180.0;
const HOME_YAW: f32 = 28.0 * PI / 180.0;
const HOME_PITCH: f32 = 16.0 * PI / 180.0;
const MAX_YAW: f32 = 85.0 * PI / 180.0;
const MAX_PITCH: f32 = 75.0 * PI / 180.0;
const ROOM_MARGIN: f32 = 14.0;
const FLOOR_DEPTH: f32 = 48.0;
const INSTANCE_FLOATS: usize = 14;

// ---- The camera ------------------------------------------------------------------------------

/// `size` is the height of world visible at the target.
#[derive(Clone, Copy, Debug)]
struct Cam {
    target: Vec3,
    yaw: f32,
    pitch: f32,
    size: f32,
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
        self.size / (2.0 * (FOV * 0.5).tan())
    }

    fn eye(&self) -> Vec3 {
        self.target + self.back() * self.dist()
    }

    fn view_proj(&self, aspect: f32, near: f32, far: f32) -> Mat4 {
        glam::camera::rh::proj::directx::perspective(FOV, aspect, near, far)
            * glam::camera::rh::view::look_at_mat4(self.eye(), self.target, Vec3::Y)
    }

    fn lerp(a: &Cam, b: &Cam, t: f32) -> Cam {
        Cam {
            target: a.target.lerp(b.target, t),
            yaw: a.yaw + (b.yaw - a.yaw) * t,
            pitch: a.pitch + (b.pitch - a.pitch) * t,
            size: (a.size.ln() + (b.size.ln() - a.size.ln()) * t).exp(),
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
    let half_tan = (FOV * 0.5).tan();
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
    accent: Rgba,
    strong: Rgba,
}

impl Pal {
    fn of(ui: &Ui) -> Self {
        Self {
            dark: ui.visuals().dark_mode,
            accent: rgba(crate::theme::drawing(ui).accent),
            strong: rgba(ui.visuals().selection.stroke.color),
        }
    }

    fn background(&self) -> Rgba {
        hex(if self.dark { 0x1d1b19 } else { 0xf4f1ec })
    }

    fn wall(&self) -> Rgba {
        hex(if self.dark { 0x2b2825 } else { 0xebe6dd })
    }

    fn floor(&self) -> Rgba {
        hex(if self.dark { 0x24211e } else { 0xc9bdac })
    }

    fn base(&self, piece: Piece) -> Rgba {
        match (piece, self.dark) {
            (Piece::Pull, true) => hex(0x8f959b),
            (Piece::Pull, false) => hex(0x9aa1a8),
            (Piece::Front(..), true) => hex(0xc9c4b6),
            (Piece::Front(..), false) => hex(0xf2eee4),
            (Piece::Carcass(_), _) => hex(0xdcc39a),
        }
    }

    fn paint(&self, piece: Piece, m: &Mark) -> (Rgba, Rgba) {
        let is_front = matches!(piece, Piece::Front(..));
        let is_pull = matches!(piece, Piece::Pull);
        let focused = m.focused(piece);
        let amount = match (focused, m.selected, m.narrowed(), is_front) {
            (true, ..) => 0.95,
            (_, true, false, true) => 0.6,
            (_, true, ..) => 0.3,
            _ => 0.0,
        };
        let mut face = mix(self.base(piece), self.accent, amount);
        let mut edge = if m.selected || m.hover {
            self.strong
        } else {
            with_alpha(mix(face, BLACK, 0.5), 0.8)
        };
        if m.see_inside() && (is_front || is_pull) && !focused {
            face = with_alpha(face, 0.14);
            edge = with_alpha(edge, 0.5);
        }
        (face, edge)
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
    hover: bool,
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

// ---- Turning the stub cabinets into boxes -----------------------------------------------------

struct Inst {
    min: Vec3,
    size: Vec3,
    face: Rgba,
    edge: Rgba,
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

fn cabinet(out: &mut Vec<Inst>, c: &Cab, x: f32, pal: &Pal, m: &Mark) {
    let origin = Vec3::new(x, c.off_floor, 0.0);
    let (w, h, d, k, s) = (c.w, c.h, c.d, c.toe_h, c.toe_s);
    let mut add = |min: [f32; 3], max: [f32; 3], piece: Piece| {
        let (min, max) = (Vec3::from(min), Vec3::from(max));
        if (max - min).min_element() <= 0.001 {
            return;
        }
        let (face, edge) = pal.paint(piece, m);
        out.push(Inst {
            min: origin + min,
            size: max - min,
            face,
            edge,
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

        let instance_attrs = wgpu::vertex_attr_array![2 => Float32x3, 3 => Float32x3, 4 => Float32x4, 5 => Float32x4];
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
    cam: Cam,
    tween: Option<Tween>,
    framed: bool,
    /// The camera keeps the kitchen in frame until the user moves it.
    auto: bool,
    last_goal: Option<[i32; 6]>,
    anim: Vec<[f32; 6]>,
    room: [f32; 2],
    gpu: GpuState,
    action: String,
}

impl Default for View3d {
    fn default() -> Self {
        Self {
            cam: Cam {
                target: Vec3::ZERO,
                yaw: HOME_YAW,
                pitch: HOME_PITCH,
                size: 100.0,
            },
            tween: None,
            framed: false,
            auto: true,
            last_goal: None,
            anim: Vec::new(),
            room: [96.0, 102.0],
            gpu: GpuState::Pending,
            action: "opened".to_owned(),
        }
    }
}

impl View3d {
    /// Starts the capture script's next step from the opening view.
    pub fn reset(&mut self) {
        self.cam.yaw = HOME_YAW;
        self.cam.pitch = HOME_PITCH;
        self.framed = false;
        self.tween = None;
        self.last_goal = None;
        self.auto = true;
        self.action = "opened".to_owned();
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
        self.tween = Some(Tween {
            from: self.cam,
            to,
            t: 0.0,
        });
    }

    fn moved(&mut self, action: &str) {
        self.tween = None;
        self.auto = false;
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
        let opens_out = !self.anim.is_empty();
        self.anim.truncate(cabs.len());
        while self.anim.len() < cabs.len() {
            let mut a = targets[self.anim.len()];
            if opens_out {
                a[1] = 0.01;
            }
            self.anim.push(a);
        }
        let alpha = 1.0 - (-16.0 * dt).exp();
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
            if tween.t >= 1.0 {
                self.tween = None;
            }
            ui.ctx().request_repaint();
        }
    }

    fn follow_kitchen(&mut self, cabs: &[Cab], aspect: f32) {
        if !self.auto {
            self.last_goal = None;
            return;
        }
        let (min, max) = room_bounds(room_size(cabs));
        let key = [min.x, min.y, min.z, max.x, max.y, max.z].map(|v| (v * 8.0) as i32);
        if self.last_goal != Some(key) {
            self.last_goal = Some(key);
            let aim = self.tween.as_ref().map_or(self.cam, |t| t.to);
            self.tween_to(fit(aim, (min, max), aspect, 1.08));
        }
    }

    fn go_home(&mut self, cabs: &[Cab], aspect: f32) {
        let aim = Cam {
            yaw: HOME_YAW,
            pitch: HOME_PITCH,
            ..self.cam
        };
        self.tween_to(fit(aim, room_bounds(room_size(cabs)), aspect, 1.08));
        self.auto = true;
        self.last_goal = None;
        self.action = "reset view".to_owned();
    }

    fn frame_selection(&mut self, cabs: &[Cab], scope: &[usize], aspect: f32) {
        let pos = positions(cabs);
        let bounds = union(scope.iter().map(|&i| cabinet_bounds(&cabs[i], pos[i])))
            .unwrap_or_else(|| room_bounds(room_size(cabs)));
        self.tween_to(fit(self.cam, bounds, aspect, 1.6));
        self.action = "frame selection".to_owned();
    }

    fn orbit(&mut self, dyaw: f32, dpitch: f32) {
        self.cam.yaw = (self.cam.yaw + dyaw).clamp(-MAX_YAW, MAX_YAW);
        self.cam.pitch = (self.cam.pitch + dpitch).clamp(0.0, MAX_PITCH);
    }

    fn pan(&mut self, delta: egui::Vec2, world_per_point: f32) {
        self.cam.target += (self.cam.up() * delta.y - self.cam.right() * delta.x) * world_per_point;
    }

    fn zoom(&mut self, factor: f32) {
        self.cam.size = (self.cam.size * factor).clamp(6.0, 4000.0);
    }

    fn input(
        &mut self,
        ui: &Ui,
        resp: &egui::Response,
        rect: Rect,
        cabs: &[Cab],
        scope: &[usize],
        aspect: f32,
    ) {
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
                self.zoom(0.88_f32.powf(lines));
            }
            if points != egui::Vec2::ZERO {
                self.moved("scroll pan");
                self.pan(points, world_per_point);
            }
            if (pinch - 1.0).abs() > 1e-4 {
                self.moved("pinch zoom");
                self.zoom(1.0 / pinch);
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
                self.go_home(cabs, aspect);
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
        all.push(Inst {
            min: Vec3::new(lo.x, 0.0, -1.0),
            size: Vec3::new(hi.x - lo.x, hi.y, 1.0),
            face: pal.wall(),
            edge: CLEAR,
            shadow: false,
        });
        all.push(Inst {
            min: Vec3::new(lo.x, -1.0, -1.0),
            size: Vec3::new(hi.x - lo.x, 1.0, hi.z + 1.0),
            face: pal.floor(),
            edge: CLEAR,
            shadow: false,
        });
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
        contact_shadows(&mut all, shown, &self.anim, pal.dark);
        for (i, (c, a)) in shown.iter().zip(&self.anim).enumerate() {
            let narrowed = part_of == Some(i);
            let mark = Mark {
                selected: scope.contains(&i),
                hover: hovered == Some(i),
                row: if narrowed { row } else { None },
                part: if narrowed { part_name } else { None },
            };
            cabinet(&mut all, c, a[0], pal, &mark);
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
            self.cam = fit(self.cam, room_bounds(room_size(cabs)), aspect, 1.08);
            self.framed = true;
        }
        self.step_layout(ui, cabs, dt);
        self.follow_kitchen(cabs, aspect);
        self.step_camera(ui, dt);
        self.input(ui, &resp, rect, cabs, scope, aspect);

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

        let [r, g, b, _] = pal.background().map(|v| (v * 255.0) as u8);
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

        self.overlays(ui, rect, cabs, prompt, boxes, aspect);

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

    fn overlays(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        cabs: &[Cab],
        prompt: &str,
        boxes: usize,
        aspect: f32,
    ) {
        let painter = ui.painter_at(rect);
        let v = ui.visuals().clone();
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
                "yaw {:.0}° · pitch {:.0}° · shows {:.0}\" · {boxes} boxes · {}",
                self.cam.yaw.to_degrees(),
                self.cam.pitch.to_degrees(),
                self.cam.size,
                self.action,
            ),
            FontId::proportional(11.0),
            v.weak_text_color(),
        );
        let corner = Rect::from_min_size(rect.right_top() + vec2(-130.0, 10.0), vec2(120.0, 26.0));
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(corner)
                .layout(Layout::right_to_left(Align::Min)),
            |ui| {
                if ui.button("Reset view").clicked() {
                    self.go_home(cabs, aspect);
                }
            },
        );
    }
}
