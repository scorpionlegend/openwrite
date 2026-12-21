//! A small editor state bundling a document, a selection and history.
//!
//! [`Editor`] gathers the orchestration most GUI integrations need – applying
//! keyboard commands as undoable transactions, formatting, clipboard
//! operations and IME composition – so applications do not have to rebuild it.

use crate::document::Document;
use crate::editing::{
    CharacterFormatChange, ClipboardContent, Composition, History, KeyboardCommand, KeyboardResult,
    Movement, ParagraphFormatChange, Position, Selection,
};
use crate::errors::{Error, Result};
use crate::formatting::CharacterFormat;

/// Document, selection and undo history in one place.
///
/// Every mutating method either records one transaction in the history or
/// changes no document text. Movement and selection methods are not undoable.
///
/// ```
/// use openwrite::{CharacterFormat, Document, Editor};
///
/// # fn main() -> openwrite::Result<()> {
/// let mut editor = Editor::new(Document::new());
/// editor.type_text("hello", CharacterFormat::default())?;
/// assert_eq!(editor.document().plain_text(), "hello");
///
/// editor.undo()?;
/// assert_eq!(editor.document().plain_text(), "");
/// # Ok(())
/// # }
/// ```
#[derive(Debug)]
pub struct Editor {
    document: Document,
    selection: Selection,
    history: History,
    composition: Option<Composition>,
}

impl Editor {
    /// Creates an editor for `document` with a fresh history and the caret at
    /// the start.
    #[must_use]
    pub fn new(document: Document) -> Self {
        Self::with_history(document, History::new())
    }

    /// Creates an editor with an existing history.
    ///
    /// The initial selection is the start of the document, clamped to a valid
    /// paragraph position.
    #[must_use]
    pub fn with_history(document: Document, history: History) -> Self {
        let selection = Selection::caret(Position::START).clamp_to(&document);
        Self {
            document,
            selection,
            history,
            composition: None,
        }
    }

    /// Creates an editor from all its parts.
    ///
    /// `selection` is clamped into `document`.
    #[must_use]
    pub fn from_parts(document: Document, selection: Selection, history: History) -> Self {
        let selection = selection.clamp_to(&document);
        Self {
            document,
            selection,
            history,
            composition: None,
        }
    }

    /// The edited document.
    #[must_use]
    pub fn document(&self) -> &Document {
        &self.document
    }

    /// The current selection or caret.
    #[must_use]
    pub fn selection(&self) -> Selection {
        self.selection
    }

    /// The undo/redo history.
    #[must_use]
    pub fn history(&self) -> &History {
        &self.history
    }

    /// The active composition, if any.
    #[must_use]
    pub fn composition(&self) -> Option<&Composition> {
        self.composition.as_ref()
    }

    /// Whether an IME composition is active.
    #[must_use]
    pub fn is_composing(&self) -> bool {
        self.composition.is_some()
    }

    /// Replaces the selection, clamping it into the document.
    ///
    /// Returns the clamped selection.
    pub fn set_selection(&mut self, selection: Selection) -> Selection {
        self.selection = selection.clamp_to(&self.document);
        self.selection
    }

    /// Applies a keyboard command as one undoable transaction.
    ///
    /// # Errors
    ///
    /// Returns an error when the command fails or the history is busy.
    pub fn apply_keyboard(&mut self, command: KeyboardCommand) -> Result<KeyboardResult> {
        let result = self
            .history
            .apply_keyboard(&mut self.document, self.selection, command)?;
        self.selection = result.selection();
        Ok(result)
    }

    /// Replaces the selection with formatted text.
    ///
    /// # Errors
    ///
    /// See [`Editor::apply_keyboard`].
    pub fn type_text(&mut self, text: &str, format: CharacterFormat) -> Result<Selection> {
        let result = self.apply_keyboard(KeyboardCommand::InsertText {
            text: text.to_string(),
            format,
        })?;
        Ok(result.selection())
    }

    /// Replaces the selection with unformatted text.
    ///
    /// # Errors
    ///
    /// See [`Editor::apply_keyboard`].
    pub fn type_plain_text(&mut self, text: &str) -> Result<Selection> {
        self.type_text(text, CharacterFormat::default())
    }

    /// Inserts a paragraph break at the selection.
    ///
    /// # Errors
    ///
    /// See [`Editor::apply_keyboard`].
    pub fn insert_paragraph_break(&mut self) -> Result<Selection> {
        Ok(self
            .apply_keyboard(KeyboardCommand::InsertParagraphBreak)?
            .selection())
    }

    /// Deletes the selection or the character before the caret.
    ///
    /// # Errors
    ///
    /// See [`Editor::apply_keyboard`].
    pub fn backspace(&mut self) -> Result<Selection> {
        Ok(self.apply_keyboard(KeyboardCommand::Backspace)?.selection())
    }

