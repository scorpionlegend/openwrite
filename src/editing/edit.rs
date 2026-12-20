//! Document-level editing operations.
//!
//! These methods extend [`Document`] with text insertion and range deletion.
//! Offsets are UTF-8 byte offsets and positions are [`Position`] values, so
//! edits never split a multi-byte character.

use crate::document::{Block, Document, Paragraph};
use crate::editing::{Position, Selection, invalid_position};
use crate::errors::{Error, Result};
use crate::formatting::CharacterFormat;

impl Document {
    /// Inserts text at `position` using `format`, returning the caret position
    /// just after the inserted text.
    ///
    /// On an empty document, [`Position::START`] creates the first paragraph.
    /// Line breaks are not accepted here; use
    /// [`Document::insert_paragraph_break`] to start a new paragraph.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidPosition`] when `position` is not valid in this
    /// document, [`Error::InvalidDocument`] for invalid text or formatting, or
    /// [`Error::IndexOutOfBounds`] for an internal block error.
    pub fn insert_text(
        &mut self,
        position: Position,
        text: &str,
        format: CharacterFormat,
    ) -> Result<Position> {
        if text.contains('\n') || text.contains('\r') {
            return Err(Error::InvalidDocument(
                "insert_text does not accept line breaks; use insert_paragraph_break".into(),
            ));
        }

        if self.is_empty() {
            if position != Position::START {
                return Err(invalid_position(position));
            }
            if text.is_empty() {
                return Ok(position);
            }
            let mut paragraph = Paragraph::new();
            paragraph.push_text(text, format)?;
            self.push_paragraph(paragraph)?;
            return Ok(Position::new(0, text.len()));
        }

        if !position.is_valid_in(self) {
            return Err(invalid_position(position));
        }

        let offset =
            self.paragraph_mut(position.block())?
                .insert_text(position.offset(), text, format)?;
        Ok(Position::new(position.block(), offset))
    }

    /// Splits the paragraph at `position`, returning the caret at the start of
    /// the new paragraph.
    ///
    /// On an empty document this creates two empty paragraphs and returns
    /// `Position::new(1, 0)`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidPosition`] when `position` is not valid in this
    /// document.
    pub fn insert_paragraph_break(&mut self, position: Position) -> Result<Position> {
        if self.is_empty() {
            if position != Position::START {
                return Err(invalid_position(position));
            }
            self.push_paragraph(Paragraph::new())?;
            self.push_paragraph(Paragraph::new())?;
            return Ok(Position::new(1, 0));
        }

        if !position.is_valid_in(self) {
            return Err(invalid_position(position));
        }

        let tail = self
            .paragraph_mut(position.block())?
            .split_at(position.offset())?;
        self.insert_block(position.block() + 1, Block::from(tail))?;
        Ok(Position::new(position.block() + 1, 0))
    }

    /// Deletes the text between two positions and returns the caret position.
    ///
    /// The positions may be given in either order. A range spanning paragraphs
    /// removes the intervening blocks and merges the remaining text into the
    /// first paragraph, which keeps its paragraph formatting.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidPosition`] when either position is not valid in
    /// this document.
    pub fn delete_range(&mut self, start: Position, end: Position) -> Result<Position> {
        let (start, end) = if start <= end {
            (start, end)
        } else {
            (end, start)
        };

        if self.is_empty() {
            return if start == Position::START && end == Position::START {
                Ok(start)
            } else {
                Err(invalid_position(start))
            };
        }

        if !start.is_valid_in(self) {
            return Err(invalid_position(start));
        }
        if !end.is_valid_in(self) {
            return Err(invalid_position(end));
        }
        if start == end {
            return Ok(start);
        }

        if start.block() == end.block() {
            self.paragraph_mut(start.block())?
                .delete_range(start.offset(), end.offset())?;
            return Ok(start);
        }

        let start_len = self.paragraph(start.block())?.text_len_bytes();
        self.paragraph_mut(start.block())?
            .delete_range(start.offset(), start_len)?;

        // Remove everything between the first and last block, then merge the
        // last block into the first.
        while self.block_count() > start.block() + 2 {
            self.remove_block(start.block() + 1)?;
        }
        let end_block = self.remove_block(start.block() + 1)?;
        match end_block {
            Block::Paragraph(mut end_paragraph) => {
                end_paragraph.delete_range(0, end.offset())?;
                self.paragraph_mut(start.block())?.merge(end_paragraph);
            }
            other => {
                self.insert_block(start.block() + 1, other)?;
                return Err(Error::NotAParagraph(start.block() + 1));
            }
        }

        Ok(start)
    }

