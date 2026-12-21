//! Backend interface for GUI frameworks.
//!
//! Backends translate [`DisplayCommand`] values into their own drawing
//! primitives. The engine provides the commands; it has no GUI dependency.

use crate::layout::{DisplayCommand, DisplayList, DisplayText};

/// A rendering backend that consumes display-list commands.
///
/// Implement this trait for a GUI framework adapter (Slint, egui, iced, a
/// custom canvas, or an export target). Drawing is driven by [`render`].
pub trait RenderBackend {
    /// Backend-specific error type.
    type Error;

    /// Draws one command.
    ///
    /// # Errors
    ///
    /// Returns a backend-specific error when drawing fails.
    fn draw(&mut self, command: &DisplayCommand) -> Result<(), Self::Error>;

    /// Draws a text command together with its source text.
    ///
    /// The default implementation ignores the source and forwards the command
    /// to [`RenderBackend::draw`], so existing backends keep working.
    /// Backends that rasterize or lay out text themselves can override this
    /// to avoid holding the document.
    ///
    /// # Errors
    ///
    /// Returns a backend-specific error when drawing fails.
    fn draw_text(&mut self, text: &DisplayText, source: &str) -> Result<(), Self::Error> {
        let _ = source;
        self.draw(&DisplayCommand::DrawText(text.clone()))
    }
}

/// Sends every command in `display_list` to `backend`, in order.
///
/// Text commands with known source text are delivered through
/// [`RenderBackend::draw_text`]; everything else goes through
/// [`RenderBackend::draw`].
///
/// # Errors
///
/// Returns the first error reported by the backend.
pub fn render<B: RenderBackend>(
    display_list: &DisplayList,
    backend: &mut B,
) -> Result<(), B::Error> {
    for (command, source) in display_list.iter_with_source() {
        match (command, source) {
            (DisplayCommand::DrawText(text), Some(source)) => backend.draw_text(text, source)?,
            _ => backend.draw(command)?,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CharacterFormat, Document, DocumentLayout, LayoutOptions, Paragraph, TextShaper};
    use std::convert::Infallible;

    #[derive(Default)]
    struct RecordingBackend {
        commands: Vec<DisplayCommand>,
        texts: Vec<(String, std::ops::Range<usize>)>,
    }

    impl RenderBackend for RecordingBackend {
        type Error = Infallible;

        fn draw(&mut self, command: &DisplayCommand) -> Result<(), Self::Error> {
            self.commands.push(command.clone());
            Ok(())
        }

        fn draw_text(&mut self, text: &DisplayText, source: &str) -> Result<(), Self::Error> {
            self.texts
                .push((source.to_string(), text.text_range.clone()));
            Ok(())
        }
    }

    #[test]
    fn render_visits_every_command_in_order() {
        let display_list = DocumentLayout::default().display_list();
        let mut backend = RecordingBackend::default();

        render(&display_list, &mut backend).unwrap();

        assert_eq!(backend.commands, display_list.commands());
    }

    #[test]
    fn render_passes_source_text_to_text_commands() {
        let shaper = TextShaper::with_system_fonts();
        if shaper.fonts().is_empty() {
            return;
        }

        let mut document = Document::new();
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text("hello", CharacterFormat::default())
            .unwrap();
        document.push_paragraph(paragraph).unwrap();
        let layout = document
            .layout(&shaper, &LayoutOptions::new(300.0))
            .unwrap();

        let mut backend = RecordingBackend::default();
        render(&layout.display_list(), &mut backend).unwrap();

        assert!(
            backend
                .texts
                .iter()
                .any(|(source, _)| source.contains("hello"))
        );
    }
}
