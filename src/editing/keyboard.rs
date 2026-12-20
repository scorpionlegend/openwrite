//! Keyboard editing operations.
//!
//! This module maps editing intents (what a key press means) onto document
//! operations. It is GUI-independent: a frontend translates its key bindings
//! into [`KeyboardCommand`] values and applies the returned selection.
//!
//! ```
//! use openwrite::{
//!     CharacterFormat, Document, KeyboardCommand, Selection,
//! };
//!
//! # fn main() -> openwrite::Result<()> {
//! let mut document = Document::new();
//! let selection = Selection::caret(openwrite::Position::START);
//!
//! let result = document.apply_keyboard(
//!     selection,
//!     KeyboardCommand::InsertText {
//!         text: "hi".into(),
//!         format: CharacterFormat::default(),
//!     },
//! )?;
//!
//! assert_eq!(document.plain_text(), "hi");
//! assert_eq!(result.selection().focus(), openwrite::Position::new(0, 2));
//! # Ok(())
//! # }
//! ```

use crate::document::{Document, Paragraph};
use crate::editing::{ClipboardContent, Movement, Position, Selection, invalid_position};
use crate::errors::Result;
use crate::formatting::CharacterFormat;

/// A keyboard editing intent.
///
/// The enum is non-exhaustive so more commands (formatting, lists, undo) can be
/// added without breaking downstream matches.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum KeyboardCommand {
    /// Replace the selection with text in the given format.
    InsertText {
        /// Text to insert.
        text: String,
        /// Character formatting for the inserted text.
        format: CharacterFormat,
    },
    /// Delete the selection, or the character before the caret. At the start
    /// of a paragraph this joins it with the previous one.
    Backspace,
    /// Delete the selection, or the character after the caret. At the end of a
    /// paragraph this joins it with the next one.
    Delete,
    /// Replace the selection with a paragraph break.
    InsertParagraphBreak,
    /// Move the caret, collapsing the selection.
    Move(Movement),
    /// Move the caret while keeping the selection anchor.
    Extend(Movement),
    /// Select the whole document.
    SelectAll,
    /// Copy the selection into the result's clipboard payload.
    Copy,
    /// Copy the selection and remove it.
    Cut,
    /// Replace the selection with clipboard content.
    Paste(ClipboardContent),
}

/// The outcome of a [`KeyboardCommand`].
#[derive(Debug, Clone, PartialEq)]
pub struct KeyboardResult {
    selection: Selection,
    clipboard: Option<ClipboardContent>,
}

impl KeyboardResult {
    fn new(selection: Selection, clipboard: Option<ClipboardContent>) -> Self {
        Self {
            selection,
            clipboard,
        }
    }

    fn caret(position: Position) -> Self {
        Self::new(Selection::caret(position), None)
    }

    /// The selection after the command.
    #[must_use]
    pub fn selection(&self) -> Selection {
        self.selection
    }

    /// Clipboard content produced by [`KeyboardCommand::Copy`] or
    /// [`KeyboardCommand::Cut`].
    #[must_use]
    pub fn clipboard(&self) -> Option<&ClipboardContent> {
        self.clipboard.as_ref()
    }
}

