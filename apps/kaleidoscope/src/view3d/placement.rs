//! Scene guides for an uncommitted destination. They aren't part of cabinet picking or layout.

use eframe::egui::{Color32, Label, Rect, RichText, Ui, vec2};
use glam::{Mat4, Vec3};
use kaleidoscope_core::Length;
use kaleidoscope_doc::EntityId;
use kaleidoscope_model::{Bounds, Run};

use super::{Instance, ROOM_MARGIN, box_corners, inches, rgba};

const LIFT: f32 = 0.04;
const THICKNESS: f32 = 0.12;

pub(crate) struct Placement {
    pub(crate) bounds: Bounds,
    pub(crate) blocker: Option<PlacementMark>,
}

#[derive(Clone, Copy)]
pub(crate) enum PlacementMark {
    Cabinet(EntityId),
    Reservation {
        run: Run,
        start: Length,
        end: Length,
    },
    WallEnd(Length),
}

impl Placement {
    pub(super) fn offscreen(&self, view_proj: Mat4) -> bool {
        let min = self.bounds.min.map(inches).into();
        let size = self.bounds.size.map(inches).into();
        let corners = box_corners(min, size).map(|p| view_proj * p.extend(1.0));
        // A box entirely outside one clip plane can't be visible, even with a manual camera.
        [-1.0, 1.0].into_iter().any(|sign| {
            corners.iter().all(|p| sign * p.x > p.w) || corners.iter().all(|p| sign * p.y > p.w)
        }) || corners.iter().all(|p| p.z < 0.0)
            || corners.iter().all(|p| p.z > p.w)
    }

    pub(super) fn furnish(
        &self,
        room: &mut [Instance; 2],
        parts: &mut Vec<Instance>,
        accent: Color32,
        alert: Color32,
    ) {
        let right = match self.blocker {
            Some(PlacementMark::WallEnd(x)) => x,
            Some(PlacementMark::Reservation { end, .. }) => self.bounds.right().max(end),
            _ => self.bounds.right(),
        };
        for slab in &mut *room {
            slab.size[0] = slab.size[0].max(inches(right) + 2.0 * ROOM_MARGIN);
        }
        // The draw pass puts opaque guides before the transparent destination.
        parts.splice(..0, self.markers(room, alert).into_iter().flatten());
        let mut face = rgba(accent);
        face[3] = 0.30;
        parts.push(Instance {
            min: self.bounds.min.map(inches),
            size: self.bounds.size.map(inches),
            face,
            edge: face,
        });
    }

    fn markers(&self, room: &[Instance; 2], alert: Color32) -> [Option<Instance>; 2] {
        match self.blocker {
            Some(PlacementMark::WallEnd(x)) => wall_end_guide(room, inches(x), alert).map(Some),
            Some(PlacementMark::Reservation { run, start, end }) => {
                let x = inches(start);
                let width = inches(end - start);
                let [_, y, z] = self.bounds.min.map(inches);
                let [_, height, depth] = self.bounds.size.map(inches);
                let span = match run {
                    Run::Base => mark(
                        [x, LIFT, 0.0],
                        [width, THICKNESS, (z + depth).max(0.0) + 4.0],
                        alert,
                    ),
                    Run::Wall => mark([x, y, LIFT], [width, height, THICKNESS], alert),
                };
                [Some(span), None]
            }
            _ => [None, None],
        }
    }
}

pub(super) fn mark_origin(room: &[Instance; 2], parts: &mut Vec<Instance>, ink: Color32) {
    parts.splice(..0, wall_end_guide(room, 0.0, ink));
}

fn wall_end_guide(room: &[Instance; 2], x: f32, ink: Color32) -> [Instance; 2] {
    let [floor, wall] = room;
    let left = x - 0.25;
    [
        mark([left, 0.0, LIFT], [0.5, wall.size[1], THICKNESS], ink),
        mark([left, LIFT, 0.0], [0.5, THICKNESS, floor.size[2]], ink),
    ]
}

fn mark(min: [f32; 3], size: [f32; 3], ink: Color32) -> Instance {
    let colour = rgba(ink);
    Instance {
        min,
        size,
        face: colour,
        edge: colour,
    }
}

pub(super) fn origin_label(
    ui: &mut Ui,
    rect: Rect,
    view_proj: Mat4,
    room: &[Instance; 2],
    ink: Color32,
) {
    let [floor, wall] = room;
    // Use the wall or floor end of the same X=0 guide, whichever fits in the viewport.
    for (anchor, offset) in [
        (Vec3::new(0.0, wall.size[1], LIFT), -10.0),
        (Vec3::new(0.0, LIFT, floor.size[2]), 10.0),
    ] {
        let clip = view_proj * anchor.extend(1.0);
        if clip.w <= 0.0 || clip.z < 0.0 || clip.z > clip.w {
            continue;
        }
        let centre = rect.center() + rect.size() * vec2(clip.x, -clip.y) / (2.0 * clip.w);
        let label_rect = Rect::from_center_size(centre + vec2(0.0, offset), vec2(28.0, 18.0));
        if rect.contains_rect(label_rect) {
            ui.place(
                label_rect,
                Label::new(
                    RichText::new("0″")
                        .monospace()
                        .color(ink)
                        .background_color(ui.visuals().panel_fill),
                )
                .selectable(false),
            );
            return;
        }
    }
}
