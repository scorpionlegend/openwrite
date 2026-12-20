//! Typography: font discovery, shaping, bidi, measurement and line breaking.
//!
//! Font enumeration is provided by the cross-platform [`fontdb`] crate,
//! shaping by [`rustybuzz`], bidirectional analysis by [`unicode_bidi`], and
//! line-break opportunities by [`unicode_linebreak`]. Layout builds on this in
//! later phases.

mod bidi;
mod font;
mod measure;
mod shaping;

pub use bidi::{BidiRun, TextDirection, bidi_runs};
pub use font::{
    FontFace, FontFaceId, FontFamily, FontManager, FontMetrics, FontRequest, FontStyle, FontWeight,
};
pub use measure::{LineLayout, TextLine, TextMetrics};
pub use shaping::{ShapedGlyph, ShapedRun, ShapedText, TextShaper};
