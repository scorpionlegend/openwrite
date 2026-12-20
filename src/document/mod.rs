//! The core document model.

mod block;
mod decoration;
mod limits;
mod metadata;
mod paragraph;
mod template;

pub use block::Block;
pub use decoration::{
    Background, BackgroundPosition, BackgroundRepeat, BackgroundSize, Border, BorderStyle,
};
pub use limits::Limits;
pub use metadata::DocumentMetadata;
pub use paragraph::{Inline, Paragraph, TextRun};
pub use template::DocumentTemplate;

use serde::{Deserialize, Serialize};

use crate::errors::{Error, Result};
use crate::media::MediaBlock;

/// A rich-text document: metadata plus an ordered list of blocks.
///
/// `Document` keeps its blocks private so structural invariants (valid indices,
/// validated content) can be maintained by its methods. Read access is
/// available through [`Document::blocks`]; mutation goes through insertion and
/// removal methods.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Document {
    #[serde(default)]
    metadata: DocumentMetadata,
    #[serde(default)]
    blocks: Vec<Block>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    header: Vec<Block>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    footer: Vec<Block>,
    #[serde(default, skip_serializing_if = "Background::is_empty")]
    background: Background,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    border: Option<Border>,
}

impl Document {
    /// Creates an empty document.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a document from blocks and validates it with default limits.
    ///
    /// # Errors
    ///
    /// Returns an error when the resulting document is invalid or exceeds the
    /// default [`Limits`].
    pub fn from_blocks(blocks: Vec<Block>) -> Result<Self> {
        let document = Self {
            blocks,
            ..Self::default()
        };
        document.validate()?;
        Ok(document)
    }

    /// Document metadata.
    #[must_use]
    pub fn metadata(&self) -> &DocumentMetadata {
        &self.metadata
    }

    /// Mutable access to document metadata.
    pub fn metadata_mut(&mut self) -> &mut DocumentMetadata {
        &mut self.metadata
    }

    /// The document's blocks.
    #[must_use]
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// Blocks repeated in the document header.
    #[must_use]
    pub fn header(&self) -> &[Block] {
        &self.header
    }

    /// Mutable access to header blocks.
    ///
    /// Structural changes should be validated with [`Document::validate`]
    /// before layout or serialization.
    pub fn header_mut(&mut self) -> &mut Vec<Block> {
        &mut self.header
    }

    /// Replaces the header after validating the new blocks.
    ///
    /// # Errors
    ///
    /// Returns an error when the blocks are invalid or exceed default limits.
    pub fn set_header(&mut self, blocks: Vec<Block>) -> Result<()> {
        Document::from_blocks(blocks.clone())?;
        self.header = blocks;
        Ok(())
    }

    /// Blocks repeated in the document footer.
    #[must_use]
    pub fn footer(&self) -> &[Block] {
        &self.footer
    }

    /// Mutable access to footer blocks.
    ///
    /// Structural changes should be validated with [`Document::validate`]
    /// before layout or serialization.
    pub fn footer_mut(&mut self) -> &mut Vec<Block> {
        &mut self.footer
    }

    /// Replaces the footer after validating the new blocks.
    ///
    /// # Errors
    ///
    /// Returns an error when the blocks are invalid or exceed default limits.
    pub fn set_footer(&mut self, blocks: Vec<Block>) -> Result<()> {
        Document::from_blocks(blocks.clone())?;
        self.footer = blocks;
        Ok(())
    }

    /// The document background.
    #[must_use]
    pub fn background(&self) -> &Background {
        &self.background
    }

    /// Mutable access to the document background.
    pub fn background_mut(&mut self) -> &mut Background {
        &mut self.background
    }

    /// The decorative page border, if any.
    #[must_use]
    pub fn border(&self) -> Option<&Border> {
        self.border.as_ref()
    }

    /// Sets or clears the decorative page border.
    ///
    /// # Errors
    ///
    /// Returns an error when the border dimensions are invalid.
    pub fn set_border(&mut self, border: Option<Border>) -> Result<()> {
        if let Some(border) = &border {
            border.validate()?;
        }
        self.border = border;
        Ok(())
    }

    /// Number of top-level blocks.
    #[must_use]
    pub fn block_count(&self) -> usize {
        self.blocks.len()
    }

    /// Whether the document has no blocks.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    /// Returns the block at `index`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::IndexOutOfBounds`] when `index >= block_count()`.
    pub fn block(&self, index: usize) -> Result<&Block> {
        self.blocks.get(index).ok_or(Error::IndexOutOfBounds {
            index,
            len: self.blocks.len(),
        })
    }

