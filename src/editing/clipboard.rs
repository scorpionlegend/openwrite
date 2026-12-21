//! Clipboard integration points.
//!
//! The engine never touches the operating system clipboard. Instead it
//! produces and consumes [`ClipboardContent`], which an application maps to
//! its platform clipboard:
//!
//! - On copy/cut, call [`Document::copy_selection`] or
//!   [`Document::cut_selection`] and write [`ClipboardContent::plain_text`]
//!   and/or the rich blocks from [`ClipboardContent::blocks`] to the platform.
//! - On paste, build content with [`ClipboardContent::from_plain_text`] (or
//!   reuse rich content captured earlier) and call [`Document::paste`].
//!
//! This keeps the engine GUI-independent while giving integrations a single,
//! well-defined payload type.

use crate::document::{Block, Document, Inline, Paragraph};
use crate::editing::{Position, Selection, invalid_position};
use crate::errors::{Error, Result};
use crate::formatting::CharacterFormat;

/// A rich-text clipboard payload: an ordered list of document blocks.
///
/// Content is validated when it is constructed, so pasting it cannot insert
/// malformed runs into a document.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ClipboardContent {
    blocks: Vec<Block>,
}

impl ClipboardContent {
    /// Creates empty clipboard content.
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// Creates clipboard content from blocks, validating them first.
    ///
    /// # Errors
    ///
    /// Returns an error when the blocks do not form a valid document.
    pub fn from_blocks(blocks: Vec<Block>) -> Result<Self> {
        Document::from_blocks(blocks.clone())?;
        Ok(Self { blocks })
    }

    /// Creates clipboard content from plain text.
    ///
    /// Lines become paragraphs. `\r\n` and `\r` are normalized to `\n`.
    /// Empty text produces empty content; a trailing newline produces a
    /// trailing empty paragraph.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDocument`] when the text contains NUL.
    pub fn from_plain_text(text: &str) -> Result<Self> {
        if text.is_empty() {
            return Ok(Self::default());
        }

        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        let mut blocks = Vec::new();
        for line in normalized.split('\n') {
            let mut paragraph = Paragraph::new();
            paragraph.push_text(line, CharacterFormat::default())?;
            blocks.push(Block::from(paragraph));
        }

        Ok(Self { blocks })
    }

    /// The payload's blocks.
    #[must_use]
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// Whether the payload contains no blocks.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    /// The payload as plain text, with blocks separated by newlines.
    #[must_use]
    pub fn plain_text(&self) -> String {
        let mut text = String::new();
        for (index, block) in self.blocks.iter().enumerate() {
            if index > 0 {
                text.push('\n');
            }
            if let Some(paragraph) = block.as_paragraph() {
                text.push_str(&paragraph.text());
            }
        }
        text
    }

    /// The payload as plain text for an OS clipboard.
    ///
    /// This is the same newline-joined text as [`ClipboardContent::plain_text`],
    /// provided as a convenience so applications can round-trip copy and cut
    /// results without traversing blocks themselves. Media blocks contribute
    /// no text.
    #[must_use]
    pub fn to_plain_text(&self) -> String {
        self.plain_text()
    }
}

impl Document {
    /// Copies a selection into a clipboard payload.
    ///
    /// A collapsed selection produces empty content. A selection spanning
    /// paragraphs includes the paragraph boundaries, so pasting reproduces
    /// them.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidPosition`] when either end of the selection is
    /// not valid in this document.
    pub fn copy_selection(&self, selection: Selection) -> Result<ClipboardContent> {
        if selection.is_collapsed() {
            return Ok(ClipboardContent::empty());
        }

        let start = selection.start();
        let end = selection.end();
        if self.is_empty() {
            return Err(invalid_position(start));
        }
        if !start.is_valid_in(self) {
            return Err(invalid_position(start));
        }
        if !end.is_valid_in(self) {
            return Err(invalid_position(end));
        }

        let mut blocks = Vec::new();
        if start.block() == end.block() {
            let paragraph = self.paragraph(start.block())?;
            blocks.push(Block::from(paragraph.slice(start.offset(), end.offset())?));
        } else {
            let first = self.paragraph(start.block())?;
            blocks.push(Block::from(
                first.slice(start.offset(), first.text_len_bytes())?,
            ));
            for index in (start.block() + 1)..end.block() {
                blocks.push(self.block(index)?.clone());
            }
            let last = self.paragraph(end.block())?;
            blocks.push(Block::from(last.slice(0, end.offset())?));
        }

        ClipboardContent::from_blocks(blocks)
    }

