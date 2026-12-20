//! Character-level formatting.

use serde::{Deserialize, Serialize};

use crate::errors::{Error, Result};

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_none<T>(value: &Option<T>) -> bool {
    value.is_none()
}

fn opaque_alpha() -> u8 {
    u8::MAX
}

/// An RGBA color with 8 bits per channel.
///
/// Colors are stored as plain data; the engine does not assume any particular
/// color space or rendering backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Color {
    /// Red channel.
    pub red: u8,
    /// Green channel.
    pub green: u8,
    /// Blue channel.
    pub blue: u8,
    /// Alpha channel; `255` is fully opaque.
    #[serde(default = "opaque_alpha")]
    pub alpha: u8,
}

impl Color {
    /// Opaque black.
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    /// Opaque white.
    pub const WHITE: Self = Self::rgb(255, 255, 255);
    /// Fully transparent black.
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);

    /// Creates an opaque RGB color.
    #[must_use]
    pub const fn rgb(red: u8, green: u8, blue: u8) -> Self {
        Self {
            red,
            green,
            blue,
            alpha: u8::MAX,
        }
    }

    /// Creates an RGBA color.
    #[must_use]
    pub const fn rgba(red: u8, green: u8, blue: u8, alpha: u8) -> Self {
        Self {
            red,
            green,
            blue,
            alpha,
        }
    }
}

impl Default for Color {
    fn default() -> Self {
        Self::BLACK
    }
}

/// Character-level formatting applied to a [`TextRun`](crate::TextRun).
///
/// Fields are optional where "inherit or unset" is meaningful. A run with
/// `font_family: None` leaves the choice to the rendering backend.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CharacterFormat {
    /// Bold text.
    #[serde(skip_serializing_if = "is_false")]
    pub bold: bool,
    /// Italic text.
    #[serde(skip_serializing_if = "is_false")]
    pub italic: bool,
    /// Underlined text.
    #[serde(skip_serializing_if = "is_false")]
    pub underline: bool,
    /// Struck-through text.
    #[serde(skip_serializing_if = "is_false")]
    pub strikethrough: bool,
    /// Font family name, for example `"DejaVu Sans"`.
    #[serde(skip_serializing_if = "is_none")]
    pub font_family: Option<String>,
    /// Font size in typographic points.
    #[serde(skip_serializing_if = "is_none")]
    pub font_size_pt: Option<f32>,
    /// Text color.
    #[serde(skip_serializing_if = "is_none")]
    pub color: Option<Color>,
    /// Highlight (background) color behind the text.
    #[serde(skip_serializing_if = "is_none")]
    pub highlight: Option<Color>,
    /// Hyperlink target. Supported schemes are `http`, `https`, `mailto` and
    /// `tel`; fragment links starting with `#` are also accepted.
    #[serde(skip_serializing_if = "is_none")]
    pub hyperlink: Option<String>,
}

impl CharacterFormat {
    /// Creates an empty character format.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets bold.
    #[must_use]
    pub fn with_bold(mut self, bold: bool) -> Self {
        self.bold = bold;
        self
    }

    /// Sets italic.
    #[must_use]
    pub fn with_italic(mut self, italic: bool) -> Self {
        self.italic = italic;
        self
    }

    /// Sets underline.
    #[must_use]
    pub fn with_underline(mut self, underline: bool) -> Self {
        self.underline = underline;
        self
    }

    /// Sets strikethrough.
    #[must_use]
    pub fn with_strikethrough(mut self, strikethrough: bool) -> Self {
        self.strikethrough = strikethrough;
        self
    }

    /// Sets the font family.
    #[must_use]
    pub fn with_font_family(mut self, family: impl Into<String>) -> Self {
        self.font_family = Some(family.into());
        self
    }

    /// Sets the font size in points.
    #[must_use]
    pub fn with_font_size_pt(mut self, size_pt: f32) -> Self {
        self.font_size_pt = Some(size_pt);
        self
    }

    /// Sets the text color.
    #[must_use]
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    /// Sets the highlight color.
    #[must_use]
    pub fn with_highlight(mut self, color: Color) -> Self {
        self.highlight = Some(color);
        self
    }

    /// Sets the hyperlink target.
    ///
    /// The target is validated by [`CharacterFormat::validate`].
    #[must_use]
    pub fn with_hyperlink(mut self, url: impl Into<String>) -> Self {
        self.hyperlink = Some(url.into());
        self
    }