    /// Returns the block at `index` mutably.
    ///
    /// # Errors
    ///
    /// Returns [`Error::IndexOutOfBounds`] when `index >= block_count()`.
    pub fn block_mut(&mut self, index: usize) -> Result<&mut Block> {
        let len = self.blocks.len();
        self.blocks
            .get_mut(index)
            .ok_or(Error::IndexOutOfBounds { index, len })
    }

    /// Returns the paragraph at `index`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::IndexOutOfBounds`] when `index >= block_count()`, or
    /// [`Error::NotAParagraph`] when the block is not a paragraph.
    pub fn paragraph(&self, index: usize) -> Result<&Paragraph> {
        match self.block(index)? {
            Block::Paragraph(paragraph) => Ok(paragraph),
            Block::Media(_) => Err(Error::NotAParagraph(index)),
        }
    }

    /// Returns the paragraph at `index` mutably.
    ///
    /// # Errors
    ///
    /// Returns [`Error::IndexOutOfBounds`] when `index >= block_count()`, or
    /// [`Error::NotAParagraph`] when the block is not a paragraph.
    pub fn paragraph_mut(&mut self, index: usize) -> Result<&mut Paragraph> {
        match self.block_mut(index)? {
            Block::Paragraph(paragraph) => Ok(paragraph),
            Block::Media(_) => Err(Error::NotAParagraph(index)),
        }
    }

    /// Returns the media block at `index`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::IndexOutOfBounds`] when `index >= block_count()`, or
    /// [`Error::NotMedia`] when the block is not media.
    pub fn media(&self, index: usize) -> Result<&MediaBlock> {
        match self.block(index)? {
            Block::Media(media) => Ok(media),
            Block::Paragraph(_) => Err(Error::NotMedia(index)),
        }
    }

    /// Returns the media block at `index` mutably.
    ///
    /// # Errors
    ///
    /// Returns [`Error::IndexOutOfBounds`] when `index >= block_count()`, or
    /// [`Error::NotMedia`] when the block is not media.
    pub fn media_mut(&mut self, index: usize) -> Result<&mut MediaBlock> {
        match self.block_mut(index)? {
            Block::Media(media) => Ok(media),
            Block::Paragraph(_) => Err(Error::NotMedia(index)),
        }
    }

    /// Appends a block.
    ///
    /// # Errors
    ///
    /// Currently infallible, but returns a `Result` so later validation can be
    /// added without changing the signature.
    pub fn push_block(&mut self, block: Block) -> Result<()> {
        self.insert_block(self.blocks.len(), block)
    }

    /// Appends a paragraph.
    ///
    /// # Errors
    ///
    /// See [`Document::push_block`].
    pub fn push_paragraph(&mut self, paragraph: Paragraph) -> Result<()> {
        self.push_block(paragraph.into())
    }

    /// Appends a media block.
    ///
    /// # Errors
    ///
    /// See [`Document::push_block`].
    pub fn push_media(&mut self, media: MediaBlock) -> Result<()> {
        self.push_block(Block::Media(media))
    }

    /// Inserts a block at `index`, shifting later blocks right.
    ///
    /// # Errors
    ///
    /// Returns [`Error::IndexOutOfBounds`] when `index > block_count()`.
    pub fn insert_block(&mut self, index: usize, block: Block) -> Result<()> {
        if index > self.blocks.len() {
            return Err(Error::IndexOutOfBounds {
                index,
                len: self.blocks.len(),
            });
        }
        self.blocks.insert(index, block);
        Ok(())
    }

    /// Removes and returns the block at `index`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::IndexOutOfBounds`] when `index >= block_count()`.
    pub fn remove_block(&mut self, index: usize) -> Result<Block> {
        if index >= self.blocks.len() {
            return Err(Error::IndexOutOfBounds {
                index,
                len: self.blocks.len(),
            });
        }
        Ok(self.blocks.remove(index))
    }

    /// Plain text of the document's paragraphs and media descriptions,
    /// separated by newlines.
    ///
    /// Media blocks contribute their alternative text when present.
    #[must_use]
    pub fn plain_text(&self) -> String {
        let mut text = String::new();
        let mut first = true;
        for block in &self.blocks {
            let content = match block {
                Block::Paragraph(paragraph) => Some(paragraph.text()),
                Block::Media(media) => media.alternative_text().map(str::to_string),
            };
            let Some(content) = content else {
                continue;
            };
            if !first {
                text.push('\n');
            }
            text.push_str(&content);
            first = false;
        }
        text
    }

    /// Validates the document using default [`Limits`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDocument`] or [`Error::LimitExceeded`] when the
    /// document is malformed or too large.
    pub fn validate(&self) -> Result<()> {
        self.validate_with(&Limits::default())
    }