    /// Copies a selection and removes it from the document.
    ///
    /// A collapsed selection returns empty content and leaves the document
    /// unchanged.
    ///
    /// # Errors
    ///
    /// Returns an error when the selection is invalid, or when the copied
    /// content fails validation.
    pub fn cut_selection(&mut self, selection: Selection) -> Result<ClipboardContent> {
        let content = self.copy_selection(selection)?;
        if !content.is_empty() {
            self.delete_selection(selection)?;
        }
        Ok(content)
    }

    /// Pastes clipboard content at `position`, returning the caret after the
    /// pasted text.
    ///
    /// A single-block payload is inserted inline and keeps the destination
    /// paragraph's formatting. A multi-block payload joins its first block to
    /// the paragraph before the caret and its last block to the text after the
    /// caret; those boundary paragraphs keep the destination's paragraph
    /// formatting, while fully inserted middle blocks keep the clipboard's
    /// formatting. Character formatting is preserved throughout.
    ///
    /// Media blocks are not supported by paste yet; they produce
    /// [`Error::NotAParagraph`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidPosition`] when `position` is not valid in this
    /// document, or [`Error::NotAParagraph`] for unsupported block content.
    pub fn paste(&mut self, position: Position, content: &ClipboardContent) -> Result<Position> {
        if content.is_empty() {
            return if self.is_empty() {
                if position == Position::START {
                    Ok(position)
                } else {
                    Err(invalid_position(position))
                }
            } else if position.is_valid_in(self) {
                Ok(position)
            } else {
                Err(invalid_position(position))
            };
        }

        for (index, block) in content.blocks.iter().enumerate() {
            if block.as_paragraph().is_none() {
                return Err(Error::NotAParagraph(index));
            }
        }

        if self.is_empty() {
            if position != Position::START {
                return Err(invalid_position(position));
            }
            for block in &content.blocks {
                self.push_block(block.clone())?;
            }
            return Ok(Position::end_of(self));
        }

        if !position.is_valid_in(self) {
            return Err(invalid_position(position));
        }

        if content.blocks.len() == 1 {
            let paragraph = content.blocks[0]
                .as_paragraph()
                .ok_or(Error::NotAParagraph(0))?;
            let mut offset = position.offset();
            let target = self.paragraph_mut(position.block())?;
            for inline in paragraph.content() {
                let Inline::Text(run) = inline;
                target.insert_text(offset, run.text(), run.format().clone())?;
                offset += run.text().len();
            }
            return Ok(Position::new(position.block(), offset));
        }

        let tail = self
            .paragraph_mut(position.block())?
            .split_at(position.offset())?;

        let first = content.blocks[0]
            .as_paragraph()
            .ok_or(Error::NotAParagraph(0))?;
        self.paragraph_mut(position.block())?.merge(first.clone());

        let last_index = content.blocks.len() - 1;
        let mut insert_at = position.block() + 1;
        for block in &content.blocks[1..last_index] {
            self.insert_block(insert_at, block.clone())?;
            insert_at += 1;
        }

        let last = content.blocks[last_index]
            .as_paragraph()
            .ok_or(Error::NotAParagraph(last_index))?;
        let caret_offset = last.text_len_bytes();
        let mut final_tail = tail;
        final_tail.prepend(last.clone());
        self.insert_block(insert_at, Block::from(final_tail))?;

        Ok(Position::new(insert_at, caret_offset))
    }

    /// Pastes plain text at `position`, splitting lines into paragraphs.
    ///
    /// # Errors
    ///
    /// See [`ClipboardContent::from_plain_text`] and [`Document::paste`].
    pub fn paste_plain_text(&mut self, position: Position, text: &str) -> Result<Position> {
        let content = ClipboardContent::from_plain_text(text)?;
        self.paste(position, &content)
    }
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

    #[test]
    fn plain_text_is_split_into_paragraphs() {
        let content = ClipboardContent::from_plain_text("one\r\ntwo\nthree").unwrap();
        assert_eq!(content.blocks().len(), 3);
        assert_eq!(content.plain_text(), "one\ntwo\nthree");
    }

    #[test]
    fn empty_plain_text_has_no_blocks() {
        let content = ClipboardContent::from_plain_text("").unwrap();
        assert!(content.is_empty());
        assert_eq!(content.plain_text(), "");
    }

    #[test]
    fn to_plain_text_roundtrips_copy_output() {
        let document = document();
        let content = document
            .copy_selection(Selection::new(Position::new(0, 6), Position::new(1, 3)))
            .unwrap();
        assert_eq!(content.to_plain_text(), "world\nSec");
        assert_eq!(content.to_plain_text(), content.plain_text());

        let pasted = ClipboardContent::from_plain_text(&content.to_plain_text()).unwrap();
        assert_eq!(pasted.to_plain_text(), "world\nSec");
    }

