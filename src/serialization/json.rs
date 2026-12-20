//! Versioned JSON serialization for documents.
//!
//! The wire format is an envelope:
//!
//! ```json
//! {
//!   "format": "openwrite",
//!   "version": 1,
//!   "document": { "metadata": {}, "blocks": [] }
//! }
//! ```
//!
//! The format marker and version are checked before the document is accepted.
//! Deserialized documents are validated with [`Limits`] before being returned.

use serde::{Deserialize, Serialize};

use crate::document::{Document, Limits};
use crate::errors::{Error, Result};

/// Marker identifying an OpenWrite JSON document.
pub const FORMAT_MARKER: &str = "openwrite";

/// Current JSON format version.
pub const FORMAT_VERSION: u32 = 1;

#[derive(Serialize)]
struct EnvelopeRef<'a> {
    format: &'a str,
    version: u32,
    document: &'a Document,
}

#[derive(Deserialize)]
struct Envelope {
    format: String,
    version: u32,
    document: Document,
}

/// Serializes a document to compact JSON using default [`Limits`].
///
/// # Errors
///
/// Returns an error when the document is invalid, exceeds the limits, or
/// cannot be represented as JSON.
pub fn to_json(document: &Document) -> Result<String> {
    to_json_with_limits(document, &Limits::default())
}

/// Serializes a document to compact JSON using custom [`Limits`].
///
/// # Errors
///
/// Returns an error when the document is invalid, exceeds `limits`, or cannot
/// be represented as JSON.
pub fn to_json_with_limits(document: &Document, limits: &Limits) -> Result<String> {
    document.validate_with(limits)?;
    let json = serde_json::to_string(&EnvelopeRef {
        format: FORMAT_MARKER,
        version: FORMAT_VERSION,
        document,
    })?;
    if json.len() > limits.max_serialized_bytes {
        return Err(Error::LimitExceeded(format!(
            "serialized document exceeds {} bytes",
            limits.max_serialized_bytes
        )));
    }
    Ok(json)
}

/// Serializes a document to pretty-printed JSON using default [`Limits`].
///
/// # Errors
///
/// Returns an error when the document is invalid, exceeds the limits, or
/// cannot be represented as JSON.
pub fn to_json_pretty(document: &Document) -> Result<String> {
    to_json_pretty_with_limits(document, &Limits::default())
}

/// Serializes a document to pretty-printed JSON using custom [`Limits`].
///
/// # Errors
///
/// Returns an error when the document is invalid, exceeds `limits`, or cannot
/// be represented as JSON.
pub fn to_json_pretty_with_limits(document: &Document, limits: &Limits) -> Result<String> {
    document.validate_with(limits)?;
    let json = serde_json::to_string_pretty(&EnvelopeRef {
        format: FORMAT_MARKER,
        version: FORMAT_VERSION,
        document,
    })?;
    if json.len() > limits.max_serialized_bytes {
        return Err(Error::LimitExceeded(format!(
            "serialized document exceeds {} bytes",
            limits.max_serialized_bytes
        )));
    }
    Ok(json)
}

/// Deserializes a document from JSON using default [`Limits`].
///
/// The input must use the OpenWrite format marker and the current format
/// version. The resulting document is validated before it is returned.
///
/// # Errors
///
/// Returns an error for malformed JSON, an unknown format or version, or an
/// invalid or oversized document.
pub fn from_json(input: &str) -> Result<Document> {
    from_json_with_limits(input, &Limits::default())
}

/// Deserializes a document from JSON using custom [`Limits`].
///
/// # Errors
///
/// Returns an error for input larger than `limits.max_serialized_bytes`,
/// malformed JSON, an unknown format or version, or an invalid or oversized
/// document.
pub fn from_json_with_limits(input: &str, limits: &Limits) -> Result<Document> {
    if input.len() > limits.max_serialized_bytes {
        return Err(Error::LimitExceeded(format!(
            "serialized input exceeds {} bytes",
            limits.max_serialized_bytes
        )));
    }

    let envelope: Envelope = serde_json::from_str(input)?;

    if envelope.format != FORMAT_MARKER {
        return Err(Error::UnsupportedFormat(truncate(&envelope.format, 64)));
    }
    if envelope.version != FORMAT_VERSION {
        return Err(Error::UnsupportedVersion(envelope.version));
    }

    envelope.document.validate_with(limits)?;
    Ok(envelope.document)
}

