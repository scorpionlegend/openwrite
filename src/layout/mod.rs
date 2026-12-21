//! GUI-independent document layout.
//!
//! The layout engine turns a [`Document`](crate::Document) into positioned
//! block, line and glyph boxes using a [`TextShaper`](crate::TextShaper). No
//! GUI framework is involved; rendering backends consume the resulting
//! [`DocumentLayout`].

mod display_list;
mod engine;
mod geometry;
mod hit_test;
mod model;
mod selection_geometry;

pub use display_list::{DisplayCommand, DisplayGlyph, DisplayList, DisplayText};
pub use engine::LayoutOptions;
pub use geometry::Rect;
pub use model::{BlockBox, DocumentLayout, LineBox, PositionedGlyph, PositionedRun};
