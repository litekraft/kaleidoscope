//! The job's 3D view: every part of every cabinet as a box, on a floor and against a wall, drawn into the view's own texture, which egui shows as an image (see `docs/decisions.md`, how the MVP 3D view looks and moves).

mod camera;
mod move_handle;
mod placement;
mod render;

use std::collections::{BTreeMap, BTreeSet};

use bytemuck::{Pod, Zeroable};
use eframe::egui::emath::GuiRounding as _;
use eframe::egui::{
    Button, Color32, Event, Frame, Key, PointerButton, Rect, Response, Role, Sense, Theme, Tooltip,
    Ui, Vec2, WidgetInfo, pos2,
};
use eframe::egui_wgpu::RenderState;
use glam::{Mat4, Vec3};
use kaleidoscope_core::Length;
use kaleidoscope_doc::EntityId;
use kaleidoscope_model::{
    Bounds, Cabinet, FrontBox, JointDefaults, Opening, PartName, Placed, Run, layout,
};
use kaleidoscope_report::pull_spacing;

pub(super) use self::placement::{Placement, PlacementMark};
use self::{
    camera::ViewportCamera,
    move_handle::{MoveGesture, MoveHandle},
    render::Outline,
};
use crate::theme::SPACE_4;

#[derive(Default)]
pub(super) struct Selection {
    pub(super) wall_length: Option<Length>,
    pub(super) joint_defaults: JointDefaults,
    pub(super) cabinets: BTreeSet<EntityId>,
    pub(super) focus: Option<SelectionFocus>,
    pub(super) preview: Option<Placement>,
    pub(super) placement_origin: bool,
    pub(super) move_cabinet: Option<EntityId>,
}

#[derive(Default)]
pub(super) struct ViewOutcome {
    /// A primary click picks a cabinet or clears selection if it hits empty space.
    pub(super) picked: Option<Option<EntityId>>,
    pub(super) preview_offscreen: bool,
    pub(super) movement: Option<MoveAction>,
}

pub(super) enum MoveAction {
    Preview(Length),
    Drop(Length),
    Cancel,
}

#[derive(Clone, Copy)]
pub(super) enum SelectionFocus {
    Opening(EntityId, EntityId),
    Part(EntityId, PartName),
}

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
    /// No edge pass: adjacent rectangles of different depths must look seamless.
    countertops: Vec<Instance>,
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
        &mut layout(cabinets, openings, Default::default()),
        theme,
        &BTreeMap::new(),
        &Selection::default(),
        Color32::TRANSPARENT,
    )
}

impl Selection {
    fn inspected_box(&self) -> Option<EntityId> {
        match self.focus {
            Some(SelectionFocus::Part(_, PartName::Door | PartName::DrawerFront)) => None,
            Some(SelectionFocus::Part(id, _)) => Some(id),
            _ => None,
        }
    }
}

