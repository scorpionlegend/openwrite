//! Positions inside a document.

use crate::document::Document;

/// A position in a document, expressed as a block index and a UTF-8 byte
/// offset into that block's text.
///
/// Positions are ordered lexicographically: first by block, then by offset.
/// Offsets are byte offsets, so callers must use character boundaries when
/// converting them to or from string indices; [`Position::is_valid_in`] checks
/// this against a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Position {
    block: usize,
    offset: usize,
}

impl Position {
    /// The start of a document.
    pub const START: Self = Self::new(0, 0);

    /// Creates a position.
    #[must_use]
    pub const fn new(block: usize, offset: usize) -> Self {
        Self { block, offset }
    }

    /// The block index.
    #[must_use]
    pub const fn block(self) -> usize {
        self.block
    }

    /// The UTF-8 byte offset within the block's text.
    #[must_use]
    pub const fn offset(self) -> usize {
        self.offset
    }

    /// Whether this position is valid in `document`.
    ///
    /// A position is valid when its block exists, the block is a paragraph,
    /// the offset is within the paragraph's text, and the offset lies on a
    /// UTF-8 character boundary.
    #[must_use]
    pub fn is_valid_in(self, document: &Document) -> bool {
        match document
            .blocks()
            .get(self.block)
            .and_then(|block| block.as_paragraph())
        {
            Some(paragraph) => {
                self.offset <= paragraph.text_len_bytes() && paragraph.is_char_boundary(self.offset)
            }
            None => false,
        }
    }

    /// Clamps this position into `document`.
    ///
    /// The block index is limited to the last block and the offset is limited
    /// to the block's text and rounded down to a UTF-8 character boundary. For
    /// an empty document this returns [`Position::START`], the insertion point
    /// where the first block would go.
    #[must_use]
    pub fn clamp_to(self, document: &Document) -> Self {
        if document.block_count() == 0 {
            return Self::START;
        }

        let block = self.block.min(document.block_count() - 1);
        let block = if document.blocks()[block].as_paragraph().is_some() {
            block
        } else if let Some(next) = (block + 1..document.block_count())
            .find(|index| document.blocks()[*index].as_paragraph().is_some())
        {
            next
        } else if let Some(previous) = (0..block)
            .rev()
            .find(|index| document.blocks()[*index].as_paragraph().is_some())
        {
            previous
        } else {
            return Self::START;
        };

        let offset = document.blocks()[block]
            .as_paragraph()
            .map_or(0, |paragraph| paragraph.clamp_text_offset(self.offset));
        Self { block, offset }
    }

    /// The end of `document`: after the last character of the last paragraph.
    ///
    /// Returns [`Position::START`] for an empty document or a document with no
    /// paragraphs.
    #[must_use]
    pub fn end_of(document: &Document) -> Self {
        let Some(block) = document
            .blocks()
            .iter()
            .rposition(|block| block.as_paragraph().is_some())
        else {
            return Self::START;
        };
        let offset = document.blocks()[block]
            .as_paragraph()
            .map_or(0, |paragraph| paragraph.text_len_bytes());
        Self { block, offset }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CharacterFormat, Document, Paragraph};

    fn document() -> Document {
        let mut document = Document::new();

        let mut first = Paragraph::new();
        first
            .push_text("héllo", CharacterFormat::default())
            .unwrap();
        document.push_paragraph(first).unwrap();

        let mut second = Paragraph::new();
        second
            .push_text("world", CharacterFormat::default())
            .unwrap();
        document.push_paragraph(second).unwrap();

        document
    }

    #[test]
    fn start_and_end_are_valid() {
        let document = document();
        assert!(Position::START.is_valid_in(&document));
        let end = Position::end_of(&document);
        assert_eq!(end, Position::new(1, 5));
        assert!(end.is_valid_in(&document));
    }

    #[test]
    fn multibyte_offsets_must_be_char_boundaries() {
        let document = document();
        assert!(Position::new(0, 1).is_valid_in(&document));
        assert!(!Position::new(0, 2).is_valid_in(&document));
        assert!(Position::new(0, 3).is_valid_in(&document));
        assert!(!Position::new(0, 7).is_valid_in(&document));
    }

    #[test]
    fn missing_blocks_are_invalid() {
        let document = document();
        assert!(!Position::new(2, 0).is_valid_in(&document));
    }

    #[test]
    fn clamp_limits_block_and_offset() {
        let document = document();
        assert_eq!(Position::new(0, 2).clamp_to(&document), Position::new(0, 1));
        assert_eq!(
            Position::new(99, 99).clamp_to(&document),
            Position::new(1, 5)
        );
    }

    #[test]
    fn empty_document_clamps_to_start() {
        let document = Document::new();
        assert_eq!(Position::new(5, 5).clamp_to(&document), Position::START);
        assert_eq!(Position::end_of(&document), Position::START);
    }

    #[test]
    fn end_of_skips_trailing_media() {
        let mut document = document();
        document
            .push_media(crate::MediaBlock::new(crate::MediaRef::image("x.png")))
            .unwrap();

        assert_eq!(Position::end_of(&document), Position::new(1, 5));
        let clamped = Position::new(2, 0).clamp_to(&document);
        assert!(clamped.is_valid_in(&document));
    }
}
