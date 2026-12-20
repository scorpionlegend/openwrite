//! Formatting operations over ranges.
//!
//! A paragraph stores formatting per text run, so a document can contain any
//! number of independent formatting ranges. These APIs expose those ranges and
//! update them without disturbing formatting outside the selection.

use crate::document::{Document, Inline};
use crate::editing::{Position, Selection, invalid_position};
use crate::errors::Result;
use crate::formatting::{CharacterFormat, Color};

/// A maximal range of text sharing one character format.
#[derive(Debug, Clone, PartialEq)]
pub struct FormatRange {
    /// Inclusive start position.
    pub start: Position,
    /// Exclusive end position.
    pub end: Position,
    /// Formatting shared by the whole range.
    pub format: CharacterFormat,
}

/// A single character-format attribute change.
///
/// Changes touch one attribute at a time, so applying bold does not clear
/// italic, color or any other formatting.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum CharacterFormatChange {
    /// Set or clear bold.
    Bold(bool),
    /// Set or clear italic.
    Italic(bool),
    /// Set or clear underline.
    Underline(bool),
    /// Set or clear strikethrough.
    Strikethrough(bool),
    /// Set or clear the font family.
    FontFamily(Option<String>),
    /// Set or clear the font size in points.
    FontSize(Option<f32>),
    /// Set or clear the text color.
    Color(Option<Color>),
    /// Set or clear the highlight color.
    Highlight(Option<Color>),
}

impl CharacterFormatChange {
    fn apply(&self, format: &mut CharacterFormat) {
        match self {
            Self::Bold(value) => format.bold = *value,
            Self::Italic(value) => format.italic = *value,
            Self::Underline(value) => format.underline = *value,
            Self::Strikethrough(value) => format.strikethrough = *value,
            Self::FontFamily(value) => format.font_family = value.clone(),
            Self::FontSize(value) => format.font_size_pt = *value,
            Self::Color(value) => format.color = *value,
            Self::Highlight(value) => format.highlight = *value,
        }
    }
}

