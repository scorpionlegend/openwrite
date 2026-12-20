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
    /// a paragraph; [`Document::validate`](crate::Document::validate) rejects
    /// empty runs.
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

    /// The previous UTF-8 character boundary before `offset`.
    #[must_use]
    pub fn previous_char_boundary(&self, offset: usize) -> usize {
        let mut index = offset.min(self.text_len_bytes()).saturating_sub(1);
        while index > 0 && !self.is_char_boundary(index) {
            index -= 1;
        }
        index
    }

    /// The next UTF-8 character boundary after `offset`.
    #[must_use]
    pub fn next_char_boundary(&self, offset: usize) -> usize {
        let len = self.text_len_bytes();
        let mut index = offset.min(len).saturating_add(1).min(len);
        while index < len && !self.is_char_boundary(index) {
            index += 1;
        }
        index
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

    /// Inserts text at a byte offset, splitting a run when the offset falls
    /// inside it. Returns the offset just after the inserted text.
    ///
    /// Adjacent runs with equal formatting are merged afterwards.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDocument`] when the offset is out of range or
    /// not a UTF-8 character boundary, when the text contains NUL, or when the
    /// formatting is invalid.
    pub fn insert_text(
        &mut self,
        offset: usize,
        text: &str,
        format: CharacterFormat,
    ) -> Result<usize> {
        let len = self.text_len_bytes();
        if offset > len || !self.is_char_boundary(offset) {
            return Err(Error::InvalidDocument(format!(
                "offset {offset} is not a character boundary in paragraph of {len} bytes"
            )));
        }
        if text.is_empty() {
            return Ok(offset);
        }
        if text.contains('\0') {
            return Err(Error::InvalidDocument("text must not contain NUL".into()));
        }
        format.validate()?;

        if offset == len {
            self.push_text(text, format)?;
            return Ok(offset + text.len());
        }

        let mut consumed = 0usize;
        for index in 0..self.content.len() {
            let Inline::Text(run) = &self.content[index];
            let run_end = consumed + run.text.len();
            if offset < run_end {
                let local = offset - consumed;
                if local == 0 {
                    self.content
                        .insert(index, Inline::Text(TextRun::new(text, format)));
                } else {
                    let Inline::Text(mut run) = self.content.remove(index);
                    let right_text = run.text.split_off(local);
                    let right_format = run.format.clone();
                    self.content.insert(index, Inline::Text(run));
                    self.content
                        .insert(index + 1, Inline::Text(TextRun::new(text, format)));
                    self.content.insert(
                        index + 2,
                        Inline::Text(TextRun::new(right_text, right_format)),
                    );
                }
                self.normalize();
                return Ok(offset + text.len());
            }
            consumed = run_end;
        }

        // Unreachable for a valid offset below the text length, but behave
        // like an append rather than panicking.
        self.push_text(text, format)?;
        Ok(offset + text.len())
    }

    /// Deletes the text between two byte offsets.
    ///
    /// The range may span multiple runs. Empty runs produced by the deletion
    /// are removed and adjacent runs with equal formatting are merged.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDocument`] when the range is reversed or out of
    /// bounds, or when either offset is not a UTF-8 character boundary.
    pub fn delete_range(&mut self, start: usize, end: usize) -> Result<()> {
        let len = self.text_len_bytes();
        if start > end || end > len || !self.is_char_boundary(start) || !self.is_char_boundary(end)
        {
            return Err(Error::InvalidDocument(format!(
                "invalid deletion range {start}..{end} for paragraph of {len} bytes"
            )));
        }
        if start == end {
            return Ok(());
        }

        let content = std::mem::take(&mut self.content);
        let mut result = Vec::with_capacity(content.len());
        let mut position = 0usize;

        for inline in content {
            let Inline::Text(run) = inline;
            let run_start = position;
            let run_end = position + run.text.len();
            position = run_end;

            if run_end <= start || run_start >= end {
                result.push(Inline::Text(run));
                continue;
            }
            if run_start < start {
                result.push(Inline::Text(TextRun::new(
                    &run.text[..start - run_start],
                    run.format.clone(),
                )));
            }
            if run_end > end {
                result.push(Inline::Text(TextRun::new(
                    &run.text[end - run_start..],
                    run.format,
                )));
            }
        }

        self.content = result;
        self.normalize();
        Ok(())
    }

    /// Splits the paragraph at a byte offset, returning the tail as a new
    /// paragraph with the same paragraph formatting.
    ///
    /// The original paragraph keeps the text before the offset.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDocument`] when the offset is out of range or
    /// not a UTF-8 character boundary.
    pub fn split_at(&mut self, offset: usize) -> Result<Paragraph> {
        let len = self.text_len_bytes();
        if offset > len || !self.is_char_boundary(offset) {
            return Err(Error::InvalidDocument(format!(
                "offset {offset} is not a character boundary in paragraph of {len} bytes"
            )));
        }

        let mut tail = Paragraph::with_format(self.format.clone());
        if offset == len {
            return Ok(tail);
        }

        let content = std::mem::take(&mut self.content);
        let mut head = Vec::with_capacity(content.len());
        let mut position = 0usize;

        for inline in content {
            let Inline::Text(run) = inline;
            let run_start = position;
            let run_end = position + run.text.len();
            position = run_end;

            if run_end <= offset {
                head.push(Inline::Text(run));
            } else if run_start >= offset {
                tail.content.push(Inline::Text(run));
            } else {
                let mut left = run;
                let right_text = left.text.split_off(offset - run_start);
                let right_format = left.format.clone();
                head.push(Inline::Text(left));
                tail.content
                    .push(Inline::Text(TextRun::new(right_text, right_format)));
            }
        }

        self.content = head;
        self.normalize();
        tail.normalize();
        Ok(tail)
    }

    /// Appends another paragraph's inline content, keeping this paragraph's
    /// formatting. Adjacent runs with equal formatting are merged.
    pub fn merge(&mut self, other: Paragraph) {
        self.content.extend(other.content);
        self.normalize();
    }

    /// Prepends another paragraph's inline content, keeping this paragraph's
    /// formatting. Adjacent runs with equal formatting are merged.
    pub fn prepend(&mut self, other: Paragraph) {
        let mut content = other.content;
        content.append(&mut self.content);
        self.content = content;
        self.normalize();
    }

    /// Extracts the text between two byte offsets as a new paragraph with the
    /// same paragraph formatting.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDocument`] when the range is reversed or out of
    /// bounds, or when either offset is not a UTF-8 character boundary.
    pub fn slice(&self, start: usize, end: usize) -> Result<Paragraph> {
        let len = self.text_len_bytes();
        if start > end || end > len || !self.is_char_boundary(start) || !self.is_char_boundary(end)
        {
            return Err(Error::InvalidDocument(format!(
                "invalid slice {start}..{end} for paragraph of {len} bytes"
            )));
        }

        let mut slice = self.clone();
        slice.delete_range(end, len)?;
        slice.delete_range(0, start)?;
        Ok(slice)
    }

    /// Updates character formatting between two byte offsets.
    ///
    /// Runs are split at the range boundaries, `update` is applied to every
    /// run inside the range, and adjacent runs with equal formatting are
    /// merged afterwards. If `update` produces an invalid format, the
    /// paragraph is left unchanged.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDocument`] when the range is reversed or out of
    /// bounds, when either offset is not a UTF-8 character boundary, or when
    /// the resulting formatting is invalid.
    pub fn update_format(
        &mut self,
        start: usize,
        end: usize,
        update: impl Fn(&mut CharacterFormat),
    ) -> Result<()> {
        let len = self.text_len_bytes();
        if start > end || end > len || !self.is_char_boundary(start) || !self.is_char_boundary(end)
        {
            return Err(Error::InvalidDocument(format!(
                "invalid formatting range {start}..{end} for paragraph of {len} bytes"
            )));
        }
        if start == end {
            return Ok(());
        }

        let mut updated = self.clone();
        let tail = updated.split_at(end)?;
        let mut middle = updated.split_at(start)?;

        for inline in &mut middle.content {
            let Inline::Text(run) = inline;
            update(&mut run.format);
        }
        for inline in &middle.content {
            let Inline::Text(run) = inline;
            run.format.validate()?;
        }

        updated.merge(middle);
        updated.merge(tail);
        *self = updated;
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
    use crate::formatting::{Color, TextAlignment};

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

    #[test]
    fn insert_text_splits_a_run() {
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text("Hello world", CharacterFormat::default())
            .unwrap();

        let offset = paragraph
            .insert_text(5, " there", CharacterFormat::default().with_bold(true))
            .unwrap();

        assert_eq!(offset, 11);
        assert_eq!(paragraph.text(), "Hello there world");
        assert_eq!(paragraph.content().len(), 3);
    }

    #[test]
    fn insert_text_merges_equal_neighbors() {
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text("Hello world", CharacterFormat::default())
            .unwrap();

        paragraph
            .insert_text(5, "X", CharacterFormat::default())
            .unwrap();

        assert_eq!(paragraph.text(), "HelloX world");
        assert_eq!(paragraph.content().len(), 1);
    }

    #[test]
    fn insert_text_rejects_mid_character_offsets() {
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text("aé", CharacterFormat::default())
            .unwrap();

        assert!(
            paragraph
                .insert_text(2, "x", CharacterFormat::default())
                .is_err()
        );
        assert_eq!(
            paragraph
                .insert_text(3, "x", CharacterFormat::default())
                .unwrap(),
            4
        );
    }

    #[test]
    fn delete_range_spans_runs() {
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text("abc", CharacterFormat::default())
            .unwrap();
        paragraph
            .push_text("def", CharacterFormat::default().with_bold(true))
            .unwrap();

        paragraph.delete_range(2, 4).unwrap();

        assert_eq!(paragraph.text(), "abef");
        assert_eq!(paragraph.content().len(), 2);
    }

    #[test]
    fn delete_range_handles_multibyte_text() {
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text("aéb", CharacterFormat::default())
            .unwrap();

        assert!(paragraph.delete_range(1, 2).is_err());
        paragraph.delete_range(1, 3).unwrap();
        assert_eq!(paragraph.text(), "ab");
    }

    #[test]
    fn delete_range_rejects_reversed_range() {
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text("abc", CharacterFormat::default())
            .unwrap();
        assert!(paragraph.delete_range(2, 1).is_err());
    }

    #[test]
    fn split_at_preserves_formatting() {
        let mut paragraph = Paragraph::with_format(
            ParagraphFormat::default().with_alignment(TextAlignment::Center),
        );
        paragraph
            .push_text("abc", CharacterFormat::default())
            .unwrap();
        paragraph
            .push_text("def", CharacterFormat::default().with_bold(true))
            .unwrap();

        let tail = paragraph.split_at(4).unwrap();

        assert_eq!(paragraph.text(), "abcd");
        assert_eq!(tail.text(), "ef");
        assert_eq!(tail.format().alignment, TextAlignment::Center);
        assert_eq!(tail.content().len(), 1);
    }

    #[test]
    fn merge_keeps_receiver_format_and_joins_runs() {
        let mut first = Paragraph::new();
        first.push_text("foo", CharacterFormat::default()).unwrap();

        let mut second = Paragraph::new();
        second.push_text("bar", CharacterFormat::default()).unwrap();
        second
            .push_text("!", CharacterFormat::default().with_bold(true))
            .unwrap();

        first.merge(second);

        assert_eq!(first.text(), "foobar!");
        assert_eq!(first.content().len(), 2);
    }

    #[test]
    fn prepend_keeps_receiver_format_and_joins_runs() {
        let mut first = Paragraph::new();
        first
            .push_text("world", CharacterFormat::default())
            .unwrap();

        let mut second = Paragraph::new();
        second
            .push_text("hello ", CharacterFormat::default())
            .unwrap();

        first.prepend(second);

        assert_eq!(first.text(), "hello world");
        assert_eq!(first.content().len(), 1);
    }

    #[test]
    fn slice_extracts_text_and_keeps_formatting() {
        let mut paragraph = Paragraph::with_format(
            ParagraphFormat::default().with_alignment(TextAlignment::Center),
        );
        paragraph
            .push_text("abc", CharacterFormat::default())
            .unwrap();
        paragraph
            .push_text("def", CharacterFormat::default().with_bold(true))
            .unwrap();

        let slice = paragraph.slice(2, 5).unwrap();

        assert_eq!(slice.text(), "cde");
        assert_eq!(slice.format().alignment, TextAlignment::Center);
        assert_eq!(slice.content().len(), 2);
        assert_eq!(paragraph.text(), "abcdef");
    }

    #[test]
    fn slice_rejects_invalid_range() {
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text("aé", CharacterFormat::default())
            .unwrap();

        assert!(paragraph.slice(2, 3).is_err());
        assert!(paragraph.slice(3, 1).is_err());
        assert!(paragraph.slice(0, 99).is_err());
    }

    #[test]
    fn char_boundaries_step_over_multibyte_text() {
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text("aé", CharacterFormat::default())
            .unwrap();

        assert_eq!(paragraph.previous_char_boundary(3), 1);
        assert_eq!(paragraph.previous_char_boundary(1), 0);
        assert_eq!(paragraph.previous_char_boundary(0), 0);
        assert_eq!(paragraph.next_char_boundary(0), 1);
        assert_eq!(paragraph.next_char_boundary(1), 3);
        assert_eq!(paragraph.next_char_boundary(3), 3);
    }

    #[test]
    fn update_format_applies_only_to_range() {
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text("abcdef", CharacterFormat::default())
            .unwrap();

        paragraph
            .update_format(2, 4, |format| format.bold = true)
            .unwrap();

        let runs: Vec<_> = paragraph
            .content()
            .iter()
            .map(|inline| inline.as_text().unwrap())
            .collect();
        assert_eq!(runs.len(), 3);
        assert_eq!(runs[0].text(), "ab");
        assert_eq!(runs[1].text(), "cd");
        assert!(runs[1].format().bold);
        assert_eq!(runs[2].text(), "ef");
        assert_eq!(paragraph.text(), "abcdef");
    }

    #[test]
    fn update_format_rejects_invalid_result() {
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text("abc", CharacterFormat::default())
            .unwrap();
        let before = paragraph.clone();

        assert!(
            paragraph
                .update_format(0, 3, |format| format.font_size_pt = Some(f32::NAN))
                .is_err()
        );
        assert_eq!(paragraph, before);
    }

    #[test]
    fn update_format_rejects_invalid_range() {
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text("aé", CharacterFormat::default())
            .unwrap();

        assert!(paragraph.update_format(2, 3, |_| {}).is_err());
        assert!(paragraph.update_format(3, 1, |_| {}).is_err());
        assert!(paragraph.update_format(0, 99, |_| {}).is_err());
    }
}