    /// Deletes the selection or the character after the caret.
    ///
    /// # Errors
    ///
    /// See [`Editor::apply_keyboard`].
    pub fn delete(&mut self) -> Result<Selection> {
        Ok(self.apply_keyboard(KeyboardCommand::Delete)?.selection())
    }

    /// Moves the caret, collapsing the selection.
    ///
    /// # Errors
    ///
    /// Returns an error when the current focus is not a valid position.
    pub fn move_caret(&mut self, movement: Movement) -> Result<Selection> {
        let selection = self
            .document
            .move_selection(self.selection, movement, false)?;
        self.selection = selection;
        Ok(selection)
    }

    /// Moves the focus while keeping the anchor, extending the selection.
    ///
    /// # Errors
    ///
    /// Returns an error when the current focus is not a valid position.
    pub fn extend_selection(&mut self, movement: Movement) -> Result<Selection> {
        let selection = self
            .document
            .move_selection(self.selection, movement, true)?;
        self.selection = selection;
        Ok(selection)
    }

    /// Selects the whole document.
    pub fn select_all(&mut self) -> Selection {
        self.selection = Selection::all(&self.document);
        self.selection
    }

    /// Applies a character-format change to the selection as one transaction.
    ///
    /// # Errors
    ///
    /// See [`Document::apply_character_format`].
    pub fn format(&mut self, change: CharacterFormatChange) -> Result<Selection> {
        let selection = self.selection;
        self.history
            .transact(&mut self.document, selection, |document| {
                document.apply_character_format(selection, change)?;
                Ok(((), selection))
            })?;
        Ok(self.selection)
    }

    /// Applies a paragraph-format change to the selected paragraphs.
    ///
    /// # Errors
    ///
    /// See [`Document::apply_paragraph_format`].
    pub fn format_paragraph(&mut self, change: ParagraphFormatChange) -> Result<Selection> {
        let selection = self.selection;
        self.history
            .transact(&mut self.document, selection, |document| {
                document.apply_paragraph_format(selection, change)?;
                Ok(((), selection))
            })?;
        Ok(self.selection)
    }

    /// Undoes the most recent transaction.
    ///
    /// Returns the restored selection, or `None` when there is nothing to
    /// undo.
    ///
    /// # Errors
    ///
    /// Returns an error while a transaction is open.
    pub fn undo(&mut self) -> Result<Option<Selection>> {
        let restored = self.history.undo(&mut self.document)?;
        if let Some(selection) = restored {
            self.selection = selection.clamp_to(&self.document);
        }
        Ok(restored)
    }

    /// Redoes the most recently undone transaction.
    ///
    /// Returns the restored selection, or `None` when there is nothing to
    /// redo.
    ///
    /// # Errors
    ///
    /// Returns an error while a transaction is open.
    pub fn redo(&mut self) -> Result<Option<Selection>> {
        let restored = self.history.redo(&mut self.document)?;
        if let Some(selection) = restored {
            self.selection = selection.clamp_to(&self.document);
        }
        Ok(restored)
    }

    /// Copies the selection, returning `None` for a collapsed selection.
    ///
    /// # Errors
    ///
    /// Returns an error when the selection is invalid.
    pub fn copy(&self) -> Result<Option<ClipboardContent>> {
        let content = self.document.copy_selection(self.selection)?;
        Ok(if content.is_empty() {
            None
        } else {
            Some(content)
        })
    }

    /// Cuts the selection as one undoable transaction.
    ///
    /// Returns `None` for a collapsed selection.
    ///
    /// # Errors
    ///
    /// Returns an error when the selection is invalid.
    pub fn cut(&mut self) -> Result<Option<ClipboardContent>> {
        let selection = self.selection;
        let content = self
            .history
            .transact(&mut self.document, selection, |document| {
                let content = document.cut_selection(selection)?;
                Ok((content, Selection::caret(selection.start())))
            })?;
        self.selection = Selection::caret(selection.start());
        Ok(if content.is_empty() {
            None
        } else {
            Some(content)
        })
    }

    /// Pastes plain text at the selection as one undoable transaction.
    ///
    /// # Errors
    ///
    /// See [`ClipboardContent::from_plain_text`] and [`Editor::apply_keyboard`].
    pub fn paste_plain_text(&mut self, text: &str) -> Result<Selection> {
        let content = ClipboardContent::from_plain_text(text)?;
        let result = self.apply_keyboard(KeyboardCommand::Paste(content))?;
        Ok(result.selection())
    }

