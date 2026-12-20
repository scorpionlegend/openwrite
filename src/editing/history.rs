//! Undo and redo with transactions.
//!
//! A [`History`] groups edits into transactions. Each committed transaction
//! records the document and selection before and after the edit, so undo and
//! redo restore both exactly.
//!
//! ```
//! use openwrite::{
//!     CharacterFormat, Document, History, Position, Selection,
//! };
//!
//! # fn main() -> openwrite::Result<()> {
//! let mut document = Document::new();
//! let mut history = History::new();
//! let selection = Selection::caret(Position::START);
//!
//! history.transact(&mut document, selection, |document| {
//!     let caret = document.insert_text(
//!         Position::START,
//!         "hello",
//!         CharacterFormat::default(),
//!     )?;
//!     Ok(((), Selection::caret(caret)))
//! })?;
//!
//! assert_eq!(document.plain_text(), "hello");
//! history.undo(&mut document)?;
//! assert_eq!(document.plain_text(), "");
//! history.redo(&mut document)?;
//! assert_eq!(document.plain_text(), "hello");
//! # Ok(())
//! # }
//! ```

use crate::document::Document;
use crate::editing::{KeyboardCommand, KeyboardResult, Selection};
use crate::errors::{Error, Result};

/// Default maximum number of undoable transactions retained.
pub const DEFAULT_HISTORY_LIMIT: usize = 100;

#[derive(Debug, Clone)]
struct Snapshot {
    document: Document,
    selection: Selection,
}

#[derive(Debug)]
struct PendingTransaction {
    before: Snapshot,
}

#[derive(Debug)]
struct Transaction {
    before: Snapshot,
    after: Snapshot,
}

/// An undo/redo stack for document edits.
///
/// Transactions store document snapshots, so memory use grows with document
/// size and history depth. Use [`History::with_limit`] to bound it.
#[derive(Debug)]
pub struct History {
    undo: Vec<Transaction>,
    redo: Vec<Transaction>,
    pending: Option<PendingTransaction>,
    limit: usize,
}

impl Default for History {
    fn default() -> Self {
        Self::new()
    }
}

impl History {
    /// Creates an empty history with [`DEFAULT_HISTORY_LIMIT`].
    #[must_use]
    pub fn new() -> Self {
        Self::with_limit(DEFAULT_HISTORY_LIMIT)
    }

