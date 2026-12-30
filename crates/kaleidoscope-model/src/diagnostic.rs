use std::fmt;

use kaleidoscope_core::Length;

use crate::PartName;
use crate::cabinet::{DEPTH, HEIGHT, SHELVES, TOE_HEIGHT, TOE_SETBACK, TOP};

/// A build or fit problem in one cabinet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Diagnostic {
    WideDoor,
    OpeningStackDoesNotFit,
    FrontDepthOverflow,
    UnknownTop(String),
    StoppedJointPending {
        part: PartName,
    },
    PartTooSmall {
        part: PartName,
        length: Length,
        width: Length,
    },
    StretcherDepthConflict {
        shortfall: Length,
    },
    ToeReachesCabinetHeight,
    ToeSetbackTooDeep {
        excess: Length,
    },
    CarcassHeightConflict {
        shortfall: Length,
    },
    ShelfStackDoesNotFit,
    DoorAboveHingeRange {
        maximum: Length,
        hinges: u8,
    },
    NoDrawerSlideFits,
    DrawerBoxDoesNotFit,
}

/// The part or cabinet property affected by a diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticTarget {
    Part(PartName),
    Property(&'static str),
}

impl Diagnostic {
    /// Stable reason code, independent of the display message and its dimensions.
    pub fn code(&self) -> &'static str {
        match self {
            Self::WideDoor => "wide_door",
            Self::OpeningStackDoesNotFit => "opening_stack_does_not_fit",
            Self::FrontDepthOverflow => "front_depth_overflow",
            Self::UnknownTop(_) => "unknown_top",
            Self::StoppedJointPending { .. } => "stopped_joint_pending",
            Self::PartTooSmall { .. } => "part_too_small",
            Self::StretcherDepthConflict { .. } => "stretcher_depth_conflict",
            Self::ToeReachesCabinetHeight => "toe_reaches_cabinet_height",
            Self::ToeSetbackTooDeep { .. } => "toe_setback_too_deep",
            Self::CarcassHeightConflict { .. } => "carcass_height_conflict",
            Self::ShelfStackDoesNotFit => "shelf_stack_does_not_fit",
            Self::DoorAboveHingeRange { .. } => "door_above_hinge_range",
            Self::NoDrawerSlideFits => "no_drawer_slide_fits",
            Self::DrawerBoxDoesNotFit => "drawer_box_does_not_fit",
        }
    }

    /// Cabinet-wide warnings have no individual target.
    pub fn target(&self) -> Option<DiagnosticTarget> {
        match self {
            Self::UnknownTop(_) => Some(DiagnosticTarget::Property(TOP)),
            Self::PartTooSmall { part, .. } | Self::StoppedJointPending { part } => {
                Some(DiagnosticTarget::Part(*part))
            }
            Self::StretcherDepthConflict { .. } => Some(DiagnosticTarget::Property(DEPTH)),
            Self::ToeReachesCabinetHeight => Some(DiagnosticTarget::Property(TOE_HEIGHT)),
            Self::ToeSetbackTooDeep { .. } => Some(DiagnosticTarget::Property(TOE_SETBACK)),
            Self::CarcassHeightConflict { .. } => Some(DiagnosticTarget::Property(HEIGHT)),
            Self::ShelfStackDoesNotFit => Some(DiagnosticTarget::Property(SHELVES)),
            Self::FrontDepthOverflow => Some(DiagnosticTarget::Property(crate::stock::FRONT)),
            Self::WideDoor
            | Self::OpeningStackDoesNotFit
            | Self::DoorAboveHingeRange { .. }
            | Self::NoDrawerSlideFits
            | Self::DrawerBoxDoesNotFit => None,
        }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WideDoor => f.write_str("A door is wider than 24 inches"),
            Self::OpeningStackDoesNotFit => {
                f.write_str("The opening stack does not fit on the cabinet face")
            }
            Self::FrontDepthOverflow => f.write_str("Front stock is too thick to place on the cabinet"),
            Self::UnknownTop(top) => {
                write!(f, "Top `{top}` is unknown, so no top or stretchers are listed")
            }
            Self::StoppedJointPending { part } => write!(
                f,
                "{part} uses a stopped joint; its geometry is not implemented and the preview shows a butt joint"
            ),
            Self::PartTooSmall { part, length, width } => {
                write!(f, "{part} works out to {length} × {width}, too small to cut")
            }
            Self::StretcherDepthConflict { shortfall } => write!(
                f,
                "Cabinet is {} too shallow for the front and rear stretchers",
                shortfall.to_coordinate_string()
            ),
            Self::ToeReachesCabinetHeight => f.write_str("Toe height must be less than cabinet height"),
            Self::ToeSetbackTooDeep { excess } => write!(
                f,
                "Toe setback is {} too deep for the side notch or toe kick",
                excess.to_coordinate_string()
            ),
            Self::CarcassHeightConflict { shortfall } => write!(
                f,
                "Cabinet is {} too short for the bottom to fit below the top or stretchers",
                shortfall.to_coordinate_string()
            ),
            Self::ShelfStackDoesNotFit => {
                f.write_str("The shelf stack does not fit inside the cabinet; shelves are omitted")
            }
            Self::DoorAboveHingeRange { maximum, hinges } => {
                write!(f, "A door is over {maximum} tall; {hinges} hinges are listed per door")
            }
            Self::NoDrawerSlideFits => f.write_str(
                "No Library slide fits this cabinet's drawers; slides, locking devices and boxes are omitted",
            ),
            Self::DrawerBoxDoesNotFit => f.write_str("A drawer box does not fit and is omitted"),
        }
    }
}
