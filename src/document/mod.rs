//! The core document model.

mod block;
mod limits;
mod metadata;
mod paragraph;

pub use block::Block;
pub use limits::Limits;
pub use metadata::DocumentMetadata;
pub use paragraph::{Inline, Paragraph, TextRun};

use serde::{Deserialize, Serialize};

use crate::errors::{Error, Result};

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
            metadata: DocumentMetadata::default(),
            blocks,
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

    /// Plain text of the document, with blocks separated by newlines.
    #[must_use]
    pub fn plain_text(&self) -> String {
        let mut text = String::new();
        for (index, block) in self.blocks.iter().enumerate() {
            if index > 0 {
                text.push('\n');
            }
            match block {
                Block::Paragraph(paragraph) => text.push_str(&paragraph.text()),
            }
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
        if self.blocks.len() > limits.max_blocks {
            return Err(Error::LimitExceeded(format!(
                "document has {} blocks (maximum {})",
                self.blocks.len(),
                limits.max_blocks
            )));
        }

        let mut total_text_bytes = 0usize;
        for (index, block) in self.blocks.iter().enumerate() {
            match block {
                Block::Paragraph(paragraph) => {
                    let paragraph_bytes = paragraph.validate_with(index, limits)?;
                    total_text_bytes = total_text_bytes
                        .checked_add(paragraph_bytes)
                        .ok_or_else(|| Error::LimitExceeded("text size overflow".into()))?;
                    if total_text_bytes > limits.max_total_text_bytes {
                        return Err(Error::LimitExceeded(format!(
                            "document text exceeds {} bytes",
                            limits.max_total_text_bytes
                        )));
                    }
                }
            }
        }

        self.metadata.validate(limits.max_metadata_bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatting::CharacterFormat;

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
}