    /// Starts an IME composition that will replace `selection`.
    ///
    /// The selection is clamped into the document and becomes the editor's
    /// selection. Returns that selection.
    ///
    /// # Errors
    ///
    /// Returns [`Error::CompositionInProgress`] when a composition is already
    /// active.
    pub fn start_composition(&mut self, selection: Selection) -> Result<Selection> {
        if self.composition.is_some() {
            return Err(Error::CompositionInProgress);
        }

        let composition = Composition::start(&self.document, selection);
        let selection = composition.selection();
        self.composition = Some(composition);
        self.selection = selection;
        Ok(selection)
    }

    /// Updates the active composition's preedit text and caret.
    ///
    /// `cursor` is a byte offset into `text`; `None` puts the caret at the end.
    /// The returned selection is the caret inside the composition preview, not
    /// a position in the edited document. Use [`Editor::composed_document`] to
    /// obtain the preview for layout and rendering.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NoActiveComposition`] when no composition is active,
    /// or [`Error::InvalidDocument`] for invalid preedit text.
    pub fn set_composition_text(&mut self, text: &str, cursor: Option<usize>) -> Result<Selection> {
        let composition = self
            .composition
            .as_mut()
            .ok_or(Error::NoActiveComposition)?;
        composition.set_text(text, cursor)?;
        Ok(composition.caret())
    }

    /// Commits the active composition as one undoable transaction.
    ///
    /// Returns the caret after the committed text.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NoActiveComposition`] when no composition is active,
    /// or an editing error when the commit fails.
    pub fn commit_composition(&mut self) -> Result<Selection> {
        let composition = self.composition.take().ok_or(Error::NoActiveComposition)?;
        let selection = composition.commit(&mut self.document, &mut self.history)?;
        self.selection = selection.clamp_to(&self.document);
        Ok(self.selection)
    }

    /// Cancels the active composition, restoring the original selection.
    ///
    /// The document is unchanged because the preedit was never written to it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NoActiveComposition`] when no composition is active.
    pub fn cancel_composition(&mut self) -> Result<Selection> {
        let composition = self.composition.take().ok_or(Error::NoActiveComposition)?;
        self.selection = composition.cancel().clamp_to(&self.document);
        Ok(self.selection)
    }

    /// The caret inside the composition preview, if a composition is active.
    #[must_use]
    pub fn composition_caret(&self) -> Option<Selection> {
        self.composition.as_ref().map(Composition::caret)
    }

    /// The document with the active preedit applied, for rendering.
    ///
    /// Returns `None` when no composition is active. The preview is for
    /// rendering only: the real document remains unchanged and is what
    /// serialization, HTML export and copy operations use. The preview is
    /// never stored in the editor or the document.
    ///
    /// # Errors
    ///
    /// Returns an error when the preedit cannot be inserted.
    pub fn composed_document(&self) -> Result<Option<Document>> {
        self.composition
            .as_ref()
            .map(|composition| composition.preview(&self.document))
            .transpose()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CharacterFormat, ListFormat, Paragraph, Position, TextAlignment, to_html};

    fn editor() -> Editor {
        let mut document = Document::new();
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text("Hello world", CharacterFormat::default())
            .unwrap();
        document.push_paragraph(paragraph).unwrap();
        Editor::new(document)
    }

    #[test]
    fn typing_backspace_and_undo() {
        let mut editor = editor();
        editor.set_selection(Selection::caret(Position::new(0, 5)));
        editor
            .type_text(" there", CharacterFormat::default())
            .unwrap();

        assert_eq!(editor.document().plain_text(), "Hello there world");
        assert_eq!(editor.selection().focus(), Position::new(0, 11));

        editor.backspace().unwrap();
        assert_eq!(editor.document().plain_text(), "Hello ther world");

        editor.undo().unwrap();
        assert_eq!(editor.document().plain_text(), "Hello there world");
        editor.undo().unwrap();
        assert_eq!(editor.document().plain_text(), "Hello world");
        editor.redo().unwrap();
        assert_eq!(editor.document().plain_text(), "Hello there world");
    }

    #[test]
    fn move_and_extend_update_selection() {
        let mut editor = editor();
        editor.set_selection(Selection::caret(Position::START));

        let moved = editor.move_caret(Movement::WordRight).unwrap();
        assert_eq!(moved, Selection::caret(Position::new(0, 6)));

        let extended = editor.extend_selection(Movement::WordRight).unwrap();
        assert_eq!(extended.anchor(), Position::new(0, 6));
        assert_eq!(extended.focus(), Position::new(0, 11));
    }

    #[test]
    fn formatting_is_undoable() {
        let mut editor = editor();
        editor.set_selection(Selection::new(Position::new(0, 0), Position::new(0, 5)));
        editor.format(CharacterFormatChange::Bold(true)).unwrap();
        assert!(
            editor
                .document()
                .format_at(Position::new(0, 0))
                .unwrap()
                .bold
        );

        editor.undo().unwrap();
        assert!(
            !editor
                .document()
                .format_at(Position::new(0, 0))
                .unwrap()
                .bold
        );
    }

