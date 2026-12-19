//! GUI-independent character and paragraph formatting.
//!
//! Formatting is plain data stored in the document model. A rendering backend
//! is responsible for translating it into fonts, colors and layout.

mod character;
mod paragraph;

pub use character::{CharacterFormat, Color};
pub use paragraph::{LineSpacing, ListFormat, ListKind, ParagraphFormat, TextAlignment};
