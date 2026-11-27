//! The job's 3D view: every part of every cabinet as a box, on a floor and against a wall, drawn into the view's own texture, which egui shows as an image (see `docs/decisions.md`, how the MVP 3D view looks and moves).

use std::collections::{BTreeMap, BTreeSet};
use std::task::{Context, Poll, Waker};

use bytemuck::{Pod, Zeroable};
use eframe::egui::emath::GuiRounding as _;
use eframe::egui::{
    Button, Color32, Event, Frame, Key, MouseWheelSource, MouseWheelUnit, PointerButton, Rect,
    Response, Role, Sense, TextureId, Theme, Tooltip, Ui, Vec2, WidgetInfo, pos2,
};
use eframe::egui_wgpu::{self, RenderState};
use eframe::wgpu::{self, util::DeviceExt as _};
use glam::{Mat4, Vec3};
use kaleidoscope_core::Length;
use kaleidoscope_doc::EntityId;
use kaleidoscope_model::{Bounds, Cabinet, FrontBox, Opening, Placed, Run, layout};
use kaleidoscope_report::pull_spacing;

use crate::theme::SPACE_4;

/// One box, in inches: x along the wall, y up from the floor, z out from the wall.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
struct Instance {
    min: [f32; 3],
    size: [f32; 3],
    face: [f32; 4],
    edge: [f32; 4],
}

/// What the view draws for a job's cabinets in a viewport of `aspect`.
struct Scene {
    view_proj: Mat4,
    /// The floor and the wall, drawn with no edges.
    room: [Instance; 2],
    /// Soft shadows cast by each contiguous cabinet group.
    shadows: Vec<Instance>,
    /// Every part of every cabinet.
    parts: Vec<Instance>,
    outline: Option<Outline>,
}

/// Every part of every cabinet, and the floor and wall that fit them, in the colours of `theme`.
#[cfg(test)]
fn furnish(
    cabinets: &BTreeMap<EntityId, Cabinet>,
    openings: &BTreeMap<EntityId, Opening>,
    theme: Theme,
) -> ([Instance; 2], Vec<Instance>, Vec<Instance>) {
    furnish_at(
        cabinets,
        openings,
        theme,
        &BTreeMap::new(),
        &BTreeSet::new(),
        Color32::TRANSPARENT,
    )
}

fn collapsed(bounds: Bounds) -> Bounds {
    let mut size = bounds.size;
    size[0] = Length::ZERO;
    Bounds {
        min: bounds.min,
        size,
    }
}

#[allow(clippy::indexing_slicing)]
fn interpolate_bounds(from: Bounds, to: Bounds, progress: f32) -> Bounds {
    let blend = |a: Length, b: Length| {
        Length::from_nm((a.nm() as f64 + (b.nm() - a.nm()) as f64 * progress as f64).round() as i64)
    };
    Bounds {
        min: std::array::from_fn(|i| blend(from.min[i], to.min[i])),
        size: std::array::from_fn(|i| blend(from.size[i], to.size[i])),
    }
}

#[allow(clippy::indexing_slicing)]
fn furnish_at(
    cabinets: &BTreeMap<EntityId, Cabinet>,
    openings: &BTreeMap<EntityId, Opening>,
    theme: Theme,
    starts: &BTreeMap<EntityId, (Bounds, f32)>,
    selected: &BTreeSet<EntityId>,
    accent: Color32,
) -> ([Instance; 2], Vec<Instance>, Vec<Instance>) {
    let front = match theme {
        Theme::Light => FRONT_LIGHT,
        Theme::Dark => FRONT_DARK,
    };
    let pull = kaleidoscope_library::pulls()
        .ok()
        .and_then(|pulls| pulls.first());
    let pull_face = match theme {
        Theme::Light => [0.57, 0.58, 0.60, 1.0],
        Theme::Dark => [0.47, 0.48, 0.50, 1.0],
    };
    let accent = accent.to_array().map(|channel| f32::from(channel) / 255.0);
    let mut placed = layout(cabinets, openings);
    let mut parts = Vec::new();
    let mut far = Vec3::ZERO;
    for cabinet in &mut placed {
        let target = cabinet.bounds;
        let (from, progress) = starts.get(&cabinet.id).copied().unwrap_or((target, 1.0));
        let old_min = from.min.map(inches);
        let old_size = from.size.map(inches);
        let new_min = target.min.map(inches);
        let new_size = target.size.map(inches);
        let cabinet_min: [f32; 3] =
            std::array::from_fn(|i| old_min[i] + (new_min[i] - old_min[i]) * progress);
        let cabinet_size: [f32; 3] =
            std::array::from_fn(|i| old_size[i] + (new_size[i] - old_size[i]) * progress);
        let box_at = |min: [Length; 3], size: [Length; 3]| {
            if progress >= 1.0 {
                return Instance {
                    min: min.map(inches),
                    size: size.map(inches),
                    face: BIRCH,
                    edge: shade(BIRCH),
                };
            }
            let part_min = min.map(inches);
            let part_size = size.map(inches);
            let relative: [f32; 3] =
                std::array::from_fn(|i| (part_min[i] - new_min[i]) / new_size[i]);
            Instance {
                min: std::array::from_fn(|i| cabinet_min[i] + relative[i] * cabinet_size[i]),
                size: std::array::from_fn(|i| part_size[i] / new_size[i] * cabinet_size[i]),
                face: BIRCH,
                edge: shade(BIRCH),
            }
        };
        let tinted = selected.contains(&cabinet.id);
        let tint = |face: [f32; 4], amount: f32| {
            if tinted {
                (
                    std::array::from_fn(|i| face[i] + (accent[i] - face[i]) * amount),
                    accent,
                )
            } else {
                (face, shade(face))
            }
        };
        let carcass = tint(BIRCH, 0.10);
        let front_face = tint(front, 0.36);
        let carcass = cabinet.part_boxes.iter().map(|b| (b.min, b.size, carcass));
        let fronts = cabinet
            .front_boxes
            .iter()
            .map(|b| (b.min, b.size, front_face));
        let pulls = cabinet
            .front_boxes
            .iter()
            .filter_map(|front| {
                let spacing = pull_spacing(front, pull?)?;
                Some(pull_boxes(front, spacing, cabinet.run, target.size[1]))
            })
            .flatten()
            .map(|(min, size)| (min, size, (pull_face, shade(pull_face))));
        for (min, size, (face, edge)) in carcass.chain(fronts).chain(pulls) {
            let part = Instance {
                face,
                edge,
                ..box_at(min, size)
            };
            far = far
                .max(Vec3::from(min.map(inches)) + Vec3::from(size.map(inches)))
                .max(Vec3::from(part.min) + Vec3::from(part.size));
            parts.push(part);
        }
        cabinet.bounds = interpolate_bounds(from, target, progress);
    }
    let shadows = shadows(&placed, theme);
    (room(far, theme), shadows, parts)
}

/// The two posts and bar of a decorative pull, in job coordinates.
fn pull_boxes(
    front: &FrontBox,
    spacing: Length,
    run: Run,
    height: Length,
) -> [([Length; 3], [Length; 3]); 3] {
    const INCH: i64 = 25_400_000;
    let inset = Length::from_nm(3 * INCH / 2);
    let offset = Length::from_nm(6 * INCH);
    let overhang = Length::from_nm(3 * INCH / 4);
    let depth = Length::from_nm(5 * INCH / 4);
    let thickness = Length::from_nm(3 * INCH / 8);
    let half = |length: Length| Length::from_nm(length.nm() / 2);
    let [x, y, z] = front.min;
    let [w, h, t] = front.size;
    let surface = z + t;
    let (cx, cy) = if front.drawer {
        (x + half(w), y + half(h))
    } else {
        let edge = if front.right_leaf {
            x + inset
        } else {
            x + w - inset
        };
        let vertical = if height > Length::from_nm(60 * INCH) {
            Length::from_nm(36 * INCH)
        } else if run == Run::Wall {
            y + offset
        } else {
            y + h - offset
        };
        (edge, vertical)
    };
    let post = |center_x, center_y| {
        (
            [
                center_x - half(thickness),
                center_y - half(thickness),
                surface,
            ],
            [thickness, thickness, depth - thickness],
        )
    };
    let span = spacing + overhang + overhang;
    let bar_z = surface + depth - thickness;
    if front.drawer {
        [
            post(cx - half(spacing), cy),
            post(cx + half(spacing), cy),
            (
                [cx - half(span), cy - half(thickness), bar_z],
                [span, thickness, thickness],
            ),
        ]
    } else {
        [
            post(cx, cy - half(spacing)),
            post(cx, cy + half(spacing)),
            (
                [cx - half(thickness), cy - half(span), bar_z],
                [thickness, span, thickness],
            ),
        ]
    }
}

