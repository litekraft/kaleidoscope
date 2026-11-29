//! Hardware items for one cabinet, using the same report as the ribbon.

use kaleidoscope_model::Placed;
use kaleidoscope_report::{HardwareLine, hardware_report};

pub(super) fn hardware_items(cabinet: &Placed<'_>) -> Vec<HardwareLine> {
    hardware_report([cabinet]).map_or_else(|_| Vec::new(), |report| report.lines)
}