    /// Creates an empty history retaining at most `limit` transactions.
    ///
    /// A limit of `0` disables undo and redo while still allowing transactions
    /// to run.
    #[must_use]
    pub fn with_limit(limit: usize) -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            pending: None,
            limit,
        }
    }

    /// The configured transaction limit.
    #[must_use]
    pub fn limit(&self) -> usize {
        self.limit
    }

    /// Number of transactions available to undo.
    #[must_use]
    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }

    /// Number of transactions available to redo.
    #[must_use]
    pub fn redo_len(&self) -> usize {
        self.redo.len()
    }

    /// Whether a transaction is currently open.
    #[must_use]
    pub fn is_in_transaction(&self) -> bool {
        self.pending.is_some()
    }

    /// Whether an undo is available.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        self.pending.is_none() && !self.undo.is_empty()
    }

    /// Whether a redo is available.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        self.pending.is_none() && !self.redo.is_empty()
    }

    /// Starts a transaction, capturing the current document and selection.
    ///
    /// # Errors
    ///
    /// Returns [`Error::TransactionInProgress`] when a transaction is already
    /// open.
    pub fn begin(&mut self, document: &Document, selection: Selection) -> Result<()> {
        if self.pending.is_some() {
            return Err(Error::TransactionInProgress);
        }
        self.pending = Some(PendingTransaction {
            before: Snapshot {
                document: document.clone(),
                selection,
            },
        });
        Ok(())
    }

    /// Commits the open transaction with the final document and selection.
    ///
    /// A transaction that did not change the document is discarded. Committing
    /// clears the redo stack.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NoActiveTransaction`] when no transaction is open.
    pub fn commit(&mut self, document: &Document, selection: Selection) -> Result<()> {
        let pending = self.pending.take().ok_or(Error::NoActiveTransaction)?;

        if pending.before.document == *document {
            return Ok(());
        }
        if self.limit == 0 {
            self.redo.clear();
            return Ok(());
        }

        self.undo.push(Transaction {
            before: pending.before,
            after: Snapshot {
                document: document.clone(),
                selection,
            },
        });
        self.redo.clear();

        if self.undo.len() > self.limit {
            let excess = self.undo.len() - self.limit;
            self.undo.drain(0..excess);
        }

        Ok(())
    }

    /// Discards the open transaction without rolling back the document.
    ///
    /// Use [`History::transact`] for automatic rollback on failure.
    pub fn abort(&mut self) {
        self.pending = None;
    }

    /// Runs `edit` as one transaction.
    ///
    /// If `edit` returns an error, the document is restored to its state before
    /// the transaction and the error is returned.
    ///
    /// # Errors
    ///
    /// Returns [`Error::TransactionInProgress`] when a transaction is already
    /// open, or the error returned by `edit`.
    pub fn transact<T>(
        &mut self,
        document: &mut Document,
        selection: Selection,
        edit: impl FnOnce(&mut Document) -> Result<(T, Selection)>,
    ) -> Result<T> {
        self.begin(document, selection)?;

        match edit(document) {
            Ok((value, new_selection)) => {
                self.commit(document, new_selection)?;
                Ok(value)
            }
            Err(error) => {
                if let Some(pending) = self.pending.take() {
                    *document = pending.before.document;
                }
                Err(error)
            }
        }
    }

    /// Applies a keyboard command as a single undoable transaction.
    ///
    /// # Errors
    ///
    /// Returns an error when the command fails or the history is busy.
    pub fn apply_keyboard(
        &mut self,
        document: &mut Document,
        selection: Selection,
        command: KeyboardCommand,
    ) -> Result<KeyboardResult> {
        self.transact(document, selection, |document| {
            let result = document.apply_keyboard(selection, command)?;
            let new_selection = result.selection();
            Ok((result, new_selection))
        })
    }

    /// Undoes the most recent transaction.
    ///
    /// Returns the restored selection, or `None` when there is nothing to undo.
    ///
    /// # Errors
    ///
    /// Returns [`Error::TransactionInProgress`] while a transaction is open.
    pub fn undo(&mut self, document: &mut Document) -> Result<Option<Selection>> {
        if self.pending.is_some() {
            return Err(Error::TransactionInProgress);
        }

        let Some(transaction) = self.undo.pop() else {
            return Ok(None);
        };

        *document = transaction.before.document.clone();
        let selection = transaction.before.selection;
        self.redo.push(transaction);
        Ok(Some(selection))
    }

    /// Redoes the most recently undone transaction.
    ///
    /// Returns the restored selection, or `None` when there is nothing to redo.
    ///
    /// # Errors
    ///
    /// Returns [`Error::TransactionInProgress`] while a transaction is open.
    pub fn redo(&mut self, document: &mut Document) -> Result<Option<Selection>> {
        if self.pending.is_some() {
            return Err(Error::TransactionInProgress);
        }

        let Some(transaction) = self.redo.pop() else {
            return Ok(None);
        };

        *document = transaction.after.document.clone();
        let selection = transaction.after.selection;
        self.undo.push(transaction);
        Ok(Some(selection))
    }

    /// Clears undo, redo and any open transaction.
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.pending = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CharacterFormat, Position};

    fn insert(document: &mut Document, offset: usize, text: &str) -> Selection {
        let caret = document
            .insert_text(Position::new(0, offset), text, CharacterFormat::default())
            .unwrap();
        Selection::caret(caret)
    }

    #[test]
    fn undo_and_redo_restore_document_and_selection() {
        let mut document = Document::new();
        let mut history = History::new();

        history
            .begin(&document, Selection::caret(Position::START))
            .unwrap();
        let after = insert(&mut document, 0, "hi");
        history.commit(&document, after).unwrap();

        assert_eq!(document.plain_text(), "hi");

        let restored = history.undo(&mut document).unwrap().unwrap();
        assert_eq!(document.plain_text(), "");
        assert_eq!(restored, Selection::caret(Position::START));

        let restored = history.redo(&mut document).unwrap().unwrap();
        assert_eq!(document.plain_text(), "hi");
        assert_eq!(restored, after);
    }

    #[test]
    fn noop_commit_is_discarded() {
        let document = Document::new();
        let mut history = History::new();
        let selection = Selection::caret(Position::START);

        history.begin(&document, selection).unwrap();
        history.commit(&document, selection).unwrap();

        assert!(!history.can_undo());
        assert!(!history.can_redo());
    }

    #[test]
    fn new_edit_clears_redo() {
        let mut document = Document::new();
        let mut history = History::new();

        history
            .begin(&document, Selection::caret(Position::START))
            .unwrap();
        let after = insert(&mut document, 0, "a");
        history.commit(&document, after).unwrap();

        history.undo(&mut document).unwrap();
        assert!(history.can_redo());

        history
            .begin(&document, Selection::caret(Position::START))
            .unwrap();
        let after = insert(&mut document, 0, "b");
        history.commit(&document, after).unwrap();

        assert!(!history.can_redo());
    }

    #[test]
    fn limit_drops_oldest_transactions() {
        let mut document = Document::new();
        let mut history = History::with_limit(2);

        let mut offset = 0;
        for text in ["a", "b", "c"] {
            let selection = Selection::caret(Position::new(0, offset));
            history.begin(&document, selection).unwrap();
            let after = insert(&mut document, offset, text);
            history.commit(&document, after).unwrap();
            offset += text.len();
        }

        assert_eq!(history.undo_len(), 2);
        assert_eq!(document.plain_text(), "abc");

        history.undo(&mut document).unwrap();
        history.undo(&mut document).unwrap();
        assert!(history.undo(&mut document).unwrap().is_none());
        assert_eq!(document.plain_text(), "a");
    }

    #[test]
    fn nested_begin_is_rejected() {
        let document = Document::new();
        let mut history = History::new();
        let selection = Selection::caret(Position::START);

        history.begin(&document, selection).unwrap();
        assert!(matches!(
            history.begin(&document, selection),
            Err(Error::TransactionInProgress)
        ));
    }

    #[test]
    fn commit_without_begin_is_rejected() {
        let document = Document::new();
        let mut history = History::new();
        assert!(matches!(
            history.commit(&document, Selection::caret(Position::START)),
            Err(Error::NoActiveTransaction)
        ));
    }

    #[test]
    fn undo_during_transaction_is_rejected() {
        let mut document = Document::new();
        let mut history = History::new();

        history
            .begin(&document, Selection::caret(Position::START))
            .unwrap();
        assert!(matches!(
            history.undo(&mut document),
            Err(Error::TransactionInProgress)
        ));
        assert!(matches!(
            history.redo(&mut document),
            Err(Error::TransactionInProgress)
        ));
    }

    #[test]
    fn transact_commits_on_success() {
        let mut document = Document::new();
        let mut history = History::new();

        let caret = history
            .transact(
                &mut document,
                Selection::caret(Position::START),
                |document| {
                    let caret =
                        document.insert_text(Position::START, "x", CharacterFormat::default())?;
                    Ok((caret, Selection::caret(caret)))
                },
            )
            .unwrap();

        assert_eq!(caret, Position::new(0, 1));
        assert_eq!(document.plain_text(), "x");
        assert!(history.can_undo());
    }

    #[test]
    fn transact_rolls_back_on_error() {
        let mut document = Document::new();
        let mut history = History::new();

        let result: Result<()> = history.transact(
            &mut document,
            Selection::caret(Position::START),
            |document| {
                document.insert_text(Position::START, "x", CharacterFormat::default())?;
                Err(Error::InvalidDocument("boom".into()))
            },
        );

        assert!(result.is_err());
        assert_eq!(document.plain_text(), "");
        assert!(!history.can_undo());
        assert!(!history.is_in_transaction());
    }

    #[test]
    fn keyboard_commands_are_undoable() {
        let mut document = Document::new();
        let mut history = History::new();
        let selection = Selection::caret(Position::START);

        let result = history
            .apply_keyboard(
                &mut document,
                selection,
                KeyboardCommand::InsertText {
                    text: "hi".into(),
                    format: CharacterFormat::default(),
                },
            )
            .unwrap();

        assert_eq!(document.plain_text(), "hi");
        assert_eq!(result.selection(), Selection::caret(Position::new(0, 2)));

        history.undo(&mut document).unwrap();
        assert_eq!(document.plain_text(), "");

        history.redo(&mut document).unwrap();
        assert_eq!(document.plain_text(), "hi");
    }

    #[test]
    fn zero_limit_runs_transactions_without_history() {
        let mut document = Document::new();
        let mut history = History::with_limit(0);

        history
            .begin(&document, Selection::caret(Position::START))
            .unwrap();
        let after = insert(&mut document, 0, "x");
        history.commit(&document, after).unwrap();

        assert!(!history.can_undo());
        assert_eq!(document.plain_text(), "x");
    }

    #[test]
    fn clear_resets_everything() {
        let mut document = Document::new();
        let mut history = History::new();

        history
            .begin(&document, Selection::caret(Position::START))
            .unwrap();
        let after = insert(&mut document, 0, "x");
        history.commit(&document, after).unwrap();
        history.undo(&mut document).unwrap();

        history.clear();

        assert!(!history.can_undo());
        assert!(!history.can_redo());
        assert!(!history.is_in_transaction());
    }

    #[test]
    fn undo_returns_none_when_empty() {
        let mut document = Document::new();
        let mut history = History::new();
        assert!(history.undo(&mut document).unwrap().is_none());
        assert!(history.redo(&mut document).unwrap().is_none());
    }
}
