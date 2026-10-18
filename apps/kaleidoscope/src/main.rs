//! Kaleidoscope desktop app. Placeholder until the egui UI lands; proves the workspace builds on all platforms.

use kaleidoscope_core::Length;

fn main() {
    println!("Kaleidoscope {}", env!("CARGO_PKG_VERSION"));
    if let Some(depth) = Length::from_inches_f64(24.0) {
        println!("Standard base cabinet depth: {depth}");
    }
}