    /// Validates the document using custom [`Limits`].
    ///
    /// Checks block and run counts, total text size, metadata size, text
    /// contents (no NUL characters) and every formatting value.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDocument`] or [`Error::LimitExceeded`] when the
    /// document is malformed or exceeds `limits`.
    pub fn validate_with(&self, limits: &Limits) -> Result<()> {
        let mut total_text_bytes = 0usize;
        validate_blocks(&self.blocks, limits, &mut total_text_bytes, "document")?;
        validate_blocks(&self.header, limits, &mut total_text_bytes, "header")?;
        validate_blocks(&self.footer, limits, &mut total_text_bytes, "footer")?;

        self.metadata.validate(limits.max_metadata_bytes)?;
        self.background.validate(limits.max_metadata_bytes)?;
        if let Some(border) = &self.border {
            border.validate()?;
        }
        Ok(())
    }
}

fn validate_blocks(
    blocks: &[Block],
    limits: &Limits,
    total_text_bytes: &mut usize,
    label: &str,
) -> Result<()> {
    if blocks.len() > limits.max_blocks {
        return Err(Error::LimitExceeded(format!(
            "{label} has {} blocks (maximum {})",
            blocks.len(),
            limits.max_blocks
        )));
    }

    for (index, block) in blocks.iter().enumerate() {
        match block {
            Block::Paragraph(paragraph) => {
                let paragraph_bytes = paragraph.validate_with(index, limits)?;
                *total_text_bytes = (*total_text_bytes)
                    .checked_add(paragraph_bytes)
                    .ok_or_else(|| Error::LimitExceeded("text size overflow".into()))?;
                if *total_text_bytes > limits.max_total_text_bytes {
                    return Err(Error::LimitExceeded(format!(
                        "document text exceeds {} bytes",
                        limits.max_total_text_bytes
                    )));
                }
            }
            Block::Media(media) => media.validate()?,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatting::CharacterFormat;
    use crate::media::MediaRef;

    fn sample_document() -> Document {
        let mut document = Document::new();

        let mut first = Paragraph::new();
        first
            .push_text("Hello", CharacterFormat::default())
            .unwrap();
        first
            .push_text(" world", CharacterFormat::default().with_bold(true))
            .unwrap();

        let mut second = Paragraph::new();
        second
            .push_text("Second paragraph", CharacterFormat::default())
            .unwrap();

        document.push_paragraph(first).unwrap();
        document.push_paragraph(second).unwrap();
        document
    }

    #[test]
    fn plain_text_joins_blocks_with_newlines() {
        assert_eq!(
            sample_document().plain_text(),
            "Hello world\nSecond paragraph"
        );
    }

    #[test]
    fn block_operations_check_bounds() {
        let mut document = sample_document();
        assert!(document.block(2).is_err());
        assert!(document.insert_block(3, Paragraph::new().into()).is_err());

        let removed = document.remove_block(0).unwrap();
        assert_eq!(removed.as_paragraph().unwrap().text(), "Hello world");
        assert_eq!(document.block_count(), 1);
        assert!(document.remove_block(5).is_err());
    }

    #[test]
    fn paragraph_accessors_check_bounds() {
        let mut document = sample_document();
        assert_eq!(document.paragraph(1).unwrap().text(), "Second paragraph");
        document.paragraph_mut(0).unwrap().clear();
        assert!(document.paragraph(0).unwrap().is_empty());
        assert!(document.paragraph(9).is_err());
    }

    #[test]
    fn validation_rejects_too_many_blocks() {
        let limits = Limits {
            max_blocks: 1,
            ..Limits::default()
        };
        let document = sample_document();
        assert!(matches!(
            document.validate_with(&limits),
            Err(Error::LimitExceeded(_))
        ));
    }

    #[test]
    fn validation_rejects_oversized_metadata() {
        let limits = Limits {
            max_metadata_bytes: 3,
            ..Limits::default()
        };
        let mut document = Document::new();
        document.metadata_mut().title = Some("long title".into());
        assert!(matches!(
            document.validate_with(&limits),
            Err(Error::LimitExceeded(_))
        ));
    }

    #[test]
    fn from_blocks_validates() {
        let document = Document::from_blocks(vec![Paragraph::new().into()]).unwrap();
        assert_eq!(document.block_count(), 1);
    }

    #[test]
    fn media_blocks_are_addressable() {
        let mut document = Document::new();
        document.push_paragraph(Paragraph::new()).unwrap();
        document
            .push_media(
                MediaBlock::new(MediaRef::image("logo.png"))
                    .with_width_pt(20.0)
                    .with_height_pt(10.0),
            )
            .unwrap();

        assert!(document.paragraph(1).is_err());
        assert!(document.media(1).is_ok());
        assert!(document.media(0).is_err());
        assert_eq!(document.block_count(), 2);
        assert_eq!(document.plain_text(), "");
        document.validate().unwrap();
    }
}
