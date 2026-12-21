//! Error types shared across the engine.

use thiserror::Error;

/// Result type used throughout OpenWrite.
pub type Result<T> = std::result::Result<T, Error>;

/// Errors produced by OpenWrite operations.
///
/// The enum is non-exhaustive so later subsystems (editing, HTML import,
/// rendering) can add variants without breaking downstream matches.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum Error {
    /// The document is structurally invalid or contains invalid formatting.
    #[error("invalid document: {0}")]
    InvalidDocument(String),

    /// The document exceeds a configured size or complexity limit.
    #[error("document exceeds limit: {0}")]
    LimitExceeded(String),

    /// The serialized input declares an unsupported format marker.
    #[error("unsupported document format: {0}")]
    UnsupportedFormat(String),

    /// The serialized input uses an unsupported format version.
    #[error("unsupported document version: {0}")]
    UnsupportedVersion(u32),

    /// An index was outside the valid range.
    #[error("index {index} is out of bounds for length {len}")]
    IndexOutOfBounds {
        /// The requested index.
        index: usize,
        /// The length of the collection that was indexed.
        len: usize,
    },

    /// The block at the given index is not a paragraph.
    #[error("block at index {0} is not a paragraph")]
    NotAParagraph(usize),

    /// The block at the given index is not media.
    #[error("block at index {0} is not media")]
    NotMedia(usize),

    /// A position does not address a valid location in the document.
    #[error("position ({block}, {offset}) is not valid in the document")]
    InvalidPosition {
        /// Block index of the position.
        block: usize,
        /// UTF-8 byte offset of the position.
        offset: usize,
    },

    /// A transaction is already open in the history.
    #[error("a transaction is already in progress")]
    TransactionInProgress,

    /// No transaction is open in the history.
    #[error("no transaction is in progress")]
    NoActiveTransaction,

    /// No IME composition is active.
    #[error("no composition is in progress")]
    NoActiveComposition,

    /// An IME composition is already active.
    #[error("a composition is already in progress")]
    CompositionInProgress,

    /// JSON (de)serialization failed.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    /// An I/O operation failed.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}