impl Document {
    /// Applies a keyboard command to `selection` and returns the new selection
    /// plus any clipboard output.
    ///
    /// # Errors
    ///
    /// Returns an error when the selection or a resulting position is invalid,
    /// or when text or formatting is rejected by the document model.
    pub fn apply_keyboard(
        &mut self,
        selection: Selection,
        command: KeyboardCommand,
    ) -> Result<KeyboardResult> {
        match command {
            KeyboardCommand::InsertText { text, format } => {
                let position = if selection.is_collapsed() {
                    selection.focus()
                } else {
                    self.delete_selection(selection)?
                };
                let caret = self.insert_text(position, &text, format)?;
                Ok(KeyboardResult::caret(caret))
            }

            KeyboardCommand::Backspace => {
                if !selection.is_collapsed() {
                    let caret = self.delete_selection(selection)?;
                    return Ok(KeyboardResult::caret(caret));
                }

                let position = selection.focus();
                if self.is_empty() {
                    return if position == Position::START {
                        Ok(KeyboardResult::new(selection, None))
                    } else {
                        Err(invalid_position(position))
                    };
                }
                if !position.is_valid_in(self) {
                    return Err(invalid_position(position));
                }

                if position.offset() > 0 {
                    let start = previous_char_boundary(
                        self.paragraph(position.block())?,
                        position.offset(),
                    );
                    let caret =
                        self.delete_range(Position::new(position.block(), start), position)?;
                    Ok(KeyboardResult::caret(caret))
                } else if position.block() > 0 {
                    let previous_len = self.paragraph(position.block() - 1)?.text_len_bytes();
                    let caret = self.delete_range(
                        Position::new(position.block() - 1, previous_len),
                        position,
                    )?;
                    Ok(KeyboardResult::caret(caret))
                } else {
                    Ok(KeyboardResult::new(selection, None))
                }
            }

            KeyboardCommand::Delete => {
                if !selection.is_collapsed() {
                    let caret = self.delete_selection(selection)?;
                    return Ok(KeyboardResult::caret(caret));
                }

                let position = selection.focus();
                if self.is_empty() {
                    return if position == Position::START {
                        Ok(KeyboardResult::new(selection, None))
                    } else {
                        Err(invalid_position(position))
                    };
                }
                if !position.is_valid_in(self) {
                    return Err(invalid_position(position));
                }

                let len = self.paragraph(position.block())?.text_len_bytes();
                if position.offset() < len {
                    let end =
                        next_char_boundary(self.paragraph(position.block())?, position.offset());
                    let caret =
                        self.delete_range(position, Position::new(position.block(), end))?;
                    Ok(KeyboardResult::caret(caret))
                } else if position.block() + 1 < self.block_count() {
                    let caret =
                        self.delete_range(position, Position::new(position.block() + 1, 0))?;
                    Ok(KeyboardResult::caret(caret))
                } else {
                    Ok(KeyboardResult::new(selection, None))
                }
            }

            KeyboardCommand::InsertParagraphBreak => {
                let position = if selection.is_collapsed() {
                    selection.focus()
                } else {
                    self.delete_selection(selection)?
                };
                let caret = self.insert_paragraph_break(position)?;
                Ok(KeyboardResult::caret(caret))
            }

            KeyboardCommand::Move(movement) => {
                let selection = self.move_selection(selection, movement, false)?;
                Ok(KeyboardResult::new(selection, None))
            }

            KeyboardCommand::Extend(movement) => {
                let selection = self.move_selection(selection, movement, true)?;
                Ok(KeyboardResult::new(selection, None))
            }

            KeyboardCommand::SelectAll => Ok(KeyboardResult::new(Selection::all(self), None)),

            KeyboardCommand::Copy => {
                let content = self.copy_selection(selection)?;
                let clipboard = if content.is_empty() {
                    None
                } else {
                    Some(content)
                };
                Ok(KeyboardResult::new(selection, clipboard))
            }

            KeyboardCommand::Cut => {
                let content = self.cut_selection(selection)?;
                let clipboard = if content.is_empty() {
                    None
                } else {
                    Some(content)
                };
                Ok(KeyboardResult::new(
                    Selection::caret(selection.start()),
                    clipboard,
                ))
            }

            KeyboardCommand::Paste(content) => {
                let position = if selection.is_collapsed() {
                    selection.focus()
                } else {
                    self.delete_selection(selection)?
                };
                let caret = self.paste(position, &content)?;
                Ok(KeyboardResult::caret(caret))
            }
        }
    }
}

fn previous_char_boundary(paragraph: &Paragraph, offset: usize) -> usize {
    let mut index = offset.saturating_sub(1);
    while index > 0 && !paragraph.is_char_boundary(index) {
        index -= 1;
    }
    index
}

