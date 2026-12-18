//! Core calculation values and optional adapters for the existing engine.

pub mod native;
pub use native::DecyraValue;

#[cfg(feature = "patterns")]
pub mod pattern;
pub mod ports;

#[cfg(feature = "typed")]
pub mod typed;