    #[test]
    fn paragraph_formatting_is_undoable() {
        let mut editor = editor();
        editor
            .format_paragraph(ParagraphFormatChange::Alignment(TextAlignment::Center))
            .unwrap();
        assert_eq!(
            editor.document().paragraph(0).unwrap().format().alignment,
            TextAlignment::Center
        );

        editor.undo().unwrap();
        assert_eq!(
            editor.document().paragraph(0).unwrap().format().alignment,
            TextAlignment::Left
        );
    }

    #[test]
    fn copy_cut_and_paste() {
        let mut editor = editor();
        editor.set_selection(Selection::new(Position::new(0, 6), Position::new(0, 11)));

        let copied = editor.copy().unwrap().unwrap();
        assert_eq!(copied.to_plain_text(), "world");
        assert_eq!(editor.document().plain_text(), "Hello world");

        let cut = editor.cut().unwrap().unwrap();
        assert_eq!(cut.to_plain_text(), "world");
        assert_eq!(editor.document().plain_text(), "Hello ");

        editor.undo().unwrap();
        assert_eq!(editor.document().plain_text(), "Hello world");

        editor.set_selection(Selection::caret(Position::new(0, 5)));
        editor.paste_plain_text(" there").unwrap();
        assert_eq!(editor.document().plain_text(), "Hello there world");
    }

    #[test]
    fn select_all_covers_document() {
        let mut editor = editor();
        let selection = editor.select_all();
        assert_eq!(selection.start(), Position::START);
        assert_eq!(selection.end(), Position::end_of(editor.document()));
    }

    #[test]
    fn set_selection_clamps() {
        let mut editor = editor();
        let selection = editor.set_selection(Selection::caret(Position::new(9, 9)));
        assert!(selection.is_valid_in(editor.document()));
    }

    #[test]
    fn composition_start_update_commit_and_undo() {
        let mut editor = editor();
        editor.set_selection(Selection::caret(Position::new(0, 5)));

        editor.start_composition(editor.selection()).unwrap();
        let caret = editor.set_composition_text(" there", Some(3)).unwrap();
        assert_eq!(caret, Selection::caret(Position::new(0, 8)));
        assert!(editor.is_composing());
        assert_eq!(editor.document().plain_text(), "Hello world");

        let preview = editor.composed_document().unwrap().unwrap();
        assert_eq!(preview.plain_text(), "Hello there world");

        let caret = editor.commit_composition().unwrap();
        assert!(!editor.is_composing());
        assert_eq!(editor.document().plain_text(), "Hello there world");
        assert_eq!(caret, Selection::caret(Position::new(0, 11)));

        editor.undo().unwrap();
        assert_eq!(editor.document().plain_text(), "Hello world");
    }

    #[test]
    fn composition_cancel_keeps_document() {
        let mut editor = editor();
        let original = Selection::new(Position::new(0, 2), Position::new(0, 7));
        editor.start_composition(original).unwrap();
        editor.set_composition_text("xyz", None).unwrap();

        let restored = editor.cancel_composition().unwrap();
        assert_eq!(restored, original);
        assert_eq!(editor.document().plain_text(), "Hello world");
        assert!(!editor.is_composing());
    }

    #[test]
    fn composition_state_errors() {
        let mut editor = editor();

        assert!(matches!(
            editor.set_composition_text("x", None),
            Err(Error::NoActiveComposition)
        ));
        assert!(matches!(
            editor.commit_composition(),
            Err(Error::NoActiveComposition)
        ));
        assert!(matches!(
            editor.cancel_composition(),
            Err(Error::NoActiveComposition)
        ));

        editor
            .start_composition(Selection::caret(Position::START))
            .unwrap();
        assert!(matches!(
            editor.start_composition(Selection::caret(Position::START)),
            Err(Error::CompositionInProgress)
        ));
    }

    #[test]
    fn composition_is_not_in_document_outputs() {
        let mut editor = editor();
        editor
            .start_composition(Selection::caret(Position::new(0, 5)))
            .unwrap();
        editor.set_composition_text("XYZ", None).unwrap();

        assert_eq!(editor.document().plain_text(), "Hello world");
        assert!(!to_html(editor.document()).unwrap().contains("XYZ"));
    }

    #[test]
    fn paragraph_editing_and_formatting_through_keyboard() {
        let mut editor = editor();
        editor.set_selection(Selection::caret(Position::new(0, 5)));
        editor.insert_paragraph_break().unwrap();
        assert_eq!(editor.document().block_count(), 2);

        editor
            .format_paragraph(ParagraphFormatChange::List(Some(ListFormat::bulleted(0))))
            .unwrap();
        assert!(
            editor
                .document()
                .paragraph(1)
                .unwrap()
                .format()
                .list
                .is_some()
        );
    }
}
