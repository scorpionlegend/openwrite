//! HTML support.
//!
//! Import converts sanitized HTML into the OpenWrite document model. Export
//! is implemented in a later step.

mod import;

pub use import::{from_html, from_html_with_limits};