    /// Deletes a selection and returns the caret position.
    ///
    /// A collapsed selection is a no-op and returns its focus.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidPosition`] when the selection is not valid in
    /// this document.
    pub fn delete_selection(&mut self, selection: Selection) -> Result<Position> {
        if selection.is_collapsed() {
            let position = selection.focus();
            if self.is_empty() {
                return if position == Position::START {
                    Ok(position)
                } else {
                    Err(invalid_position(position))
                };
            }
            return if position.is_valid_in(self) {
                Ok(position)
            } else {
                Err(invalid_position(position))
            };
        }

        self.delete_range(selection.start(), selection.end())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::errors::Error;

    fn document() -> Document {
        let mut document = Document::new();

        let mut first = Paragraph::new();
        first
            .push_text("Hello ", CharacterFormat::default())
            .unwrap();
        first
            .push_text("world", CharacterFormat::default().with_bold(true))
            .unwrap();
        document.push_paragraph(first).unwrap();

        let mut second = Paragraph::new();
        second
            .push_text("Second", CharacterFormat::default().with_italic(true))
            .unwrap();
        document.push_paragraph(second).unwrap();

        document
    }

    #[test]
    fn insert_into_empty_document_creates_paragraph() {
        let mut document = Document::new();
        let caret = document
            .insert_text(Position::START, "hi", CharacterFormat::default())
            .unwrap();

        assert_eq!(caret, Position::new(0, 2));
        assert_eq!(document.block_count(), 1);
        assert_eq!(document.plain_text(), "hi");
    }

    #[test]
    fn insert_empty_text_does_not_create_block() {
        let mut document = Document::new();
        let caret = document
            .insert_text(Position::START, "", CharacterFormat::default())
            .unwrap();

        assert_eq!(caret, Position::START);
        assert!(document.is_empty());
    }

    #[test]
    fn insert_splits_run_and_returns_caret() {
        let mut document = document();
        let caret = document
            .insert_text(
                Position::new(0, 3),
                "XYZ",
                CharacterFormat::default().with_italic(true),
            )
            .unwrap();

        assert_eq!(caret, Position::new(0, 6));
        assert_eq!(document.paragraph(0).unwrap().text(), "HelXYZlo world");
    }

    #[test]
    fn insert_rejects_invalid_position() {
        let mut document = document();

        assert!(matches!(
            document.insert_text(Position::new(0, 99), "x", CharacterFormat::default()),
            Err(Error::InvalidPosition { .. })
        ));
        assert!(matches!(
            document.insert_text(Position::new(9, 0), "x", CharacterFormat::default()),
            Err(Error::InvalidPosition { .. })
        ));
    }

    #[test]
    fn insert_rejects_line_breaks() {
        let mut document = document();
        assert!(
            document
                .insert_text(Position::START, "a\nb", CharacterFormat::default())
                .is_err()
        );
    }

    #[test]
    fn delete_within_paragraph_spans_runs() {
        let mut document = document();
        let caret = document
            .delete_range(Position::new(0, 2), Position::new(0, 8))
            .unwrap();

        assert_eq!(caret, Position::new(0, 2));
        assert_eq!(document.paragraph(0).unwrap().text(), "Herld");
        assert_eq!(document.block_count(), 2);
    }

    #[test]
    fn delete_across_paragraphs_merges_blocks() {
        let mut document = document();
        let caret = document
            .delete_range(Position::new(0, 6), Position::new(1, 3))
            .unwrap();

        assert_eq!(caret, Position::new(0, 6));
        assert_eq!(document.block_count(), 1);
        assert_eq!(document.plain_text(), "Hello ond");
    }

    #[test]
    fn delete_across_three_paragraphs() {
        let mut document = document();

        let mut third = Paragraph::new();
        third
            .push_text("Third", CharacterFormat::default())
            .unwrap();
        document.push_paragraph(third).unwrap();

        document
            .delete_range(Position::new(0, 3), Position::new(2, 2))
            .unwrap();

        assert_eq!(document.block_count(), 1);
        assert_eq!(document.plain_text(), "Helird");
    }

    #[test]
    fn delete_reversed_range_uses_document_order() {
        let mut document = document();
        document
            .delete_range(Position::new(1, 3), Position::new(0, 6))
            .unwrap();

        assert_eq!(document.plain_text(), "Hello ond");
    }

    #[test]
    fn delete_to_end_leaves_one_empty_paragraph() {
        let mut document = document();
        let end = Position::end_of(&document);
        document.delete_range(Position::START, end).unwrap();

        assert_eq!(document.block_count(), 1);
        assert_eq!(document.plain_text(), "");
    }

    #[test]
    fn delete_selection_ignores_direction() {
        let mut document = document();
        let selection = Selection::new(Position::new(0, 11), Position::new(0, 6));
        document.delete_selection(selection).unwrap();

        assert_eq!(document.paragraph(0).unwrap().text(), "Hello ");
    }

    #[test]
    fn insert_paragraph_break_splits_block() {
        let mut document = document();
        let caret = document
            .insert_paragraph_break(Position::new(0, 5))
            .unwrap();

        assert_eq!(caret, Position::new(1, 0));
        assert_eq!(document.block_count(), 3);
        assert_eq!(document.paragraph(0).unwrap().text(), "Hello");
        assert_eq!(document.paragraph(1).unwrap().text(), " world");
        assert_eq!(
            document.paragraph(1).unwrap().format(),
            document.paragraph(0).unwrap().format()
        );
    }

    #[test]
    fn insert_paragraph_break_on_empty_document_creates_two_blocks() {
        let mut document = Document::new();
        let caret = document.insert_paragraph_break(Position::START).unwrap();

        assert_eq!(caret, Position::new(1, 0));
        assert_eq!(document.block_count(), 2);
    }
}
