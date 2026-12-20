//! Backend interface for GUI frameworks.
//!
//! Backends translate [`DisplayCommand`] values into their own drawing
//! primitives. The engine provides the commands; it has no GUI dependency.

use crate::layout::{DisplayCommand, DisplayList};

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
}

/// Sends every command in `display_list` to `backend`, in order.
///
/// # Errors
///
/// Returns the first error reported by the backend.
pub fn render<B: RenderBackend>(
    display_list: &DisplayList,
    backend: &mut B,
) -> Result<(), B::Error> {
    for command in display_list.commands() {
        backend.draw(command)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DocumentLayout;
    use std::convert::Infallible;

    #[derive(Default)]
    struct RecordingBackend {
        commands: Vec<DisplayCommand>,
    }

    impl RenderBackend for RecordingBackend {
        type Error = Infallible;

        fn draw(&mut self, command: &DisplayCommand) -> Result<(), Self::Error> {
            self.commands.push(command.clone());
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
}
