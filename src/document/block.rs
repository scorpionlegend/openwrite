//! Top-level document blocks.

use serde::{Deserialize, Serialize};

use crate::document::Paragraph;
use crate::media::MediaBlock;

/// A top-level block in a document.
///
/// The enum is non-exhaustive. Tables, headers and other block types are
/// planned for later phases.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
#[non_exhaustive]
pub enum Block {
    /// A paragraph of inline content.
    Paragraph(Paragraph),
    /// A block-level image or embedded media item.
    Media(MediaBlock),
}

impl Block {
    /// Returns the paragraph, if this block is a paragraph.
    #[must_use]
    pub fn as_paragraph(&self) -> Option<&Paragraph> {
        match self {
            Self::Paragraph(paragraph) => Some(paragraph),
            Self::Media(_) => None,
        }
    }

    /// Returns the paragraph mutably, if this block is a paragraph.
    pub fn as_paragraph_mut(&mut self) -> Option<&mut Paragraph> {
        match self {
            Self::Paragraph(paragraph) => Some(paragraph),
            Self::Media(_) => None,
        }
    }
}

impl From<Paragraph> for Block {
    fn from(paragraph: Paragraph) -> Self {
        Self::Paragraph(paragraph)
    }
}
