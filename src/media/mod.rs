//! Media references.
//!
//! The engine stores references to media owned by the application. It never
//! stores decoded pixels, executable content or raw media payloads. A frontend
//! resolves a reference, decodes it and draws it through the rendering
//! backend.

use serde::{Deserialize, Serialize};

use crate::errors::{Error, Result};

/// Kind of media referenced by a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    /// A static image.
    #[default]
    Image,
    /// An animated image, such as a GIF.
    Animation,
    /// Audio.
    Audio,
    /// Video.
    Video,
    /// Another embedded object.
    Embedded,
}

/// A reference to application-owned media.
///
/// `source` is an opaque URL, path, content ID or store key. The application
/// decides how to resolve it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MediaRef {
    source: String,
    #[serde(default)]
    kind: MediaKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mime_type: Option<String>,
}

impl MediaRef {
    /// Creates a media reference.
    #[must_use]
    pub fn new(source: impl Into<String>, kind: MediaKind) -> Self {
        Self {
            source: source.into(),
            kind,
            mime_type: None,
        }
    }

    /// Creates an image reference.
    #[must_use]
    pub fn image(source: impl Into<String>) -> Self {
        Self::new(source, MediaKind::Image)
    }

    /// Sets the MIME type.
    #[must_use]
    pub fn with_mime_type(mut self, mime_type: impl Into<String>) -> Self {
        self.mime_type = Some(mime_type.into());
        self
    }

    /// The opaque resource reference.
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The kind of media.
    #[must_use]
    pub fn kind(&self) -> MediaKind {
        self.kind
    }

    /// The declared MIME type, if any.
    #[must_use]
    pub fn mime_type(&self) -> Option<&str> {
        self.mime_type.as_deref()
    }

    /// Checks that the reference is well-formed.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDocument`] when the source or MIME type is
    /// empty, contains control characters, or is too long.
    pub fn validate(&self) -> Result<()> {
        if self.source.trim().is_empty() {
            return Err(Error::InvalidDocument(
                "media source must not be empty".into(),
            ));
        }
        if self.source.len() > 4096 {
            return Err(Error::InvalidDocument(
                "media source exceeds 4096 bytes".into(),
            ));
        }
        if self.source.chars().any(char::is_control) {
            return Err(Error::InvalidDocument(
                "media source must not contain control characters".into(),
            ));
        }

        if let Some(mime_type) = &self.mime_type {
            if mime_type.trim().is_empty() {
                return Err(Error::InvalidDocument(
                    "media MIME type must not be empty".into(),
                ));
            }
            if mime_type.len() > 255 {
                return Err(Error::InvalidDocument(
                    "media MIME type exceeds 255 bytes".into(),
                ));
            }
            if mime_type.chars().any(char::is_control) {
                return Err(Error::InvalidDocument(
                    "media MIME type must not contain control characters".into(),
                ));
            }
        }

        Ok(())
    }
}

/// A block-level media item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaBlock {
    media: MediaRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    width_pt: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    height_pt: Option<f32>,
}

impl MediaBlock {
    /// Creates a media block from a reference.
    #[must_use]
    pub fn new(media: MediaRef) -> Self {
        Self {
            media,
            width_pt: None,
            height_pt: None,
        }
    }

    /// Sets the requested width in points.
    #[must_use]
    pub fn with_width_pt(mut self, width_pt: f32) -> Self {
        self.width_pt = Some(width_pt);
        self
    }

    /// Sets the requested height in points.
    #[must_use]
    pub fn with_height_pt(mut self, height_pt: f32) -> Self {
        self.height_pt = Some(height_pt);
        self
    }

    /// The media reference.
    #[must_use]
    pub fn media(&self) -> &MediaRef {
        &self.media
    }

    /// Requested width in points.
    #[must_use]
    pub fn width_pt(&self) -> Option<f32> {
        self.width_pt
    }

    /// Requested height in points.
    #[must_use]
    pub fn height_pt(&self) -> Option<f32> {
        self.height_pt
    }

    /// Validates the reference and dimensions.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDocument`] for an invalid reference or a
    /// non-positive, non-finite dimension.
    pub fn validate(&self) -> Result<()> {
        self.media.validate()?;
        for (name, value) in [("width", self.width_pt), ("height", self.height_pt)] {
            if let Some(value) = value {
                if !value.is_finite() || value <= 0.0 {
                    return Err(Error::InvalidDocument(format!(
                        "media {name} must be finite and positive"
                    )));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_reference_roundtrips_through_json() {
        let media = MediaRef::new("assets/logo.png", MediaKind::Image).with_mime_type("image/png");
        let json = serde_json::to_string(&media).unwrap();
        assert_eq!(serde_json::from_str::<MediaRef>(&json).unwrap(), media);
    }

    #[test]
    fn missing_kind_defaults_to_image() {
        let media: MediaRef = serde_json::from_str(r#"{"source":"assets/logo.png"}"#).unwrap();
        assert_eq!(media.kind(), MediaKind::Image);
    }

    #[test]
    fn media_reference_validation() {
        assert!(MediaRef::image("assets/logo.png").validate().is_ok());
        assert!(MediaRef::image("").validate().is_err());
        assert!(MediaRef::image("   ").validate().is_err());
        assert!(MediaRef::image("a\0b").validate().is_err());
        assert!(MediaRef::image("x".repeat(5000)).validate().is_err());
        assert!(
            MediaRef::image("logo.png")
                .with_mime_type("")
                .validate()
                .is_err()
        );
    }

    #[test]
    fn media_block_roundtrips_and_validates() {
        let block = MediaBlock::new(MediaRef::image("logo.png"))
            .with_width_pt(120.0)
            .with_height_pt(80.0);
        let json = serde_json::to_string(&block).unwrap();
        assert_eq!(serde_json::from_str::<MediaBlock>(&json).unwrap(), block);
        assert!(block.validate().is_ok());
        assert!(
            MediaBlock::new(MediaRef::image("logo.png"))
                .validate()
                .is_ok()
        );
    }

    #[test]
    fn media_block_rejects_invalid_dimensions() {
        for value in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert!(
                MediaBlock::new(MediaRef::image("logo.png"))
                    .with_width_pt(value)
                    .validate()
                    .is_err()
            );
            assert!(
                MediaBlock::new(MediaRef::image("logo.png"))
                    .with_height_pt(value)
                    .validate()
                    .is_err()
            );
        }
    }
}
