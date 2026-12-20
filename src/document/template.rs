//! Reusable document templates and stationery.
//!
//! A [`DocumentTemplate`] packages page decoration (background, border),
//! header/footer blocks, metadata defaults and default character/paragraph
//! formats. It can be applied to an existing document or instantiated with
//! body content, and serialized as versioned JSON.

use serde::{Deserialize, Serialize};

use crate::errors::{Error, Result};
use crate::formatting::{CharacterFormat, ParagraphFormat};

use super::{Background, Block, Border, Document, DocumentMetadata, Limits, validate_blocks};

const TEMPLATE_FORMAT: &str = "openwrite-template";
const TEMPLATE_VERSION: u32 = 1;

/// A reusable document template or email stationery.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DocumentTemplate {
    name: Option<String>,
    metadata: DocumentMetadata,
    background: Background,
    border: Option<Border>,
    header: Vec<Block>,
    footer: Vec<Block>,
    paragraph_format: ParagraphFormat,
    character_format: CharacterFormat,
}

impl DocumentTemplate {
    /// Creates an empty template.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The template name.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Sets the template name.
    #[must_use]
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Metadata defaults filled into documents that do not have a value.
    #[must_use]
    pub fn metadata(&self) -> &DocumentMetadata {
        &self.metadata
    }

    /// Sets metadata defaults.
    #[must_use]
    pub fn with_metadata(mut self, metadata: DocumentMetadata) -> Self {
        self.metadata = metadata;
        self
    }

    /// The page background.
    #[must_use]
    pub fn background(&self) -> &Background {
        &self.background
    }

    /// Sets the page background.
    #[must_use]
    pub fn with_background(mut self, background: Background) -> Self {
        self.background = background;
        self
    }

    /// The page border.
    #[must_use]
    pub fn border(&self) -> Option<&Border> {
        self.border.as_ref()
    }

    /// Sets the page border.
    #[must_use]
    pub fn with_border(mut self, border: Border) -> Self {
        self.border = Some(border);
        self
    }

    /// Header blocks.
    #[must_use]
    pub fn header(&self) -> &[Block] {
        &self.header
    }

    /// Replaces the header blocks after validating them.
    ///
    /// # Errors
    ///
    /// Returns an error when the blocks are invalid or exceed default limits.
    pub fn set_header(&mut self, blocks: Vec<Block>) -> Result<()> {
        Document::from_blocks(blocks.clone())?;
        self.header = blocks;
        Ok(())
    }

    /// Footer blocks.
    #[must_use]
    pub fn footer(&self) -> &[Block] {
        &self.footer
    }

    /// Replaces the footer blocks after validating them.
    ///
    /// # Errors
    ///
    /// Returns an error when the blocks are invalid or exceed default limits.
    pub fn set_footer(&mut self, blocks: Vec<Block>) -> Result<()> {
        Document::from_blocks(blocks.clone())?;
        self.footer = blocks;
        Ok(())
    }

    /// Default paragraph format suggested for new content.
    #[must_use]
    pub fn paragraph_format(&self) -> &ParagraphFormat {
        &self.paragraph_format
    }

    /// Sets the default paragraph format.
    #[must_use]
    pub fn with_paragraph_format(mut self, format: ParagraphFormat) -> Self {
        self.paragraph_format = format;
        self
    }

    /// Default character format suggested for new content.
    #[must_use]
    pub fn character_format(&self) -> &CharacterFormat {
        &self.character_format
    }

    /// Sets the default character format.
    #[must_use]
    pub fn with_character_format(mut self, format: CharacterFormat) -> Self {
        self.character_format = format;
        self
    }

