//! Layout output types.
//!
//! A [`DocumentLayout`] is a tree of block boxes, line boxes and positioned
//! runs. Coordinates are absolute typographic points with the origin at the
//! top-left of the document.

use std::ops::Range;

use crate::document::{Background, Border};
use crate::formatting::CharacterFormat;
use crate::layout::Rect;
use crate::media::MediaBlock;
use crate::typography::FontFaceId;
use crate::typography::TextDirection;

/// The laid-out form of a document.
///
/// Layout also keeps the source text of every paragraph it laid out, aligned
/// with the corresponding block boxes. This lets display lists carry the text
/// of each drawn run and lets backends render without holding the document.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DocumentLayout {
    header: Vec<BlockBox>,
    blocks: Vec<BlockBox>,
    footer: Vec<BlockBox>,
    header_text: Vec<String>,
    block_text: Vec<String>,
    footer_text: Vec<String>,
    background: Background,
    border: Option<Border>,
    width: f32,
    height: f32,
}

impl DocumentLayout {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        header: Vec<BlockBox>,
        blocks: Vec<BlockBox>,
        footer: Vec<BlockBox>,
        header_text: Vec<String>,
        block_text: Vec<String>,
        footer_text: Vec<String>,
        background: Background,
        border: Option<Border>,
        width: f32,
        height: f32,
    ) -> Self {
        Self {
            header,
            blocks,
            footer,
            header_text,
            block_text,
            footer_text,
            background,
            border,
            width,
            height,
        }
    }

    /// Laid-out header blocks.
    #[must_use]
    pub fn header(&self) -> &[BlockBox] {
        &self.header
    }

    /// Laid-out body blocks, in document order.
    #[must_use]
    pub fn blocks(&self) -> &[BlockBox] {
        &self.blocks
    }

    /// Laid-out footer blocks.
    #[must_use]
    pub fn footer(&self) -> &[BlockBox] {
        &self.footer
    }

    /// Background carried from the document.
    #[must_use]
    pub fn background(&self) -> &Background {
        &self.background
    }

    /// Decorative border carried from the document.
    #[must_use]
    pub fn border(&self) -> Option<&Border> {
        self.border.as_ref()
    }

    /// Content width in points.
    #[must_use]
    pub fn width(&self) -> f32 {
        self.width
    }

    /// Total height in points, including header, footer, spacing and border
    /// insets.
    #[must_use]
    pub fn height(&self) -> f32 {
        self.height
    }

    /// Whether the document produced no body blocks.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    /// Source text of a body paragraph block.
    ///
    /// Returns `None` when `index` does not name a body block. Media blocks
    /// have no text and return `Some("")`.
    #[must_use]
    pub fn block_text(&self, index: usize) -> Option<&str> {
        self.block_text.get(index).map(String::as_str)
    }

    pub(crate) fn header_text(&self) -> &[String] {
        &self.header_text
    }

    pub(crate) fn body_text(&self) -> &[String] {
        &self.block_text
    }

    pub(crate) fn footer_text(&self) -> &[String] {
        &self.footer_text
    }
}

/// A laid-out top-level block.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockBox {
    /// Index of the source block in the document or header/footer list.
    pub block_index: usize,
    /// Content rectangle, excluding space before and after.
    pub rect: Rect,
    /// Laid-out lines.
    pub lines: Vec<LineBox>,
    /// Media carried by this block, if it is a media block.
    pub media: Option<MediaBlock>,
}

/// One laid-out line of a paragraph.
#[derive(Debug, Clone, PartialEq)]
pub struct LineBox {
    /// Line rectangle spanning the document width.
    pub rect: Rect,
    /// Absolute baseline y coordinate.
    pub baseline: f32,
    /// Source byte range within the paragraph, excluding trailing whitespace.
    pub text_range: Range<usize>,
    /// Positioned runs on this line, in logical order.
    pub runs: Vec<PositionedRun>,
}

/// Glyphs sharing one font and one character format.
#[derive(Debug, Clone, PartialEq)]
pub struct PositionedRun {
    /// Font used for the run.
    pub font: FontFaceId,
    /// Source character formatting.
    pub format: CharacterFormat,
    /// Font size in points used for this run.
    pub size_pt: f32,
    /// Bidirectional embedding level of the run.
    pub level: u8,
    /// Source byte range covered by the run.
    pub text_range: Range<usize>,
    /// Positioned glyphs in the run's visual order.
    pub glyphs: Vec<PositionedGlyph>,
}

impl PositionedRun {
    /// Display direction implied by the embedding level.
    #[must_use]
    pub fn direction(&self) -> TextDirection {
        TextDirection::from_level(self.level)
    }
}

/// A glyph with its absolute pen position.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PositionedGlyph {
    /// Glyph identifier in the run's font.
    pub glyph_id: u32,
    /// Source byte offset of the glyph's cluster.
    pub cluster: usize,
    /// Absolute horizontal pen position, including `x_offset`.
    pub x: f32,
    /// Absolute baseline y coordinate.
    pub y: f32,
    /// Horizontal advance in points.
    pub advance: f32,
    /// Horizontal shaping offset in points.
    pub x_offset: f32,
    /// Vertical shaping offset in points.
    pub y_offset: f32,
}