/// One feathered patch beneath each contiguous, level run of cabinets.
fn shadows(placed: &[Placed<'_>], theme: Theme) -> Vec<Instance> {
    let colour = match theme {
        Theme::Light => [0.22, 0.19, 0.16, 0.28],
        Theme::Dark => [0.03, 0.03, 0.03, 0.42],
    };
    let mut result = Vec::new();
    for run in Run::ALL {
        let mut group: Option<(f32, f32, f32, f32)> = None;
        let mut left_exposed = true;
        for cabinet in placed.iter().filter(|c| c.run == run) {
            let min = Vec3::from(cabinet.bounds.min.map(inches));
            let max = min + Vec3::from(cabinet.bounds.size.map(inches));
            let Some((left, right, depth, elevation)) = group else {
                group = Some((min.x, max.x, max.z, min.y));
                continue;
            };
            let contiguous = (min.x - right).abs() < 0.001
                && (run == Run::Base || (min.y - elevation).abs() < 0.001);
            if contiguous && (run == Run::Wall || (max.z - depth).abs() < 0.001) {
                group = Some((left, max.x, depth, elevation));
            } else {
                add_shadow(
                    &mut result,
                    (left, right),
                    (depth, elevation),
                    run,
                    colour,
                    [left_exposed, !contiguous],
                );
                left_exposed = !contiguous;
                group = Some((min.x, max.x, max.z, min.y));
            }
        }
        if let Some((left, right, depth, elevation)) = group {
            add_shadow(
                &mut result,
                (left, right),
                (depth, elevation),
                run,
                colour,
                [left_exposed, true],
            );
        }
    }
    result
}

fn add_shadow(
    result: &mut Vec<Instance>,
    horizontal: (f32, f32),
    vertical: (f32, f32),
    run: Run,
    colour: [f32; 4],
    exposed: [bool; 2],
) {
    const REACH: f32 = 8.0;
    let (left, right) = horizontal;
    let (depth, elevation) = vertical;
    let [left_margin, right_margin] = exposed.map(|edge| if edge { 4.0 } else { 0.0 });
    let (min, size) = match run {
        Run::Base => (
            [left - left_margin, 0.01, 0.0],
            [
                right - left + left_margin + right_margin,
                0.0,
                depth + REACH,
            ],
        ),
        Run::Wall => (
            [left - left_margin, (elevation - REACH).max(0.0), 0.01],
            [
                right - left + left_margin + right_margin,
                REACH.min(elevation),
                0.0,
            ],
        ),
    };
    result.push(Instance {
        min,
        size,
        face: colour,
        edge: [f32::from(exposed[0]), f32::from(exposed[1]), 0.0, 0.0],
    });
}

/// The floor and wall reach this far past the cabinets at each end, and the floor this far in front of them.
const ROOM_MARGIN: f32 = 14.0;
/// The wall rises this far above the tallest cabinet.
const HEADROOM: f32 = 6.0;
/// The least wall length, wall height and floor depth, so even an empty kitchen reads as a room.
const SMALLEST_ROOM: Vec3 = Vec3::new(96.0, 102.0, 48.0);
/// How thick the floor and wall are drawn.
const SLAB: f32 = 1.0;

/// The floor and the wall behind `parts`, both reaching past every part, in plain warm tones for `theme`.
fn room(far: Vec3, theme: Theme) -> [Instance; 2] {
    let reach = (far + Vec3::new(0.0, HEADROOM, ROOM_MARGIN)).max(SMALLEST_ROOM);
    let length = reach.x + 2.0 * ROOM_MARGIN;
    let (floor, wall) = match theme {
        Theme::Light => ([0.79, 0.74, 0.67, 1.0], [0.92, 0.9, 0.87, 1.0]),
        Theme::Dark => ([0.14, 0.13, 0.12, 1.0], [0.17, 0.16, 0.15, 1.0]),
    };
    let slab = |min, size, colour| Instance {
        min,
        size,
        face: colour,
        edge: colour,
    };
    [
        slab(
            [-ROOM_MARGIN, -SLAB, -SLAB],
            [length, SLAB, reach.z + SLAB],
            floor,
        ),
        slab([-ROOM_MARGIN, 0.0, -SLAB], [length, reach.y, SLAB], wall),
    ]
}

impl Instance {
    fn corners(&self) -> [Vec3; 8] {
        box_corners(self.min.into(), self.size.into())
    }
}

fn box_corners(min: Vec3, size: Vec3) -> [Vec3; 8] {
    std::array::from_fn(|i| min + size * unit_corner(i))
}

/// Corner `i` of the unit cube, from 0 at the origin to 7 opposite it.
fn unit_corner(i: usize) -> Vec3 {
    Vec3::new((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2 & 1) as f32)
}

const LENS: f32 = 30.0_f32.to_radians();
/// The home view, which the view opens on, looks from this far right of straight on and this far up.
const HOME_RIGHT: f32 = 28.0_f32.to_radians();
const HOME_UP: f32 = 16.0_f32.to_radians();
/// How much larger than the floor and wall the frame is.
const FRAME_PAD: f32 = 1.08;
/// The least distance from the eye to any point, in inches, so the near plane never reaches zero.
const MIN_DEPTH: f32 = 1.0;
/// How far a point of drag turns the view.
const ORBIT_PER_POINT: f32 = 0.3;
/// How far the view may turn from straight on, and how high and low it may look.
const MAX_RIGHT: f32 = 85.0;
const MIN_UP: f32 = 0.0;
const MAX_UP: f32 = 75.0;
/// How close and how far the eye may sit, as a fraction of the distance that frames the room.
const NEAREST: f32 = 0.1;
const FARTHEST: f32 = 10.0;
/// A line and a page of wheel, in points.
const POINTS_PER_LINE: f32 = 50.0;
const POINTS_PER_PAGE: f32 = 400.0;
/// How much a point of wheel moves the eye, on a log scale.
const WHEEL_ZOOM_PER_POINT: f32 = 0.005;

/// Where the shop looks from: around the room's middle, as close as they have zoomed, and panned.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Camera {
    /// Degrees right of straight on.
    right: f32,
    /// Degrees up from level.
    up: f32,
    /// The eye's distance, as a fraction of the distance that frames the room.
    distance: f32,
    /// How far the room's middle is moved from where it frames itself, in inches.
    pan: Vec3,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            right: HOME_RIGHT.to_degrees(),
            up: HOME_UP.to_degrees(),
            distance: 1.0,
            pan: Vec3::ZERO,
        }
    }
}

impl Camera {
    /// The eye's direction from the room's middle, and the view's right and up.
    fn directions(self) -> (Vec3, Vec3, Vec3) {
        let (right_sin, right_cos) = self.right.to_radians().sin_cos();
        let (up_sin, up_cos) = self.up.to_radians().sin_cos();
        let back = Vec3::new(up_cos * right_sin, up_sin, up_cos * right_cos);
        let right = Vec3::new(right_cos, 0.0, -right_sin);
        (back, right, back.cross(right))
    }

    /// Applies this frame's drags, scrolls and pinches over `response`, which covers `rect`.
    fn input(&mut self, ui: &Ui, response: &Response, framing: &Framing, rect: Rect) {
        let drag = response.drag_delta();
        if drag != Vec2::ZERO {
            let shift = ui.input(|i| i.modifiers.shift);
            let panning = response.dragged_by(PointerButton::Secondary)
                || response.dragged_by(PointerButton::Middle)
                || (shift && response.dragged_by(PointerButton::Primary));
            if panning {
                self.pan_by(drag, framing, rect.height());
            } else if response.dragged_by(PointerButton::Primary) {
                self.orbit_by(drag);
            }
        }
        if !response.hovered() {
            return;
        }
        let zoom_modifier = ui.ctx().options(|o| o.input_options.zoom_modifier);
        let (scroll, wheel) = ui.input(|i| {
            let mut scroll = Vec2::ZERO;
            let mut wheel = Vec2::ZERO;
            for event in &i.events {
                let Event::MouseWheel {
                    unit,
                    delta,
                    source,
                    modifiers,
                    ..
                } = event
                else {
                    continue;
                };
                // egui turns ctrl or cmd with the wheel into the frame's zoom, which comes in below.
                if modifiers.matches_any(zoom_modifier) {
                    continue;
                }
                let delta = match unit {
                    MouseWheelUnit::Point => *delta,
                    MouseWheelUnit::Line => *delta * POINTS_PER_LINE,
                    MouseWheelUnit::Page => *delta * POINTS_PER_PAGE,
                };
                match source {
                    MouseWheelSource::Wheel => wheel += delta,
                    MouseWheelSource::Trackpad | MouseWheelSource::Momentum => scroll += delta,
                    MouseWheelSource::Unknown => match unit {
                        MouseWheelUnit::Point => scroll += delta,
                        MouseWheelUnit::Line | MouseWheelUnit::Page => wheel += delta,
                    },
                }
            }
            (scroll, wheel)
        });
        self.pan_by(scroll, framing, rect.height());
        let pinch = ui.input(|i| i.zoom_delta());
        self.zoom_by((wheel.y * WHEEL_ZOOM_PER_POINT).exp() * pinch);
    }

    /// Orbits around the room's middle, within the limits that keep the wall behind the cabinets and the floor below them.
    fn orbit_by(&mut self, drag: Vec2) {
        self.right = (self.right - drag.x * ORBIT_PER_POINT).clamp(-MAX_RIGHT, MAX_RIGHT);
        self.up = (self.up + drag.y * ORBIT_PER_POINT).clamp(MIN_UP, MAX_UP);
    }

    /// Moves the point the view looks at with `drag`, so the room follows the pointer.
    fn pan_by(&mut self, drag: Vec2, framing: &Framing, viewport_height: f32) {
        let (_, right, up) = self.directions();
        let scale = 2.0 * self.eye_distance(framing) * (LENS / 2.0).tan() / viewport_height;
        self.pan += up * (drag.y * scale) - right * (drag.x * scale);
    }

    /// Brings the eye `factor` times nearer, within the range that keeps it out of the room.
    fn zoom_by(&mut self, factor: f32) {
        if factor.is_finite() && factor > 0.0 {
            self.distance = (self.distance / factor).clamp(NEAREST, FARTHEST);
        }
    }

    fn eye_distance(&self, framing: &Framing) -> f32 {
        framing.distance * self.distance
    }
}

/// The room's middle and the distance that fits it in a viewport.
#[derive(Clone, Copy, PartialEq)]
struct Framing {
    /// The middle of the room.
    target: Vec3,
    /// The eye's distance from the target at the home view that fits every point.
    distance: f32,
    /// How far the farthest point lies from the target.
    radius: f32,
    /// The viewport's width over its height.
    aspect: f32,
}

impl Framing {
    /// Frames `points` through the home view in a viewport of `aspect`.
    fn new(points: &[Vec3], aspect: f32) -> Self {
        let target = points
            .iter()
            .map(|&p| (p, p))
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
            .map_or(Vec3::ZERO, |(min, max)| (min + max) / 2.0);
        let distance = Self::distance_for(points, target, aspect);
        let radius = points
            .iter()
            .map(|&p| (p - target).length())
            .fold(MIN_DEPTH, f32::max);
        Self {
            target,
            distance,
            radius,
            aspect,
        }
    }

    /// The distance needed to keep every point visible from the home directions.
    fn distance_for(points: &[Vec3], target: Vec3, aspect: f32) -> f32 {
        Self::distance_from(points, target, aspect, Camera::default())
    }

    fn distance_from(points: &[Vec3], target: Vec3, aspect: f32, camera: Camera) -> f32 {
        let (back, right, up) = camera.directions();
        let half_lens = (LENS / 2.0).tan();
        points
            .iter()
            .map(|&p| p - target)
            .fold(MIN_DEPTH, |distance, c| {
                let reach = c.dot(up).abs().max(c.dot(right).abs() / aspect);
                let toward = c.dot(back);
                distance.max(toward + (FRAME_PAD * reach / half_lens).max(MIN_DEPTH))
            })
    }

    fn eye(&self, camera: &Camera) -> Vec3 {
        let (back, _, _) = camera.directions();
        self.target + camera.pan + back * camera.eye_distance(self)
    }

    /// The view of the room from `camera`.
    fn view_proj(&self, camera: &Camera) -> Mat4 {
        let target = self.target + camera.pan;
        let distance = camera.eye_distance(self);
        let near = (distance - self.radius).max(MIN_DEPTH) / 2.0;
        let far = (distance + self.radius).max(near * 2.0) * 2.0;
        glam::camera::rh::proj::directx::perspective(LENS, self.aspect, near, far)
            * glam::camera::rh::view::look_at_mat4(self.eye(camera), target, Vec3::Y)
    }
}

const BIRCH: [f32; 4] = [0.86, 0.76, 0.6, 1.0];
/// Painted warm white, and a little darker in the dark theme.
const FRONT_LIGHT: [f32; 4] = [0.95, 0.92, 0.86, 1.0];
const FRONT_DARK: [f32; 4] = [0.8, 0.77, 0.72, 1.0];
const EDGE_SHADE: f32 = 0.6;

/// The darker shade of `colour` that its box's edges are drawn in.
fn shade([r, g, b, a]: [f32; 4]) -> [f32; 4] {
    [r * EDGE_SHADE, g * EDGE_SHADE, b * EDGE_SHADE, a]
}

/// Lengths reach the GPU as single-precision inches; at kitchen scale that is far finer than a pixel.
fn inches(length: Length) -> f32 {
    length.as_inches_f64() as f32
}

/// The view's texture is in the one format egui shows from wgpu. It holds colours as the shader writes them, and the multisample resolve leaves edge pixels with premultiplied alpha, as egui blends them.
const COLOUR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SAMPLES: u32 = 4;

#[derive(Default)]
pub struct View3d {
    /// Why the view can't draw, once it fails. The view shows it in its place from then on.
    error: Option<String>,
    camera: Camera,
    framing: Option<Framing>,
    transition: Option<(Framing, Framing, f64)>,
    manual_camera: bool,
    displayed: BTreeMap<EntityId, Bounds>,
    destinations: BTreeMap<EntityId, Bounds>,
    animations: BTreeMap<EntityId, Animation>,
    initialized: bool,
}

#[derive(Clone, Copy)]
struct Animation {
    from: Bounds,
    started: f64,
}