fn countertops(placed: &[Placed<'_>], selection: &Selection) -> Vec<Instance> {
    kaleidoscope_model::countertops(placed, selection.wall_length, selection.inspected_box())
        .into_iter()
        .map(|b| Instance {
            min: b.min.map(inches),
            size: b.size.map(inches),
            face: [0.76, 0.73, 0.69, 1.0],
            edge: [0.0; 4],
        })
        .collect()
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
    placed: &mut [Placed<'_>],
    theme: Theme,
    starts: &BTreeMap<EntityId, (Bounds, f32)>,
    selection: &Selection,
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
    let accent = rgba(accent);
    let mut parts = Vec::new();
    let mut see_through_parts = Vec::new();
    let mut far = Vec3::ZERO;
    for cabinet in placed.iter_mut() {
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
        let tinted = selection.cabinets.contains(&cabinet.id);
        let tint = |face: [f32; 4], light_amount, dark_amount| {
            if !tinted {
                return (face, shade(face));
            }
            // The dark theme's bright UI accent loses edge contrast against lit faces.
            let (edge, amount) = match theme {
                Theme::Light => (accent, light_amount),
                Theme::Dark => (shade(accent), dark_amount),
            };
            (
                std::array::from_fn(|i| face[i] + (edge[i] - face[i]) * amount),
                edge,
            )
        };
        let carcass = tint(BIRCH, 0.10, 0.0);
        let selected_name = match selection.focus {
            Some(SelectionFocus::Part(id, name)) if id == cabinet.id => Some(name),
            _ => None,
        };
        let selected_opening_index = match selection.focus {
            Some(SelectionFocus::Opening(id, opening)) if id == cabinet.id => {
                cabinet.opening_ids.iter().position(|&id| id == opening)
            }
            _ => None,
        };
        let front_face = if selected_opening_index.is_some() {
            tint(front, 0.10, 0.05)
        } else {
            tint(front, 0.36, 0.15)
        };
        let see_through = selection.inspected_box() == Some(cabinet.id);
        let carcass = cabinet.part_boxes.iter().map(|b| {
            let (face, edge) = if selected_name == Some(b.part) {
                (accent, accent)
            } else {
                carcass
            };
            (b.min, b.size, (face, edge))
        });
        let fronts = cabinet.front_boxes.iter().map(|b| {
            let name = if b.drawer {
                PartName::DrawerFront
            } else {
                PartName::Door
            };
            let selected_opening = selected_opening_index == Some(b.opening_index);
            let mut colour = if selected_name == Some(name) || selected_opening {
                (accent, accent)
            } else {
                front_face
            };
            if see_through {
                colour.0[3] = 0.24;
                colour.1[3] = 0.24;
            }
            (b.min, b.size, colour)
        });
        let pulls = cabinet
            .front_boxes
            .iter()
            .filter_map(|front| {
                let spacing = pull_spacing(front, pull?)?;
                Some(pull_boxes(front, spacing, cabinet.run, target.size[1]))
            })
            .flatten()
            .map(|(min, size)| {
                let mut face = pull_face;
                let mut edge = shade(pull_face);
                if see_through {
                    face[3] = 0.24;
                    edge[3] = 0.24;
                }
                (min, size, (face, edge))
            });
        for (min, size, (face, edge)) in carcass.chain(fronts).chain(pulls) {
            let part = Instance {
                face,
                edge,
                ..box_at(min, size)
            };
            far = far
                .max(Vec3::from(min.map(inches)) + Vec3::from(size.map(inches)))
                .max(Vec3::from(part.min) + Vec3::from(part.size));
            if face[3] < 1.0 {
                see_through_parts.push(part);
            } else {
                parts.push(part);
            }
        }
        cabinet.bounds = interpolate_bounds(from, target, progress);
    }
    parts.extend(see_through_parts);
    let shadows = shadows(placed, theme);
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

/// Feather each floor footprint or wall silhouette, joining neighbors with matching outlines.
fn shadows(placed: &[Placed<'_>], theme: Theme) -> Vec<Instance> {
    let colour = match theme {
        Theme::Light => [0.22, 0.19, 0.16, 0.28],
        Theme::Dark => [0.03, 0.03, 0.03, 0.42],
    };
    let mut result = Vec::new();
    for run in Run::ALL {
        let mut cabinets: Vec<_> = placed.iter().filter(|c| c.run == run).collect();
        cabinets.sort_unstable_by_key(|c| c.bounds.min[0]);
        let mut group: Option<(Vec3, Vec3)> = None;
        let mut left_exposed = true;
        for cabinet in cabinets {
            let min = Vec3::from(cabinet.bounds.min.map(inches));
            let max = min + Vec3::from(cabinet.bounds.size.map(inches));
            let Some((start, end)) = group else {
                group = Some((min, max));
                continue;
            };
            let touches = (min.x - end.x).abs() < 0.001;
            let same_vertical_span =
                (min.y - start.y).abs() < 0.001 && (max.y - end.y).abs() < 0.001;
            let contiguous = touches && (run == Run::Base || same_vertical_span);
            if contiguous && (run == Run::Wall || (max.z - end.z).abs() < 0.001) {
                group = Some((start, Vec3::new(max.x, end.y, end.z)));
            } else {
                add_shadow(
                    &mut result,
                    start,
                    end,
                    run,
                    colour,
                    [left_exposed, !contiguous],
                );
                left_exposed = !contiguous;
                group = Some((min, max));
            }
        }
        if let Some((start, end)) = group {
            add_shadow(&mut result, start, end, run, colour, [left_exposed, true]);
        }
    }
    result
}

fn add_shadow(
    result: &mut Vec<Instance>,
    start: Vec3,
    end: Vec3,
    run: Run,
    colour: [f32; 4],
    exposed: [bool; 2],
) {
    const REACH: f32 = 8.0;
    let [left_margin, right_margin] = exposed.map(|edge| if edge { 4.0 } else { 0.0 });
    let left = start.x - left_margin;
    let width = end.x - start.x + left_margin + right_margin;
    let (min, size) = match run {
        Run::Base => ([left, 0.01, 0.0], [width, 0.0, end.z + REACH]),
        Run::Wall => {
            let bottom = (start.y - REACH).max(0.0);
            ([left, bottom, 0.01], [width, end.y + 4.0 - bottom, 0.0])
        }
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

const BIRCH: [f32; 4] = [0.86, 0.76, 0.6, 1.0];
/// Painted warm white, and a little darker in the dark theme.
const FRONT_LIGHT: [f32; 4] = [0.95, 0.92, 0.86, 1.0];
const FRONT_DARK: [f32; 4] = [0.8, 0.77, 0.72, 1.0];
const EDGE_SHADE: f32 = 0.6;

/// The darker shade of `colour` that its box's edges are drawn in.
fn shade([r, g, b, a]: [f32; 4]) -> [f32; 4] {
    [r * EDGE_SHADE, g * EDGE_SHADE, b * EDGE_SHADE, a]
}

fn rgba(color: Color32) -> [f32; 4] {
    color.to_array().map(|channel| f32::from(channel) / 255.0)
}

/// Lengths reach the GPU as single-precision inches; at kitchen scale that is far finer than a pixel.
fn inches(length: Length) -> f32 {
    length.as_inches_f64() as f32
}

#[derive(Default)]
pub struct View3d {
    /// Why the view can't draw, once it fails. The view shows it in its place from then on.
    error: Option<String>,
    camera: ViewportCamera,
    move_handle: Option<MoveHandle>,
    movement: Option<MoveGesture>,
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
    pub(super) fn is_moving(&self) -> bool {
        self.movement.is_some()
    }

    pub(super) fn cancel_move(&mut self) {
        self.movement = None;
    }

    /// Fills the space left in `ui`, or shows why it can't.
    pub(super) fn ui(
        &mut self,
        ui: &mut Ui,
        render_state: Option<&RenderState>,
        cabinets: &BTreeMap<EntityId, Cabinet>,
        openings: &BTreeMap<EntityId, Opening>,
        selection: &Selection,
    ) -> ViewOutcome {
        // On whole pixels, so each pixel of the texture lands on one pixel of the screen.
        let rect = ui
            .available_rect_before_wrap()
            .round_to_pixels(ui.pixels_per_point());
        let mut outcome = ViewOutcome::default();
        if self.movement.as_ref().is_some_and(|gesture| {
            Some(gesture.handle().cabinet()) != selection.move_cabinet
                || !ui.input(|input| input.focused)
                || rect.width() < 1.0
                || rect.height() < 1.0
        }) {
            self.cancel_move();
            outcome.movement = Some(MoveAction::Cancel);
        }
        let previous_handle = self.move_handle.take();
        if rect.width() >= 1.0 && rect.height() >= 1.0 {
            let scene_shape = ui.painter().add(eframe::egui::Shape::Noop);
            // Interacted without moving the layout on, so an empty kitchen's prompt still fills the view.
            let response = ui.interact(rect, ui.scope_id().with("view3d"), Sense::click_and_drag());
            response.widget_info(|| WidgetInfo::labeled(Role::Image, true, "3D view"));
            // Classify the drag against the handle that was shown before this camera update.
            if self.movement.is_none() {
                self.movement = previous_handle
                    .filter(|handle| Some(handle.cabinet()) == selection.move_cabinet)
                    .and_then(|handle| handle.start(ui, &response));
            }
            let now = ui.input(|input| input.time);
            let mut placed = layout(cabinets, openings, selection.joint_defaults);
            let targets: BTreeMap<_, _> = placed
                .iter()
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
            let accent = ui.visuals().selection.stroke.color;
            let alert = ui.visuals().error_fg_color;
            let (mut room, shadows, mut parts) =
                furnish_at(&mut placed, ui.ctx().theme(), &starts, selection, accent);
            // Keep the wall stationary while the drag ghost grows or shrinks the drawn slab.
            let drag_corners = self.is_moving().then(|| geometry_corners(&room));
            if let Some(preview) = &selection.preview {
                preview.furnish(&mut room, &mut parts, accent, alert);
            }
            let origin_is_blocker = matches!(
                selection
                    .preview
                    .as_ref()
                    .and_then(|preview| preview.blocker),
                Some(PlacementMark::WallEnd(Length::ZERO))
            );
            let origin_ink = if origin_is_blocker {
                alert
            } else {
                ui.visuals().weak_text_color()
            };
            if selection.placement_origin && !origin_is_blocker {
                placement::mark_origin(&room, &mut parts, origin_ink);
            }
            let corners = drag_corners.unwrap_or_else(|| geometry_corners(&room));
            let reset = (rect.width() >= 118.0 && rect.height() >= 44.0).then(|| {
                let reset_rect = Rect::from_min_size(
                    pos2(rect.right() - 110.0, rect.top() + 8.0),
                    Vec2::new(102.0, 28.0),
                );
                ui.place(reset_rect, Button::new("Reset view"))
            });
            let mut projection = self.camera.update(
                ui,
                (!self.is_moving() && outcome.movement.is_none()).then_some(&response),
                rect,
                &corners,
                reset.as_ref().is_some_and(|button| button.clicked()),
            );
            if response.clicked_by(PointerButton::Primary)
                && let Some(point) = response.interact_pointer_pos()
            {
                outcome.picked = Some(pick_cabinet(
                    point,
                    rect,
                    projection.matrix,
                    &self.displayed,
                ));
            }
            let double_clicked = response.double_clicked_by(PointerButton::Primary);
            let frame_key = !ui.ctx().egui_wants_keyboard_input()
                && ui.input(|i| i.modifiers.is_none() && i.key_pressed(Key::F));
            if double_clicked || frame_key {
                let hit = outcome.picked.flatten();
                let points: Vec<_> = self
                    .displayed
                    .iter()
                    .filter(|(id, _)| {
                        if double_clicked {
                            hit.as_ref() == Some(*id)
                        } else {
                            selection.cabinets.contains(id)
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
                    projection = self.camera.focus(&points, &corners, rect.aspect_ratio());
                }
            }
            let view_proj = projection.matrix;
            if let Some(gesture) = &self.movement {
                gesture.handle().draw(ui);
            } else {
                self.move_handle = selection.move_cabinet.and_then(|id| {
                    let handle = MoveHandle::new(
                        id,
                        *self.displayed.get(&id)?,
                        targets.get(&id)?.min[0],
                        view_proj,
                        rect,
                    )?;
                    if reset
                        .as_ref()
                        .is_some_and(|reset| handle.overlaps(reset.interact_rect))
                    {
                        return None;
                    }
                    handle.draw(ui);
                    Some(handle)
                });
            }
            if let Some(gesture) = &self.movement {
                if response.drag_stopped_by(PointerButton::Primary) {
                    let release = ui.input(|input| {
                        input.events.iter().rev().find_map(|event| match event {
                            Event::PointerButton {
                                pos,
                                button: PointerButton::Primary,
                                pressed: false,
                                ..
                            } => Some(*pos),
                            _ => None,
                        })
                    });
                    outcome.movement = Some(
                        release
                            .and_then(|p| gesture.destination(p))
                            .map_or(MoveAction::Cancel, MoveAction::Drop),
                    );
                    self.cancel_move();
                } else if response.dragged_by(PointerButton::Primary) {
                    ui.ctx().set_cursor_icon(eframe::egui::CursorIcon::Grabbing);
                    let pointer = ui.input(|input| input.pointer.latest_pos());
                    outcome.movement = Some(
                        pointer
                            .and_then(|p| gesture.destination(p))
                            .map_or(MoveAction::Cancel, MoveAction::Preview),
                    );
                } else {
                    self.cancel_move();
                    outcome.movement = Some(MoveAction::Cancel);
                }
            }
            outcome.preview_offscreen = selection
                .preview
                .as_ref()
                .is_some_and(|preview| preview.offscreen(view_proj));
            if selection.placement_origin {
                placement::origin_label(ui, rect, view_proj, &room, origin_ink);
            }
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
                    countertops: countertops(&placed, selection),
                    parts,
                    outline: selection
                        .preview
                        .as_ref()
                        .map(|preview| {
                            if let Some(PlacementMark::Cabinet(id)) = preview.blocker
                                && let Some(bounds) = self.displayed.get(&id)
                            {
                                (bounds, alert)
                            } else {
                                (&preview.bounds, accent)
                            }
                        })
                        .or_else(|| hovered.map(|(_, bounds)| (bounds, accent)))
                        .and_then(|(bounds, colour)| {
                            Outline::new(
                                bounds,
                                projection.eye,
                                view_proj,
                                colour,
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
                        render::draw(render_state, &scene, [pixels.x as u32, pixels.y as u32])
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
        outcome
    }
}

fn geometry_corners(room: &[Instance; 2]) -> Vec<Vec3> {
    room.iter().flat_map(Instance::corners).collect()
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

#[cfg(test)]
mod tests {
    use super::camera::{Camera, Framing, LENS};
    use eframe::egui::{Event, MouseWheelSource, MouseWheelUnit};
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

    fn at_x(mut cabinet: Cabinet, x: f64) -> Cabinet {
        cabinet.spec.position.x = Length::from_inches_f64(x).unwrap();
        cabinet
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
            countertops: countertops(
                &layout(cabinets, openings, Default::default()),
                &Selection::default(),
            ),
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
    fn rendered_countertop_is_seamless_and_opens_only_over_the_inspected_box() {
        let Some(render_state) = crate::tests::test_render_state() else {
            return;
        };
        let renderer =
            egui_kittest::wgpu::WgpuTestRenderer::from_render_state(render_state.clone());
        let mut shallow = at_x(base(), 48.0);
        shallow.spec.size.depth = Length::from_inches_f64(16.0).unwrap();
        let cabinets = kitchen([base(), at_x(base(), 24.0), shallow]);
        let id = EntityId::from_u128(2);
        let mut app = Harness::builder()
            .with_size(vec2(1000.0, 760.0))
            .renderer(renderer)
            .build_ui_state(
                move |ui, (view, selection): &mut (View3d, Selection)| {
                    ui.style_mut().visuals.selection.stroke.color = Color32::MAGENTA;
                    view.ui(
                        ui,
                        Some(&render_state),
                        &cabinets,
                        &BTreeMap::new(),
                        selection,
                    );
                },
                (
                    View3d::default(),
                    Selection {
                        cabinets: [id].into(),
                        ..Selection::default()
                    },
                ),
            );
        app.run();
        let viewport = app.get_by_label("3D view").rect();
        let view = &app.state().0;
        let matrix = view.camera.framing.unwrap().view_proj(&view.camera.pose);
        let pixel = |point| {
            let ndc = matrix.project_point3(point);
            let p = viewport.center() + viewport.size() * vec2(ndc.x, -ndc.y) * 0.5;
            (p.x as u32, p.y as u32)
        };
        let surface = |x| pixel(Vec3::new(x, 34.5 + 38.0 / 25.4, 9.0));
        let image = app.render().unwrap();
        let (x, y) = surface(48.0);
        let stone = *image.get_pixel(x - 6, y);
        // Sample both sides and the joint itself. A biased internal face leaves a hairline.
        for px in x - 6..=x + 6 {
            assert_eq!(*image.get_pixel(px, y), stone, "depth step at {px},{y}");
        }
        let (left_x, left_y) = surface(12.0);
        assert_eq!(*image.get_pixel(left_x, left_y), stone);
        let (rx, ry) = pixel(Vec3::new(36.0, 34.5, 2.75));
        assert_eq!(*image.get_pixel(rx, ry), stone);
        app.state_mut().1.focus = Some(SelectionFocus::Part(id, PartName::RearStretcher));
        app.run();
        let inspected = app.render().unwrap();
        assert_eq!(inspected.get_pixel(rx, ry).0, Color32::MAGENTA.to_array());
        assert_eq!(*inspected.get_pixel(left_x, left_y), stone);
        app.state_mut().1.focus = None;
        app.run();
        assert_eq!(*app.render().unwrap().get_pixel(rx, ry), stone);
    }

    #[test]
    fn shadows_join_spatial_neighbours_and_split_when_a_resize_leaves_a_gap() {
        let mut cabinets = kitchen([at_x(base(), 24.0), wall(), base()]);
        let before = scene(&cabinets);
        assert_eq!(before.shadows.len(), 2);
        assert_eq!(before.shadows[0].min, [-4.0, 0.01, 0.0]);
        assert_eq!(before.shadows[0].size, [56.0, 0.0, 32.0]);
        assert_eq!(before.shadows[1].min, [-4.0, 46.0, 0.01]);
        assert_eq!(before.shadows[1].size, [38.0, 42.0, 0.0]);
        cabinets.values_mut().next_back().unwrap().spec.size.width =
            Length::from_inches_f64(18.0).unwrap();
        let after = scene(&cabinets);
        assert_eq!(after.shadows.len(), 3);
        assert_eq!(after.shadows[0].size, [26.0, 0.0, 32.0]);
        assert_eq!(after.shadows[1].min, [20.0, 0.01, 0.0]);
        assert_eq!(after.shadows[1].size, [32.0, 0.0, 32.0]);
        assert_eq!(after.shadows[2], before.shadows[1]);
    }

    #[test]
    fn wall_shadow_tracks_the_cabinet_height_and_keeps_the_same_bottom_falloff() {
        let mut cabinets = kitchen([wall()]);
        let before = scene(&cabinets).shadows[0];
        let cabinet = cabinets.values_mut().next().unwrap();
        cabinet.spec.size.height = Length::from_inches_f64(42.0).unwrap();
        let after = scene(&cabinets).shadows[0];
        assert_eq!(before.min, [-4.0, 46.0, 0.01]);
        assert_eq!(before.size, [38.0, 42.0, 0.0]);
        assert_eq!(after.min, before.min);
        assert_eq!(after.size, [38.0, 54.0, 0.0]);
    }

    #[test]
    fn floor_shadows_follow_each_depth_and_only_feather_exposed_sides() {
        let mut shallow = base();
        shallow.spec.size.depth = Length::from_inches_f64(12.0).unwrap();
        let mut deep = base();
        deep.spec.size.depth = Length::from_inches_f64(24.0).unwrap();
        let mut cabinets = kitchen([shallow, at_x(deep, 24.0)]);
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
        let cabinets = kitchen([base(), wall(), at_x(tall(), 30.0)]);
        let boxes: Vec<_> = layout(&cabinets, &BTreeMap::new(), Default::default())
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
        let mut placed = layout(&cabinets, &openings, Default::default());
        let (tinted_room, tinted_shadows, tinted) = furnish_at(
            &mut placed,
            Theme::Light,
            &BTreeMap::new(),
            &Selection {
                cabinets: BTreeSet::from([id]),
                ..Selection::default()
            },
            accent,
        );
        let n = placed[0].part_boxes.len() + placed[0].front_boxes.len();
        assert_eq!(placed[0].front_boxes.len(), 1);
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
    fn selected_opening_accents_only_its_paired_fronts_in_a_multi_opening_cabinet() {
        let cabinets = kitchen([base()]);
        let first = opening("drawer", 1);
        let mut second = opening("doors", 2);
        second.position = first.position.after();
        let openings = openings([first, second]);
        let id = EntityId::from_u128(1);
        let opening_id = EntityId::from_u128(101);
        let accent = Color32::from_rgb(0, 128, 255);
        let mut placed = layout(&cabinets, &openings, Default::default());
        let (_, _, rendered) = furnish_at(
            &mut placed,
            Theme::Light,
            &BTreeMap::new(),
            &Selection {
                cabinets: BTreeSet::from([id]),
                focus: Some(SelectionFocus::Opening(id, opening_id)),
                ..Selection::default()
            },
            accent,
        );
        let cabinet = &placed[0];
        let front_start = cabinet.part_boxes.len();
        let front_end = front_start + cabinet.front_boxes.len();
        let fronts = &rendered[front_start..front_end];
        let accent = accent.to_array().map(|channel| f32::from(channel) / 255.0);
        assert_eq!(fronts.len(), 3);
        assert_eq!(
            fronts[0].face,
            [
                0.95 - 0.95 * 0.10,
                0.92 + (accent[1] - 0.92) * 0.10,
                0.86 + (accent[2] - 0.86) * 0.10,
                1.0
            ]
        );
        assert_eq!(fronts[0].edge, accent);
        assert_eq!(fronts[1].face, accent);
        assert_eq!(fronts[2].face, accent);
        assert_eq!(fronts[1].edge, accent);
        assert_eq!(fronts[2].edge, accent);
        assert!(
            rendered[..front_start]
                .iter()
                .all(|part| part.edge == accent)
        );
    }

    #[test]
    fn selected_interior_part_is_accented_and_fronts_and_pulls_are_transparent() {
        let cabinets = kitchen([base()]);
        let openings = openings([opening("doors", 2)]);
        let id = *cabinets.keys().next().unwrap();
        let accent = Color32::from_rgb(0, 128, 255);
        let mut placed = layout(&cabinets, &openings, Default::default());
        let (_, _, parts) = furnish_at(
            &mut placed,
            Theme::Light,
            &BTreeMap::new(),
            &Selection {
                cabinets: BTreeSet::from([id]),
                focus: Some(SelectionFocus::Part(id, PartName::Shelf)),
                ..Selection::default()
            },
            accent,
        );
        let shelf = placed[0]
            .part_boxes
            .iter()
            .find(|part| part.part == PartName::Shelf)
            .unwrap();
        let selected = parts
            .iter()
            .find(|part| part.min == shelf.min.map(inches))
            .unwrap();
        assert_eq!(selected.face, [0.0, 128.0 / 255.0, 1.0, 1.0]);
        let fronts: Vec<_> = parts.iter().filter(|part| part.face[3] < 1.0).collect();
        assert_eq!(fronts.len(), 8);
        assert!(fronts.iter().all(|part| part.face[3] == 0.24));
        assert!(
            parts[..parts.len() - fronts.len()]
                .iter()
                .any(|part| part.face[3] == 1.0 && part.face != selected.face)
        );
    }

    #[test]
    fn dark_selection_keeps_birch_and_gently_darkens_fronts() {
        let cabinets = kitchen([base(), at_x(base(), 24.0)]);
        let openings = openings([opening("doors", 2)]);
        let id = *cabinets.keys().next().unwrap();
        let (_, _, plain) = furnish(&cabinets, &openings, Theme::Dark);
        let mut placed = layout(&cabinets, &openings, Default::default());
        let (_, _, selected) = furnish_at(
            &mut placed,
            Theme::Dark,
            &BTreeMap::new(),
            &Selection {
                cabinets: BTreeSet::from([id]),
                ..Selection::default()
            },
            Color32::from_rgb(190, 183, 226),
        );
        let n = placed[0].part_boxes.len() + placed[0].front_boxes.len();
        assert_eq!(placed[0].front_boxes.len(), 2);
        assert_eq!(selected[n..], plain[n..]);
        for (before, after) in plain[..n].iter().zip(&selected[..n]) {
            if before.face == BIRCH {
                assert_eq!(after.face, before.face);
            } else {
                for (plain, selected) in before.face[..3].iter().zip(&after.face[..3]) {
                    assert!((0.025..0.06).contains(&(plain - selected)));
                }
            }
            assert_eq!(
                after.edge,
                shade([190.0 / 255.0, 183.0 / 255.0, 226.0 / 255.0, 1.0])
            );
            assert_ne!(after.edge, before.edge);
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
            let placed = layout(&cabinets, &openings, Default::default());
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
        let long = (0..3).flat_map(|i| {
            let x = f64::from(i) * 84.0;
            [
                at_x(base(), x),
                at_x(wall(), x),
                at_x(tall(), x + 30.0),
                at_x(wall(), x + 54.0),
            ]
        });
        vec![
            kitchen([]),
            kitchen([base()]),
            kitchen(long),
            kitchen([wall(), at_x(big, 30.0)]),
        ]
    }

    #[test]
    fn production_view_glides_retargets_and_settles() {
        let context = eframe::egui::Context::default();
        let mut view = View3d::default();
        let mut cabinets = kitchen([base(), at_x(base(), 48.0)]);
        let openings = BTreeMap::new();
        let frame = |time: f64, view: &mut View3d, cabinets: &BTreeMap<EntityId, Cabinet>| {
            let mut output = context.run_ui(
                eframe::egui::RawInput {
                    time: Some(time),
                    ..Default::default()
                },
                |ui| {
                    view.ui(ui, None, cabinets, &openings, &Selection::default());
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
        let scene = scene(&kitchen([base(), at_x(tall(), 24.0)]));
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
                    view.ui(ui, None, cabinets, &BTreeMap::new(), &Selection::default());
                },
                (View3d::default(), cabinets),
            );
        app.hover_at(pos2(50.0, 150.0));
        app.run();
        app.event(Event::Zoom(1.25));
        app.run();
        let camera = app.state().0.camera.pose;
        app.set_size(vec2(300.0, 500.0));
        app.run();
        assert_eq!(app.state().0.camera.pose, camera);
        let aspect = app
            .state()
            .0
            .camera
            .framing
            .expect("resized framing")
            .aspect;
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
                        view.ui(ui, None, &cabinets, &BTreeMap::new(), &Selection::default());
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
                if let Some(clicked) = view
                    .ui(ui, None, &cabinets, &BTreeMap::new(), &Selection::default())
                    .picked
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
            .camera
            .framing
            .unwrap()
            .view_proj(&view.camera.pose)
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
        let cabinets = kitchen([base(), at_x(base(), 24.0)]);
        let id = EntityId::from_u128(2);
        let mut app = Harness::builder().with_step_dt(1.0 / 60.0).build_ui_state(
            move |ui, (view, selected): &mut (View3d, BTreeSet<EntityId>)| {
                view.ui(
                    ui,
                    None,
                    &cabinets,
                    &BTreeMap::new(),
                    &Selection {
                        cabinets: selected.clone(),
                        ..Selection::default()
                    },
                );
            },
            (View3d::default(), BTreeSet::new()),
        );
        app.run();
        let view = &app.state().0;
        let room = view.camera.framing.unwrap();
        let bounds = view.displayed[&id];
        let center = Vec3::from(bounds.min.map(inches)) + Vec3::from(bounds.size.map(inches)) * 0.5;
        let projected = room.view_proj(&view.camera.pose).project_point3(center);
        let viewport = app.get_by_label("3D view").rect();
        let hit = pos2(
            viewport.left() + (projected.x + 1.0) * viewport.width() * 0.5,
            viewport.top() + (1.0 - projected.y) * viewport.height() * 0.5,
        );
        app.state_mut().1.insert(id);
        app.run();
        assert_eq!(app.state().0.camera.framing.unwrap().target, room.target);
        app.key_press(Key::F);
        app.run();
        let framed = app.state().0.camera.framing.unwrap();
        assert_eq!(framed.target, center);
        assert!(framed.distance < room.distance);

        app.key_press(Key::Home);
        app.run();
        assert_eq!(app.state().0.camera.framing.unwrap().target, room.target);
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
            assert_eq!(app.state().0.camera.framing.unwrap().target, target);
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
        let Some(render_state) = crate::tests::test_render_state() else {
            return;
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
                        &Selection::default(),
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
        let view_proj = view.camera.framing.unwrap().view_proj(&view.camera.pose);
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
                view.camera.framing.unwrap().view_proj(&view.camera.pose),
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
        app.state_mut().0.camera.pose = Camera {
            pan: center - behind_reset,
            ..Camera::default()
        };
        let view = &app.state().0;
        assert_eq!(
            pick_cabinet(
                reset,
                viewport,
                view.camera.framing.unwrap().view_proj(&view.camera.pose),
                &view.displayed
            ),
            Some(EntityId::from_u128(1)),
        );
        app.hover_at(reset);
        app.run();
        assert_hover(&mut app, false, "over reset");
        app.get_by_label("Reset view").click();
        app.run();
        assert_eq!(app.state().0.camera.pose, Camera::default());
        assert_hover(&mut app, false, "clicked reset");
        app.hover_at(hit);
        app.run();
        assert_hover(&mut app, true, "return");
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
        let large = kitchen((0..8).map(|i| at_x(base(), f64::from(i) * 24.0)));
        let mut app = Harness::builder()
            .with_step_dt(1.0 / 60.0)
            .with_size(vec2(400.0, 300.0))
            .build_ui_state(
                |ui, (view, cabinets): &mut (View3d, _)| {
                    view.ui(ui, None, cabinets, &BTreeMap::new(), &Selection::default());
                },
                (View3d::default(), small.clone()),
            );
        let initial = app
            .state()
            .0
            .camera
            .framing
            .expect("initial framing")
            .distance;
        let assert_corners_fit = |app: &Harness<'_, (View3d, BTreeMap<EntityId, Cabinet>)>| {
            let (room, ..) = furnish(&app.state().1, &BTreeMap::new(), Theme::Dark);
            let framing = app.state().0.camera.framing.expect("transition framing");
            let view_proj = framing.view_proj(&app.state().0.camera.pose);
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
        let growing = app
            .state()
            .0
            .camera
            .framing
            .expect("easing framing")
            .distance;
        app.run_steps(25);
        let grown = app
            .state()
            .0
            .camera
            .framing
            .expect("settled framing")
            .distance;
        assert!(
            (growing - initial).abs() > f32::EPSILON && (grown - initial).abs() > f32::EPSILON,
            "{initial} → {growing} → {grown}"
        );
        app.state_mut().1 = small.clone();
        app.run_steps(5);
        let shrinking = app
            .state()
            .0
            .camera
            .framing
            .expect("easing framing")
            .distance;
        assert!(initial < shrinking && shrinking < grown);
        assert_corners_fit(&app);
        app.run_steps(25);
        assert_corners_fit(&app);
        assert_eq!(
            app.state()
                .0
                .camera
                .framing
                .expect("settled framing")
                .distance,
            initial
        );

        app.hover_at(pos2(50.0, 150.0));
        app.run();
        app.event(Event::Zoom(1.25));
        app.run();
        let manual = app.state().0.camera.pose;
        assert!(manual.distance < Camera::default().distance);
        app.state_mut().1 = large;
        app.run_steps(25);
        assert_eq!(app.state().0.camera.pose, manual);
        assert_eq!(
            app.state()
                .0
                .camera
                .framing
                .expect("manual framing")
                .distance,
            initial
        );

        app.key_press(Key::Home);
        app.run();
        assert_eq!(app.state().0.camera.pose, Camera::default());
        assert_eq!(
            app.state()
                .0
                .camera
                .framing
                .expect("reset framing")
                .distance,
            grown
        );
        app.event(Event::Zoom(1.25));
        app.run();
        assert!(app.state().0.camera.pose.distance < Camera::default().distance);
        app.get_by_label("Reset view").click();
        app.run();
        assert_eq!(app.state().0.camera.pose, Camera::default());
    }

    #[test]
    fn dragging_the_view_orbits_it_and_dragging_outside_leaves_it_alone() {
        let mut app = harness(kitchen([base()]));
        let home = app.state().camera.pose;
        drag(
            &mut app,
            pos2(300.0, 250.0),
            pos2(260.0, 250.0),
            PointerButton::Primary,
            Modifiers::NONE,
        );
        assert_eq!(app.state().camera.pose, home, "dragging outside the view");

        drag(
            &mut app,
            pos2(50.0, 150.0),
            pos2(90.0, 170.0),
            PointerButton::Primary,
            Modifiers::NONE,
        );
        let camera = app.state().camera.pose;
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
            let camera = app.state().camera.pose;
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
        let home = app.state().camera.pose;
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
        let panned = app.state().camera.pose;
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
        let wheeled = app.state().camera.pose;
        assert!(wheeled.distance < panned.distance, "{wheeled:?}");
        assert_eq!((wheeled.right, wheeled.up), (home.right, home.up));

        app.event(Event::Zoom(1.25));
        app.run();
        let pinched = app.state().camera.pose;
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
        assert_eq!(app.state().camera.pose, Camera::default());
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
