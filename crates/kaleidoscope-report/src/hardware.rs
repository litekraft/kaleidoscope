use kaleidoscope_library::ShelfPin;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HardwareLine {
    pub item: String,
    pub qty: u32,
    pub spec: String,
}

/// All chosen cabinets use the same shelf pin in the MVP, so they share one line.
pub fn shelf_pin_line(
    shelves: impl IntoIterator<Item = u8>,
    pin: &ShelfPin,
) -> Option<HardwareLine> {
    let qty = shelves
        .into_iter()
        .map(|count| u32::from(count) * u32::from(pin.fit.pins_per_shelf))
        .sum();
    (qty != 0).then(|| HardwareLine {
        item: pin.name.clone(),
        qty,
        spec: format!("{} mm", pin.diameter.nm() as f64 / 1_000_000.0),
    })
}
