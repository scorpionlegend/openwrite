//! IME composition (marked text).
//!
//! A [`Composition`] tracks an in-progress input-method preedit separately
//! from the document. The real document is never modified while composing:
//! callers render [`Composition::preview`] instead, then commit or cancel when
//! the input method finishes.
//!
//! ```
//! use openwrite::{
//!     CharacterFormat, Composition, Document, History, Paragraph, Position,
//!     Selection,
//! };
//!
//! # fn main() -> openwrite::Result<()> {
//! let mut document = Document::new();
//! let mut paragraph = Paragraph::new();
//! paragraph.push_text("hello", CharacterFormat::default())?;
//! document.push_paragraph(paragraph)?;
//!
//! let mut history = History::new();
//! let mut composition = Composition::start(&document, Selection::caret(Position::new(0, 5)));
//! composition.set_text("!", Some(0))?;
//!
//! // The preedit is only visible in the preview.
//! let preview = composition.preview(&document)?;
//! assert_eq!(preview.plain_text(), "hello!");
//! assert_eq!(document.plain_text(), "hello");
//!
//! let caret = composition.commit(&mut document, &mut history)?;
//! assert_eq!(document.plain_text(), "hello!");
//! assert_eq!(caret, Selection::caret(Position::new(0, 6)));
//! # Ok(())
//! # }
//! ```

use crate::document::Document;
use crate::editing::{History, Position, Selection};
use crate::errors::{Error, Result};

/// An in-progress IME composition.
///
/// The composition remembers the document range it will replace, the current
/// preedit text and an optional caret inside that text. It is created with
/// [`Composition::start`], updated with [`Composition::set_text`] and finished
/// with [`Composition::commit`] or [`Composition::cancel`].
#[derive(Debug, Clone, PartialEq)]
pub struct Composition {
    selection: Selection,
    text: String,
    cursor: Option<usize>,
}

impl Composition {
    /// Starts a composition that will replace `selection`.
    ///
    /// The selection is clamped into `document`. The document is not changed.
    #[must_use]
    pub fn start(document: &Document, selection: Selection) -> Self {
        Self {
            selection: selection.clamp_to(document),
            text: String::new(),
            cursor: None,
        }
    }

    /// The document range the composition will replace.
    #[must_use]
    pub fn selection(&self) -> Selection {
        self.selection
    }

    /// The current preedit text.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The caret byte offset inside the preedit.
    ///
    /// `None` means the caret is at the end of the preedit text.
    #[must_use]
    pub fn cursor(&self) -> Option<usize> {
        self.cursor
    }

    /// Whether the preedit is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Updates the preedit text and caret.
    ///
    /// `cursor` is a UTF-8 byte offset into `text`; it is clamped to the text
    /// length and rounded down to a character boundary. `None` places the
    /// caret at the end of the preedit.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDocument`] when `text` contains NUL or a line
    /// break.
    pub fn set_text(&mut self, text: &str, cursor: Option<usize>) -> Result<()> {
        if text.contains('\0') {
            return Err(Error::InvalidDocument(
                "composition text must not contain NUL".into(),
            ));
        }
        if text.contains('\n') || text.contains('\r') {
            return Err(Error::InvalidDocument(
                "composition text must not contain line breaks".into(),
            ));
        }

        self.text.clear();
        self.text.push_str(text);
        self.cursor = cursor.map(|cursor| floor_char_boundary(text, cursor.min(text.len())));
        Ok(())
    }

    /// The caret selection inside the preview document.
    ///
    /// This position is valid in the document returned by
    /// [`Composition::preview`], not in the original document, because the
    /// preedit text is not part of the document while composing.
    #[must_use]
    pub fn caret(&self) -> Selection {
        let start = self.selection.start();
        let offset = self.cursor.unwrap_or(self.text.len());
        Selection::caret(Position::new(start.block(), start.offset() + offset))
    }

    /// The document as it would look if the current preedit were committed.
    ///
    /// The preedit is inserted at the composition start, replacing the
    /// composition selection, with an underlined character format. The real
    /// document is never modified, so uncommitted text cannot leak into
    /// serialization, HTML export or copy operations.
    ///
    /// # Errors
    ///
    /// Returns an error when the preedit cannot be inserted into the document.
    pub fn preview(&self, document: &Document) -> Result<Document> {
        let mut preview = document.clone();
        if self.text.is_empty() {
            return Ok(preview);
        }

        let selection = self.selection.clamp_to(&preview);
        let position = preview.delete_selection(selection)?;
        let mut format = preview.format_at(position).unwrap_or_default();
        format.underline = true;
        preview.insert_text(position, &self.text, format)?;
        Ok(preview)
    }

    /// Commits the composition as one undoable transaction.
    ///
    /// The composition selection is replaced by the preedit text, using the
    /// character format at the composition start. Returns the caret after the
    /// inserted text. An empty preedit commits nothing and returns the
    /// original selection.
    ///
    /// # Errors
    ///
    /// Returns an error when the selection is invalid or the edit fails.
    pub fn commit(self, document: &mut Document, history: &mut History) -> Result<Selection> {
        if self.text.is_empty() {
            return Ok(self.selection);
        }

        let selection = self.selection.clamp_to(document);
        let format = document.format_at(selection.start()).unwrap_or_default();
        let text = self.text;

        history
            .transact(document, selection, move |document| {
                let position = document.delete_selection(selection)?;
                let caret = document.insert_text(position, &text, format)?;
                Ok((caret, Selection::caret(caret)))
            })
            .map(Selection::caret)
    }

    /// Cancels the composition and returns the original selection.
    ///
    /// The document was never modified while composing, so the original text
    /// remains untouched.
    #[must_use]
    pub fn cancel(self) -> Selection {
        self.selection
    }
}

