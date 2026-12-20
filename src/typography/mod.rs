//! Typography: font discovery, shaping and fallback.
//!
//! Font enumeration is provided by the cross-platform [`fontdb`] crate and
//! shaping by [`rustybuzz`]. Measurement and layout build on this in later
//! phases.

mod font;
mod shaping;

pub use font::{FontFace, FontFaceId, FontFamily, FontManager, FontRequest, FontStyle, FontWeight};
pub use shaping::{ShapedGlyph, ShapedRun, ShapedText, TextShaper};
