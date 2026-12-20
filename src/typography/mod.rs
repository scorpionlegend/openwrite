//! Typography: font discovery, shaping, measurement and line breaking.
//!
//! Font enumeration is provided by the cross-platform [`fontdb`] crate,
//! shaping by [`rustybuzz`], and line-break opportunities by
//! [`unicode_linebreak`]. Layout builds on this in later phases.

mod font;
mod measure;
mod shaping;

pub use font::{FontFace, FontFaceId, FontFamily, FontManager, FontRequest, FontStyle, FontWeight};
pub use measure::{LineLayout, TextLine, TextMetrics};
pub use shaping::{ShapedGlyph, ShapedRun, ShapedText, TextShaper};
