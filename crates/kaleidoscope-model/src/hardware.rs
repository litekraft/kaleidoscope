use kaleidoscope_core::Length;
use kaleidoscope_library::Slide;

use crate::{Diagnostic, FrontBox};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawerFit {
    NoSlide,
    Slide {
        length: Length,
        size: Option<[Length; 3]>,
    },
}

/// Hardware sizing for the generated fronts, using the default Library hardware.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HardwareFit {
    pub hinges: u32,
    pub drawers: Vec<DrawerFit>,
    pub hinge_diagnostic: Option<Diagnostic>,
    pub drawer_diagnostic: Option<Diagnostic>,
}

impl HardwareFit {
    pub(crate) fn new(fronts: &[FrontBox], interior: [Length; 4]) -> Self {
        let mut fit = Self::default();
        if let Some(hinge) = kaleidoscope_library::hinges()
            .ok()
            .and_then(|items| items.first())
        {
            for front in fronts.iter().filter(|front| !front.drawer) {
                let height = front.size[1];
                if let Some(band) = hinge.fit.bands.iter().find(|band| height <= band.up_to) {
                    fit.hinges += u32::from(band.hinges);
                } else if let Some(band) = hinge.fit.bands.last() {
                    fit.hinges += u32::from(band.hinges);
                    fit.hinge_diagnostic = Some(Diagnostic::DoorAboveHingeRange {
                        maximum: band.up_to,
                        hinges: band.hinges,
                    });
                }
            }
        }
        if let Some(slide) = kaleidoscope_library::slides()
            .ok()
            .and_then(|items| items.first())
        {
            fit.drawers = drawer_fits(fronts, interior, slide).collect();
            // Slide depth is shared by all drawers, so NoSlide and a box failure cannot coexist.
            fit.drawer_diagnostic = fit.drawers.iter().find_map(|drawer| match drawer {
                DrawerFit::NoSlide => Some(Diagnostic::NoDrawerSlideFits),
                DrawerFit::Slide { size: None, .. } => Some(Diagnostic::DrawerBoxDoesNotFit),
                DrawerFit::Slide { size: Some(_), .. } => None,
            });
        }
        fit
    }
}

fn drawer_fits<'a>(
    fronts: &'a [FrontBox],
    [width, depth, bottom, top]: [Length; 4],
    slide: &Slide,
) -> impl Iterator<Item = DrawerFit> + 'a {
    let fit = &slide.fit;
    // This is the existing purchased box, not a fit rule for shop-built drawer stock.
    let width = width - fit.box_width_deduction;
    let height_deduction = fit.box_height_deduction;
    let length = fit
        .lengths
        .iter()
        .copied()
        .filter(|length| *length <= depth - fit.depth_clearance)
        .max();
    let midpoint = |lower: Length, upper: Length| lower + Length::from_nm((upper - lower).nm() / 2);
    let step = 12_700_000; // 1/2 inch
    fronts
        .iter()
        .enumerate()
        .filter(|(_, front)| front.drawer)
        .map(move |(index, front)| {
            let Some(length) = length else {
                return DrawerFit::NoSlide;
            };
            let front_top = front.min[1] + front.size[1];
            let upper = index
                .checked_sub(1)
                .and_then(|i| fronts.get(i))
                .map_or(top, |above| midpoint(front_top, above.min[1]).min(top));
            let lower = fronts.get(index + 1).map_or(bottom, |below| {
                midpoint(below.min[1] + below.size[1], front.min[1]).max(bottom)
            });
            let available = (upper - lower - height_deduction).max(Length::ZERO);
            let height = Length::from_nm(available.nm() / step * step);
            let size =
                (width > Length::ZERO && height > Length::ZERO).then_some([width, length, height]);
            DrawerFit::Slide { length, size }
        })
}