fn floor_char_boundary(text: &str, mut index: usize) -> usize {
    if index >= text.len() {
        return text.len();
    }
    while index > 0 && !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CharacterFormat, Paragraph, to_html};

    fn document() -> Document {
        let mut document = Document::new();
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text("Hello world", CharacterFormat::default())
            .unwrap();
        document.push_paragraph(paragraph).unwrap();
        document
    }

    #[test]
    fn start_update_commit() {
        let mut document = document();
        let mut history = History::new();
        let mut composition = Composition::start(&document, Selection::caret(Position::new(0, 5)));

        composition.set_text(" there", Some(3)).unwrap();
        assert_eq!(composition.text(), " there");
        assert_eq!(composition.cursor(), Some(3));
        assert_eq!(composition.caret(), Selection::caret(Position::new(0, 8)));
        assert_eq!(document.plain_text(), "Hello world");

        let caret = composition.commit(&mut document, &mut history).unwrap();
        assert_eq!(document.plain_text(), "Hello there world");
        assert_eq!(caret, Selection::caret(Position::new(0, 11)));
        assert!(history.can_undo());
    }

    #[test]
    fn start_cancel_restores_selection_and_text() {
        let document = document();
        let original = Selection::new(Position::new(0, 2), Position::new(0, 7));
        let mut composition = Composition::start(&document, original);

        composition.set_text("replacement", None).unwrap();
        let restored = composition.cancel();

        assert_eq!(restored, original);
        assert_eq!(document.plain_text(), "Hello world");
    }

    #[test]
    fn undo_after_commit_restores_document() {
        let mut document = document();
        let mut history = History::new();
        let mut composition = Composition::start(&document, Selection::caret(Position::new(0, 5)));
        composition.set_text("!", None).unwrap();
        composition.commit(&mut document, &mut history).unwrap();
        assert_eq!(document.plain_text(), "Hello! world");

        let restored = history.undo(&mut document).unwrap().unwrap();
        assert_eq!(document.plain_text(), "Hello world");
        assert_eq!(restored, Selection::caret(Position::new(0, 5)));

        history.redo(&mut document).unwrap();
        assert_eq!(document.plain_text(), "Hello! world");
    }

    #[test]
    fn preedit_is_excluded_from_document_outputs() {
        let document = document();
        let selecting = Selection::new(Position::new(0, 0), Position::new(0, 5));
        let mut composition = Composition::start(&document, selecting);
        composition.set_text("こんにちは", None).unwrap();

        assert_eq!(document.plain_text(), "Hello world");
        assert!(!to_html(&document).unwrap().contains("こんにちは"));
        assert_eq!(
            document.copy_selection(selecting).unwrap().to_plain_text(),
            "Hello"
        );

        let preview = composition.preview(&document).unwrap();
        assert_eq!(preview.plain_text(), "こんにちは world");
        let run = preview
            .paragraph(0)
            .unwrap()
            .content()
            .first()
            .unwrap()
            .as_text()
            .unwrap();
        assert!(run.format().underline);
    }

    #[test]
    fn commit_replaces_selection() {
        let mut document = document();
        let mut history = History::new();
        let selecting = Selection::new(Position::new(0, 6), Position::new(0, 11));
        let mut composition = Composition::start(&document, selecting);
        composition.set_text("there", None).unwrap();

        composition.commit(&mut document, &mut history).unwrap();
        assert_eq!(document.plain_text(), "Hello there");
    }

    #[test]
    fn commit_inherits_format_at_start() {
        let mut document = Document::new();
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text("bold", CharacterFormat::default().with_bold(true))
            .unwrap();
        paragraph
            .push_text(" plain", CharacterFormat::default())
            .unwrap();
        document.push_paragraph(paragraph).unwrap();

        let mut history = History::new();
        let mut composition = Composition::start(&document, Selection::caret(Position::new(0, 2)));
        composition.set_text("X", None).unwrap();
        composition.commit(&mut document, &mut history).unwrap();

        assert!(document.format_at(Position::new(0, 3)).unwrap().bold);
    }

    #[test]
    fn empty_commit_is_a_noop() {
        let mut document = document();
        let mut history = History::new();
        let selection = Selection::caret(Position::new(0, 5));
        let composition = Composition::start(&document, selection);

        let caret = composition.commit(&mut document, &mut history).unwrap();
        assert_eq!(caret, selection);
        assert_eq!(document.plain_text(), "Hello world");
        assert!(!history.can_undo());
    }

    #[test]
    fn cursor_is_clamped_to_char_boundaries() {
        let document = document();
        let mut composition = Composition::start(&document, Selection::caret(Position::new(0, 0)));

        composition.set_text("aé", Some(2)).unwrap();
        assert_eq!(composition.cursor(), Some(1));
        composition.set_text("aé", Some(99)).unwrap();
        assert_eq!(composition.cursor(), Some(3));
        composition.set_text("aé", None).unwrap();
        assert_eq!(composition.cursor(), None);
        assert_eq!(composition.caret().focus(), Position::new(0, 3));
    }

    #[test]
    fn invalid_preedit_is_rejected() {
        let document = document();
        let mut composition = Composition::start(&document, Selection::caret(Position::new(0, 0)));

        assert!(composition.set_text("a\0b", None).is_err());
        assert!(composition.set_text("a\nb", None).is_err());
        assert!(composition.set_text("a\rb", None).is_err());
        assert_eq!(composition.text(), "");
    }

    #[test]
    fn preview_of_empty_document_creates_paragraph() {
        let document = Document::new();
        let mut composition = Composition::start(&document, Selection::caret(Position::START));
        composition.set_text("x", None).unwrap();

        let preview = composition.preview(&document).unwrap();
        assert_eq!(preview.plain_text(), "x");
        assert!(document.is_empty());
    }
}