fn truncate(value: &str, max_chars: usize) -> String {
    let mut chars = value.chars();
    let truncated: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{truncated}…")
    } else {
        truncated
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Border, BorderStyle, Paragraph};
    use crate::formatting::{CharacterFormat, Color, ParagraphFormat, TextAlignment};
    use crate::media::{MediaAlignment, MediaBlock, MediaKind, MediaRef, MediaWrap};

    fn sample_document() -> Document {
        let mut document = Document::new();
        document.metadata_mut().title = Some("Sample".into());

        let mut first = Paragraph::with_format(
            ParagraphFormat::default().with_alignment(TextAlignment::Center),
        );
        first
            .push_text("Hello, ", CharacterFormat::default())
            .unwrap();
        first
            .push_text(
                "OpenWrite",
                CharacterFormat::default()
                    .with_bold(true)
                    .with_color(Color::rgb(0, 128, 255)),
            )
            .unwrap();
        document.push_paragraph(first).unwrap();

        let mut second = Paragraph::new();
        second
            .push_text("Second", CharacterFormat::default().with_italic(true))
            .unwrap();
        document.push_paragraph(second).unwrap();

        document
    }

    #[test]
    fn compact_roundtrip() {
        let document = sample_document();
        let json = to_json(&document).unwrap();
        let decoded = from_json(&json).unwrap();
        assert_eq!(decoded, document);
    }

    #[test]
    fn pretty_roundtrip() {
        let document = sample_document();
        let json = to_json_pretty(&document).unwrap();
        assert!(json.contains('\n'));
        assert_eq!(from_json(&json).unwrap(), document);
    }

    #[test]
    fn empty_document_roundtrip() {
        let document = Document::new();
        let json = to_json(&document).unwrap();
        assert_eq!(from_json(&json).unwrap(), document);
    }

    #[test]
    fn rejects_wrong_format_marker() {
        let json = r#"{"format":"other","version":1,"document":{"metadata":{},"blocks":[]}}"#;
        assert!(matches!(from_json(json), Err(Error::UnsupportedFormat(_))));
    }

    #[test]
    fn rejects_wrong_version() {
        let json = r#"{"format":"openwrite","version":99,"document":{"metadata":{},"blocks":[]}}"#;
        assert!(matches!(
            from_json(json),
            Err(Error::UnsupportedVersion(99))
        ));
    }

    #[test]
    fn rejects_malformed_json() {
        assert!(matches!(from_json("{not json"), Err(Error::Json(_))));
    }

    #[test]
    fn rejects_missing_document() {
        assert!(matches!(
            from_json(r#"{"format":"openwrite","version":1}"#),
            Err(Error::Json(_))
        ));
    }

    #[test]
    fn rejects_invalid_document_content() {
        let json = r#"{
            "format": "openwrite",
            "version": 1,
            "document": {
                "metadata": {},
                "blocks": [{
                    "type": "paragraph",
                    "data": {
                        "content": [{
                            "type": "text",
                            "data": {
                                "text": "a\u0000b",
                                "format": {}
                            }
                        }]
                    }
                }]
            }
        }"#;
        assert!(matches!(from_json(json), Err(Error::InvalidDocument(_))));
    }

    #[test]
    fn rejects_input_over_size_limit() {
        let limits = Limits {
            max_serialized_bytes: 1,
            ..Limits::default()
        };
        assert!(matches!(
            from_json_with_limits("{}", &limits),
            Err(Error::LimitExceeded(_))
        ));
    }

    #[test]
    fn rejects_document_over_limits() {
        let document = sample_document();
        let limits = Limits {
            max_blocks: 1,
            ..Limits::default()
        };
        assert!(matches!(
            to_json_with_limits(&document, &limits),
            Err(Error::LimitExceeded(_))
        ));
    }

    #[test]
    fn truncate_keeps_short_strings() {
        assert_eq!(truncate("abc", 5), "abc");
        assert_eq!(truncate("abcdef", 3), "abc…");
    }

    #[test]
    fn decorations_roundtrip() {
        let mut document = Document::new();

        let mut body = Paragraph::new();
        body.push_text("body", CharacterFormat::default()).unwrap();
        document.push_paragraph(body).unwrap();

        let mut header = Paragraph::new();
        header
            .push_text("header", CharacterFormat::default())
            .unwrap();
        document.set_header(vec![header.into()]).unwrap();

        let mut footer = Paragraph::new();
        footer
            .push_text("footer", CharacterFormat::default())
            .unwrap();
        document.set_footer(vec![footer.into()]).unwrap();

        document.background_mut().color = Some(Color::rgb(10, 20, 30));
        document.background_mut().image = Some("paper.png".into());
        document
            .set_border(Some(
                Border::new(2.0)
                    .with_style(BorderStyle::Dashed)
                    .with_padding_pt(4.0),
            ))
            .unwrap();

        let json = to_json(&document).unwrap();
        assert_eq!(from_json(&json).unwrap(), document);
    }

    #[test]
    fn media_blocks_roundtrip() {
        let mut document = Document::new();
        document.push_paragraph(Paragraph::new()).unwrap();
        document
            .push_media(
                MediaBlock::new(
                    MediaRef::new("clip.mp4", MediaKind::Video).with_mime_type("video/mp4"),
                )
                .with_width_pt(320.0)
                .with_height_pt(180.0)
                .with_aspect_ratio(1.5)
                .with_alignment(MediaAlignment::Center)
                .with_wrap(MediaWrap::Square)
                .with_alternative_text("A short clip"),
            )
            .unwrap();

        let json = to_json(&document).unwrap();
        assert_eq!(from_json(&json).unwrap(), document);
    }
}
