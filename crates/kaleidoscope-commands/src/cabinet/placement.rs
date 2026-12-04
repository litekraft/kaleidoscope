//! Along-wall destinations, checked against the same fit rules as other cabinet edits.

use std::fmt;

use kaleidoscope_core::Length;
use kaleidoscope_doc::{EntityId, Op, Value};
use kaleidoscope_model::{Cabinet, POSITION_X, Room};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use super::{read_cabinet, read_cabinets, read_room};
use crate::registry::params;
use crate::{CommandError, Session};

/// A named obstacle at the destination. `cabinet.preview_move` returns it as `blocker`
/// (null when clear), and `cabinet.move` reports it in [`CommandError::PlacementBlocked`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlacementBlocker {
    Cabinet { id: EntityId, name: String },
    Reservation { id: EntityId, name: String },
    LeftWallEnd,
    RightWallEnd { x: Length },
}

impl fmt::Display for PlacementBlocker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cabinet { name, .. } => write!(f, "the cabinet would overlap {name}"),
            Self::Reservation { name, .. } => {
                write!(f, "the cabinet would overlap reservation {name}")
            }
            Self::LeftWallEnd => f.write_str("the cabinet would extend past the left wall end"),
            Self::RightWallEnd { .. } => {
                f.write_str("the cabinet would extend past the right wall end")
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MoveParams {
    id: EntityId,
    x: Length,
}

pub(super) fn preview_move(s: &mut Session, p: &Json) -> Result<Json, CommandError> {
    let command = "cabinet.preview_move";
    let (_, blocker) = check_move(s, command, &params(command, p)?)?;
    Ok(json!({"blocker": blocker}))
}

pub(super) fn move_cabinet(s: &mut Session, p: &Json) -> Result<Json, CommandError> {
    let command = "cabinet.move";
    let p = params(command, p)?;
    let (old, blocker) = check_move(s, command, &p)?;
    if let Some(blocker) = blocker {
        return Err(CommandError::PlacementBlocked(blocker));
    }
    if old != p.x {
        s.commit(
            "Move cabinet",
            vec![Op::Set {
                id: p.id,
                key: POSITION_X.into(),
                old: Some(Value::Length(old)),
                new: Some(Value::Length(p.x)),
            }],
        )?;
    }
    Ok(json!({}))
}

fn check_move(
    s: &Session,
    command: &str,
    p: &MoveParams,
) -> Result<(Length, Option<PlacementBlocker>), CommandError> {
    let mut cabinet = read_cabinet(s, command, p.id)?;
    let old = cabinet.spec.position.x;
    cabinet.spec.position.x = p.x;
    let room = read_room(s, command)?;
    let cabinets = read_cabinets(s, command)?;
    let others = cabinets.iter().filter(|(id, _)| **id != p.id);
    Ok((old, blocker(command, &room, &cabinet, others)?))
}

pub(super) fn require_fit<'a>(
    command: &str,
    room: &Room,
    cabinet: &Cabinet,
    others: impl Iterator<Item = (&'a EntityId, &'a Cabinet)>,
) -> Result<(), CommandError> {
    match blocker(command, room, cabinet, others)? {
        Some(blocker) => Err(CommandError::bad_params(command, blocker.to_string())),
        None => Ok(()),
    }
}

fn blocker<'a>(
    command: &str,
    room: &Room,
    cabinet: &Cabinet,
    mut others: impl Iterator<Item = (&'a EntityId, &'a Cabinet)>,
) -> Result<Option<PlacementBlocker>, CommandError> {
    let x = cabinet.spec.position.x;
    if x < Length::ZERO {
        return Ok(Some(PlacementBlocker::LeftWallEnd));
    }
    if let Some(end) = room.wall_length
        && x.checked_add(cabinet.spec.size.width)
            .is_none_or(|right| right > end)
    {
        return Ok(Some(PlacementBlocker::RightWallEnd { x: end }));
    }
    cabinet
        .check()
        .map_err(|msg| CommandError::bad_params(command, msg))?;
    let bounds = cabinet.spec.bounds();
    if let Some((&id, other)) = others.find(|(_, other)| bounds.overlaps(other.spec.bounds())) {
        return Ok(Some(PlacementBlocker::Cabinet {
            id,
            name: other.spec.name.clone(),
        }));
    }
    let (run, right) = (cabinet.spec.run(), bounds.right());
    Ok(room
        .reservations
        .iter()
        .find(|(_, r)| r.run == run && x < r.end_x && r.start_x < right)
        .map(|(&id, r)| PlacementBlocker::Reservation {
            id,
            name: r.name.clone(),
        }))
}