impl View3d {
    /// Fills the space left in `ui`, or shows why it can't.
    /// Returns a pick only on a primary click; an empty pick clears selection.
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        render_state: Option<&RenderState>,
        cabinets: &BTreeMap<EntityId, Cabinet>,
        openings: &BTreeMap<EntityId, Opening>,
        selected: &BTreeSet<EntityId>,
    ) -> Option<Option<EntityId>> {
        // On whole pixels, so each pixel of the texture lands on one pixel of the screen.
        let rect = ui
            .available_rect_before_wrap()
            .round_to_pixels(ui.pixels_per_point());
        let mut picked = None;
        if rect.width() >= 1.0 && rect.height() >= 1.0 {
            let scene_shape = ui.painter().add(eframe::egui::Shape::Noop);
            // Interacted without moving the layout on, so an empty kitchen's prompt still fills the view.
            let response = ui.interact(rect, ui.scope_id().with("view3d"), Sense::click_and_drag());
            response.widget_info(|| WidgetInfo::labeled(Role::Image, true, "3D view"));
            let now = ui.input(|input| input.time);
            let targets: BTreeMap<_, _> = layout(cabinets, openings)
                .into_iter()
                .map(|cabinet| (cabinet.id, cabinet.bounds))
                .collect();
            let first_frame = !self.initialized;
            self.initialized = true;
            for (&id, &target) in &targets {
                if first_frame {
                    self.displayed.insert(id, target);
                    self.destinations.insert(id, target);
                } else if self.destinations.get(&id) != Some(&target) {
                    let from = self
                        .displayed
                        .get(&id)
                        .copied()
                        .unwrap_or_else(|| collapsed(target));
                    self.destinations.insert(id, target);
                    self.animations.insert(id, Animation { from, started: now });
                }
            }
            self.displayed.retain(|id, _| targets.contains_key(id));
            self.destinations.retain(|id, _| targets.contains_key(id));
            self.animations.retain(|id, _| targets.contains_key(id));
            let mut starts = BTreeMap::new();
            let mut finished = Vec::new();
            let progress = |id: EntityId, target: Bounds| {
                let animation = self.animations.get(&id).copied();
                let Some(animation) = animation else {
                    return (target, 1.0);
                };
                let elapsed = (now - animation.started).max(0.0);
                let progress = (elapsed / 0.25).min(1.0) as f32;
                if progress >= 1.0 {
                    (target, 1.0)
                } else {
                    (animation.from, progress)
                }
            };
            for (&id, &target) in &targets {
                let destination = self.destinations.get(&id).copied().unwrap_or(target);
                let (from, progress) = progress(id, destination);
                starts.insert(id, (from, progress));
                let done = progress >= 1.0;
                self.displayed
                    .insert(id, interpolate_bounds(from, target, progress));
                if done {
                    finished.push(id);
                }
            }
            for id in finished {
                self.animations.remove(&id);
            }
            if !self.animations.is_empty() {
                ui.ctx().request_repaint();
            }
            let (room, shadows, parts) = furnish_at(
                cabinets,
                openings,
                ui.ctx().theme(),
                &starts,
                selected,
                ui.visuals().selection.stroke.color,
            );
            let corners: Vec<Vec3> = room.iter().flat_map(Instance::corners).collect();
            let reset = (rect.width() >= 118.0 && rect.height() >= 44.0).then(|| {
                let reset_rect = Rect::from_min_size(
                    pos2(rect.right() - 110.0, rect.top() + 8.0),
                    Vec2::new(102.0, 28.0),
                );
                ui.place(reset_rect, Button::new("Reset view"))
            });
            let requested = Framing::new(&corners, rect.aspect_ratio());
            if self.framing.is_none() {
                self.framing = Some(requested);
            }
            let before = self.camera;
            let framing = self.framing.as_ref().copied().unwrap_or(requested);
            self.camera.input(ui, &response, &framing, rect);
            if self.camera != before {
                self.manual_camera = true;
                self.transition = None;
            }
            if !self.manual_camera {
                let displayed = self.framing.unwrap_or(requested);
                let needs_transition = self
                    .transition
                    .as_ref()
                    .is_none_or(|(_, target, _)| *target != requested);
                if displayed != requested && needs_transition {
                    self.transition = Some((displayed, requested, ui.input(|i| i.time)));
                }
                if let Some((from, to, started)) = self.transition {
                    let progress = (3.0 * (ui.input(|i| i.time) - started)).clamp(0.0, 1.0) as f32;
                    let eased = progress * progress * (3.0 - 2.0 * progress);
                    let target = from.target.lerp(to.target, eased);
                    let distance = (from.distance + (to.distance - from.distance) * eased)
                        .max(Framing::distance_for(&corners, target, to.aspect));
                    self.framing = Some(Framing {
                        target,
                        distance,
                        radius: from.radius + (to.radius - from.radius) * eased,
                        aspect: to.aspect,
                    });
                    if progress >= 1.0 {
                        self.framing = Some(to);
                        self.transition = None;
                    } else {
                        ui.ctx().request_repaint();
                    }
                }
            }
            if reset.as_ref().is_some_and(|button| button.clicked())
                || (!ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(Key::Home)))
            {
                self.camera = Camera::default();
                self.manual_camera = false;
                self.transition = None;
                self.framing = Some(requested);
            }
            let mut framing = self.framing.unwrap_or(requested);
            if self.manual_camera {
                // Manual camera placement is stable, but projection follows the live texture aspect.
                framing.aspect = requested.aspect;
                self.framing = Some(framing);
            }
            if response.clicked_by(PointerButton::Primary)
                && let Some(point) = response.interact_pointer_pos()
            {
                picked = Some(pick_cabinet(
                    point,
                    rect,
                    framing.view_proj(&self.camera),
                    &self.displayed,
                ));
            }
            let double_clicked = response.double_clicked_by(PointerButton::Primary);
            let frame_key = !ui.ctx().egui_wants_keyboard_input()
                && ui.input(|i| i.modifiers.is_none() && i.key_pressed(Key::F));
            if double_clicked || frame_key {
                let hit = picked.flatten();
                let points: Vec<_> = self
                    .displayed
                    .iter()
                    .filter(|(id, _)| {
                        if double_clicked {
                            hit.as_ref() == Some(*id)
                        } else {
                            selected.contains(id)
                        }
                    })
                    .flat_map(|(_, bounds)| {
                        box_corners(
                            bounds.min.map(inches).into(),
                            bounds.size.map(inches).into(),
                        )
                    })
                    .collect();
                if !points.is_empty() {
                    framing = Framing::new(&points, requested.aspect);
                    framing.distance = Framing::distance_from(
                        &points,
                        framing.target,
                        framing.aspect,
                        self.camera,
                    );
                    // Keep the whole room within the clipping range even when framing only part of it.
                    framing.radius = corners
                        .iter()
                        .map(|p| p.distance(framing.target))
                        .fold(framing.radius, f32::max);
                    self.camera.pan = Vec3::ZERO;
                    self.camera.distance = 1.0;
                    self.framing = Some(framing);
                    self.manual_camera = true;
                    self.transition = None;
                }
            }
            let view_proj = framing.view_proj(&self.camera);
            if self.error.is_none() {
                let hovered = response
                    .hover_pos()
                    .filter(|&point| {
                        response.contains_pointer()
                            && response.interact_rect.contains(point)
                            && !response.dragged()
                            && !hovered_by_another_control(&response)
                            && reset.as_ref().is_none_or(|button| {
                                !button.clicked() && !button.interact_rect.contains(point)
                            })
                    })
                    .and_then(|point| {
                        pick_visible_cabinet(point, rect, view_proj, &self.displayed, &room)
                    })
                    .and_then(|id| Some((cabinets.get(&id)?, self.displayed.get(&id)?)));
                let scene = Scene {
                    view_proj,
                    room,
                    shadows,
                    parts,
                    outline: hovered.and_then(|(_, bounds)| {
                        Outline::new(
                            bounds,
                            framing.eye(&self.camera),
                            view_proj,
                            ui.visuals().selection.stroke.color,
                            ui.pixels_per_point(),
                        )
                    }),
                };
                let pixels = (rect.size() * ui.pixels_per_point())
                    .round()
                    .max(Vec2::splat(1.0));
                let drawn = render_state
                    .ok_or_else(|| "the window has no wgpu renderer".to_owned())
                    .and_then(|render_state| {
                        draw(render_state, &scene, [pixels.x as u32, pixels.y as u32])
                    });
                match drawn {
                    Ok(texture) => {
                        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                        ui.painter().set(
                            scene_shape,
                            eframe::egui::Shape::image(texture, rect, uv, Color32::WHITE),
                        );
                        if let Some((cabinet, _)) = hovered {
                            Tooltip::for_widget(&response)
                                .at_pointer()
                                .gap(12.0)
                                .show(|ui| cabinet_tooltip(ui, cabinet));
                        }
                    }
                    Err(error) => self.error = Some(error),
                }
            }
        }
        if let Some(error) = &self.error {
            Frame::NONE.inner_margin(SPACE_4).show(ui, |ui| {
                let message = format!("The 3D view could not draw: {error}");
                ui.colored_label(ui.visuals().error_fg_color, message);
            });
        }
        picked
    }
}

fn cabinet_tooltip(ui: &mut Ui, cabinet: &Cabinet) {
    let size = cabinet.spec.size;
    let dimensions = format!("{} × {} × {}", size.width, size.height, size.depth);
    let galley = ui.painter().layout_no_wrap(
        dimensions,
        eframe::egui::TextStyle::Body.resolve(ui.style()),
        ui.visuals().text_color(),
    );
    // Don't inherit a narrow wrap width when the pointer is near the window edge.
    ui.set_min_width(galley.size().x);
    ui.strong(&cabinet.spec.name);
    ui.add(eframe::egui::Label::new(galley));
}

fn hovered_by_another_control(response: &Response) -> bool {
    // egui can give a covering button the click hit while the viewport still gets the drag hit.
    let hovered = response
        .ctx
        .interaction_snapshot(|hits| hits.hovered.clone());
    hovered
        .into_iter()
        .filter(|&id| id != response.id)
        .any(|id| {
            response.ctx.read_response(id).is_some_and(|other| {
                (other.sense.senses_click() || other.sense.senses_drag())
                    && other
                        .hover_pos()
                        .is_some_and(|point| other.interact_rect.contains(point))
            })
        })
}

fn pick_cabinet(
    point: eframe::egui::Pos2,
    viewport: Rect,
    view_proj: Mat4,
    bounds: &BTreeMap<EntityId, Bounds>,
) -> Option<EntityId> {
    pick_visible_cabinet(point, viewport, view_proj, bounds, &[])
}