impl Document {
    /// Lists the maximal uniform formatting ranges inside a selection.
    ///
    /// A collapsed selection returns an empty list. Ranges never cross a
    /// paragraph boundary.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::InvalidPosition`] when either end of the
    /// selection is not valid in this document.
    pub fn format_ranges(&self, selection: Selection) -> Result<Vec<FormatRange>> {
        if selection.is_collapsed() {
            return Ok(Vec::new());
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

        let mut ranges = Vec::new();
        for block in start.block()..=end.block() {
            let paragraph = self.paragraph(block)?;
            let len = paragraph.text_len_bytes();
            let (from, to) = if block == start.block() && block == end.block() {
                (start.offset(), end.offset())
            } else if block == start.block() {
                (start.offset(), len)
            } else if block == end.block() {
                (0, end.offset())
            } else {
                (0, len)
            };

            if from >= to {
                continue;
            }

            let mut offset = 0;
            for inline in paragraph.content() {
                let Inline::Text(run) = inline;
                let run_start = offset;
                let run_end = offset + run.text().len();
                offset = run_end;

                let clipped_start = run_start.max(from);
                let clipped_end = run_end.min(to);
                if clipped_start < clipped_end {
                    ranges.push(FormatRange {
                        start: Position::new(block, clipped_start),
                        end: Position::new(block, clipped_end),
                        format: run.format().clone(),
                    });
                }
            }
        }

        Ok(ranges)
    }

    /// The character format at a position.
    ///
    /// Returns the format of the run starting at `position`. At the end of a
    /// paragraph it returns the last run's format; for an empty paragraph it
    /// returns the default format.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::InvalidPosition`] when `position` is not valid
    /// in this document. On an empty document, [`Position::START`] is accepted.
    pub fn format_at(&self, position: Position) -> Result<CharacterFormat> {
        if self.is_empty() {
            return if position == Position::START {
                Ok(CharacterFormat::default())
            } else {
                Err(invalid_position(position))
            };
        }
        if !position.is_valid_in(self) {
            return Err(invalid_position(position));
        }

        let paragraph = self.paragraph(position.block())?;
        let mut offset = 0;
        for inline in paragraph.content() {
            let Inline::Text(run) = inline;
            let run_end = offset + run.text().len();
            if position.offset() < run_end {
                return Ok(run.format().clone());
            }
            offset = run_end;
        }

        let format = paragraph
            .content()
            .iter()
            .rev()
            .find_map(Inline::as_text)
            .map(|run| run.format().clone());
        Ok(format.unwrap_or_default())
    }

    /// Applies a single formatting attribute change to a selection.
    ///
    /// # Errors
    ///
    /// See [`Document::update_character_format`].
    pub fn apply_character_format(
        &mut self,
        selection: Selection,
        change: CharacterFormatChange,
    ) -> Result<()> {
        self.update_character_format(selection, |format| change.apply(format))
    }

    /// Applies an arbitrary character-format update to a selection.
    ///
    /// Runs are split at the selection boundaries and adjacent runs with equal
    /// formatting are merged afterwards. A collapsed selection is a no-op.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::InvalidPosition`] for an invalid selection, or
    /// [`crate::Error::InvalidDocument`] when the resulting formatting is
    /// invalid.
    pub fn update_character_format(
        &mut self,
        selection: Selection,
        update: impl Fn(&mut CharacterFormat),
    ) -> Result<()> {
        let start = selection.start();
        let end = selection.end();

        if selection.is_collapsed() {
            return if self.is_empty() {
                if start == Position::START {
                    Ok(())
                } else {
                    Err(invalid_position(start))
                }
            } else if start.is_valid_in(self) {
                Ok(())
            } else {
                Err(invalid_position(start))
            };
        }
        if self.is_empty() {
            return Err(invalid_position(start));
        }
        if !start.is_valid_in(self) {
            return Err(invalid_position(start));
        }
        if !end.is_valid_in(self) {
            return Err(invalid_position(end));
        }

        if start.block() == end.block() {
            self.paragraph_mut(start.block())?.update_format(
                start.offset(),
                end.offset(),
                &update,
            )?;
            return Ok(());
        }

        let start_len = self.paragraph(start.block())?.text_len_bytes();
        self.paragraph_mut(start.block())?
            .update_format(start.offset(), start_len, &update)?;

        for block in (start.block() + 1)..end.block() {
            let len = self.paragraph(block)?.text_len_bytes();
            self.paragraph_mut(block)?.update_format(0, len, &update)?;
        }

        self.paragraph_mut(end.block())?
            .update_format(0, end.offset(), &update)?;
        Ok(())
    }

    /// Replaces the character format of a selection.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::InvalidDocument`] when `format` is invalid, or
    /// [`crate::Error::InvalidPosition`] for an invalid selection.
    pub fn set_character_format(
        &mut self,
        selection: Selection,
        format: CharacterFormat,
    ) -> Result<()> {
        format.validate()?;
        self.update_character_format(selection, move |current| *current = format.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CharacterFormat, Document, Paragraph};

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

    fn selection(start: (usize, usize), end: (usize, usize)) -> Selection {
        Selection::new(Position::new(start.0, start.1), Position::new(end.0, end.1))
    }

    #[test]
    fn format_ranges_lists_uniform_runs() {
        let document = document();
        let ranges = document.format_ranges(selection((0, 0), (0, 11))).unwrap();

        assert_eq!(ranges.len(), 2);
        assert_eq!(ranges[0].start, Position::new(0, 0));
        assert_eq!(ranges[0].end, Position::new(0, 6));
        assert!(!ranges[0].format.bold);
        assert_eq!(ranges[1].start, Position::new(0, 6));
        assert_eq!(ranges[1].end, Position::new(0, 11));
        assert!(ranges[1].format.bold);
    }

    #[test]
    fn format_ranges_clip_to_selection() {
        let document = document();
        let ranges = document.format_ranges(selection((0, 3), (0, 8))).unwrap();

        assert_eq!(ranges.len(), 2);
        assert_eq!(ranges[0].start, Position::new(0, 3));
        assert_eq!(ranges[0].end, Position::new(0, 6));
        assert_eq!(ranges[1].start, Position::new(0, 6));
        assert_eq!(ranges[1].end, Position::new(0, 8));
    }

    #[test]
    fn format_ranges_span_paragraphs() {
        let document = document();
        let ranges = document.format_ranges(selection((0, 6), (1, 3))).unwrap();

        assert_eq!(ranges.len(), 2);
        assert_eq!(ranges[0].end, Position::new(0, 11));
        assert_eq!(ranges[1].start, Position::new(1, 0));
        assert_eq!(ranges[1].end, Position::new(1, 3));
    }

    #[test]
    fn collapsed_selection_has_no_ranges() {
        let document = document();
        assert!(
            document
                .format_ranges(Selection::caret(Position::new(0, 3)))
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn format_at_reads_runs() {
        let document = document();
        assert!(!document.format_at(Position::new(0, 0)).unwrap().bold);
        assert!(document.format_at(Position::new(0, 6)).unwrap().bold);
        assert!(document.format_at(Position::new(0, 11)).unwrap().bold);
        assert!(document.format_at(Position::new(1, 0)).unwrap().italic);
    }

    #[test]
    fn apply_bold_splits_runs_without_clearing_other_attributes() {
        let mut document = document();
        document
            .apply_character_format(selection((0, 3), (0, 8)), CharacterFormatChange::Bold(true))
            .unwrap();

        let paragraph = document.paragraph(0).unwrap();
        assert_eq!(paragraph.text(), "Hello world");
        let ranges = document.format_ranges(selection((0, 0), (0, 11))).unwrap();

        assert_eq!(ranges.len(), 2);
        assert!(!ranges[0].format.bold);
        assert!(ranges[1].format.bold);

        // The originally bold range is still bold, and applying bold did not
        // clear any other attribute.
        assert_eq!(ranges[1].start, Position::new(0, 3));
        assert_eq!(ranges[1].end, Position::new(0, 11));
    }

    #[test]
    fn apply_format_across_paragraphs() {
        let mut document = document();
        document
            .apply_character_format(
                selection((0, 9), (1, 2)),
                CharacterFormatChange::Underline(true),
            )
            .unwrap();

        assert!(document.format_at(Position::new(0, 10)).unwrap().underline);
        assert!(document.format_at(Position::new(1, 1)).unwrap().underline);
        assert!(!document.format_at(Position::new(1, 3)).unwrap().underline);
    }

    #[test]
    fn color_change_only_touches_color() {
        let mut document = document();
        document
            .apply_character_format(
                selection((0, 6), (0, 11)),
                CharacterFormatChange::Color(Some(Color::rgb(255, 0, 0))),
            )
            .unwrap();

        let format = document.format_at(Position::new(0, 6)).unwrap();
        assert_eq!(format.color, Some(Color::rgb(255, 0, 0)));
        assert!(format.bold);
    }

    #[test]
    fn set_character_format_replaces_everything() {
        let mut document = document();
        document
            .set_character_format(
                selection((0, 6), (0, 11)),
                CharacterFormat::default().with_italic(true),
            )
            .unwrap();

        let format = document.format_at(Position::new(0, 6)).unwrap();
        assert!(format.italic);
        assert!(!format.bold);
    }

    #[test]
    fn collapsed_selection_is_noop() {
        let mut document = document();
        let before = document.clone();
        document
            .apply_character_format(
                Selection::caret(Position::new(0, 3)),
                CharacterFormatChange::Bold(true),
            )
            .unwrap();
        assert_eq!(document, before);
    }

    #[test]
    fn invalid_update_leaves_document_unchanged() {
        let mut document = document();
        let before = document.clone();

        let result = document.update_character_format(selection((0, 0), (0, 5)), |format| {
            format.font_size_pt = Some(f32::NAN)
        });

        assert!(result.is_err());
        assert_eq!(document, before);
    }

    #[test]
    fn invalid_selection_is_rejected() {
        let mut document = document();
        assert!(
            document
                .apply_character_format(
                    selection((0, 0), (0, 99)),
                    CharacterFormatChange::Bold(true),
                )
                .is_err()
        );
        assert!(document.format_at(Position::new(9, 0)).is_err());
    }
}
