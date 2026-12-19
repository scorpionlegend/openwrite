//! Paragraphs, inline content and text runs.

use serde::{Deserialize, Serialize};

use crate::document::Limits;
use crate::errors::{Error, Result};
use crate::formatting::{CharacterFormat, ParagraphFormat};

/// A contiguous piece of text sharing one [`CharacterFormat`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextRun {
    text: String,
    format: CharacterFormat,
}

impl TextRun {
    /// Creates a text run. The text may be empty until the run is inserted into
    /// a paragraph; [`Paragraph::validate`] rejects empty runs.
    #[must_use]
    pub fn new(text: impl Into<String>, format: CharacterFormat) -> Self {
        Self {
            text: text.into(),
            format,
        }
    }

    /// The run's text.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The run's character formatting.
    #[must_use]
    pub fn format(&self) -> &CharacterFormat {
        &self.format
    }

    /// Mutable access to the run's character formatting.
    pub fn format_mut(&mut self) -> &mut CharacterFormat {
        &mut self.format
    }
}

/// Inline content inside a paragraph.
///
/// The enum is non-exhaustive; hyperlinks, inline images and other inline
/// objects are planned for later phases.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
#[non_exhaustive]
pub enum Inline {
    /// A formatted text run.
    Text(TextRun),
}

impl Inline {
    /// Returns the text run, if this inline is text.
    #[must_use]
    pub fn as_text(&self) -> Option<&TextRun> {
        match self {
            Self::Text(run) => Some(run),
        }
    }

    /// Returns the text run mutably, if this inline is text.
    pub fn as_text_mut(&mut self) -> Option<&mut TextRun> {
        match self {
            Self::Text(run) => Some(run),
        }
    }
}

/// A block of inline content sharing paragraph-level formatting.
///
/// Adjacent text runs with identical formatting are merged by
/// [`Paragraph::push_text`] and [`Paragraph::normalize`], so a paragraph's run
/// list is a compact representation of arbitrary formatting ranges.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Paragraph {
    #[serde(default)]
    format: ParagraphFormat,
    #[serde(default)]
    content: Vec<Inline>,
}

impl Paragraph {
    /// Creates an empty paragraph with default formatting.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates an empty paragraph with the given formatting.
    #[must_use]
    pub fn with_format(format: ParagraphFormat) -> Self {
        Self {
            format,
            content: Vec::new(),
        }
    }

    /// The paragraph's formatting.
    #[must_use]
    pub fn format(&self) -> &ParagraphFormat {
        &self.format
    }

    /// Mutable access to the paragraph's formatting.
    pub fn format_mut(&mut self) -> &mut ParagraphFormat {
        &mut self.format
    }

    /// Replaces the paragraph's formatting.
    pub fn set_format(&mut self, format: ParagraphFormat) {
        self.format = format;
    }

    /// The paragraph's inline content.
    #[must_use]
    pub fn content(&self) -> &[Inline] {
        &self.content
    }

