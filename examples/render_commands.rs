//! Prints the display-list commands for a sample document.
//!
//! This is the shape of a GUI backend: implement [`RenderBackend`] and forward
//! each command to the framework's drawing API. A Slint backend would map the
//! same commands onto Slint items instead of printing them.
//!
//! Run with:
//!
//! ```text
//! cargo run --example render_commands
//! ```

use openwrite::{
    Border, CharacterFormat, Color, DisplayCommand, Document, LayoutOptions, Paragraph,
    RenderBackend, TextShaper, render,
};

struct ConsoleBackend;

impl RenderBackend for ConsoleBackend {
    type Error = std::convert::Infallible;

    fn draw(&mut self, command: &DisplayCommand) -> Result<(), Self::Error> {
        match command {
            DisplayCommand::FillRect { rect, color } => {
                println!("fill {rect:?} with {color:?}");
            }
            DisplayCommand::DrawBorder {
                rect,
                width,
                color,
                style,
            } => {
                println!("border {rect:?} {width}pt {color:?} {style:?}");
            }
            DisplayCommand::DrawBackgroundImage { rect, source, .. } => {
                println!("background image {source} in {rect:?}");
            }
            DisplayCommand::DrawMedia {
                rect,
                media,
                animation,
                ..
            } => {
                println!(
                    "media {} ({:?}) in {rect:?}, animated: {}",
                    media.source(),
                    media.kind(),
                    animation.is_some()
                );
            }
            DisplayCommand::DrawText(text) => {
                let origin = text.glyphs.first().map(|glyph| (glyph.x, glyph.y));
                println!(
                    "text {:?} at {origin:?} ({} glyphs, {}pt)",
                    text.text_range,
                    text.glyphs.len(),
                    text.size_pt
                );
            }
            DisplayCommand::PushClip { rect } => println!("push clip {rect:?}"),
            DisplayCommand::PopClip => println!("pop clip"),
            _ => println!("unsupported command"),
        }
        Ok(())
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let shaper = TextShaper::with_system_fonts();

    let mut document = Document::new();

    let mut paragraph = Paragraph::new();
    paragraph.push_text("Hello, ", CharacterFormat::default())?;
    paragraph.push_text(
        "world",
        CharacterFormat::default()
            .with_bold(true)
            .with_color(Color::rgb(0, 128, 255)),
    )?;
    document.push_paragraph(paragraph)?;

    document.background_mut().color = Some(Color::rgb(250, 250, 245));
    document.set_border(Some(Border::new(1.0).with_padding_pt(12.0)))?;

    let view = document.view(&shaper, &LayoutOptions::new(360.0))?;
    let mut backend = ConsoleBackend;
    render(view.display_list(), &mut backend)?;

    Ok(())
}
