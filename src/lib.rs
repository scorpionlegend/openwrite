//! OpenWrite is a GUI-independent rich-text editing engine written in pure Rust.
//!
//! The crate is organised around a small, serialisable document model. Formatting
//! is stored in the model as data, so any GUI framework can render a document by
//! reading it, and no GUI framework is required to use the engine.
//!
//! # Current state
//!
//! The core engine is implemented:
//!
//! - [`Document`], [`Block`], [`Paragraph`], [`Inline`] and [`TextRun`]
//! - character and paragraph formatting data
//! - structural validation with configurable [`Limits`]
//! - versioned JSON serialisation
//! - editing, selections, clipboard, undo/redo and IME composition
//!   ([`Editor`], [`Composition`])
//! - typography, layout, hit testing and rendering interfaces
//! - media blocks and HTML import/export
//!
//! Concrete GUI backends live in the application, not in the engine. See the
//! project README for the roadmap.
//!
//! # Example
//!
//! ```
//! use openwrite::{CharacterFormat, Document, Paragraph};
//!
//! # fn main() -> openwrite::Result<()> {
//! let mut document = Document::new();
//! let mut paragraph = Paragraph::new();
//! paragraph.push_text("Hello, ", CharacterFormat::default())?;
//! paragraph.push_text("world", CharacterFormat::default().with_bold(true))?;
//! document.push_paragraph(paragraph)?;
//!
//! assert_eq!(document.plain_text(), "Hello, world");
//! # Ok(())
//! # }
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod document;
pub mod editing;
pub mod errors;
pub mod formatting;
pub mod html;
pub mod layout;
pub mod media;
pub mod rendering;
pub mod serialization;
pub mod typography;

pub use document::{
    Background, BackgroundPosition, BackgroundRepeat, BackgroundSize, Block, Border, BorderStyle,
    Document, DocumentMetadata, DocumentTemplate, Inline, Limits, Paragraph, TextRun,
};
pub use editing::{
    CharacterFormatChange, ClipboardContent, Composition, DEFAULT_HISTORY_LIMIT, Editor,
    FormatRange, History, KeyboardCommand, KeyboardResult, Movement, ParagraphFormatChange,
    Position, Selection, SelectionDirection,
};
pub use errors::{Error, Result};
pub use formatting::{
    CharacterFormat, Color, LineSpacing, ListFormat, ListKind, ParagraphFormat, TextAlignment,
};
pub use html::{
    HtmlExportOptions, from_html, from_html_with_limits, to_html, to_html_fragment,
    to_html_with_options,
};
pub use layout::{
    BlockBox, DisplayCommand, DisplayGlyph, DisplayList, DisplayText, DocumentLayout,
    LayoutOptions, LineBox, PositionedGlyph, PositionedRun, Rect,
};
pub use media::{
    Animation, AnimationFrame, AnimationPlayback, AnimationPlayer, MAX_ANIMATION_FRAMES,
    MediaBlock, MediaKind, MediaRef, PlaybackFrame,
};
pub use rendering::{DocumentView, RenderBackend, render};
pub use serialization::json::{from_json, to_json, to_json_pretty};
pub use typography::{
    BidiRun, FontFace, FontFaceId, FontFamily, FontManager, FontMetrics, FontRequest, FontStyle,
    FontWeight, LineLayout, ShapedGlyph, ShapedRun, ShapedText, TextDirection, TextLine,
    TextMetrics, TextShaper, bidi_runs,
};
