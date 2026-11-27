//! Layer L1: Library entry types and their validation.
//!
//! Entries are TOML files under `library/`, embedded at compile time and parsed together on first use (see `docs/decisions.md` and `library/README.md`).

mod cabinet;
mod hardware;

use std::collections::BTreeSet;
use std::fmt;
use std::sync::OnceLock;

use serde::Deserialize;
use serde::de::DeserializeOwned;

pub use cabinet::{CabinetTemplate, OpeningTemplate};
pub use hardware::{
    Hinge, HingeBand, HingeFit, Pull, PullFit, ShelfPin, ShelfPinFit, Slide, SlideFit,
};
pub use uuid::Uuid;

/// Every cabinet template in the Library.
pub fn cabinet_templates() -> Result<&'static [CabinetTemplate], LibraryError> {
    library().map(|l| l.cabinets.as_slice())
}

pub fn hinges() -> Result<&'static [Hinge], LibraryError> {
    library().map(|l| l.hinges.as_slice())
}

pub fn slides() -> Result<&'static [Slide], LibraryError> {
    library().map(|l| l.slides.as_slice())
}

pub fn shelf_pins() -> Result<&'static [ShelfPin], LibraryError> {
    library().map(|l| l.shelf_pins.as_slice())
}

pub fn pulls() -> Result<&'static [Pull], LibraryError> {
    library().map(|l| l.pulls.as_slice())
}

/// One kind's entry files: each file's stem and text.
type Files<'a> = &'a [(&'static str, &'a str)];

#[cfg_attr(test, derive(Default))]
struct LibraryFiles<'a> {
    cabinets: Files<'a>,
    hinges: Files<'a>,
    slides: Files<'a>,
    shelf_pins: Files<'a>,
    pulls: Files<'a>,
}

const FILES: LibraryFiles<'static> = LibraryFiles {
    cabinets: cabinet::CABINETS,
    hinges: hardware::HINGES,
    slides: hardware::SLIDES,
    shelf_pins: hardware::SHELF_PINS,
    pulls: hardware::PULLS,
};

struct Library {
    cabinets: Vec<CabinetTemplate>,
    hinges: Vec<Hinge>,
    slides: Vec<Slide>,
    shelf_pins: Vec<ShelfPin>,
    pulls: Vec<Pull>,
}

fn library() -> Result<&'static Library, LibraryError> {
    static LIBRARY: OnceLock<Result<Library, LibraryError>> = OnceLock::new();
    LIBRARY
        .get_or_init(|| Library::load(&FILES))
        .as_ref()
        .map_err(Clone::clone)
}

impl Library {
    /// Parses every kind into one set of ids, so an id is unique across the whole Library.
    fn load(files: &LibraryFiles) -> Result<Self, LibraryError> {
        let mut ids = BTreeSet::new();
        Ok(Self {
            cabinets: parse(files.cabinets, &mut ids)?,
            hinges: parse(files.hinges, &mut ids)?,
            slides: parse(files.slides, &mut ids)?,
            shelf_pins: parse(files.shelf_pins, &mut ids)?,
            pulls: parse(files.pulls, &mut ids)?,
        })
    }
}

/// The `id` every entry has, read on its own whatever the entry's kind.
#[derive(Deserialize)]
struct Id {
    id: Uuid,
}

fn parse<T: DeserializeOwned>(
    files: Files,
    ids: &mut BTreeSet<Uuid>,
) -> Result<Vec<T>, LibraryError> {
    files
        .iter()
        .map(|&(entry, text)| {
            let err = |msg: String| LibraryError { entry, msg };
            let item: T = toml::from_str(text).map_err(|e| err(e.to_string()))?;
            let Id { id } = toml::from_str(text).map_err(|e| err(e.to_string()))?;
            if id.get_version_num() != 7 {
                return Err(err(format!("id {id} is not a UUIDv7")));
            }
            if !ids.insert(id) {
                return Err(err(format!("id {id} is used twice")));
            }
            Ok(item)
        })
        .collect()
}

