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

struct FlatSegment {
    block: usize,
    start: usize,
    end: usize,
    paragraph: bool,
}

fn flat_segments(document: &Document) -> Vec<FlatSegment> {
    let mut segments = Vec::new();
    let mut flat = 0usize;
    let mut first = true;

    for (index, block) in document.blocks().iter().enumerate() {
        let (text, paragraph) = match block {
            crate::document::Block::Paragraph(paragraph) => (paragraph.text(), true),
            crate::document::Block::Media(media) => {
                let Some(text) = media.alternative_text() else {
                    continue;
                };
                (text.to_string(), false)
            }
        };

        if !first {
            flat += 1;
        }
        let start = flat;
        flat += text.len();
        segments.push(FlatSegment {
            block: index,
            start,
            end: flat,
            paragraph,
        });
        first = false;
    }

    segments
}

fn nearest_paragraph(segments: &[FlatSegment], index: usize) -> Position {
    if let Some(next) = segments[index..].iter().find(|segment| segment.paragraph) {
        return Position::new(next.block, 0);
    }
    if let Some(previous) = segments[..index]
        .iter()
        .rev()
        .find(|segment| segment.paragraph)
    {
        return Position::new(previous.block, previous.end - previous.start);
    }
    Position::START
}

impl Document {
    /// Converts a position to a byte offset in the document's flat text.
    ///
    /// The flat text is the document's newline-joined plain text: each
    /// paragraph contributes its text and media blocks contribute their
    /// alternative text, with `\n` between contributing blocks (the same
    /// layout as [`Document::plain_text`]). Offsets are UTF-8 byte offsets.
    ///
    /// The position's offset is clamped to its paragraph and rounded down to a
    /// character boundary. Positions on media blocks map to the start of the
    /// block's text. Out-of-range blocks map to the end of the flat text.
    #[must_use]
    pub fn offset_of(&self, position: Position) -> usize {
        let mut previous_end = 0;

        for segment in flat_segments(self) {
            if segment.block == position.block() {
                if segment.paragraph {
                    let local = self.paragraph(segment.block).map_or(0, |paragraph| {
                        paragraph.clamp_text_offset(position.offset())
                    });
                    return segment.start + local;
                }
                return segment.start;
            }
            if segment.block > position.block() {
                return segment.start;
            }
            previous_end = segment.end;
        }

        previous_end
    }

    /// Converts a byte offset in the document's flat text to a position.
    ///
    /// The flat text is the document's newline-joined plain text (see
    /// [`Document::offset_of`]). Offsets inside a paragraph map to that
    /// paragraph, rounded down to a character boundary. Offsets inside media
    /// alternative text or between blocks map to the nearest paragraph
    /// position. Offsets past the end map to the end of the last paragraph.
    ///
    /// An empty document returns [`Position::START`].
    #[must_use]
    pub fn position_at_offset(&self, byte_offset: usize) -> Position {
        let segments = flat_segments(self);
        let Some(last) = segments.last() else {
            return Position::START;
        };
        let offset = byte_offset.min(last.end);

        let mut index = 0;
        for (candidate, segment) in segments.iter().enumerate() {
            if segment.start <= offset {
                index = candidate;
            } else {
                break;
            }
        }

        let segment = &segments[index];
        if offset < segment.end {
            return if segment.paragraph {
                let local = offset - segment.start;
                let local = self
                    .paragraph(segment.block)
                    .map_or(0, |paragraph| paragraph.clamp_text_offset(local));
                Position::new(segment.block, local)
            } else {
                nearest_paragraph(&segments, index)
            };
        }

        if segment.paragraph {
            let len = self
                .paragraph(segment.block)
                .map_or(0, |paragraph| paragraph.text_len_bytes());
            Position::new(segment.block, len)
        } else {
            nearest_paragraph(&segments, index)
        }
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

    #[test]
    fn flat_offsets_follow_newline_joined_text() {
        let document = document();
        assert_eq!(document.plain_text(), "héllo\nworld");

        assert_eq!(document.offset_of(Position::new(0, 0)), 0);
        assert_eq!(document.offset_of(Position::new(0, 6)), 6);
        assert_eq!(document.offset_of(Position::new(1, 0)), 7);
        assert_eq!(document.offset_of(Position::new(1, 5)), 12);

        assert_eq!(document.position_at_offset(0), Position::new(0, 0));
        assert_eq!(document.position_at_offset(6), Position::new(0, 6));
        assert_eq!(document.position_at_offset(7), Position::new(1, 0));
        assert_eq!(document.position_at_offset(12), Position::new(1, 5));
    }

    #[test]
    fn flat_offsets_are_utf8_boundary_safe() {
        let document = document();

        // Offset 2 is inside the two-byte `é`; both directions round down.
        assert_eq!(document.offset_of(Position::new(0, 2)), 1);
        assert_eq!(document.position_at_offset(2), Position::new(0, 1));

        // Out-of-range positions and offsets clamp.
        assert_eq!(document.offset_of(Position::new(0, 99)), 6);
        assert_eq!(document.position_at_offset(99), Position::new(1, 5));
    }

    #[test]
    fn flat_offsets_cross_media_alternative_text() {
        let mut document = document();
        let media =
            crate::MediaBlock::new(crate::MediaRef::image("x.png")).with_alternative_text("img");
        document
            .insert_block(1, crate::document::Block::Media(media))
            .unwrap();

        assert_eq!(document.plain_text(), "héllo\nimg\nworld");
        assert_eq!(document.offset_of(Position::new(0, 6)), 6);
        assert_eq!(document.offset_of(Position::new(2, 0)), 11);

        // Offsets inside the media text have no paragraph position, so they
        // map to the nearest paragraph.
        assert_eq!(document.position_at_offset(8), Position::new(2, 0));
    }

    #[test]
    fn flat_offsets_of_empty_document_are_start() {
        let document = Document::new();
        assert_eq!(document.offset_of(Position::START), 0);
        assert_eq!(document.position_at_offset(0), Position::START);
        assert_eq!(document.position_at_offset(10), Position::START);
    }
}