    /// Applies the template to a document.
    ///
    /// Background, border, header and footer replace the document's values.
    /// Metadata defaults are only filled when the document field is empty.
    /// Body blocks are not modified.
    ///
    /// # Errors
    ///
    /// Returns an error when the template or the resulting document is
    /// invalid.
    pub fn apply(&self, document: &mut Document) -> Result<()> {
        self.validate()?;

        *document.background_mut() = self.background.clone();
        document.set_border(self.border)?;
        document.set_header(self.header.clone())?;
        document.set_footer(self.footer.clone())?;

        let metadata = document.metadata_mut();
        if metadata.title.is_none() {
            metadata.title.clone_from(&self.metadata.title);
        }
        if metadata.author.is_none() {
            metadata.author.clone_from(&self.metadata.author);
        }
        if metadata.subject.is_none() {
            metadata.subject.clone_from(&self.metadata.subject);
        }
        if metadata.language.is_none() {
            metadata.language.clone_from(&self.metadata.language);
        }
        if metadata.created.is_none() {
            metadata.created.clone_from(&self.metadata.created);
        }
        if metadata.modified.is_none() {
            metadata.modified.clone_from(&self.metadata.modified);
        }

        document.validate()
    }

    /// Creates a document from body blocks with this template applied.
    ///
    /// # Errors
    ///
    /// Returns an error when the body or template is invalid.
    pub fn instantiate(&self, body: Vec<Block>) -> Result<Document> {
        let mut document = Document::from_blocks(body)?;
        self.apply(&mut document)?;
        Ok(document)
    }

    /// Validates the template with default [`Limits`].
    ///
    /// # Errors
    ///
    /// Returns an error when any reference, block or format is invalid.
    pub fn validate(&self) -> Result<()> {
        self.validate_with(&Limits::default())
    }

    /// Validates the template with custom [`Limits`].
    ///
    /// # Errors
    ///
    /// Returns an error when any reference, block or format is invalid or the
    /// content exceeds `limits`.
    pub fn validate_with(&self, limits: &Limits) -> Result<()> {
        if let Some(name) = &self.name {
            if name.trim().is_empty() {
                return Err(Error::InvalidDocument(
                    "template name must not be empty".into(),
                ));
            }
            if name.len() > 256 {
                return Err(Error::InvalidDocument(
                    "template name exceeds 256 bytes".into(),
                ));
            }
            if name.contains('\0') {
                return Err(Error::InvalidDocument(
                    "template name must not contain NUL".into(),
                ));
            }
        }

        self.metadata.validate(limits.max_metadata_bytes)?;
        self.background.validate(limits.max_metadata_bytes)?;
        if let Some(border) = &self.border {
            border.validate()?;
        }

        let mut total_text_bytes = 0usize;
        validate_blocks(
            &self.header,
            limits,
            &mut total_text_bytes,
            "template header",
        )?;
        validate_blocks(
            &self.footer,
            limits,
            &mut total_text_bytes,
            "template footer",
        )?;

        self.paragraph_format.validate()?;
        self.character_format.validate()?;
        Ok(())
    }

    /// Serializes the template as versioned JSON.
    ///
    /// # Errors
    ///
    /// Returns an error when the template is invalid or cannot be serialized.
    pub fn to_json(&self) -> Result<String> {
        self.validate()?;
        let envelope = TemplateEnvelopeRef {
            format: TEMPLATE_FORMAT,
            version: TEMPLATE_VERSION,
            template: self,
        };
        Ok(serde_json::to_string(&envelope)?)
    }

    /// Deserializes a template from versioned JSON using default [`Limits`].
    ///
    /// # Errors
    ///
    /// Returns an error for malformed JSON, an unsupported format or version,
    /// or an invalid template.
    pub fn from_json(input: &str) -> Result<Self> {
        Self::from_json_with_limits(input, &Limits::default())
    }

    /// Deserializes a template from versioned JSON using custom [`Limits`].
    ///
    /// # Errors
    ///
    /// Returns an error for oversized input, malformed JSON, an unsupported
    /// format or version, or an invalid template.
    pub fn from_json_with_limits(input: &str, limits: &Limits) -> Result<Self> {
        if input.len() > limits.max_serialized_bytes {
            return Err(Error::LimitExceeded(format!(
                "template input exceeds {} bytes",
                limits.max_serialized_bytes
            )));
        }

        let envelope: TemplateEnvelope = serde_json::from_str(input)?;
        if envelope.format != TEMPLATE_FORMAT {
            return Err(Error::UnsupportedFormat(envelope.format));
        }
        if envelope.version != TEMPLATE_VERSION {
            return Err(Error::UnsupportedVersion(envelope.version));
        }

        envelope.template.validate_with(limits)?;
        Ok(envelope.template)
    }
}

