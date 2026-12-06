//! Scene guides for an uncommitted destination. They aren't part of cabinet picking or layout.

use eframe::egui::Color32;
use kaleidoscope_core::Length;
use kaleidoscope_doc::EntityId;
use kaleidoscope_model::{Bounds, Run};

use super::{Instance, ROOM_MARGIN, inches};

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
        const LIFT: f32 = 0.04;
        const THICKNESS: f32 = 0.12;
        let edge = rgba(alert);
        let mark = |min, size| Instance {
            min,
            size,
            face: edge,
            edge,
        };
        match self.blocker {
            Some(PlacementMark::WallEnd(x)) => {
                let [floor, wall] = room;
                let left = inches(x) - 0.25;
                [
                    Some(mark([left, 0.0, LIFT], [0.5, wall.size[1], THICKNESS])),
                    Some(mark([left, LIFT, 0.0], [0.5, THICKNESS, floor.size[2]])),
                ]
            }
            Some(PlacementMark::Reservation { run, start, end }) => {
                let x = inches(start);
                let width = inches(end - start);
                let [_, y, z] = self.bounds.min.map(inches);
                let [_, height, depth] = self.bounds.size.map(inches);
                let span = match run {
                    Run::Base => mark(
                        [x, LIFT, 0.0],
                        [width, THICKNESS, (z + depth).max(0.0) + 4.0],
                    ),
                    Run::Wall => mark([x, y, LIFT], [width, height, THICKNESS]),
                };
                [Some(span), None]
            }
            _ => [None, None],
        }
    }
}

fn rgba(color: Color32) -> [f32; 4] {
    color.to_array().map(|channel| f32::from(channel) / 255.0)
}