fn pick_visible_cabinet(
    point: eframe::egui::Pos2,
    viewport: Rect,
    view_proj: Mat4,
    bounds: &BTreeMap<EntityId, Bounds>,
    opaque_room: &[Instance],
) -> Option<EntityId> {
    let ndc = Vec2::new(
        (point.x - viewport.left()) / viewport.width() * 2.0 - 1.0,
        1.0 - (point.y - viewport.top()) / viewport.height() * 2.0,
    );
    let inverse = view_proj.inverse();
    let near = inverse.project_point3(Vec3::new(ndc.x, ndc.y, 0.0));
    let far = inverse.project_point3(Vec3::new(ndc.x, ndc.y, 1.0));
    let segment = far - near;
    let direction = segment.try_normalize()?;
    let reach = segment.length();
    let first_slab = opaque_room
        .iter()
        .filter_map(|slab| {
            let min = Vec3::from(slab.min);
            ray_box(near, direction, min, min + Vec3::from(slab.size))
        })
        .fold(f32::INFINITY, f32::min);
    bounds
        .iter()
        .filter_map(|(&id, bounds)| {
            let min = bounds.min.map(inches).into();
            let size: Vec3 = bounds.size.map(inches).into();
            ray_box(near, direction, min, min + size)
                .filter(|&distance| distance <= reach && distance < first_slab)
                .map(|distance| (id, distance))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
}

fn ray_box(origin: Vec3, direction: Vec3, min: Vec3, max: Vec3) -> Option<f32> {
    let mut entry: f32 = 0.0;
    let mut exit = f32::INFINITY;
    for axis in 0..3 {
        if direction[axis].abs() < f32::EPSILON {
            if origin[axis] < min[axis] || origin[axis] > max[axis] {
                return None;
            }
        } else {
            let a = (min[axis] - origin[axis]) / direction[axis];
            let b = (max[axis] - origin[axis]) / direction[axis];
            entry = entry.max(a.min(b));
            exit = exit.min(a.max(b));
            if entry > exit {
                return None;
            }
        }
    }
    Some(entry)
}

/// Draws `scene` into the view's texture at `size` physical pixels and returns the texture for egui to show.
fn draw(render_state: &RenderState, scene: &Scene, size: [u32; 2]) -> Result<TextureId, String> {
    let device = &render_state.device;
    let mut renderer = render_state.renderer.write();
    // One `Gpu` per window, kept in egui's callback resources so every job view shares it. It leaves the map while it draws, since drawing also registers its texture with the renderer.
    let mut gpu = match renderer.callback_resources.remove::<Gpu>() {
        Some(gpu) => gpu,
        None => captured(device, || Gpu::new(device))?,
    };
    let drawn = captured(device, || {
        gpu.draw(device, &render_state.queue, &mut renderer, scene, size)
    });
    renderer.callback_resources.insert(gpu);
    drawn
}

/// Runs `f`, returning every GPU error it causes instead of handing them to wgpu, which panics on errors nobody captures.
fn captured<T>(device: &wgpu::Device, f: impl FnOnce() -> T) -> Result<T, String> {
    let scopes = [
        wgpu::ErrorFilter::Validation,
        wgpu::ErrorFilter::OutOfMemory,
        wgpu::ErrorFilter::Internal,
    ]
    .map(|filter| device.push_error_scope(filter));
    let value = f();
    // Native wgpu settles a scope as it pops, so one poll answers without an async runtime. Scopes pop in reverse.
    let errors: Vec<String> = scopes
        .into_iter()
        .rev()
        .filter_map(|scope| {
            let mut popped = std::pin::pin!(scope.pop());
            match popped
                .as_mut()
                .poll(&mut Context::from_waker(Waker::noop()))
            {
                Poll::Ready(error) => error.map(|e| e.to_string()),
                Poll::Pending => Some("the GPU did not answer".to_owned()),
            }
        })
        .collect();
    if errors.is_empty() {
        Ok(value)
    } else {
        Err(errors.join("\n"))
    }
}

/// Matches `Uniforms` in the shader, padded to its 16-byte alignment.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    view_proj: [f32; 16],
    viewport: [f32; 2],
    _pad: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FaceVertex {
    position: [f32; 3],
    normal: [f32; 3],
}

/// A corner of the quad that draws the unit cube's edge from `a` to `b`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct EdgeVertex {
    a: [f32; 3],
    b: [f32; 3],
    along: f32,
    side: f32,
}

/// The unit cube's faces, each wound counter-clockwise seen from outside.
fn cube_faces() -> (Vec<FaceVertex>, Vec<u16>) {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for normal in [
        Vec3::X,
        Vec3::NEG_X,
        Vec3::Y,
        Vec3::NEG_Y,
        Vec3::Z,
        Vec3::NEG_Z,
    ] {
        let u = normal.any_orthonormal_vector();
        let v = normal.cross(u);
        let centre = Vec3::splat(0.5) + normal * 0.5;
        let first = vertices.len() as u16;
        for (a, b) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
            vertices.push(FaceVertex {
                position: (centre + u * a + v * b).into(),
                normal: normal.into(),
            });
        }
        indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
    }
    (vertices, indices)
}

fn cube_edge_corners() -> impl Iterator<Item = (usize, usize)> {
    (0..8).flat_map(|a| {
        [1, 2, 4]
            .into_iter()
            .filter(move |&axis| a & axis == 0)
            .map(move |axis| (a, a | axis))
    })
}

/// Two triangles widen an edge to a quad, with one vertex per `(along, side)` pair.
fn edge_quad(a: Vec3, b: Vec3, width: f32) -> [EdgeVertex; 6] {
    [
        (0.0, -1.0),
        (1.0, -1.0),
        (1.0, 1.0),
        (0.0, -1.0),
        (1.0, 1.0),
        (0.0, 1.0),
    ]
    .map(|(along, side)| EdgeVertex {
        a: a.into(),
        b: b.into(),
        along,
        side: side * width,
    })
}

fn cube_edges() -> Vec<EdgeVertex> {
    cube_edge_corners()
        .flat_map(|(a, b)| edge_quad(unit_corner(a), unit_corner(b), 1.0))
        .collect()
}

struct Outline {
    instance: Instance,
    vertices: Vec<EdgeVertex>,
}

impl Outline {
    fn new(
        bounds: &Bounds,
        eye: Vec3,
        view_proj: Mat4,
        colour: Color32,
        scale: f32,
    ) -> Option<Self> {
        let min = Vec3::from(bounds.min.map(inches));
        let size = Vec3::from(bounds.size.map(inches));
        if size.min_element() <= 0.0 {
            return None;
        }
        let low = eye.cmplt(min).bitmask();
        let high = eye.cmpgt(min + size).bitmask();
        let vertices: Vec<_> = cube_edge_corners()
            .filter_map(|(a, b)| {
                // Only an edge between one front-facing and one back-facing face is on the silhouette.
                let fixed = !(a ^ b) as u32;
                let visible = (low & !(a as u32)) | (high & a as u32);
                if (visible & fixed).count_ones() != 1 {
                    return None;
                }
                let (a, b) = (unit_corner(a), unit_corner(b));
                // Clip to the near plane before the edge shader divides by w to widen the line.
                // The render pass clips the remaining planes and depth-tests against the scene.
                let depth = |p: Vec3| (view_proj * (min + size * p).extend(1.0)).z;
                let (za, zb) = (depth(a), depth(b));
                let (a, b) = match (za < 0.0, zb < 0.0) {
                    (true, true) => return None,
                    (true, false) => (a.lerp(b, za / (za - zb)), b),
                    (false, true) => (a, b.lerp(a, zb / (zb - za))),
                    (false, false) => (a, b),
                };
                Some(edge_quad(a, b, 2.5 * scale))
            })
            .flatten()
            .collect();
        (!vertices.is_empty()).then(|| Self {
            instance: Instance {
                min: min.into(),
                size: size.into(),
                face: [0.0; 4],
                edge: colour.to_array().map(|channel| f32::from(channel) / 255.0),
            },
            vertices,
        })
    }
}

/// The view's pipelines, buffers and texture.
struct Gpu {
    faces: wgpu::RenderPipeline,
    edges: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    bind: wgpu::BindGroup,
    face_vertices: wgpu::Buffer,
    face_indices: wgpu::Buffer,
    face_index_count: u32,
    edge_vertices: wgpu::Buffer,
    edge_vertex_count: u32,
    outline_vertices: wgpu::Buffer,
    instances: wgpu::Buffer,
    /// Made at the view's size on first draw, and again whenever the size changes.
    target: Option<Target>,
}

/// What the view draws into, `size` physical pixels: multisampled colour and depth, resolved into the texture egui shows.
struct Target {
    size: [u32; 2],
    colour: wgpu::TextureView,
    depth: wgpu::TextureView,
    resolved: wgpu::TextureView,
    texture: TextureId,
}

impl Target {
    /// Registers the resolved texture with egui as `texture`, or as a new texture when `None`.
    fn new(
        device: &wgpu::Device,
        renderer: &mut egui_wgpu::Renderer,
        size: [u32; 2],
        texture: Option<TextureId>,
    ) -> Self {
        let view = |label, format, sample_count, usage| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: size[0],
                        height: size[1],
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        let resolved = view(
            "view3d",
            COLOUR,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let filter = wgpu::FilterMode::Linear;
        let texture = match texture {
            Some(id) => {
                renderer.update_egui_texture_from_wgpu_texture(device, &resolved, filter, id);
                id
            }
            None => renderer.register_native_texture(device, &resolved, filter),
        };
        Target {
            size,
            colour: view(
                "view3d samples",
                COLOUR,
                SAMPLES,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            ),
            depth: view(
                "view3d depth",
                DEPTH,
                SAMPLES,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            ),
            resolved,
            texture,
        }
    }
}

impl Gpu {
    fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("view3d"),
            source: wgpu::ShaderSource::Wgsl(include_str!("view3d.wgsl").into()),
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("view3d uniforms"),
            size: size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("view3d"),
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
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("view3d"),
            layout: &bind_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("view3d"),
            bind_group_layouts: &[Some(&bind_layout)],
            immediate_size: 0,
        });
        let instance_attributes = wgpu::vertex_attr_array![
            2 => Float32x3, 3 => Float32x3, 4 => Float32x4, 5 => Float32x4
        ];
        let face_attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];
        let edge_attributes = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32x3, 6 => Float32, 7 => Float32
        ];
        let pipeline = |label: &str,
                        entry: (&str, &str),
                        vertex: wgpu::VertexBufferLayout,
                        cull_mode: Option<wgpu::Face>,
                        bias: wgpu::DepthBiasState| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(entry.0),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[
                        Some(vertex),
                        Some(wgpu::VertexBufferLayout {
                            array_stride: size_of::<Instance>() as u64,
                            step_mode: wgpu::VertexStepMode::Instance,
                            attributes: &instance_attributes,
                        }),
                    ],
                },
                primitive: wgpu::PrimitiveState {
                    cull_mode,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: wgpu::StencilState::default(),
                    bias,
                }),
                multisample: wgpu::MultisampleState {
                    count: SAMPLES,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(entry.1),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: COLOUR,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        // Faces sit a little deeper than their edges, so every edge wins the depth test against its own faces. Depth bias works only on triangles, and a zero clamp keeps it working on GLES.
        let faces = pipeline(
            "view3d faces",
            ("vs_face", "fs_face"),
            wgpu::VertexBufferLayout {
                array_stride: size_of::<FaceVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &face_attributes,
            },
            Some(wgpu::Face::Back),
            wgpu::DepthBiasState {
                constant: 4,
                slope_scale: 2.0,
                clamp: 0.0,
            },
        );
        let edges = pipeline(
            "view3d edges",
            ("vs_edge", "fs_edge"),
            wgpu::VertexBufferLayout {
                array_stride: size_of::<EdgeVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &edge_attributes,
            },
            None,
            wgpu::DepthBiasState::default(),
        );
        let (face_vertices, face_indices) = cube_faces();
        let edge_vertices = cube_edges();
        let buffer = |label, contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        Gpu {
            faces,
            edges,
            uniforms,
            bind,
            face_vertices: buffer(
                "view3d face vertices",
                bytemuck::cast_slice(&face_vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            face_indices: buffer(
                "view3d face indices",
                bytemuck::cast_slice(&face_indices),
                wgpu::BufferUsages::INDEX,
            ),
            face_index_count: face_indices.len() as u32,
            edge_vertices: buffer(
                "view3d edge vertices",
                bytemuck::cast_slice(&edge_vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            edge_vertex_count: edge_vertices.len() as u32,
            outline_vertices: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("view3d outline vertices"),
                size: (edge_vertices.len() * size_of::<EdgeVertex>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            instances: instance_buffer(device, INSTANCE_BUFFER_START),
            target: None,
        }
    }

    /// Draws `scene` into the view's texture, made anew whenever `size` changes, and returns the texture.
    fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        renderer: &mut egui_wgpu::Renderer,
        scene: &Scene,
        size: [u32; 2],
    ) -> TextureId {
        let target = match self.target.take() {
            Some(target) if target.size == size => target,
            old => Target::new(device, renderer, size, old.map(|t| t.texture)),
        };
        let uniforms = Uniforms {
            view_proj: scene.view_proj.to_cols_array(),
            viewport: size.map(|s| s as f32),
            _pad: [0.0; 2],
        };
        queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&uniforms));
        let room: &[u8] = bytemuck::cast_slice(&scene.room);
        let shadows: &[u8] = bytemuck::cast_slice(&scene.shadows);
        let parts: &[u8] = bytemuck::cast_slice(&scene.parts);
        let outline_offset = (room.len() + shadows.len() + parts.len()) as u64;
        let needed = outline_offset
            + scene
                .outline
                .as_ref()
                .map_or(0, |_| size_of::<Instance>() as u64);
        if needed > self.instances.size() {
            self.instances = instance_buffer(device, needed.next_power_of_two());
        }
        queue.write_buffer(&self.instances, 0, room);
        if !shadows.is_empty() {
            queue.write_buffer(&self.instances, room.len() as u64, shadows);
        }
        if !parts.is_empty() {
            queue.write_buffer(&self.instances, (room.len() + shadows.len()) as u64, parts);
        }
        if let Some(outline) = &scene.outline {
            queue.write_buffer(
                &self.instances,
                outline_offset,
                bytemuck::bytes_of(&outline.instance),
            );
            queue.write_buffer(
                &self.outline_vertices,
                0,
                bytemuck::cast_slice(&outline.vertices),
            );
        }
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("view3d"),
        });
        {
            // Only the resolved texture outlives the pass.
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("view3d"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.colour,
                    depth_slice: None,
                    resolve_target: Some(&target.resolved),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &target.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            // The room comes first in the buffer, and only the parts after it have edges.
            let first_shadow = scene.room.len() as u32;
            let first_part = first_shadow + scene.shadows.len() as u32;
            let count = first_part + scene.parts.len() as u32;
            pass.set_bind_group(0, &self.bind, &[]);
            pass.set_vertex_buffer(1, self.instances.slice(..));
            pass.set_pipeline(&self.faces);
            pass.set_vertex_buffer(0, self.face_vertices.slice(..));
            pass.set_index_buffer(self.face_indices.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..self.face_index_count, 0, 0..count);
            pass.set_pipeline(&self.edges);
            pass.set_vertex_buffer(0, self.edge_vertices.slice(..));
            pass.draw(0..self.edge_vertex_count, first_part..count);
            if let Some(outline) = &scene.outline {
                pass.set_vertex_buffer(0, self.outline_vertices.slice(..));
                pass.draw(0..outline.vertices.len() as u32, count..count + 1);
            }
        }
        queue.submit([encoder.finish()]);
        let texture = target.texture;
        self.target = Some(target);
        texture
    }
}