    #[test]
    fn plain_text_rejects_nul() {
        assert!(ClipboardContent::from_plain_text("a\0b").is_err());
    }

    #[test]
    fn copy_selection_within_paragraph_preserves_runs() {
        let document = document();
        let content = document
            .copy_selection(Selection::new(Position::new(0, 6), Position::new(0, 11)))
            .unwrap();

        assert_eq!(content.blocks().len(), 1);
        assert_eq!(content.plain_text(), "world");

        let paragraph = content.blocks()[0].as_paragraph().unwrap();
        let run = paragraph.content()[0].as_text().unwrap();
        assert!(run.format().bold);
    }

    #[test]
    fn copy_across_paragraphs_keeps_boundary_blocks() {
        let document = document();
        let content = document
            .copy_selection(Selection::new(Position::new(0, 6), Position::new(1, 3)))
            .unwrap();

        assert_eq!(content.blocks().len(), 2);
        assert_eq!(content.plain_text(), "world\nSec");
    }

    #[test]
    fn copy_collapsed_selection_is_empty() {
        let document = document();
        let content = document
            .copy_selection(Selection::caret(Position::new(0, 3)))
            .unwrap();
        assert!(content.is_empty());
    }

    #[test]
    fn cut_removes_selection() {
        let mut document = document();
        let content = document
            .cut_selection(Selection::new(Position::new(0, 6), Position::new(0, 11)))
            .unwrap();

        assert_eq!(content.plain_text(), "world");
        assert_eq!(document.paragraph(0).unwrap().text(), "Hello ");
    }

    #[test]
    fn paste_single_block_inserts_runs() {
        let mut document = document();
        let content = ClipboardContent::from_plain_text("there ").unwrap();
        let caret = document.paste(Position::new(0, 6), &content).unwrap();

        assert_eq!(caret, Position::new(0, 12));
        assert_eq!(document.paragraph(0).unwrap().text(), "Hello there world");
    }

    #[test]
    fn paste_multi_block_merges_boundaries() {
        let mut document = document();
        let content = ClipboardContent::from_plain_text("A\nB").unwrap();
        let caret = document.paste(Position::new(0, 6), &content).unwrap();

        assert_eq!(document.block_count(), 3);
        assert_eq!(document.paragraph(0).unwrap().text(), "Hello A");
        assert_eq!(document.paragraph(1).unwrap().text(), "Bworld");
        assert_eq!(caret, Position::new(1, 1));
    }

    #[test]
    fn paste_multi_block_inserts_middle_blocks() {
        let mut document = document();
        let content = ClipboardContent::from_plain_text("A\nB\nC").unwrap();
        let caret = document.paste(Position::new(0, 6), &content).unwrap();

        assert_eq!(document.block_count(), 4);
        assert_eq!(document.paragraph(0).unwrap().text(), "Hello A");
        assert_eq!(document.paragraph(1).unwrap().text(), "B");
        assert_eq!(document.paragraph(2).unwrap().text(), "Cworld");
        assert_eq!(caret, Position::new(2, 1));
    }

    #[test]
    fn paste_into_empty_document_creates_blocks() {
        let mut document = Document::new();
        let content = ClipboardContent::from_plain_text("A\nB").unwrap();
        let caret = document.paste(Position::START, &content).unwrap();

        assert_eq!(document.block_count(), 2);
        assert_eq!(document.plain_text(), "A\nB");
        assert_eq!(caret, Position::new(1, 1));
    }

    #[test]
    fn paste_empty_content_is_noop() {
        let mut document = document();
        let caret = document
            .paste(Position::new(0, 3), &ClipboardContent::empty())
            .unwrap();

        assert_eq!(caret, Position::new(0, 3));
        assert_eq!(document.plain_text(), "Hello world\nSecond");
    }

    #[test]
    fn copy_paste_roundtrip_at_end() {
        let mut document = document();
        let content = document
            .copy_selection(Selection::new(Position::new(0, 6), Position::new(0, 11)))
            .unwrap();

        let end = Position::end_of(&document);
        document.paste(end, &content).unwrap();

        assert_eq!(document.plain_text(), "Hello world\nSecondworld");
    }

    #[test]
    fn paste_rejects_invalid_position() {
        let mut document = document();
        let content = ClipboardContent::from_plain_text("x").unwrap();
        assert!(document.paste(Position::new(0, 99), &content).is_err());
    }
}