#[derive(Serialize)]
struct TemplateEnvelopeRef<'a> {
    format: &'a str,
    version: u32,
    template: &'a DocumentTemplate,
}

#[derive(Deserialize)]
struct TemplateEnvelope {
    format: String,
    version: u32,
    template: DocumentTemplate,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Paragraph;
    use crate::formatting::{Color, TextAlignment};

    fn template() -> DocumentTemplate {
        let mut template = DocumentTemplate::new()
            .with_name("Stationery")
            .with_background(Background::new().with_color(Color::rgb(250, 240, 220)))
            .with_border(Border::new(2.0).with_padding_pt(12.0))
            .with_paragraph_format(
                ParagraphFormat::default().with_alignment(TextAlignment::Center),
            );
        template
            .set_header(vec![Block::from(Paragraph::new())])
            .unwrap();
        template.metadata.title = Some("Template title".into());
        template.metadata.subject = Some("Template subject".into());
        template
    }

    #[test]
    fn applies_decorations_and_metadata_defaults() {
        let mut document = Document::new();
        document.push_paragraph(Paragraph::new()).unwrap();
        document.metadata_mut().title = Some("Keep me".into());

        template().apply(&mut document).unwrap();

        assert_eq!(document.metadata().title.as_deref(), Some("Keep me"));
        assert_eq!(
            document.metadata().subject.as_deref(),
            Some("Template subject")
        );
        assert_eq!(document.header().len(), 1);
        assert_eq!(document.background().color, Some(Color::rgb(250, 240, 220)));
        assert_eq!(document.border().unwrap().width_pt, 2.0);
        assert_eq!(document.block_count(), 1);
    }

    #[test]
    fn instantiates_document_with_body() {
        let body = vec![Block::from(Paragraph::new())];
        let document = template().instantiate(body).unwrap();

        assert_eq!(document.block_count(), 1);
        assert_eq!(document.header().len(), 1);
        assert!(document.validate().is_ok());
    }

    #[test]
    fn json_roundtrip() {
        let template = template();
        let json = template.to_json().unwrap();
        assert_eq!(DocumentTemplate::from_json(&json).unwrap(), template);
    }

    #[test]
    fn json_rejects_wrong_format_and_version() {
        let json = r#"{"format":"other","version":1,"template":{}}"#;
        assert!(matches!(
            DocumentTemplate::from_json(json),
            Err(Error::UnsupportedFormat(_))
        ));
        let json = r#"{"format":"openwrite-template","version":99,"template":{}}"#;
        assert!(matches!(
            DocumentTemplate::from_json(json),
            Err(Error::UnsupportedVersion(99))
        ));
    }

    #[test]
    fn json_rejects_oversized_input() {
        let limits = Limits {
            max_serialized_bytes: 8,
            ..Limits::default()
        };
        assert!(DocumentTemplate::from_json_with_limits("{}", &limits).is_err());
    }

    #[test]
    fn validation_rejects_invalid_border() {
        let template = DocumentTemplate::new().with_border(Border::new(f32::NAN));
        assert!(template.validate().is_err());
    }

    #[test]
    fn apply_does_not_change_body_blocks() {
        let mut document = Document::new();
        document
            .push_paragraph({
                let mut paragraph = Paragraph::new();
                paragraph
                    .push_text("body", CharacterFormat::default())
                    .unwrap();
                paragraph
            })
            .unwrap();
        let before = document.clone();

        template().apply(&mut document).unwrap();

        assert_eq!(document.blocks(), before.blocks());
        assert_eq!(document.plain_text(), "body");
    }
}
