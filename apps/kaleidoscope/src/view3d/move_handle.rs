use eframe::egui::{
    Button, CursorIcon, PointerButton, Pos2, Rect, Response, TextWrapMode, Ui, Vec2, vec2,
};
use glam::{Mat4, Vec3};
use kaleidoscope_core::Length;
use kaleidoscope_doc::EntityId;
use kaleidoscope_model::Bounds;

use super::inches;

pub(super) struct MoveHandle {
    id: EntityId,
    rect: Rect,
    initial: Length,
    axis: Vec2,
    start_w: f32,
    end_w: f32,
}

pub(super) struct MoveGesture {
    handle: MoveHandle,
    press: Pos2,
}

impl MoveHandle {
    pub(super) fn new(
        id: EntityId,
        bounds: Bounds,
        initial: Length,
        matrix: Mat4,
        view: Rect,
    ) -> Option<Self> {
        let [x, y, z] = bounds.min.map(inches);
        let [width, height, depth] = bounds.size.map(inches);
        let anchor = Vec3::new(x + width / 2.0, y + height / 2.0, z + depth);
        let start = matrix * anchor.extend(1.0);
        let end = matrix * (anchor + 12.0 * Vec3::X).extend(1.0);
        if start.w <= 0.0 || end.w <= 0.0 || !(0.0..=start.w).contains(&start.z) {
            return None;
        }
        let project =
            |clip: glam::Vec4| view.center() + view.size() * vec2(clip.x, -clip.y) / (2.0 * clip.w);
        let center = project(start);
        let axis = project(end) - center;
        let rect = Rect::from_center_size(center, vec2(70.0, 28.0));
        // Too little projected wall length to pick a destination reliably.
        (axis.length() >= 4.0 && view.contains_rect(rect)).then_some(Self {
            id,
            rect,
            initial,
            axis,
            start_w: start.w,
            end_w: end.w,
        })
    }

    pub(super) fn draw(&self, ui: &mut Ui) {
        // Claim clicks; the viewport routes drags so camera gestures still work here.
        ui.place(
            self.rect,
            Button::new("↔ Move").wrap_mode(TextWrapMode::Extend),
        )
        .on_hover_cursor(CursorIcon::Grab)
        .on_hover_text("Drag this cabinet along the wall");
    }

    pub(super) fn cabinet(&self) -> EntityId {
        self.id
    }

    pub(super) fn overlaps(&self, rect: Rect) -> bool {
        self.rect.intersects(rect)
    }

    pub(super) fn start(self, ui: &Ui, response: &Response) -> Option<MoveGesture> {
        if !response.drag_started_by(PointerButton::Primary) {
            return None;
        }
        let press = ui.input(|input| {
            (input.focused && input.modifiers.is_none())
                .then(|| input.pointer.press_origin())
                .flatten()
        })?;
        self.rect.contains(press).then_some(MoveGesture {
            handle: self,
            press,
        })
    }
}

impl MoveGesture {
    pub(super) fn handle(&self) -> &MoveHandle {
        &self.handle
    }

    pub(super) fn destination(&self, pointer: Pos2) -> Option<Length> {
        let handle = &self.handle;
        // Project the pointer displacement onto the wall axis, then undo perspective division.
        let along = (pointer - self.press).dot(handle.axis) / handle.axis.length_sq();
        let denominator = handle.end_w + along * (handle.start_w - handle.end_w);
        if denominator <= 0.0 {
            return None;
        }
        let dx = 12.0 * along * handle.start_w / denominator;
        handle
            .initial
            .checked_add(Length::from_inches_f64(f64::from(dx))?)
    }
}
