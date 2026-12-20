//! Word and paragraph navigation.
//!
//! Movements operate on a [`Position`] and never return an offset inside a
//! multi-byte character. Word boundaries follow Unicode segmentation rules.

use unicode_segmentation::UnicodeSegmentation;

use crate::document::Document;
use crate::editing::{Position, Selection, invalid_position};
use crate::errors::Result;

/// A caret movement command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Movement {
    /// Previous character.
    #[doc(alias = "ArrowLeft")]
    CharLeft,
    /// Next character.
    #[doc(alias = "ArrowRight")]
    CharRight,
    /// Move to the previous word boundary, skipping whitespace.
    WordLeft,
    /// Move to the next word boundary, skipping whitespace.
    WordRight,
    /// Move to the start of the current paragraph.
    ParagraphStart,
    /// Move to the end of the current paragraph.
    ParagraphEnd,
    /// Move to the start of the previous paragraph, or the document start.
    ParagraphUp,
    /// Move to the start of the next paragraph, or the document end.
    ParagraphDown,
    /// Move to the start of the document.
    DocumentStart,
    /// Move to the end of the document.
    DocumentEnd,
}

impl Document {
    /// Applies a [`Movement`] to a position and returns the new position.
    ///
    /// Word movements cross paragraph boundaries: moving left from the start
    /// of a paragraph lands at the end of the previous one, and moving right
    /// from the end of a paragraph lands at the start of the next.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::InvalidPosition`] when `position` is not valid
    /// in this document. On an empty document, [`Position::START`] is accepted
    /// and returned unchanged.
    pub fn move_position(&self, position: Position, movement: Movement) -> Result<Position> {
        if self.is_empty() {
            return if position == Position::START {
                Ok(position)
            } else {
                Err(invalid_position(position))
            };
        }
        if !position.is_valid_in(self) {
            return Err(invalid_position(position));
        }

        let block = position.block();
        let offset = position.offset();
        let paragraph = self.paragraph(block)?;
        let len = paragraph.text_len_bytes();

        let target = match movement {
            Movement::CharLeft => {
                if offset > 0 {
                    Position::new(block, paragraph.previous_char_boundary(offset))
                } else {
                    match previous_paragraph(self, block) {
                        Some(previous) => {
                            Position::new(previous, self.paragraph(previous)?.text_len_bytes())
                        }
                        None => Position::START,
                    }
                }
            }
            Movement::CharRight => {
                if offset < len {
                    Position::new(block, paragraph.next_char_boundary(offset))
                } else {
                    match next_paragraph(self, block) {
                        Some(next) => Position::new(next, 0),
                        None => position,
                    }
                }
            }
            Movement::WordLeft => {
                if offset == 0 {
                    match previous_paragraph(self, block) {
                        Some(previous) => {
                            Position::new(previous, self.paragraph(previous)?.text_len_bytes())
                        }
                        None => Position::START,
                    }
                } else {
                    let text = paragraph.text();
                    Position::new(block, previous_word_boundary(&text, offset))
                }
            }
            Movement::WordRight => {
                if offset == len {
                    match next_paragraph(self, block) {
                        Some(next) => Position::new(next, 0),
                        None => position,
                    }
                } else {
                    let text = paragraph.text();
                    Position::new(block, next_word_boundary(&text, offset))
                }
            }
            Movement::ParagraphStart => Position::new(block, 0),
            Movement::ParagraphEnd => Position::new(block, len),
            Movement::ParagraphUp => previous_paragraph(self, block)
                .map_or(Position::START, |previous| Position::new(previous, 0)),
            Movement::ParagraphDown => next_paragraph(self, block)
                .map_or_else(|| Position::end_of(self), |next| Position::new(next, 0)),
            Movement::DocumentStart => Position::START,
            Movement::DocumentEnd => Position::end_of(self),
        };

        Ok(target)
    }

    /// Applies a [`Movement`] to a selection.
    ///
    /// When `extend` is `true` the anchor is kept and the focus moves, growing
    /// or shrinking the selection. When `extend` is `false` the selection is
    /// collapsed to a caret at the new position.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::InvalidPosition`] when the selection focus is
    /// not valid in this document.
    pub fn move_selection(
        &self,
        selection: Selection,
        movement: Movement,
        extend: bool,
    ) -> Result<Selection> {
        let target = self.move_position(selection.focus(), movement)?;
        Ok(if extend {
            selection.extended_to(target)
        } else {
            Selection::caret(target)
        })
    }
}

