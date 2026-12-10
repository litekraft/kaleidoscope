//! Viewport navigation and automatic room framing.

use eframe::egui::{
    Event, Key, MouseWheelSource, MouseWheelUnit, PointerButton, Rect, Response, Ui, Vec2,
};
use glam::{Mat4, Vec3};

pub(super) const LENS: f32 = 30.0_f32.to_radians();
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
pub(super) struct Camera {
    /// Degrees right of straight on.
    pub(super) right: f32,
    /// Degrees up from level.
    pub(super) up: f32,
    /// The eye's distance, as a fraction of the distance that frames the room.
    pub(super) distance: f32,
    /// How far the room's middle is moved from where it frames itself, in inches.
    pub(super) pan: Vec3,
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
    pub(super) fn orbit_by(&mut self, drag: Vec2) {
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
pub(super) struct Framing {
    /// The middle of the room.
    pub(super) target: Vec3,
    /// The eye's distance from the target at the home view that fits every point.
    pub(super) distance: f32,
    /// How far the farthest point lies from the target.
    radius: f32,
    /// The viewport's width over its height.
    pub(super) aspect: f32,
}

impl Framing {
    /// Frames `points` through the home view in a viewport of `aspect`.
    pub(super) fn new(points: &[Vec3], aspect: f32) -> Self {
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
    pub(super) fn view_proj(&self, camera: &Camera) -> Mat4 {
        let target = self.target + camera.pan;
        let distance = camera.eye_distance(self);
        let near = (distance - self.radius).max(MIN_DEPTH) / 2.0;
        let far = (distance + self.radius).max(near * 2.0) * 2.0;
        glam::camera::rh::proj::directx::perspective(LENS, self.aspect, near, far)
            * glam::camera::rh::view::look_at_mat4(self.eye(camera), target, Vec3::Y)
    }
}

pub(super) struct Projection {
    pub(super) matrix: Mat4,
    pub(super) eye: Vec3,
}

#[derive(Default)]
pub(super) struct ViewportCamera {
    pub(super) pose: Camera,
    pub(super) framing: Option<Framing>,
    transition: Option<(Framing, Framing, f64)>,
    manual: bool,
}

impl ViewportCamera {
    pub(super) fn update(
        &mut self,
        ui: &Ui,
        response: Option<&Response>,
        rect: Rect,
        corners: &[Vec3],
        reset: bool,
    ) -> Projection {
        let now = ui.input(|i| i.time);
        let requested = Framing::new(corners, rect.aspect_ratio());
        if self.framing.is_none() {
            self.framing = Some(requested);
        }
        let before = self.pose;
        let framing = self.framing.as_ref().copied().unwrap_or(requested);
        if let Some(response) = response {
            self.pose.input(ui, response, &framing, rect);
        }
        if self.pose != before {
            self.manual = true;
            self.transition = None;
        }
        if !self.manual {
            let displayed = self.framing.unwrap_or(requested);
            let needs_transition = self
                .transition
                .as_ref()
                .is_none_or(|(_, target, _)| *target != requested);
            if displayed != requested && needs_transition {
                self.transition = Some((displayed, requested, now));
            }
            if let Some((from, to, started)) = self.transition {
                let progress = (3.0 * (now - started)).clamp(0.0, 1.0) as f32;
                let eased = progress * progress * (3.0 - 2.0 * progress);
                let target = from.target.lerp(to.target, eased);
                let distance = (from.distance + (to.distance - from.distance) * eased)
                    .max(Framing::distance_for(corners, target, to.aspect));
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
        if reset
            || (!ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(Key::Home)))
        {
            self.pose = Camera::default();
            self.manual = false;
            self.transition = None;
            self.framing = Some(requested);
        }
        let mut framing = self.framing.unwrap_or(requested);
        if self.manual {
            // Manual camera placement is stable, but projection follows the live texture aspect.
            framing.aspect = requested.aspect;
            self.framing = Some(framing);
        }
        self.projection(framing)
    }

    pub(super) fn focus(&mut self, points: &[Vec3], room: &[Vec3], aspect: f32) -> Projection {
        let mut framing = Framing::new(points, aspect);
        framing.distance = Framing::distance_from(points, framing.target, aspect, self.pose);
        // Keep the whole room within the clipping range even when framing only part of it.
        framing.radius = room
            .iter()
            .map(|p| p.distance(framing.target))
            .fold(framing.radius, f32::max);
        self.pose.pan = Vec3::ZERO;
        self.pose.distance = 1.0;
        self.framing = Some(framing);
        self.manual = true;
        self.transition = None;
        self.projection(framing)
    }

    fn projection(&self, framing: Framing) -> Projection {
        Projection {
            matrix: framing.view_proj(&self.pose),
            eye: framing.eye(&self.pose),
        }
    }
}