fn next_char_boundary(paragraph: &Paragraph, offset: usize) -> usize {
    let len = paragraph.text_len_bytes();
    let mut index = offset.saturating_add(1).min(len);
    while index < len && !paragraph.is_char_boundary(index) {
        index += 1;
    }
    index
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn apply(
        document: &mut Document,
        selection: Selection,
        command: KeyboardCommand,
    ) -> KeyboardResult {
        document.apply_keyboard(selection, command).unwrap()
    }

    #[test]
    fn insert_text_replaces_selection() {
        let mut document = document();
        let selection = Selection::new(Position::new(0, 6), Position::new(0, 11));

        let result = apply(
            &mut document,
            selection,
            KeyboardCommand::InsertText {
                text: "there".into(),
                format: CharacterFormat::default(),
            },
        );

        assert_eq!(document.paragraph(0).unwrap().text(), "Hello there");
        assert_eq!(result.selection(), Selection::caret(Position::new(0, 11)));
    }

    #[test]
    fn backspace_deletes_previous_character() {
        let mut document = document();
        let result = apply(
            &mut document,
            Selection::caret(Position::new(0, 6)),
            KeyboardCommand::Backspace,
        );

        assert_eq!(document.paragraph(0).unwrap().text(), "Helloworld");
        assert_eq!(result.selection().focus(), Position::new(0, 5));
    }

    #[test]
    fn backspace_handles_multibyte_characters() {
        let mut document = Document::new();
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text("aé", CharacterFormat::default())
            .unwrap();
        document.push_paragraph(paragraph).unwrap();

        let result = apply(
            &mut document,
            Selection::caret(Position::new(0, 3)),
            KeyboardCommand::Backspace,
        );

        assert_eq!(document.paragraph(0).unwrap().text(), "a");
        assert_eq!(result.selection().focus(), Position::new(0, 1));
    }

    #[test]
    fn backspace_at_paragraph_start_merges_previous() {
        let mut document = document();
        let result = apply(
            &mut document,
            Selection::caret(Position::new(1, 0)),
            KeyboardCommand::Backspace,
        );

        assert_eq!(document.block_count(), 1);
        assert_eq!(document.plain_text(), "Hello worldSecond");
        assert_eq!(result.selection().focus(), Position::new(0, 11));
    }

    #[test]
    fn backspace_at_document_start_is_noop() {
        let mut document = document();
        let result = apply(
            &mut document,
            Selection::caret(Position::START),
            KeyboardCommand::Backspace,
        );

        assert_eq!(document.plain_text(), "Hello world\nSecond");
        assert_eq!(result.selection(), Selection::caret(Position::START));
    }

    #[test]
    fn delete_removes_next_character() {
        let mut document = document();
        let result = apply(
            &mut document,
            Selection::caret(Position::new(0, 5)),
            KeyboardCommand::Delete,
        );

        assert_eq!(document.paragraph(0).unwrap().text(), "Helloworld");
        assert_eq!(result.selection().focus(), Position::new(0, 5));
    }

    #[test]
    fn delete_at_paragraph_end_merges_next() {
        let mut document = document();
        let result = apply(
            &mut document,
            Selection::caret(Position::new(0, 11)),
            KeyboardCommand::Delete,
        );

        assert_eq!(document.block_count(), 1);
        assert_eq!(document.plain_text(), "Hello worldSecond");
        assert_eq!(result.selection().focus(), Position::new(0, 11));
    }

    #[test]
    fn delete_at_document_end_is_noop() {
        let mut document = document();
        let end = Position::end_of(&document);
        let result = apply(
            &mut document,
            Selection::caret(end),
            KeyboardCommand::Delete,
        );

        assert_eq!(document.plain_text(), "Hello world\nSecond");
        assert_eq!(result.selection(), Selection::caret(end));
    }

    #[test]
    fn delete_with_selection_removes_it() {
        let mut document = document();
        let selection = Selection::new(Position::new(0, 6), Position::new(0, 11));
        let result = apply(&mut document, selection, KeyboardCommand::Delete);

        assert_eq!(document.paragraph(0).unwrap().text(), "Hello ");
        assert_eq!(result.selection().focus(), Position::new(0, 6));
    }

    #[test]
    fn paragraph_break_splits_and_clears_selection() {
        let mut document = document();
        let selection = Selection::new(Position::new(0, 3), Position::new(0, 8));
        let result = apply(
            &mut document,
            selection,
            KeyboardCommand::InsertParagraphBreak,
        );

        assert_eq!(document.block_count(), 3);
        assert_eq!(document.paragraph(0).unwrap().text(), "Hel");
        assert_eq!(result.selection(), Selection::caret(Position::new(1, 0)));
    }

    #[test]
    fn move_and_extend_update_selection() {
        let mut document = document();
        let selection = Selection::caret(Position::START);

        let moved = apply(
            &mut document,
            selection,
            KeyboardCommand::Move(Movement::WordRight),
        );
        assert_eq!(moved.selection(), Selection::caret(Position::new(0, 6)));

        let extended = apply(
            &mut document,
            moved.selection(),
            KeyboardCommand::Extend(Movement::WordRight),
        );
        assert_eq!(extended.selection().anchor(), Position::new(0, 6));
        assert_eq!(extended.selection().focus(), Position::new(0, 11));
    }

    #[test]
    fn select_all_covers_document() {
        let mut document = document();
        let result = apply(
            &mut document,
            Selection::caret(Position::START),
            KeyboardCommand::SelectAll,
        );

        assert_eq!(result.selection().start(), Position::START);
        assert_eq!(result.selection().end(), Position::end_of(&document));
    }

    #[test]
    fn copy_returns_clipboard_and_keeps_selection() {
        let mut document = document();
        let selection = Selection::new(Position::new(0, 6), Position::new(0, 11));
        let result = apply(&mut document, selection, KeyboardCommand::Copy);

        assert_eq!(result.selection(), selection);
        assert_eq!(result.clipboard().unwrap().plain_text(), "world");
    }

    #[test]
    fn cut_returns_clipboard_and_collapses() {
        let mut document = document();
        let selection = Selection::new(Position::new(0, 6), Position::new(0, 11));
        let result = apply(&mut document, selection, KeyboardCommand::Cut);

        assert_eq!(result.selection(), Selection::caret(Position::new(0, 6)));
        assert_eq!(result.clipboard().unwrap().plain_text(), "world");
        assert_eq!(document.paragraph(0).unwrap().text(), "Hello ");
    }

    #[test]
    fn paste_inserts_content_and_moves_caret() {
        let mut document = document();
        let content = ClipboardContent::from_plain_text("there ").unwrap();
        let result = apply(
            &mut document,
            Selection::caret(Position::new(0, 6)),
            KeyboardCommand::Paste(content),
        );

        assert_eq!(document.paragraph(0).unwrap().text(), "Hello there world");
        assert_eq!(result.selection().focus(), Position::new(0, 12));
    }

    #[test]
    fn paste_replaces_selection() {
        let mut document = document();
        let content = ClipboardContent::from_plain_text("there").unwrap();
        let result = apply(
            &mut document,
            Selection::new(Position::new(0, 6), Position::new(0, 11)),
            KeyboardCommand::Paste(content),
        );

        assert_eq!(document.paragraph(0).unwrap().text(), "Hello there");
        assert_eq!(result.selection().focus(), Position::new(0, 11));
    }

    #[test]
    fn empty_document_commands_are_safe() {
        let mut document = Document::new();
        let selection = Selection::caret(Position::START);

        let result = apply(&mut document, selection, KeyboardCommand::Backspace);
        assert_eq!(result.selection(), selection);
        assert!(result.clipboard().is_none());

        let result = apply(
            &mut document,
            selection,
            KeyboardCommand::InsertText {
                text: "x".into(),
                format: CharacterFormat::default(),
            },
        );
        assert_eq!(document.plain_text(), "x");
        assert_eq!(result.selection().focus(), Position::new(0, 1));
    }

    #[test]
    fn invalid_selection_is_rejected() {
        let mut document = document();
        assert!(
            document
                .apply_keyboard(
                    Selection::caret(Position::new(9, 0)),
                    KeyboardCommand::Backspace
                )
                .is_err()
        );
    }
}
