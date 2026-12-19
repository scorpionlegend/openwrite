//! Selections and carets.

use crate::document::Document;
use crate::editing::Position;

/// A selection with a fixed anchor and a movable focus.
///
/// The focus is the caret. When `anchor == focus` the selection is collapsed
/// and behaves as a cursor. A non-collapsed selection can run forwards or
/// backwards; [`Selection::start`] and [`Selection::end`] always return the
/// earlier and later ends in document order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Selection {
    anchor: Position,
    focus: Position,
}

/// Direction of a non-collapsed selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SelectionDirection {
    /// The selection is collapsed (a caret).
    None,
    /// The focus is after the anchor.
    Forward,
    /// The focus is before the anchor.
    Backward,
}

impl Selection {
    /// A collapsed selection (caret) at `position`.
    #[must_use]
    pub const fn caret(position: Position) -> Self {
        Self {
            anchor: position,
            focus: position,
        }
    }

    /// Creates a selection from an anchor and focus.
    #[must_use]
    pub const fn new(anchor: Position, focus: Position) -> Self {
        Self { anchor, focus }
    }

    /// The fixed end of the selection.
    #[must_use]
    pub const fn anchor(self) -> Position {
        self.anchor
    }

    /// The movable end; also the caret position.
    #[must_use]
    pub const fn focus(self) -> Position {
        self.focus
    }

    /// Whether the selection is collapsed.
    #[must_use]
    pub fn is_collapsed(self) -> bool {
        self.anchor == self.focus
    }

    /// The earlier end in document order.
    #[must_use]
    pub fn start(self) -> Position {
        self.anchor.min(self.focus)
    }

    /// The later end in document order.
    #[must_use]
    pub fn end(self) -> Position {
        self.anchor.max(self.focus)
    }

    /// Direction from the anchor to the focus.
    #[must_use]
    pub fn direction(self) -> SelectionDirection {
        if self.is_collapsed() {
            SelectionDirection::None
        } else if self.focus > self.anchor {
            SelectionDirection::Forward
        } else {
            SelectionDirection::Backward
        }
    }

    /// Whether both ends are valid positions in `document`.
    #[must_use]
    pub fn is_valid_in(self, document: &Document) -> bool {
        self.anchor.is_valid_in(document) && self.focus.is_valid_in(document)
    }

    /// Clamps both ends into `document`, preserving direction.
    #[must_use]
    pub fn clamp_to(self, document: &Document) -> Self {
        Self {
            anchor: self.anchor.clamp_to(document),
            focus: self.focus.clamp_to(document),
        }
    }

    /// Selects the entire document.
    #[must_use]
    pub fn all(document: &Document) -> Self {
        Self::new(Position::START, Position::end_of(document))
    }

    /// Moves the caret, collapsing the selection.
    #[must_use]
    pub fn moved_to(self, position: Position) -> Self {
        Self::caret(position)
    }

    /// Extends the selection to `position`, keeping the anchor.
    #[must_use]
    pub fn extended_to(self, position: Position) -> Self {
        Self {
            anchor: self.anchor,
            focus: position,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CharacterFormat, Document, Paragraph};

    fn document() -> Document {
        let mut document = Document::new();
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text("hello", CharacterFormat::default())
            .unwrap();
        document.push_paragraph(paragraph).unwrap();
        document
    }

    #[test]
    fn caret_is_collapsed() {
        let selection = Selection::caret(Position::new(0, 2));
        assert!(selection.is_collapsed());
        assert_eq!(selection.direction(), SelectionDirection::None);
        assert_eq!(selection.start(), Position::new(0, 2));
        assert_eq!(selection.end(), Position::new(0, 2));
    }

    #[test]
    fn forward_selection_orders_ends() {
        let selection = Selection::new(Position::new(0, 1), Position::new(0, 4));
        assert!(!selection.is_collapsed());
        assert_eq!(selection.direction(), SelectionDirection::Forward);
        assert_eq!(selection.start(), Position::new(0, 1));
        assert_eq!(selection.end(), Position::new(0, 4));
    }

    #[test]
    fn backward_selection_orders_ends() {
        let selection = Selection::new(Position::new(0, 4), Position::new(0, 1));
        assert_eq!(selection.direction(), SelectionDirection::Backward);
        assert_eq!(selection.start(), Position::new(0, 1));
        assert_eq!(selection.end(), Position::new(0, 4));
    }

    #[test]
    fn selection_spanning_blocks_orders_correctly() {
        let selection = Selection::new(Position::new(1, 0), Position::new(0, 3));
        assert_eq!(selection.start(), Position::new(0, 3));
        assert_eq!(selection.end(), Position::new(1, 0));
    }

    #[test]
    fn extended_selection_keeps_anchor() {
        let selection = Selection::caret(Position::new(0, 2)).extended_to(Position::new(0, 5));
        assert_eq!(selection.anchor(), Position::new(0, 2));
        assert_eq!(selection.focus(), Position::new(0, 5));
        assert_eq!(selection.direction(), SelectionDirection::Forward);
    }

    #[test]
    fn select_all_covers_document() {
        let document = document();
        let selection = Selection::all(&document);
        assert_eq!(selection.start(), Position::START);
        assert_eq!(selection.end(), Position::new(0, 5));
        assert!(selection.is_valid_in(&document));
    }

    #[test]
    fn clamp_validates_both_ends() {
        let document = document();
        let selection =
            Selection::new(Position::new(9, 9), Position::new(0, 99)).clamp_to(&document);
        assert_eq!(selection.anchor(), Position::new(0, 5));
        assert_eq!(selection.focus(), Position::new(0, 5));
        assert!(selection.is_valid_in(&document));
    }
}
