//! Paragraph-level formatting.

use serde::{Deserialize, Serialize};

use crate::errors::{Error, Result};

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

fn is_none<T>(value: &Option<T>) -> bool {
    value.is_none()
}

/// Horizontal alignment of paragraph text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextAlignment {
    /// Align text to the left edge.
    #[default]
    Left,
    /// Align text to the right edge.
    Right,
    /// Center text.
    Center,
    /// Justify text to both edges.
    Justify,
}

/// How line height is computed.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum LineSpacing {
    /// A multiple of the font's natural line height, for example `1.5`.
    Multiple(f32),
    /// An exact line height in typographic points.
    Exact(f32),
}

impl Default for LineSpacing {
    fn default() -> Self {
        Self::Multiple(1.0)
    }
}

/// Kind of list a paragraph belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListKind {
    /// Bulleted list.
    #[default]
    Bulleted,
    /// Numbered list.
    Numbered,
}

/// List membership and nesting for a paragraph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ListFormat {
    /// Bulleted or numbered.
    pub kind: ListKind,
    /// Nesting level, starting at `0`.
    pub level: u8,
    /// First number for numbered lists. Ignored for bulleted lists.
    #[serde(skip_serializing_if = "is_none")]
    pub start: Option<u32>,
}

impl Default for ListFormat {
    fn default() -> Self {
        Self {
            kind: ListKind::Bulleted,
            level: 0,
            start: None,
        }
    }
}

impl ListFormat {
    /// Creates a bulleted list format at the given level.
    #[must_use]
    pub fn bulleted(level: u8) -> Self {
        Self {
            kind: ListKind::Bulleted,
            level,
            start: None,
        }
    }

    /// Creates a numbered list format at the given level, starting at `start`.
    #[must_use]
    pub fn numbered(level: u8, start: u32) -> Self {
        Self {
            kind: ListKind::Numbered,
            level,
            start: Some(start),
        }
    }

    /// Checks that the list settings are usable.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDocument`] when the nesting level exceeds `9`
    /// or a numbered list starts at `0`.
    pub fn validate(&self) -> Result<()> {
        if self.level > 9 {
            return Err(Error::InvalidDocument(
                "list nesting level must be at most 9".into(),
            ));
        }
        if self.start == Some(0) {
            return Err(Error::InvalidDocument(
                "numbered list start must be at least 1".into(),
            ));
        }
        Ok(())
    }
}

/// Paragraph-level formatting.
///
/// Lengths are expressed in typographic points. The rendering backend decides
/// how points map to device pixels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ParagraphFormat {
    /// Horizontal text alignment.
    #[serde(skip_serializing_if = "is_default")]
    pub alignment: TextAlignment,
    /// Space above the paragraph, in points.
    #[serde(skip_serializing_if = "is_default")]
    pub space_before_pt: f32,
    /// Space below the paragraph, in points.
    #[serde(skip_serializing_if = "is_default")]
    pub space_after_pt: f32,
    /// Line height.
    #[serde(skip_serializing_if = "is_default")]
    pub line_spacing: LineSpacing,
    /// Left/start indentation, in points.
    #[serde(skip_serializing_if = "is_default")]
    pub indent_start_pt: f32,
    /// Right/end indentation, in points.
    #[serde(skip_serializing_if = "is_default")]
    pub indent_end_pt: f32,
    /// Additional indent for the first line. Negative values create a hanging
    /// indent.
    #[serde(skip_serializing_if = "is_default")]
    pub first_line_indent_pt: f32,
    /// List membership, if any.
    #[serde(skip_serializing_if = "is_none")]
    pub list: Option<ListFormat>,
}

impl Default for ParagraphFormat {
    fn default() -> Self {
        Self {
            alignment: TextAlignment::default(),
            space_before_pt: 0.0,
            space_after_pt: 0.0,
            line_spacing: LineSpacing::default(),
            indent_start_pt: 0.0,
            indent_end_pt: 0.0,
            first_line_indent_pt: 0.0,
            list: None,
        }
    }
}

impl ParagraphFormat {
    /// Creates an empty paragraph format.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the alignment.
    #[must_use]
    pub fn with_alignment(mut self, alignment: TextAlignment) -> Self {
        self.alignment = alignment;
        self
    }