fn previous_word_boundary(text: &str, offset: usize) -> usize {
    let mut boundary = 0;
    for (index, segment) in text.split_word_bound_indices() {
        if index >= offset {
            break;
        }
        if !segment.chars().all(char::is_whitespace) {
            boundary = index;
        }
    }
    boundary
}

fn next_word_boundary(text: &str, offset: usize) -> usize {
    let len = text.len();
    for (index, segment) in text.split_word_bound_indices() {
        if index <= offset {
            continue;
        }
        if index == len || !segment.chars().all(char::is_whitespace) {
            return index;
        }
    }
    len
}

fn previous_paragraph(document: &Document, block: usize) -> Option<usize> {
    (0..block)
        .rev()
        .find(|index| document.blocks()[*index].as_paragraph().is_some())
}

fn next_paragraph(document: &Document, block: usize) -> Option<usize> {
    (block + 1..document.block_count())
        .find(|index| document.blocks()[*index].as_paragraph().is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CharacterFormat, Paragraph};

    fn document() -> Document {
        let mut document = Document::new();

        let mut first = Paragraph::new();
        first
            .push_text("hello, world", CharacterFormat::default())
            .unwrap();
        document.push_paragraph(first).unwrap();

        let mut second = Paragraph::new();
        second
            .push_text("second line", CharacterFormat::default())
            .unwrap();
        document.push_paragraph(second).unwrap();

        document
    }

    #[test]
    fn word_left_stops_at_unicode_word_boundaries() {
        let document = document();
        let mut position = Position::new(0, 12);

        position = document
            .move_position(position, Movement::WordLeft)
            .unwrap();
        assert_eq!(position, Position::new(0, 7));

        position = document
            .move_position(position, Movement::WordLeft)
            .unwrap();
        assert_eq!(position, Position::new(0, 5));

        position = document
            .move_position(position, Movement::WordLeft)
            .unwrap();
        assert_eq!(position, Position::new(0, 0));
    }

    #[test]
    fn word_right_stops_at_unicode_word_boundaries() {
        let document = document();
        let mut position = Position::new(0, 0);

        position = document
            .move_position(position, Movement::WordRight)
            .unwrap();
        assert_eq!(position, Position::new(0, 5));

        position = document
            .move_position(position, Movement::WordRight)
            .unwrap();
        assert_eq!(position, Position::new(0, 7));

        position = document
            .move_position(position, Movement::WordRight)
            .unwrap();
        assert_eq!(position, Position::new(0, 12));
    }

    #[test]
    fn word_movements_cross_paragraphs() {
        let document = document();

        assert_eq!(
            document
                .move_position(Position::new(1, 0), Movement::WordLeft)
                .unwrap(),
            Position::new(0, 12)
        );
        assert_eq!(
            document
                .move_position(Position::new(0, 12), Movement::WordRight)
                .unwrap(),
            Position::new(1, 0)
        );
    }

    #[test]
    fn word_movements_handle_multibyte_text() {
        let mut document = Document::new();
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text("héllo wörld", CharacterFormat::default())
            .unwrap();
        let len = paragraph.text_len_bytes();
        document.push_paragraph(paragraph).unwrap();

        let position = document
            .move_position(Position::new(0, len), Movement::WordLeft)
            .unwrap();
        assert_eq!(position, Position::new(0, 7));
        assert!(
            document
                .paragraph(0)
                .unwrap()
                .is_char_boundary(position.offset())
        );
    }

    #[test]
    fn paragraph_movements_go_to_boundaries() {
        let document = document();
        let position = Position::new(0, 7);

        assert_eq!(
            document
                .move_position(position, Movement::ParagraphStart)
                .unwrap(),
            Position::new(0, 0)
        );
        assert_eq!(
            document
                .move_position(position, Movement::ParagraphEnd)
                .unwrap(),
            Position::new(0, 12)
        );
        assert_eq!(
            document
                .move_position(position, Movement::ParagraphUp)
                .unwrap(),
            Position::START
        );
        assert_eq!(
            document
                .move_position(position, Movement::ParagraphDown)
                .unwrap(),
            Position::new(1, 0)
        );
        assert_eq!(
            document
                .move_position(Position::new(1, 3), Movement::ParagraphUp)
                .unwrap(),
            Position::new(0, 0)
        );
        assert_eq!(
            document
                .move_position(Position::new(1, 3), Movement::ParagraphDown)
                .unwrap(),
            Position::end_of(&document)
        );
    }

    #[test]
    fn document_movements_go_to_ends() {
        let document = document();
        assert_eq!(
            document
                .move_position(Position::new(1, 5), Movement::DocumentStart)
                .unwrap(),
            Position::START
        );
        assert_eq!(
            document
                .move_position(Position::new(0, 1), Movement::DocumentEnd)
                .unwrap(),
            Position::end_of(&document)
        );
    }

    #[test]
    fn move_selection_extends_or_collapses() {
        let document = document();
        let selection = Selection::caret(Position::START);

        let extended = document
            .move_selection(selection, Movement::WordRight, true)
            .unwrap();
        assert_eq!(extended.anchor(), Position::START);
        assert_eq!(extended.focus(), Position::new(0, 5));
        assert!(!extended.is_collapsed());

        let collapsed = document
            .move_selection(extended, Movement::WordRight, false)
            .unwrap();
        assert!(collapsed.is_collapsed());
        assert_eq!(collapsed.focus(), Position::new(0, 7));
    }

    #[test]
    fn invalid_positions_are_rejected() {
        let document = document();
        assert!(
            document
                .move_position(Position::new(9, 0), Movement::WordLeft)
                .is_err()
        );
        assert!(
            document
                .move_position(Position::new(0, 99), Movement::WordLeft)
                .is_err()
        );
    }

    #[test]
    fn empty_document_only_accepts_start() {
        let document = Document::new();
        assert_eq!(
            document
                .move_position(Position::START, Movement::WordRight)
                .unwrap(),
            Position::START
        );
        assert!(
            document
                .move_position(Position::new(0, 5), Movement::WordRight)
                .is_err()
        );
    }

    #[test]
    fn navigation_skips_media_blocks() {
        let mut document = Document::new();

        let mut first = Paragraph::new();
        first.push_text("a", CharacterFormat::default()).unwrap();
        document.push_paragraph(first).unwrap();

        document
            .push_media(crate::MediaBlock::new(crate::MediaRef::image("x.png")))
            .unwrap();

        let mut second = Paragraph::new();
        second.push_text("b", CharacterFormat::default()).unwrap();
        document.push_paragraph(second).unwrap();

        assert_eq!(
            document
                .move_position(Position::new(2, 0), Movement::WordLeft)
                .unwrap(),
            Position::new(0, 1)
        );
        assert_eq!(
            document
                .move_position(Position::new(0, 1), Movement::WordRight)
                .unwrap(),
            Position::new(2, 0)
        );
        assert_eq!(
            document
                .move_position(Position::new(2, 0), Movement::ParagraphUp)
                .unwrap(),
            Position::new(0, 0)
        );
    }

    #[test]
    fn char_movements_cross_paragraphs_and_multibyte_text() {
        let mut document = Document::new();

        let mut first = Paragraph::new();
        first.push_text("aé", CharacterFormat::default()).unwrap();
        document.push_paragraph(first).unwrap();

        let mut second = Paragraph::new();
        second.push_text("b", CharacterFormat::default()).unwrap();
        document.push_paragraph(second).unwrap();

        assert_eq!(
            document
                .move_position(Position::new(0, 3), Movement::CharLeft)
                .unwrap(),
            Position::new(0, 1)
        );
        assert_eq!(
            document
                .move_position(Position::new(0, 0), Movement::CharLeft)
                .unwrap(),
            Position::START
        );
        assert_eq!(
            document
                .move_position(Position::new(0, 3), Movement::CharRight)
                .unwrap(),
            Position::new(1, 0)
        );
        assert_eq!(
            document
                .move_position(Position::new(1, 1), Movement::CharRight)
                .unwrap(),
            Position::new(1, 1)
        );
    }
}
