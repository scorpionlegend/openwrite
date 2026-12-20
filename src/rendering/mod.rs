//! GUI backend interfaces.
//!
//! The engine is GUI-independent. A frontend builds a
//! [`DocumentView`](crate::DocumentView) and walks its display list with a
//! [`RenderBackend`](crate::RenderBackend) implementation. Adapters for Slint
//! and other frameworks live in the application, not in the core engine.

mod backend;
mod view;

pub use backend::{RenderBackend, render};
pub use view::DocumentView;