/// Room for a small kitchen's parts; the buffer doubles past it.
const INSTANCE_BUFFER_START: u64 = 256 * size_of::<Instance>() as u64;

fn instance_buffer(device: &wgpu::Device, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("view3d instances"),
        size,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use eframe::egui::{Modifiers, PointerButton, Pos2, TouchPhase, pos2, vec2};
    use egui_kittest::{Harness, kittest::Queryable as _};
    use kaleidoscope_doc::EntityId;
    use kaleidoscope_library::cabinet_templates;
    use kaleidoscope_model::{OpeningSpec, Position};

    use super::*;

    #[test]
    fn ray_box_handles_hit_miss_parallel_and_grazing_rays() {
        let unit_min = Vec3::ZERO;
        let unit_max = Vec3::ONE;
        assert_eq!(
            ray_box(Vec3::new(0.5, 0.5, -3.0), Vec3::Z, unit_min, unit_max),
            Some(3.0)
        );
        assert_eq!(
            ray_box(Vec3::new(2.0, 2.0, -3.0), Vec3::Z, unit_min, unit_max),
            None
        );
        assert_eq!(
            ray_box(
                Vec3::new(0.0, 0.5, -1.0),
                Vec3::new(0.0, 0.0, 1.0),
                unit_min,
                unit_max
            ),
            Some(1.0)
        );
        assert_eq!(
            ray_box(Vec3::new(-1.0, 0.5, 0.5), Vec3::X, unit_min, unit_max),
            Some(1.0)
        );
    }

    #[test]
    fn picking_overlapping_cabinets_prefers_the_nearest_not_the_first_id() {
        let near_id = EntityId::from_u128(2);
        let far_id = EntityId::from_u128(1);
        let bounds = |z| Bounds {
            min: [
                Length::ZERO,
                Length::ZERO,
                Length::from_inches_f64(z).unwrap(),
            ],
            size: [Length::from_inches_f64(0.125).unwrap(); 3],
        };
        let cabinets = BTreeMap::from([(far_id, bounds(0.75)), (near_id, bounds(0.25))]);
        let viewport = Rect::from_min_size(pos2(30.0, 20.0), vec2(200.0, 100.0));
        // Under the identity projection, screen center is the corner shared by both silhouettes.
        assert_eq!(
            pick_cabinet(viewport.center(), viewport, Mat4::IDENTITY, &cabinets),
            Some(near_id)
        );
        assert_eq!(
            pick_cabinet(viewport.left_top(), viewport, Mat4::IDENTITY, &cabinets),
            None
        );
        let clipped = BTreeMap::from([(far_id, bounds(1.25))]);
        assert_eq!(
            pick_cabinet(viewport.center(), viewport, Mat4::IDENTITY, &clipped),
            None
        );
    }

    fn template(name: &str) -> Cabinet {
        let templates = cabinet_templates().unwrap();
        Cabinet::from_template(templates.iter().find(|t| t.name == name).unwrap())
    }

    fn base() -> Cabinet {
        template("Base, 1 door")
    }

    fn wall() -> Cabinet {
        template("Wall, 2 doors")
    }

    fn tall() -> Cabinet {
        template("Tall pantry")
    }

    /// Cabinets keyed by IDs that sort in the order given, as UUIDv7 IDs sort in creation order.
    fn kitchen(cabinets: impl IntoIterator<Item = Cabinet>) -> BTreeMap<EntityId, Cabinet> {
        (1..).map(EntityId::from_u128).zip(cabinets).collect()
    }

    /// An opening on the first cabinet, which takes an equal share of the front.
    fn opening(kind: &str, doors: u8) -> Opening {
        Opening {
            cabinet: EntityId::from_u128(1),
            position: Position::first(),
            spec: OpeningSpec {
                kind: kind.into(),
                doors,
                height: None,
            },
        }
    }

    fn openings(openings: impl IntoIterator<Item = Opening>) -> BTreeMap<EntityId, Opening> {
        (100..).map(EntityId::from_u128).zip(openings).collect()
    }

    /// `cabinets` with `openings` in a room of `theme`, in a viewport of `aspect`, seen from `camera`.
    fn framed(
        cabinets: &BTreeMap<EntityId, Cabinet>,
        openings: &BTreeMap<EntityId, Opening>,
        aspect: f32,
        theme: Theme,
        camera: &Camera,
    ) -> Scene {
        let (room, shadows, parts) = furnish(cabinets, openings, theme);
        let corners: Vec<Vec3> = room.iter().flat_map(Instance::corners).collect();
        let framing = Framing::new(&corners, aspect);
        Scene {
            view_proj: framing.view_proj(camera),
            room,
            shadows,
            parts,
            outline: None,
        }
    }

    fn scene(cabinets: &BTreeMap<EntityId, Cabinet>) -> Scene {
        framed(
            cabinets,
            &BTreeMap::new(),
            1.6,
            Theme::Light,
            &Camera::default(),
        )
    }

    #[test]
    fn shadows_follow_contiguous_groups_and_resize_with_cabinets() {
        let mut cabinets = kitchen([base(), wall(), base()]);
        let before = scene(&cabinets);
        assert_eq!(before.shadows.len(), 2);
        assert_eq!(before.shadows[0].min, [-4.0, 0.01, 0.0]);
        assert_eq!(before.shadows[0].size, [56.0, 0.0, 32.0]);
        assert_eq!(before.shadows[1].min, [-4.0, 46.0, 0.01]);
        cabinets.values_mut().next().unwrap().spec.size.width =
            Length::from_inches_f64(30.0).unwrap();
        let after = scene(&cabinets);
        assert_eq!(after.shadows.len(), 2);
        assert_eq!(after.shadows[0].size, [62.0, 0.0, 32.0]);
        assert_eq!(after.shadows[1].min, before.shadows[1].min);
    }

    #[test]
    fn floor_shadows_follow_each_depth_and_only_feather_exposed_sides() {
        let mut shallow = base();
        shallow.spec.size.depth = Length::from_inches_f64(12.0).unwrap();
        let mut deep = base();
        deep.spec.size.depth = Length::from_inches_f64(24.0).unwrap();
        let mut cabinets = kitchen([shallow, deep]);
        let shadows = scene(&cabinets).shadows;

        assert_eq!(shadows.len(), 2);
        assert_eq!(shadows[0].min, [-4.0, 0.01, 0.0]);
        assert_eq!(shadows[0].size, [28.0, 0.0, 20.0]);
        assert_eq!(shadows[0].edge, [1.0, 0.0, 0.0, 0.0]);
        assert_eq!(shadows[1].min, [24.0, 0.01, 0.0]);
        assert_eq!(shadows[1].size, [28.0, 0.0, 32.0]);
        assert_eq!(shadows[1].edge, [0.0, 1.0, 0.0, 0.0]);

        cabinets.values_mut().next().unwrap().spec.size.depth =
            Length::from_inches_f64(16.0).unwrap();
        let edited = scene(&cabinets).shadows;
        assert_eq!(edited[0].size, [28.0, 0.0, 24.0]);
        assert_eq!(edited[1].size, shadows[1].size);
    }

    #[test]
    fn every_part_in_the_room_draws_as_a_birch_box() {
        let cabinets = kitchen([base(), wall(), tall()]);
        let boxes: Vec<_> = layout(&cabinets, &BTreeMap::new())
            .into_iter()
            .flat_map(|c| c.part_boxes)
            .map(|b| (b.min.map(inches), b.size.map(inches)))
            .collect();
        let parts = scene(&cabinets).parts;
        let drawn: Vec<_> = parts.iter().map(|p| (p.min, p.size)).collect();
        assert_eq!(drawn, boxes);
        assert!(parts.iter().all(|p| p.face == BIRCH), "{parts:?}");
    }

    #[test]
    fn fronts_paint_warm_white_and_darken_a_little_in_the_dark_theme() {
        let cabinets = kitchen([base()]);
        let openings = openings([opening("doors", 1)]);
        let front = |scene: &Scene, colour: [f32; 4]| {
            scene.parts.iter().filter(|p| p.face == colour).count()
        };
        let light = framed(&cabinets, &openings, 1.6, Theme::Light, &Camera::default());
        let dark = framed(&cabinets, &openings, 1.6, Theme::Dark, &Camera::default());
        assert_eq!(front(&light, FRONT_LIGHT), 1);
        assert_eq!(front(&dark, FRONT_DARK), 1);
        let lightness = |colour: [f32; 4]| colour[..3].iter().sum::<f32>();
        assert!(lightness(FRONT_DARK) < lightness(FRONT_LIGHT));
        assert!(lightness(FRONT_DARK) > lightness(FRONT_LIGHT) / 2.0);
    }

    #[test]
    fn selected_cabinet_edges_take_the_accent_and_fronts_take_more_tint() {
        let cabinets = kitchen([base(), wall()]);
        let openings = openings([opening("doors", 1)]);
        let id = *cabinets.keys().next().unwrap();
        let accent = Color32::from_rgb(0, 128, 255);
        let (room, shadows, plain) = furnish(&cabinets, &openings, Theme::Light);
        let (tinted_room, tinted_shadows, tinted) = furnish_at(
            &cabinets,
            &openings,
            Theme::Light,
            &BTreeMap::new(),
            &BTreeSet::from([id]),
            accent,
        );
        let selected = layout(&cabinets, &openings);
        let n = selected[0].part_boxes.len() + selected[0].front_boxes.len();
        assert_eq!(selected[0].front_boxes.len(), 1);
        assert_eq!(tinted_room, room);
        assert_eq!(tinted_shadows, shadows);
        assert_eq!(tinted[n..], plain[n..]);
        for (before, after) in plain[..n].iter().zip(&tinted[..n]) {
            assert_eq!(after.edge, [0.0, 128.0 / 255.0, 1.0, 1.0]);
            assert_eq!(after.min, before.min);
            assert_eq!(after.size, before.size);
            let tint = 1.0 - after.face[0] / before.face[0];
            let range = if before.face == BIRCH {
                0.05..0.16
            } else {
                0.25..0.45
            };
            assert!(range.contains(&tint), "unexpected tint: {tint}");
        }
    }

    #[test]
    fn adding_or_removing_a_front_shows_in_the_very_next_frame() {
        let cabinets = kitchen([base()]);
        let bare = scene(&cabinets);
        let fronted = framed(
            &cabinets,
            &openings([opening("doors", 1)]),
            1.6,
            Theme::Light,
            &Camera::default(),
        );
        assert_eq!(fronted.parts.len(), bare.parts.len() + 4);
        assert_eq!(scene(&cabinets).parts, bare.parts);
    }

    #[test]
    fn pulls_follow_fronts_and_use_the_reported_hole_spacing() {
        for (cabinet, kind, doors) in [
            (base(), "drawer", 1),
            (base(), "doors", 2),
            (wall(), "doors", 2),
            (tall(), "doors", 1),
        ] {
            let cabinets = kitchen([cabinet]);
            let openings = openings([opening(kind, doors)]);
            let placed = layout(&cabinets, &openings);
            let cab = &placed[0];
            let light = framed(&cabinets, &openings, 1.6, Theme::Light, &Camera::default());
            let dark = framed(&cabinets, &openings, 1.6, Theme::Dark, &Camera::default());
            let first = cab.part_boxes.len() + cab.front_boxes.len();
            let pulls = &light.parts[first..];
            assert_eq!(pulls.len(), 3 * cab.front_boxes.len());
            for ((boxes, dark_boxes), front) in pulls
                .as_chunks::<3>()
                .0
                .iter()
                .zip(dark.parts[first..].as_chunks::<3>().0)
                .zip(&cab.front_boxes)
            {
                let [x, y, z] = front.min.map(inches);
                let [w, h, t] = front.size.map(inches);
                let [a, b, bar] = boxes;
                let [axis, other] = if front.drawer { [0, 1] } else { [1, 0] };
                let center = |part: &Instance, i| part.min[i] + part.size[i] / 2.0;
                let close = |actual: f32, expected: f32| {
                    assert!(
                        (actual - expected).abs() < 0.00002,
                        "{actual} != {expected}"
                    )
                };
                let expected_spacing = if front.drawer { 192.0 } else { 128.0 } / 25.4;
                close(center(b, axis) - center(a, axis), expected_spacing);
                close(bar.size[axis], expected_spacing + 1.5);
                close(a.min[2], z + t);
                close(bar.min[2] + bar.size[2], z + t + 1.25);
                if front.drawer {
                    close(center(bar, axis), x + w / 2.0);
                    close(center(bar, other), y + h / 2.0);
                } else {
                    close(
                        center(bar, other),
                        if front.right_leaf {
                            x + 1.5
                        } else {
                            x + w - 1.5
                        },
                    );
                    let height = if inches(cab.bounds.size[1]) > 60.0 {
                        36.0
                    } else if cab.run == Run::Wall {
                        y + 6.0
                    } else {
                        y + h - 6.0
                    };
                    close(center(bar, axis), height);
                }
                assert!(bar.face[0] > dark_boxes[2].face[0]);
            }
        }
    }

    #[test]
    fn edges_are_a_darker_shade_of_their_box() {
        for Instance { face, edge, .. } in scene(&kitchen([base()])).parts {
            let shade = edge[0] / face[0];
            assert!(shade < 0.9, "edge {edge:?} on face {face:?}");
            for c in 1..3 {
                assert!(
                    (edge[c] / face[c] - shade).abs() < 1e-6,
                    "the same hue: edge {edge:?} on face {face:?}"
                );
            }
            assert_eq!(edge[3], face[3]);
        }
    }

    /// The least and greatest corners of `b`.
    fn extent(b: &Instance) -> (Vec3, Vec3) {
        let min = Vec3::from(b.min);
        (min, min + Vec3::from(b.size))
    }

    /// Kitchens from empty to long, tall and deep.
    fn kitchens() -> Vec<BTreeMap<EntityId, Cabinet>> {
        let mut big = tall();
        big.spec.size.height = Length::from_inches_f64(120.0).unwrap();
        big.spec.size.depth = Length::from_inches_f64(40.0).unwrap();
        let long = [base(), wall(), tall(), wall()]
            .into_iter()
            .cycle()
            .take(12);
        vec![
            kitchen([]),
            kitchen([base()]),
            kitchen(long),
            kitchen([wall(), big]),
        ]
    }

    #[test]
    fn production_view_glides_retargets_and_settles() {
        let context = eframe::egui::Context::default();
        let mut view = View3d::default();
        let mut cabinets = kitchen([base(), base()]);
        let openings = BTreeMap::new();
        let frame = |time: f64, view: &mut View3d, cabinets: &BTreeMap<EntityId, Cabinet>| {
            let mut output = context.run_ui(
                eframe::egui::RawInput {
                    time: Some(time),
                    ..Default::default()
                },
                |ui| {
                    view.ui(ui, None, cabinets, &openings, &BTreeSet::new());
                },
            );
            output.textures_delta.clear();
        };
        frame(0.0, &mut view, &BTreeMap::new());
        frame(0.01, &mut view, &cabinets);
        let id = EntityId::from_u128(1);
        assert_eq!(view.displayed[&id].size[0], Length::ZERO);
        assert_eq!(view.displayed[&id].min, view.destinations[&id].min);
        frame(0.27, &mut view, &cabinets);
        assert_eq!(view.displayed, view.destinations);
        let first = view.displayed.clone();
        cabinets
            .get_mut(&EntityId::from_u128(1))
            .unwrap()
            .spec
            .size
            .width = Length::from_inches_f64(40.0).unwrap();
        frame(0.3, &mut view, &cabinets);
        assert!(!view.animations.is_empty());
        frame(0.4, &mut view, &cabinets);
        let moving = view.displayed[&EntityId::from_u128(1)];
        assert_ne!(moving, first[&EntityId::from_u128(1)]);
        cabinets
            .get_mut(&EntityId::from_u128(1))
            .unwrap()
            .spec
            .size
            .width = Length::from_inches_f64(20.0).unwrap();
        frame(0.5, &mut view, &cabinets);
        assert_eq!(view.animations[&EntityId::from_u128(1)].from, moving);
        frame(0.8, &mut view, &cabinets);
        assert!(view.animations.is_empty());
        assert_eq!(view.displayed, view.destinations);
    }

    #[test]
    fn a_new_cabinet_starts_collapsed_at_its_left_edge() {
        let target = Bounds {
            min: [
                Length::from_nm(10),
                Length::from_nm(20),
                Length::from_nm(30),
            ],
            size: [
                Length::from_nm(40),
                Length::from_nm(50),
                Length::from_nm(60),
            ],
        };
        let start = collapsed(target);
        assert_eq!(start.min, target.min);
        assert_eq!(start.size, [Length::ZERO, target.size[1], target.size[2]]);
    }

    #[test]
    fn cabinet_bounds_interpolate_size_and_movement() {
        let from = Bounds {
            min: [Length::ZERO; 3],
            size: [Length::from_nm(10); 3],
        };
        let to = Bounds {
            min: [Length::from_nm(20); 3],
            size: [Length::from_nm(30); 3],
        };
        assert_eq!(
            interpolate_bounds(from, to, 0.5),
            Bounds {
                min: [Length::from_nm(10); 3],
                size: [Length::from_nm(20); 3],
            }
        );
    }

    #[test]
    fn interrupted_glide_can_retarget_from_its_displayed_bounds() {
        let first = Bounds {
            min: [Length::ZERO; 3],
            size: [Length::from_nm(10); 3],
        };
        let target = Bounds {
            min: [Length::from_nm(20); 3],
            size: [Length::from_nm(30); 3],
        };
        let displayed = interpolate_bounds(first, target, 0.4);
        let next = Bounds {
            min: [Length::from_nm(5); 3],
            size: [Length::from_nm(15); 3],
        };
        assert_eq!(interpolate_bounds(displayed, next, 0.0), displayed);
        assert_eq!(interpolate_bounds(displayed, next, 1.0), next);
    }

    #[test]
    fn the_floor_and_wall_reach_past_every_cabinet_standing_on_and_against_them() {
        for cabinets in kitchens() {
            let scene = scene(&cabinets);
            let [floor, wall] = scene.room.each_ref().map(extent);
            assert_eq!(floor.1.y, 0.0, "the floor's top");
            assert_eq!(wall.1.z, 0.0, "the wall's face");
            for part in &scene.parts {
                let (min, max) = extent(part);
                assert!(
                    floor.0.x < min.x && max.x < floor.1.x && max.z < floor.1.z,
                    "{part:?} off the floor {floor:?}"
                );
                assert!(
                    wall.0.x < min.x && max.x < wall.1.x && max.y < wall.1.y,
                    "{part:?} past the wall {wall:?}"
                );
            }
        }
    }

    #[test]
    fn the_floor_and_wall_darken_in_the_dark_theme_and_the_birch_stays() {
        let cabinets = kitchen([base(), wall()]);
        let light = framed(
            &cabinets,
            &BTreeMap::new(),
            1.6,
            Theme::Light,
            &Camera::default(),
        );
        let dark = framed(
            &cabinets,
            &BTreeMap::new(),
            1.6,
            Theme::Dark,
            &Camera::default(),
        );
        let lightness = |b: &Instance| b.face[..3].iter().sum::<f32>();
        for (light, dark) in light.room.iter().zip(&dark.room) {
            assert!(lightness(dark) < lightness(light) / 2.0, "{dark:?}");
        }
        assert_eq!(light.parts, dark.parts);
    }

    /// The direction the view looks through the point `(x, y)` of the viewport, from -1 to 1 across it.
    fn ray(scene: &Scene, x: f32, y: f32) -> Vec3 {
        let inverse = scene.view_proj.inverse();
        let near = inverse.project_point3(Vec3::new(x, y, 0.0));
        let far = inverse.project_point3(Vec3::new(x, y, 1.0));
        (far - near).normalize()
    }

    #[test]
    fn the_home_view_looks_through_a_30_degree_lens_from_28_degrees_right_and_16_up() {
        let scene = scene(&kitchen([base(), tall()]));
        let look = ray(&scene, 0.0, 0.0);
        let right = (-look.x).atan2(-look.z).to_degrees();
        let up = (-look.y).asin().to_degrees();
        let lens = ray(&scene, 0.0, 1.0)
            .angle_between(ray(&scene, 0.0, -1.0))
            .to_degrees();
        assert!((right - 28.0).abs() < 0.01, "{right}° right");
        assert!((up - 16.0).abs() < 0.01, "{up}° up");
        assert!((lens - 30.0).abs() < 0.01, "{lens}° lens");
    }

    #[test]
    fn the_home_view_fits_the_floor_and_wall_snugly_in_frame() {
        for cabinets in kitchens() {
            for aspect in [0.5, 1.6, 3.0] {
                let scene = framed(
                    &cabinets,
                    &BTreeMap::new(),
                    aspect,
                    Theme::Dark,
                    &Camera::default(),
                );
                let mut reach = 0.0_f32;
                for corner in scene.room.iter().flat_map(Instance::corners) {
                    let p = scene.view_proj.project_point3(corner);
                    assert!(
                        p.x.abs() <= 1.0 && p.y.abs() <= 1.0 && (0.0..=1.0).contains(&p.z),
                        "{} cabinets at aspect {aspect}: corner {corner} lands at {p}",
                        cabinets.len()
                    );
                    reach = reach.max(p.x.abs()).max(p.y.abs());
                }
                assert!(
                    reach > 0.9,
                    "{} cabinets at aspect {aspect} fill only {reach} of the frame",
                    cabinets.len()
                );
            }
        }
    }

    #[test]
    fn manual_camera_keeps_position_when_the_view_is_resized() {
        let cabinets = kitchen([base()]);
        let mut app = Harness::builder()
            .with_size(vec2(400.0, 300.0))
            .build_ui_state(
                |ui, (view, cabinets): &mut (View3d, _)| {
                    view.ui(ui, None, cabinets, &BTreeMap::new(), &BTreeSet::new());
                },
                (View3d::default(), cabinets),
            );
        app.hover_at(pos2(50.0, 150.0));
        app.run();
        app.event(Event::Zoom(1.25));
        app.run();
        let camera = app.state().0.camera;
        app.set_size(vec2(300.0, 500.0));
        app.run();
        assert_eq!(app.state().0.camera, camera);
        let aspect = app.state().0.framing.expect("resized framing").aspect;
        assert!((aspect - 300.0 / 500.0).abs() < 0.02, "{aspect}");
    }

    #[test]
    fn orbiting_stops_at_85_degrees_either_side_and_between_level_and_75_up() {
        let mut camera = Camera::default();
        camera.orbit_by(vec2(-10_000.0, 10_000.0));
        assert_eq!((camera.right, camera.up), (85.0, 75.0));
        camera.orbit_by(vec2(20_000.0, -20_000.0));
        assert_eq!((camera.right, camera.up), (-85.0, 0.0));
    }

    /// A view filling 200 × 200 points at the top left of the test window, with `cabinets`.
    fn harness(cabinets: BTreeMap<EntityId, Cabinet>) -> Harness<'static, View3d> {
        Harness::builder()
            .with_size(vec2(400.0, 300.0))
            .build_ui_state(
                move |ui, view: &mut View3d| {
                    ui.allocate_ui(vec2(200.0, 200.0), |ui| {
                        view.ui(ui, None, &cabinets, &BTreeMap::new(), &BTreeSet::new());
                    });
                },
                View3d::default(),
            )
    }

    #[test]
    fn the_view_picks_on_click_clears_on_miss_and_does_not_pick_on_drag() {
        let cabinets = kitchen([base()]);
        let mut app = Harness::builder().build_ui_state(
            move |ui, (view, pick): &mut (View3d, Option<Option<EntityId>>)| {
                if let Some(clicked) =
                    view.ui(ui, None, &cabinets, &BTreeMap::new(), &BTreeSet::new())
                {
                    *pick = Some(clicked);
                }
            },
            (View3d::default(), None),
        );
        app.run();
        let viewport = app.get_by_label("3D view").rect();
        let id = EntityId::from_u128(1);
        let view = &app.state().0;
        let bounds = view.displayed[&id];
        let center = Vec3::from_array(bounds.min.map(inches))
            + Vec3::from_array(bounds.size.map(inches)) * 0.5;
        let projected = view
            .framing
            .unwrap()
            .view_proj(&view.camera)
            .project_point3(center);
        let hit = pos2(
            viewport.left() + (projected.x + 1.0) * viewport.width() * 0.5,
            viewport.top() + (1.0 - projected.y) * viewport.height() * 0.5,
        );
        let miss = viewport.left_top() + vec2(12.0, 12.0);
        drag(&mut app, hit, miss, PointerButton::Primary, Modifiers::NONE);
        assert_eq!(app.state().1, None);

        app.get_by_label("Reset view").click();
        app.run();
        for (point, expected) in [(hit, Some(id)), (miss, None)] {
            app.hover_at(point);
            app.run();
            for pressed in [true, false] {
                app.event(Event::PointerButton {
                    pos: point,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                });
            }
            app.run();
            assert_eq!(app.state().1, Some(expected), "click at {point:?}");
        }
    }

    #[test]
    fn framing_requires_f_or_a_double_click_and_reset_restores_the_room() {
        let cabinets = kitchen([base(), base()]);
        let id = EntityId::from_u128(2);
        let mut app = Harness::builder().with_step_dt(1.0 / 60.0).build_ui_state(
            move |ui, (view, selected): &mut (View3d, BTreeSet<EntityId>)| {
                view.ui(ui, None, &cabinets, &BTreeMap::new(), selected);
            },
            (View3d::default(), BTreeSet::new()),
        );
        app.run();
        let view = &app.state().0;
        let room = view.framing.unwrap();
        let bounds = view.displayed[&id];
        let center = Vec3::from(bounds.min.map(inches)) + Vec3::from(bounds.size.map(inches)) * 0.5;
        let projected = room.view_proj(&view.camera).project_point3(center);
        let viewport = app.get_by_label("3D view").rect();
        let hit = pos2(
            viewport.left() + (projected.x + 1.0) * viewport.width() * 0.5,
            viewport.top() + (1.0 - projected.y) * viewport.height() * 0.5,
        );
        app.state_mut().1.insert(id);
        app.run();
        assert_eq!(app.state().0.framing.unwrap().target, room.target);
        app.key_press(Key::F);
        app.run();
        let framed = app.state().0.framing.unwrap();
        assert_eq!(framed.target, center);
        assert!(framed.distance < room.distance);

        app.key_press(Key::Home);
        app.run();
        assert_eq!(app.state().0.framing.unwrap().target, room.target);
        app.state_mut().1.clear();
        app.hover_at(hit);
        app.run();
        for target in [room.target, center] {
            for pressed in [true, false] {
                app.event(Event::PointerButton {
                    pos: hit,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                });
            }
            app.step();
            assert_eq!(app.state().0.framing.unwrap().target, target);
        }
    }

    #[test]
    fn the_room_floor_occludes_hover_but_not_click_picking() {
        let id = EntityId::from_u128(1);
        let cabinet = Bounds {
            min: [Length::ZERO; 3],
            size: [Length::from_inches_f64(24.0).unwrap(); 3],
        };
        let bounds = BTreeMap::from([(id, cabinet)]);
        let viewport = Rect::from_min_size(Pos2::ZERO, vec2(200.0, 200.0));
        let view_proj = glam::camera::rh::proj::directx::perspective(LENS, 1.0, 1.0, 100.0)
            * glam::camera::rh::view::look_at_mat4(
                Vec3::new(12.0, -10.0, 10.0),
                Vec3::new(12.0, 12.0, 10.0),
                Vec3::Z,
            );
        let point = viewport.center();
        assert_eq!(pick_cabinet(point, viewport, view_proj, &bounds), Some(id));
        let slabs = room(Vec3::splat(24.0), Theme::Light);
        assert_eq!(
            pick_visible_cabinet(point, viewport, view_proj, &bounds, &slabs),
            None
        );
    }

    #[test]
    fn the_cabinet_tooltip_keeps_its_two_lines_with_a_narrow_available_width() {
        let app = Harness::new_ui(|ui| {
            ui.set_max_width(48.0);
            cabinet_tooltip(ui, &base());
        });
        for label in ["Base, 1 door", "24\" × 34 1/2\" × 24\""] {
            let rect = app.get_by_label(label).rect();
            assert!(
                rect.width() > 48.0 && rect.height() < 24.0,
                "{label}: {rect:?}"
            );
        }
    }

    #[test]
    fn hovering_the_rendered_cabinet_shows_its_outline_and_size_until_obstructed() {
        let setup = egui_kittest::wgpu::default_wgpu_setup();
        let instance = pollster::block_on(setup.new_instance());
        let render_state = match pollster::block_on(RenderState::create(
            &egui_wgpu::WgpuConfiguration {
                wgpu_setup: setup,
                ..Default::default()
            },
            &instance,
            None,
            egui_wgpu::RendererOptions::PREDICTABLE,
        )) {
            Ok(state) => state,
            Err(egui_wgpu::WgpuError::CustomNativeAdapterSelectionError(message))
                if message == "No adapter found" =>
            {
                eprintln!("Skipping rendered hover test: no wgpu adapter");
                return;
            }
            Err(error) => panic!("Could not initialize the hover test renderer: {error}"),
        };
        let renderer =
            egui_kittest::wgpu::WgpuTestRenderer::from_render_state(render_state.clone());
        let mut cabinet = base();
        cabinet.spec.name = "Island storage".into();
        cabinet.spec.size.width = Length::from_inches_f64(23.875).unwrap();
        let cabinets = kitchen([cabinet]);
        let accent = Color32::MAGENTA;
        let mut app = Harness::builder()
            .with_size(vec2(500.0, 400.0))
            .renderer(renderer)
            .build_ui_state(
                move |ui, (view, overlay): &mut (View3d, Option<Pos2>)| {
                    ui.style_mut().visuals.selection.stroke.color = accent;
                    view.ui(
                        ui,
                        Some(&render_state),
                        &cabinets,
                        &BTreeMap::new(),
                        &BTreeSet::new(),
                    );
                    if let Some(point) = overlay {
                        ui.place(
                            Rect::from_center_size(*point, vec2(60.0, 30.0)),
                            Button::new("Overlay"),
                        );
                    }
                },
                (View3d::default(), None),
            );
        let viewport = app.get_by_label("3D view").rect();
        let view = &app.state().0;
        let bounds = view.displayed[&EntityId::from_u128(1)];
        let center = Vec3::from(bounds.min.map(inches)) + Vec3::from(bounds.size.map(inches)) * 0.5;
        let view_proj = view.framing.unwrap().view_proj(&view.camera);
        let ndc = view_proj.project_point3(center);
        let hit = viewport.center() + viewport.size() * vec2(ndc.x, -ndc.y) * 0.5;
        let miss = viewport.left_top() + vec2(12.0, 12.0);
        let assert_hover = |app: &mut Harness<'_, (View3d, Option<Pos2>)>, expected, step| {
            assert!(app.state().0.error.is_none(), "{:?}", app.state().0.error);
            assert_eq!(
                app.query_by_label("Island storage").is_some(),
                expected,
                "{step}"
            );
            assert_eq!(
                app.query_by_label("23 7/8\" × 34 1/2\" × 24\"").is_some(),
                expected,
            );
            let image = app.render().unwrap();
            assert_eq!(
                image.pixels().any(|pixel| pixel.0 == accent.to_array()),
                expected
            );
        };
        app.hover_at(hit);
        app.run();
        assert_hover(&mut app, true, "hit");
        app.hover_at(miss);
        app.run();
        assert_hover(&mut app, false, "miss");
        app.hover_at(hit);
        app.run();
        app.event(Event::PointerGone);
        app.run();
        assert_hover(&mut app, false, "leave");

        app.state_mut().1 = Some(hit);
        app.run();
        app.hover_at(hit);
        app.run();
        assert_hover(&mut app, false, "overlay");
        app.state_mut().1 = None;
        // Hit-testing uses the previous pass, and a newly shown tooltip needs a sizing pass.
        app.run_steps(3);
        assert_hover(&mut app, true, "remove overlay");

        app.event(Event::PointerButton {
            pos: hit,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        });
        app.run();
        let dragged_to = hit + vec2(9.0, 0.0);
        app.hover_at(dragged_to);
        app.run();
        let view = &app.state().0;
        assert_eq!(
            pick_cabinet(
                dragged_to,
                viewport,
                view.framing.unwrap().view_proj(&view.camera),
                &view.displayed
            ),
            Some(EntityId::from_u128(1)),
        );
        assert_hover(&mut app, false, "drag");
        app.event(Event::PointerButton {
            pos: dragged_to,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        });
        app.run();
        assert_hover(&mut app, true, "release");

        // Put the cabinet behind Reset so the test distinguishes blocking from a ray miss.
        let reset = app.get_by_label("Reset view").rect().center();
        let rel = (reset - viewport.center()) * 2.0 / viewport.size();
        let behind_reset = view_proj
            .inverse()
            .project_point3(Vec3::new(rel.x, -rel.y, ndc.z));
        app.state_mut().0.camera = Camera {
            pan: center - behind_reset,
            ..Camera::default()
        };
        let view = &app.state().0;
        assert_eq!(
            pick_cabinet(
                reset,
                viewport,
                view.framing.unwrap().view_proj(&view.camera),
                &view.displayed
            ),
            Some(EntityId::from_u128(1)),
        );
        app.hover_at(reset);
        app.run();
        assert_hover(&mut app, false, "over reset");
        app.get_by_label("Reset view").click();
        app.run();
        assert_eq!(app.state().0.camera, Camera::default());
        assert_hover(&mut app, false, "clicked reset");
        app.hover_at(hit);
        app.run();
        assert_hover(&mut app, true, "return");
    }

    #[test]
    fn the_outline_uses_only_silhouette_edges_and_clips_at_the_near_plane() {
        let bounds = Bounds {
            min: [Length::ZERO; 3],
            size: [Length::from_inches_f64(1.0).unwrap(); 3],
        };
        let edges = |eye, view_proj| {
            Outline::new(&bounds, eye, view_proj, Color32::WHITE, 1.0)
                .unwrap()
                .vertices
                .iter()
                .step_by(6)
                .map(|edge| (edge.a, edge.b))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            edges(Vec3::new(0.5, 0.5, 3.0), Mat4::IDENTITY),
            [
                ([0., 0., 1.], [1., 0., 1.]),
                ([0., 0., 1.], [0., 1., 1.]),
                ([1., 0., 1.], [1., 1., 1.]),
                ([0., 1., 1.], [1., 1., 1.])
            ],
        );
        let angled = edges(Vec3::splat(3.0), Mat4::IDENTITY);
        assert_eq!(angled.len(), 6);
        assert!(angled.iter().all(|(a, b)| *a != [0.; 3] && *b != [1.; 3]));
        let clipped = edges(
            Vec3::splat(3.0),
            Mat4::from_translation(Vec3::new(0., 0., -0.5)),
        );
        assert_eq!(clipped.len(), 4);
        assert!(clipped.iter().all(|(a, b)| a[2] >= 0.5 && b[2] == 1.0));
    }

    /// Drags from `start` to `end` with `button` held down, optionally with Shift.
    fn drag<S>(
        app: &mut Harness<'_, S>,
        start: Pos2,
        end: Pos2,
        button: PointerButton,
        modifiers: Modifiers,
    ) {
        app.hover_at(start);
        app.run();
        if modifiers != Modifiers::NONE {
            app.event(Event::ModifiersChanged(modifiers));
        }
        let press = |pos| Event::PointerButton {
            pos,
            button,
            pressed: true,
            modifiers,
        };
        let release = |pos| Event::PointerButton {
            pos,
            button,
            pressed: false,
            modifiers,
        };
        app.event(press(start));
        app.run();
        app.event(Event::PointerMoved(end));
        app.run();
        app.event(release(end));
        app.event(Event::ModifiersChanged(Modifiers::NONE));
        app.run();
    }

    #[test]
    fn framing_eases_with_kitchen_size_until_manual_zoom_then_resumes_on_reset() {
        let small = kitchen([base()]);
        let large = kitchen((0..8).map(|_| base()));
        let mut app = Harness::builder()
            .with_step_dt(1.0 / 60.0)
            .with_size(vec2(400.0, 300.0))
            .build_ui_state(
                |ui, (view, cabinets): &mut (View3d, _)| {
                    view.ui(ui, None, cabinets, &BTreeMap::new(), &BTreeSet::new());
                },
                (View3d::default(), small.clone()),
            );
        let initial = app.state().0.framing.expect("initial framing").distance;
        let assert_corners_fit = |app: &Harness<'_, (View3d, BTreeMap<EntityId, Cabinet>)>| {
            let (room, ..) = furnish(&app.state().1, &BTreeMap::new(), Theme::Dark);
            let framing = app.state().0.framing.expect("transition framing");
            let view_proj = framing.view_proj(&app.state().0.camera);
            for corner in room.iter().flat_map(Instance::corners) {
                let p = view_proj.project_point3(corner);
                assert!(
                    p.x.abs() <= 1.0 && p.y.abs() <= 1.0 && (0.0..=1.0).contains(&p.z),
                    "corner {corner} lands at {p}"
                );
            }
        };
        app.state_mut().1 = large.clone();
        app.run_steps(5);
        assert_corners_fit(&app);
        let growing = app.state().0.framing.expect("easing framing").distance;
        app.run_steps(25);
        let grown = app.state().0.framing.expect("settled framing").distance;
        assert!(
            (growing - initial).abs() > f32::EPSILON && (grown - initial).abs() > f32::EPSILON,
            "{initial} → {growing} → {grown}"
        );
        app.state_mut().1 = small.clone();
        app.run_steps(5);
        let shrinking = app.state().0.framing.expect("easing framing").distance;
        assert!(initial < shrinking && shrinking < grown);
        assert_corners_fit(&app);
        app.run_steps(25);
        assert_corners_fit(&app);
        assert_eq!(
            app.state().0.framing.expect("settled framing").distance,
            initial
        );

        app.hover_at(pos2(50.0, 150.0));
        app.run();
        app.event(Event::Zoom(1.25));
        app.run();
        let manual = app.state().0.camera;
        assert!(manual.distance < Camera::default().distance);
        app.state_mut().1 = large;
        app.run_steps(25);
        assert_eq!(app.state().0.camera, manual);
        assert_eq!(
            app.state().0.framing.expect("manual framing").distance,
            initial
        );

        app.key_press(Key::Home);
        app.run();
        assert_eq!(app.state().0.camera, Camera::default());
        assert_eq!(
            app.state().0.framing.expect("reset framing").distance,
            grown
        );
        app.event(Event::Zoom(1.25));
        app.run();
        assert!(app.state().0.camera.distance < Camera::default().distance);
        app.get_by_label("Reset view").click();
        app.run();
        assert_eq!(app.state().0.camera, Camera::default());
    }

    #[test]
    fn dragging_the_view_orbits_it_and_dragging_outside_leaves_it_alone() {
        let mut app = harness(kitchen([base()]));
        let home = app.state().camera;
        drag(
            &mut app,
            pos2(300.0, 250.0),
            pos2(260.0, 250.0),
            PointerButton::Primary,
            Modifiers::NONE,
        );
        assert_eq!(app.state().camera, home, "dragging outside the view");

        drag(
            &mut app,
            pos2(50.0, 150.0),
            pos2(90.0, 170.0),
            PointerButton::Primary,
            Modifiers::NONE,
        );
        let camera = app.state().camera;
        assert!((camera.right - 16.0).abs() < 1e-4, "{camera:?}");
        assert!((camera.up - 22.0).abs() < 1e-4, "{camera:?}");
        assert_eq!((camera.distance, camera.pan), (home.distance, home.pan));
    }

    #[test]
    fn right_middle_and_shift_drags_pan_the_room() {
        let home = Camera::default();
        for (button, modifiers) in [
            (PointerButton::Secondary, Modifiers::NONE),
            (PointerButton::Middle, Modifiers::NONE),
            (PointerButton::Primary, Modifiers::SHIFT),
        ] {
            let mut app = harness(kitchen([base()]));
            drag(
                &mut app,
                pos2(50.0, 150.0),
                pos2(90.0, 170.0),
                button,
                modifiers,
            );
            let camera = app.state().camera;
            assert_eq!(
                (camera.right, camera.up, camera.distance),
                (home.right, home.up, home.distance),
                "{button:?} with {modifiers:?}"
            );
            assert!(camera.pan.x < 0.0 && camera.pan.y > 0.0, "{:?}", camera.pan);
        }
    }

    #[test]
    fn a_two_finger_scroll_pans_while_the_wheel_and_pinch_zoom() {
        let mut app = harness(kitchen([base()]));
        app.hover_at(pos2(50.0, 150.0));
        app.run();
        let home = app.state().camera;
        let scroll = |delta, unit, source| Event::MouseWheel {
            unit,
            delta,
            phase: TouchPhase::Move,
            source,
            modifiers: Modifiers::NONE,
        };
        app.event(scroll(
            vec2(20.0, 40.0),
            MouseWheelUnit::Point,
            MouseWheelSource::Trackpad,
        ));
        app.run();
        let panned = app.state().camera;
        assert_eq!(
            (panned.right, panned.up, panned.distance),
            (home.right, home.up, home.distance)
        );
        assert_ne!(panned.pan, home.pan);

        app.event(scroll(
            vec2(0.0, 1.0),
            MouseWheelUnit::Line,
            MouseWheelSource::Wheel,
        ));
        app.run();
        let wheeled = app.state().camera;
        assert!(wheeled.distance < panned.distance, "{wheeled:?}");
        assert_eq!((wheeled.right, wheeled.up), (home.right, home.up));

        app.event(Event::Zoom(1.25));
        app.run();
        let pinched = app.state().camera;
        assert!(pinched.distance < wheeled.distance, "{pinched:?}");
        assert_eq!((pinched.right, pinched.up), (home.right, home.up));
    }

    #[test]
    fn scrolling_and_pinching_outside_the_view_leave_the_camera_alone() {
        let mut app = harness(kitchen([base()]));
        app.hover_at(pos2(300.0, 250.0));
        app.run();
        for event in [
            Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: vec2(20.0, 40.0),
                phase: TouchPhase::Move,
                source: MouseWheelSource::Trackpad,
                modifiers: Modifiers::NONE,
            },
            Event::MouseWheel {
                unit: MouseWheelUnit::Line,
                delta: vec2(0.0, 1.0),
                phase: TouchPhase::Move,
                source: MouseWheelSource::Wheel,
                modifiers: Modifiers::NONE,
            },
            Event::Zoom(1.25),
        ] {
            app.event(event);
            app.run();
        }
        assert_eq!(app.state().camera, Camera::default());
    }

    #[test]
    fn an_empty_kitchen_draws_the_floor_and_wall_through_a_sound_view() {
        let scene = scene(&BTreeMap::new());
        assert_eq!(scene.parts, []);
        for b in &scene.room {
            assert!(b.size.iter().all(|&s| s > 0.0), "{b:?}");
        }
        assert!(scene.view_proj.is_finite(), "{}", scene.view_proj);
        assert!(scene.view_proj.determinant() != 0.0, "{}", scene.view_proj);
    }
}