/// A Library entry that failed to load. Names the entry's file stem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryError {
    pub entry: &'static str,
    pub msg: String,
}

impl fmt::Display for LibraryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Library entry `{}`: {}", self.entry, self.msg)
    }
}

impl std::error::Error for LibraryError {}

#[cfg(test)]
mod tests {
    use kaleidoscope_core::Length;

    use super::*;

    fn len(text: &str) -> Length {
        Length::parse(text, Length::ZERO).unwrap()
    }

    const V7: &str = "01a14f98-58bf-75ce-a7b2-000000000001";

    fn shelf_pin(id: &str) -> String {
        format!(
            "id = \"{id}\"\nname = \"Test\"\nsource = \"test\"\ndiameter = 5000000\n[fit]\npins_per_shelf = 4\n"
        )
    }

    fn pull(id: &str) -> String {
        format!(
            "id = \"{id}\"\nname = \"Test\"\nsource = \"test\"\nfinishes = []\n[fit]\nhole_spacings = [1]\n"
        )
    }

    #[test]
    fn rejects_an_id_used_twice_across_kinds() {
        let (a, b) = (shelf_pin(V7), pull(V7));
        let files = LibraryFiles {
            shelf_pins: &[("a", &a)],
            pulls: &[("b", &b)],
            ..LibraryFiles::default()
        };
        assert_eq!(
            Library::load(&files).err(),
            Some(LibraryError {
                entry: "b",
                msg: format!("id {V7} is used twice"),
            })
        );
    }

    #[test]
    fn rejects_an_id_that_is_not_v7() {
        let v4 = "01a14f98-58bf-45ce-a7b2-000000000001";
        let a = shelf_pin(v4);
        let files = LibraryFiles {
            shelf_pins: &[("a", &a)],
            ..LibraryFiles::default()
        };
        assert_eq!(
            Library::load(&files).err(),
            Some(LibraryError {
                entry: "a",
                msg: format!("id {v4} is not a UUIDv7"),
            })
        );
    }

    #[test]
    fn rejects_an_unknown_field() {
        let a = pull(V7) + "finish = \"brass\"\n";
        let files = LibraryFiles {
            pulls: &[("a", &a)],
            ..LibraryFiles::default()
        };
        let err = Library::load(&files).err().unwrap();
        assert_eq!(err.entry, "a");
        assert!(err.msg.contains("unknown field `finish`"), "{}", err.msg);
    }

    #[test]
    fn the_hinge_has_the_decided_door_height_bands() {
        let [hinge] = hinges().unwrap() else {
            panic!("expected one hinge");
        };
        let bands: Vec<_> = hinge
            .fit
            .bands
            .iter()
            .map(|b| (b.up_to, b.hinges))
            .collect();
        assert_eq!(
            bands,
            [
                (len("36\""), 2),
                (len("64\""), 3),
                (len("87\""), 4),
                (len("98\""), 5)
            ]
        );
    }

    #[test]
    fn the_slide_has_the_decided_lengths_and_deductions() {
        let [slide] = slides().unwrap() else {
            panic!("expected one slide");
        };
        assert_eq!(
            slide.fit.lengths,
            ["9\"", "12\"", "15\"", "18\"", "21\""].map(len)
        );
        assert_eq!(slide.fit.depth_clearance, len("3/4\""));
        assert_eq!(slide.fit.box_width_deduction, len("13/32\""));
        assert_eq!(slide.fit.box_height_deduction, len("21mm"));
    }

    #[test]
    fn a_shelf_takes_four_pins() {
        let pins: Vec<_> = shelf_pins()
            .unwrap()
            .iter()
            .map(|p| p.fit.pins_per_shelf)
            .collect();
        assert_eq!(pins, [4]);
    }

    #[test]
    fn the_pull_comes_in_six_hole_spacings() {
        let [pull] = pulls().unwrap() else {
            panic!("expected one pull");
        };
        assert_eq!(
            pull.fit.hole_spacings,
            ["96mm", "128mm", "160mm", "192mm", "224mm", "256mm"].map(len)
        );
    }
}