    /// Checks that the format contains usable values.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDocument`] when a font family is empty or
    /// oversized, or when a font size is not a finite, positive value.
    pub fn validate(&self) -> Result<()> {
        if let Some(family) = &self.font_family {
            if family.trim().is_empty() {
                return Err(Error::InvalidDocument(
                    "font family must not be empty".into(),
                ));
            }
            if family.len() > 1024 {
                return Err(Error::InvalidDocument(
                    "font family exceeds 1024 bytes".into(),
                ));
            }
            if family.contains('\0') {
                return Err(Error::InvalidDocument(
                    "font family must not contain NUL".into(),
                ));
            }
        }

        if let Some(size) = self.font_size_pt {
            if !size.is_finite() || size <= 0.0 || size > 10_000.0 {
                return Err(Error::InvalidDocument(
                    "font size must be finite and between 0 and 10000 points".into(),
                ));
            }
        }

        if let Some(url) = &self.hyperlink {
            validate_hyperlink(url)?;
        }

        Ok(())
    }
}

fn validate_hyperlink(url: &str) -> Result<()> {
    if url.trim().is_empty() {
        return Err(Error::InvalidDocument("hyperlink must not be empty".into()));
    }
    if url.len() > 4096 {
        return Err(Error::InvalidDocument(
            "hyperlink exceeds 4096 bytes".into(),
        ));
    }
    if url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(Error::InvalidDocument(
            "hyperlink must not contain whitespace or control characters".into(),
        ));
    }
    if url.starts_with('#') {
        return Ok(());
    }

    match url
        .split_once(':')
        .map(|(scheme, _)| scheme.to_ascii_lowercase())
    {
        Some(scheme) if matches!(scheme.as_str(), "http" | "https" | "mailto" | "tel") => Ok(()),
        Some(scheme) => Err(Error::InvalidDocument(format!(
            "unsupported hyperlink scheme `{scheme}`"
        ))),
        None => Err(Error::InvalidDocument(
            "hyperlink must be absolute or start with `#`".into(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_color_is_opaque_black() {
        assert_eq!(Color::default(), Color::rgba(0, 0, 0, 255));
    }

    #[test]
    fn color_roundtrips_through_json() {
        let color = Color::rgba(10, 20, 30, 40);
        let json = serde_json::to_string(&color).unwrap();
        assert_eq!(serde_json::from_str::<Color>(&json).unwrap(), color);
    }

    #[test]
    fn missing_alpha_deserializes_as_opaque() {
        let color: Color = serde_json::from_str(r#"{"red":1,"green":2,"blue":3}"#).unwrap();
        assert_eq!(color.alpha, 255);
    }

    #[test]
    fn format_validation_rejects_bad_font_sizes() {
        for size in [0.0, -1.0, f32::NAN, f32::INFINITY, 10_001.0] {
            let format = CharacterFormat::default().with_font_size_pt(size);
            assert!(format.validate().is_err(), "expected {size} to be rejected");
        }
        assert!(
            CharacterFormat::default()
                .with_font_size_pt(12.0)
                .validate()
                .is_ok()
        );
    }

    #[test]
    fn format_validation_rejects_empty_font_family() {
        assert!(
            CharacterFormat::default()
                .with_font_family("  ")
                .validate()
                .is_err()
        );
        assert!(
            CharacterFormat::default()
                .with_font_family("Open Sans")
                .validate()
                .is_ok()
        );
    }

    #[test]
    fn hyperlink_validation_accepts_safe_targets() {
        for url in [
            "https://example.com",
            "http://example.com/path?q=1",
            "mailto:user@example.com",
            "tel:+15551234567",
            "#section-1",
        ] {
            assert!(
                CharacterFormat::default()
                    .with_hyperlink(url)
                    .validate()
                    .is_ok(),
                "expected {url} to be accepted"
            );
        }
    }

    #[test]
    fn hyperlink_validation_rejects_unsafe_targets() {
        for url in [
            "",
            "   ",
            "javascript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "vbscript:msgbox(1)",
            "relative/path",
            "https://example.com/has space",
            "https://example.com/\u{0}",
        ] {
            assert!(
                CharacterFormat::default()
                    .with_hyperlink(url)
                    .validate()
                    .is_err(),
                "expected {url:?} to be rejected"
            );
        }
    }
}
