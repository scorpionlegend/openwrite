//! Editing state: cursor and selection positions.
//!
//! Editing operates on positions rather than raw string indices. A
//! [`Position`] names a block and a UTF-8 byte offset inside that block's text;
//! a [`Selection`] pairs two positions to represent a caret or a range.

mod clipboard;
mod composition;
mod edit;
mod editor;
mod format;
mod history;
mod keyboard;
mod navigation;
mod position;
mod selection;

use crate::errors::Error;

pub use clipboard::ClipboardContent;
pub use composition::Composition;
pub use editor::Editor;
pub use format::{CharacterFormatChange, FormatRange, ParagraphFormatChange};
pub use history::{DEFAULT_HISTORY_LIMIT, History};
pub use keyboard::{KeyboardCommand, KeyboardResult};
pub use navigation::Movement;
pub use position::Position;
pub use selection::{Selection, SelectionDirection};

pub(crate) fn invalid_position(position: Position) -> Error {
    Error::InvalidPosition {
        block: position.block(),
        offset: position.offset(),
    }
}