    /// Sets the space above the paragraph in points.
    #[must_use]
    pub fn with_space_before_pt(mut self, points: f32) -> Self {
        self.space_before_pt = points;
        self
    }

    /// Sets the space below the paragraph in points.
    #[must_use]
    pub fn with_space_after_pt(mut self, points: f32) -> Self {
        self.space_after_pt = points;
        self
    }

    /// Sets the line spacing.
    #[must_use]
    pub fn with_line_spacing(mut self, spacing: LineSpacing) -> Self {
        self.line_spacing = spacing;
        self
    }

    /// Sets the left/start indentation in points.
    #[must_use]
    pub fn with_indent_start_pt(mut self, points: f32) -> Self {
        self.indent_start_pt = points;
        self
    }

    /// Sets the right/end indentation in points.
    #[must_use]
    pub fn with_indent_end_pt(mut self, points: f32) -> Self {
        self.indent_end_pt = points;
        self
    }

    /// Sets the first-line indent in points.
    #[must_use]
    pub fn with_first_line_indent_pt(mut self, points: f32) -> Self {
        self.first_line_indent_pt = points;
        self
    }

    /// Sets list membership.
    #[must_use]
    pub fn with_list(mut self, list: ListFormat) -> Self {
        self.list = Some(list);
        self
    }

    /// Checks that the paragraph format contains usable values.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDocument`] when spacing or indentation is not
    /// finite or out of range, or when the list format is invalid.
    pub fn validate(&self) -> Result<()> {
        validate_length("space before", self.space_before_pt, 0.0, 100_000.0)?;
        validate_length("space after", self.space_after_pt, 0.0, 100_000.0)?;
        validate_length("start indent", self.indent_start_pt, 0.0, 100_000.0)?;
        validate_length("end indent", self.indent_end_pt, 0.0, 100_000.0)?;
        validate_length(
            "first-line indent",
            self.first_line_indent_pt,
            -100_000.0,
            100_000.0,
        )?;

        match self.line_spacing {
            LineSpacing::Multiple(value) => {
                validate_length("line spacing multiple", value, 0.1, 100.0)?;
            }
            LineSpacing::Exact(value) => {
                validate_length("exact line spacing", value, 0.1, 10_000.0)?;
            }
        }

        if let Some(list) = &self.list {
            list.validate()?;
        }

        Ok(())
    }
}

fn validate_length(name: &str, value: f32, min: f32, max: f32) -> Result<()> {
    if !value.is_finite() || value < min || value > max {
        return Err(Error::InvalidDocument(format!(
            "{name} must be finite and between {min} and {max} points"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_line_spacing_is_multiple_one() {
        assert_eq!(LineSpacing::default(), LineSpacing::Multiple(1.0));
    }

    #[test]
    fn paragraph_validation_rejects_negative_indent() {
        let format = ParagraphFormat::default().with_indent_start_pt(-1.0);
        assert!(format.validate().is_err());
    }

    #[test]
    fn paragraph_validation_allows_hanging_indent() {
        let format = ParagraphFormat::default().with_first_line_indent_pt(-18.0);
        assert!(format.validate().is_ok());
    }

    #[test]
    fn paragraph_validation_rejects_bad_line_spacing() {
        for spacing in [
            LineSpacing::Multiple(0.0),
            LineSpacing::Multiple(f32::NAN),
            LineSpacing::Exact(-2.0),
        ] {
            let format = ParagraphFormat::default().with_line_spacing(spacing);
            assert!(
                format.validate().is_err(),
                "expected {spacing:?} to be rejected"
            );
        }
    }

    #[test]
    fn list_validation_checks_level_and_start() {
        assert!(ListFormat::bulleted(0).validate().is_ok());
        assert!(ListFormat::bulleted(10).validate().is_err());
        assert!(ListFormat::numbered(0, 0).validate().is_err());
        assert!(ListFormat::numbered(0, 1).validate().is_ok());
    }

    #[test]
    fn paragraph_format_roundtrips_through_json() {
        let format = ParagraphFormat::default()
            .with_alignment(TextAlignment::Justify)
            .with_line_spacing(LineSpacing::Exact(14.0))
            .with_list(ListFormat::numbered(1, 3));
        let json = serde_json::to_string(&format).unwrap();
        assert_eq!(
            serde_json::from_str::<ParagraphFormat>(&json).unwrap(),
            format
        );
    }
}
