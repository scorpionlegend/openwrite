//! Typography: font discovery and management.
//!
//! Font enumeration is provided by the cross-platform [`fontdb`] crate.
//! Shaping, measurement and layout build on this in later phases.

mod font;

pub use font::{FontFace, FontFaceId, FontFamily, FontManager, FontRequest, FontStyle, FontWeight};
