//! A complete view of a laid-out document for rendering backends.

use crate::document::Document;
use crate::editing::{Position, Selection};
use crate::errors::Result;
use crate::layout::{DisplayList, DocumentLayout, LayoutOptions, Rect};
use crate::typography::TextShaper;

/// Everything a GUI backend needs to paint a document and place its caret.
///
/// A view owns the layout and the display list derived from it, and forwards
/// caret and selection geometry queries.
#[derive(Debug, Clone, PartialEq)]
pub struct DocumentView {
    layout: DocumentLayout,
    display_list: DisplayList,
}

impl DocumentView {
    /// Builds a view from an existing layout.
    #[must_use]
    pub fn new(layout: DocumentLayout) -> Self {
        let display_list = layout.display_list();
        Self {
            layout,
            display_list,
        }
    }

    /// The underlying layout.
    #[must_use]
    pub fn layout(&self) -> &DocumentLayout {
        &self.layout
    }

    /// Painting commands for this view.
    #[must_use]
    pub fn display_list(&self) -> &DisplayList {
        &self.display_list
    }

    /// Width in typographic points.
    #[must_use]
    pub fn width(&self) -> f32 {
        self.layout.width()
    }

    /// Height in typographic points.
    #[must_use]
    pub fn height(&self) -> f32 {
        self.layout.height()
    }

    /// The caret rectangle for a body position.
    #[must_use]
    pub fn caret_rect(&self, position: Position) -> Option<Rect> {
        self.layout.caret_rect(position)
    }

    /// Highlight rectangles for a selection.
    #[must_use]
    pub fn selection_rects(&self, selection: Selection) -> Vec<Rect> {
        self.layout.selection_rects(selection)
    }
}

impl Document {
    /// Lays the document out and builds a rendering view.
    ///
    /// # Errors
    ///
    /// Returns an error when layout options are invalid or layout fails.
    pub fn view(&self, shaper: &TextShaper, options: &LayoutOptions) -> Result<DocumentView> {
        Ok(DocumentView::new(self.layout(shaper, options)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CharacterFormat, FontManager, Paragraph, Position};

    #[test]
    fn empty_view_has_clip_commands_only() {
        let view = DocumentView::new(DocumentLayout::default());
        assert_eq!(view.width(), 0.0);
        assert_eq!(view.height(), 0.0);
        assert_eq!(view.display_list().commands().len(), 2);
        assert!(view.caret_rect(Position::START).is_none());
    }

    #[test]
    fn document_view_exposes_geometry() {
        let shaper = TextShaper::with_system_fonts();
        if shaper.fonts().is_empty() {
            return;
        }

        let mut document = Document::new();
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text("Hello", CharacterFormat::default())
            .unwrap();
        document.push_paragraph(paragraph).unwrap();

        let view = document.view(&shaper, &LayoutOptions::new(300.0)).unwrap();

        assert!(view.width() > 0.0);
        assert!(view.height() > 0.0);
        assert!(view.caret_rect(Position::new(0, 0)).is_some());
        assert!(!view.display_list().commands().is_empty());
    }

    #[test]
    fn view_with_empty_shaper_still_has_page_clip() {
        let shaper = TextShaper::new(FontManager::new());
        let document = Document::new();
        let view = document.view(&shaper, &LayoutOptions::new(100.0)).unwrap();
        assert_eq!(view.display_list().commands().len(), 2);
    }
}
