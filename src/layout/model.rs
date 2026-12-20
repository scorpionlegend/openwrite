//! Layout output types.
//!
//! A [`DocumentLayout`] is a tree of block boxes, line boxes and positioned
//! runs. Coordinates are absolute typographic points with the origin at the
//! top-left of the document.

use std::ops::Range;

use crate::formatting::CharacterFormat;
use crate::layout::Rect;
use crate::typography::FontFaceId;

/// The laid-out form of a document.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DocumentLayout {
    blocks: Vec<BlockBox>,
    width: f32,
    height: f32,
}

impl DocumentLayout {
    pub(crate) fn new(blocks: Vec<BlockBox>, width: f32, height: f32) -> Self {
        Self {
            blocks,
            width,
            height,
        }
    }

    /// Laid-out blocks, in document order.
    #[must_use]
    pub fn blocks(&self) -> &[BlockBox] {
        &self.blocks
    }

    /// Content width in points.
    #[must_use]
    pub fn width(&self) -> f32 {
        self.width
    }

    /// Total height in points, including paragraph spacing.
    #[must_use]
    pub fn height(&self) -> f32 {
        self.height
    }

    /// Whether the document produced no blocks.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }
}

/// A laid-out top-level block.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockBox {
    /// Index of the source block in the document.
    pub block_index: usize,
    /// Content rectangle, excluding space before and after.
    pub rect: Rect,
    /// Laid-out lines.
    pub lines: Vec<LineBox>,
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
    /// Source byte range covered by the run.
    pub text_range: Range<usize>,
    /// Positioned glyphs in the run's visual order.
    pub glyphs: Vec<PositionedGlyph>,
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
