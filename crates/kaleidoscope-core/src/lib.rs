//! Layer L0: units, geometry primitives and shared types.
//!
//! No filesystem or OS access here, so this crate can target wasm32.

pub mod units;

pub use units::Length;
