//! Configurable limits used when validating documents and serialized input.

/// Size and complexity limits applied to documents.
///
/// The defaults are generous for ordinary rich-text documents but bounded so
/// untrusted input cannot allocate without limit. Applications that accept
/// documents from the network or from users should use
/// [`Document::validate_with`](crate::Document::validate_with) and
/// [`from_json_with_limits`](crate::serialization::json::from_json_with_limits)
/// with limits appropriate for their use case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Maximum number of top-level blocks in a document.
    pub max_blocks: usize,
    /// Maximum number of inline runs in a single paragraph.
    pub max_runs_per_paragraph: usize,
    /// Maximum total number of UTF-8 bytes of text across the document.
    pub max_total_text_bytes: usize,
    /// Maximum size of a single metadata string, in UTF-8 bytes.
    pub max_metadata_bytes: usize,
    /// Maximum size of serialized JSON input or output, in bytes.
    pub max_serialized_bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_blocks: 100_000,
            max_runs_per_paragraph: 100_000,
            max_total_text_bytes: 64 * 1024 * 1024,
            max_metadata_bytes: 64 * 1024,
            max_serialized_bytes: 256 * 1024 * 1024,
        }
    }
}
