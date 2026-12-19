//! Document-level metadata.

use serde::{Deserialize, Serialize};

use crate::errors::{Error, Result};

/// Descriptive metadata attached to a [`Document`](crate::Document).
///
/// All fields are optional. The engine deliberately avoids a date/time
/// dependency; applications may store timestamps in `created` and `modified`
/// as ISO 8601 strings.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DocumentMetadata {
    /// Document title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Author or creator.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// Subject or short description.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    /// BCP 47 language tag, for example `"en-US"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// Creation timestamp, if known. Stored as an opaque string.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created: Option<String>,
    /// Last-modification timestamp, if known. Stored as an opaque string.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modified: Option<String>,
}

impl DocumentMetadata {
    /// Creates empty metadata.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn validate(&self, max_bytes: usize) -> Result<()> {
        let fields = [
            ("title", &self.title),
            ("author", &self.author),
            ("subject", &self.subject),
            ("language", &self.language),
            ("created", &self.created),
            ("modified", &self.modified),
        ];

        for (name, value) in fields {
            if let Some(value) = value {
                if value.len() > max_bytes {
                    return Err(Error::LimitExceeded(format!(
                        "metadata field `{name}` exceeds {max_bytes} bytes"
                    )));
                }
                if value.contains('\0') {
                    return Err(Error::InvalidDocument(format!(
                        "metadata field `{name}` must not contain NUL"
                    )));
                }
            }
        }

        Ok(())
    }
}
