//! Editing state: cursor and selection positions.
//!
//! Editing operates on positions rather than raw string indices. A
//! [`Position`] names a block and a UTF-8 byte offset inside that block's text;
//! a [`Selection`] pairs two positions to represent a caret or a range.

mod edit;
mod position;
mod selection;

pub use position::Position;
pub use selection::{Selection, SelectionDirection};