    /// Whether the paragraph has no inline content.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.content.is_empty()
    }

    /// Concatenates the text of all inline content.
    #[must_use]
    pub fn text(&self) -> String {
        let mut text = String::new();
        for inline in &self.content {
            match inline {
                Inline::Text(run) => text.push_str(&run.text),
            }
        }
        text
    }

    /// Total number of UTF-8 bytes in the paragraph's text.
    #[must_use]
    pub fn text_len_bytes(&self) -> usize {
        self.content
            .iter()
            .filter_map(Inline::as_text)
            .map(|run| run.text.len())
            .sum()
    }

    /// Whether `offset` is a valid UTF-8 byte boundary in the paragraph text.
    ///
    /// The start and end of the text are boundaries. Offsets inside a
    /// multi-byte character are not.
    #[must_use]
    pub fn is_char_boundary(&self, offset: usize) -> bool {
        let mut remaining = offset;
        for run in self.content.iter().filter_map(Inline::as_text) {
            if remaining <= run.text.len() {
                return run.text.is_char_boundary(remaining);
            }
            remaining -= run.text.len();
        }
        remaining == 0
    }

    /// Clamps a byte offset to the paragraph text, rounding down to the
    /// nearest UTF-8 character boundary.
    #[must_use]
    pub fn clamp_text_offset(&self, offset: usize) -> usize {
        let mut remaining = offset;
        let mut consumed = 0usize;
        for run in self.content.iter().filter_map(Inline::as_text) {
            if remaining <= run.text.len() {
                return consumed + floor_char_boundary(&run.text, remaining);
            }
            remaining -= run.text.len();
            consumed += run.text.len();
        }
        consumed
    }

    /// Appends text with the given formatting.
    ///
    /// If the last run has identical formatting, the text is appended to it
    /// instead of creating a new run. Empty text is a no-op.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDocument`] when the text contains a NUL
    /// character or the formatting is invalid.
    pub fn push_text(&mut self, text: &str, format: CharacterFormat) -> Result<()> {
        if text.is_empty() {
            return Ok(());
        }
        if text.contains('\0') {
            return Err(Error::InvalidDocument("text must not contain NUL".into()));
        }
        format.validate()?;

        if let Some(Inline::Text(last)) = self.content.last_mut() {
            if last.format == format {
                last.text.push_str(text);
                return Ok(());
            }
        }

        self.content.push(Inline::Text(TextRun::new(text, format)));
        Ok(())
    }

    /// Removes all inline content.
    pub fn clear(&mut self) {
        self.content.clear();
    }

    /// Merges adjacent runs with identical formatting and drops empty runs.
    pub fn normalize(&mut self) {
        let content = std::mem::take(&mut self.content);
        let mut normalized: Vec<Inline> = Vec::with_capacity(content.len());

        for inline in content {
            let Inline::Text(run) = inline;
            if run.text.is_empty() {
                continue;
            }

            match normalized.last_mut() {
                Some(Inline::Text(last)) if last.format == run.format => {
                    last.text.push_str(&run.text);
                }
                _ => normalized.push(Inline::Text(run)),
            }
        }

        self.content = normalized;
    }

    /// Validates the paragraph and returns its text length in bytes.
    pub(crate) fn validate_with(&self, index: usize, limits: &Limits) -> Result<usize> {
        if self.content.len() > limits.max_runs_per_paragraph {
            return Err(Error::LimitExceeded(format!(
                "paragraph {index} has {} runs (maximum {})",
                self.content.len(),
                limits.max_runs_per_paragraph
            )));
        }

        self.format.validate()?;

        let mut text_bytes = 0usize;
        for (run_index, inline) in self.content.iter().enumerate() {
            let Inline::Text(run) = inline;

            if run.text.is_empty() {
                return Err(Error::InvalidDocument(format!(
                    "paragraph {index}, run {run_index} is empty"
                )));
            }
            if run.text.contains('\0') {
                return Err(Error::InvalidDocument(format!(
                    "paragraph {index}, run {run_index} contains NUL"
                )));
            }
            run.format.validate()?;

            text_bytes = text_bytes
                .checked_add(run.text.len())
                .ok_or_else(|| Error::LimitExceeded("text size overflow".into()))?;
        }

        Ok(text_bytes)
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
    use crate::formatting::Color;

    #[test]
    fn push_text_merges_adjacent_runs_with_equal_format() {
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text("Hello", CharacterFormat::default())
            .unwrap();
        paragraph
            .push_text(", world", CharacterFormat::default())
            .unwrap();

        assert_eq!(paragraph.content().len(), 1);
        assert_eq!(paragraph.text(), "Hello, world");
    }

    #[test]
    fn push_text_splits_runs_when_format_changes() {
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text("plain", CharacterFormat::default())
            .unwrap();
        paragraph
            .push_text("bold", CharacterFormat::default().with_bold(true))
            .unwrap();
        paragraph
            .push_text(
                "red",
                CharacterFormat::default().with_color(Color::rgb(255, 0, 0)),
            )
            .unwrap();

        assert_eq!(paragraph.content().len(), 3);
        assert_eq!(paragraph.text(), "plainboldred");
    }

    #[test]
    fn push_text_ignores_empty_text() {
        let mut paragraph = Paragraph::new();
        paragraph.push_text("", CharacterFormat::default()).unwrap();
        assert!(paragraph.is_empty());
    }

    #[test]
    fn push_text_rejects_nul() {
        let mut paragraph = Paragraph::new();
        assert!(
            paragraph
                .push_text("a\0b", CharacterFormat::default())
                .is_err()
        );
        assert!(paragraph.is_empty());
    }

    #[test]
    fn normalize_merges_runs_and_drops_empty_ones() {
        let mut paragraph = Paragraph::new();
        paragraph
            .content
            .push(Inline::Text(TextRun::new("a", CharacterFormat::default())));
        paragraph
            .content
            .push(Inline::Text(TextRun::new("", CharacterFormat::default())));
        paragraph
            .content
            .push(Inline::Text(TextRun::new("b", CharacterFormat::default())));
        paragraph.content.push(Inline::Text(TextRun::new(
            "c",
            CharacterFormat::default().with_italic(true),
        )));

        paragraph.normalize();

        assert_eq!(paragraph.content().len(), 2);
        assert_eq!(paragraph.text(), "abc");
    }

    #[test]
    fn validate_rejects_empty_runs() {
        let mut paragraph = Paragraph::new();
        paragraph
            .content
            .push(Inline::Text(TextRun::new("", CharacterFormat::default())));

        assert!(paragraph.validate_with(0, &Limits::default()).is_err());
    }

    #[test]
    fn text_len_bytes_counts_utf8_bytes() {
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text("héllo", CharacterFormat::default())
            .unwrap();
        assert_eq!(paragraph.text_len_bytes(), 6);
    }

    #[test]
    fn char_boundaries_span_runs() {
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text("a", CharacterFormat::default())
            .unwrap();
        paragraph
            .push_text("é", CharacterFormat::default().with_bold(true))
            .unwrap();

        assert!(paragraph.is_char_boundary(0));
        assert!(paragraph.is_char_boundary(1));
        assert!(!paragraph.is_char_boundary(2));
        assert!(paragraph.is_char_boundary(3));
        assert!(!paragraph.is_char_boundary(4));
    }

    #[test]
    fn clamp_text_offset_rounds_down() {
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text("aé", CharacterFormat::default())
            .unwrap();

        assert_eq!(paragraph.clamp_text_offset(0), 0);
        assert_eq!(paragraph.clamp_text_offset(2), 1);
        assert_eq!(paragraph.clamp_text_offset(3), 3);
        assert_eq!(paragraph.clamp_text_offset(99), 3);
    }
}
