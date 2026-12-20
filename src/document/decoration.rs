//! Document decorations: backgrounds and borders.

use serde::{Deserialize, Serialize};

use crate::errors::{Error, Result};
use crate::formatting::Color;

/// How a background image repeats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundRepeat {
    /// Tile in both directions.
    #[default]
    Repeat,
    /// Draw once.
    NoRepeat,
    /// Tile horizontally only.
    RepeatX,
    /// Tile vertically only.
    RepeatY,
}

/// How a background image is sized.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundSize {
    /// Use the image's intrinsic size.
    #[default]
    Auto,
    /// Scale to cover the page, preserving aspect ratio.
    Cover,
    /// Scale to fit inside the page, preserving aspect ratio.
    Contain,
}

/// Anchor point of a background image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundPosition {
    /// Top-left corner.
    #[default]
    TopLeft,
    /// Top edge, horizontally centered.
    Top,
    /// Top-right corner.
    TopRight,
    /// Left edge, vertically centered.
    Left,
    /// Center of the page.
    Center,
    /// Right edge, vertically centered.
    Right,
    /// Bottom-left corner.
    BottomLeft,
    /// Bottom edge, horizontally centered.
    Bottom,
    /// Bottom-right corner.
    BottomRight,
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// Background of a document page.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Background {
    /// Solid background color.
    pub color: Option<Color>,
    /// Opaque reference to a background image resource. Decoding and
    /// rendering are handled by the media engine in a later phase.
    pub image: Option<String>,
    /// How the image repeats.
    #[serde(skip_serializing_if = "is_default")]
    pub repeat: BackgroundRepeat,
    /// How the image is sized.
    #[serde(skip_serializing_if = "is_default")]
    pub size: BackgroundSize,
    /// Where the image is anchored.
    #[serde(skip_serializing_if = "is_default")]
    pub position: BackgroundPosition,
}

impl Background {
    /// Creates an empty background.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the background color.
    #[must_use]
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    /// Sets the background image reference.
    #[must_use]
    pub fn with_image(mut self, source: impl Into<String>) -> Self {
        self.image = Some(source.into());
        self
    }

    /// Sets the background image repeat mode.
    #[must_use]
    pub fn with_repeat(mut self, repeat: BackgroundRepeat) -> Self {
        self.repeat = repeat;
        self
    }

    /// Sets the background image sizing mode.
    #[must_use]
    pub fn with_size(mut self, size: BackgroundSize) -> Self {
        self.size = size;
        self
    }

    /// Sets the background image anchor point.
    #[must_use]
    pub fn with_position(mut self, position: BackgroundPosition) -> Self {
        self.position = position;
        self
    }

    /// Whether the background has no color and no image.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.color.is_none() && self.image.is_none()
    }

    pub(crate) fn validate(&self, max_bytes: usize) -> Result<()> {
        if let Some(image) = &self.image {
            if image.trim().is_empty() {
                return Err(Error::InvalidDocument(
                    "background image reference must not be empty".into(),
                ));
            }
            if image.len() > max_bytes {
                return Err(Error::LimitExceeded(format!(
                    "background image reference exceeds {max_bytes} bytes"
                )));
            }
            if image.contains('\0') {
                return Err(Error::InvalidDocument(
                    "background image reference must not contain NUL".into(),
                ));
            }
        }
        Ok(())
    }
}

/// Style of a decorative border.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BorderStyle {
    /// Continuous line.
    #[default]
    Solid,
    /// Dashed line.
    Dashed,
    /// Dotted line.
    Dotted,
    /// Two parallel lines.
    Double,
}

/// A decorative border around the document page.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Border {
    /// Border line width in points.
    pub width_pt: f32,
    /// Border color.
    pub color: Color,
    /// Border line style.
    pub style: BorderStyle,
    /// Padding between the border and document content, in points.
    pub padding_pt: f32,
}

impl Default for Border {
    fn default() -> Self {
        Self {
            width_pt: 1.0,
            color: Color::BLACK,
            style: BorderStyle::Solid,
            padding_pt: 0.0,
        }
    }
}

impl Border {
    /// Creates a solid black border with the given width.
    #[must_use]
    pub fn new(width_pt: f32) -> Self {
        Self {
            width_pt,
            ..Self::default()
        }
    }

    /// Sets the border color.
    #[must_use]
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Sets the border style.
    #[must_use]
    pub fn with_style(mut self, style: BorderStyle) -> Self {
        self.style = style;
        self
    }

    /// Sets the padding between border and content.
    #[must_use]
    pub fn with_padding_pt(mut self, padding_pt: f32) -> Self {
        self.padding_pt = padding_pt;
        self
    }

    /// Total inset from the page edge to the content: width plus padding.
    #[must_use]
    pub fn inset_pt(&self) -> f32 {
        self.width_pt + self.padding_pt
    }

    /// Checks that width and padding are finite and in range.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDocument`] for invalid dimensions.
    pub fn validate(&self) -> Result<()> {
        if !self.width_pt.is_finite() || self.width_pt < 0.0 || self.width_pt > 1000.0 {
            return Err(Error::InvalidDocument(
                "border width must be finite and between 0 and 1000 points".into(),
            ));
        }
        if !self.padding_pt.is_finite() || self.padding_pt < 0.0 || self.padding_pt > 10_000.0 {
            return Err(Error::InvalidDocument(
                "border padding must be finite and between 0 and 10000 points".into(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_roundtrips_through_json() {
        let background = Background::new()
            .with_color(Color::rgb(1, 2, 3))
            .with_image("images/paper.png")
            .with_repeat(BackgroundRepeat::NoRepeat)
            .with_size(BackgroundSize::Cover)
            .with_position(BackgroundPosition::Center);
        let json = serde_json::to_string(&background).unwrap();
        assert_eq!(
            serde_json::from_str::<Background>(&json).unwrap(),
            background
        );
    }

    #[test]
    fn background_defaults_are_stable() {
        let background = Background::default();
        assert_eq!(background.repeat, BackgroundRepeat::Repeat);
        assert_eq!(background.size, BackgroundSize::Auto);
        assert_eq!(background.position, BackgroundPosition::TopLeft);
    }

    #[test]
    fn background_validation_checks_image_reference() {
        assert!(Background::new().validate(1024).is_ok());
        assert!(Background::new().with_image("  ").validate(1024).is_err());
        assert!(
            Background::new()
                .with_image("x".repeat(2000))
                .validate(1024)
                .is_err()
        );
        assert!(Background::new().with_image("a\0b").validate(1024).is_err());
    }

    #[test]
    fn border_validation_checks_dimensions() {
        assert!(Border::new(1.0).validate().is_ok());
        assert!(Border::new(-1.0).validate().is_err());
        assert!(Border::new(f32::NAN).validate().is_err());
        assert!(Border::new(1.0).with_padding_pt(-1.0).validate().is_err());
    }

    #[test]
    fn border_builders_set_fields() {
        let border = Border::new(2.0)
            .with_color(Color::rgb(9, 8, 7))
            .with_style(BorderStyle::Dashed)
            .with_padding_pt(6.0);
        assert_eq!(border.width_pt, 2.0);
        assert_eq!(border.color, Color::rgb(9, 8, 7));
        assert_eq!(border.style, BorderStyle::Dashed);
        assert_eq!(border.inset_pt(), 8.0);
    }
}
