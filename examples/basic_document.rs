//! Builds a small document, prints its plain text and serializes it to JSON.
//!
//! Run with:
//!
//! ```text
//! cargo run --example basic_document
//! ```

use openwrite::{CharacterFormat, Color, Document, Paragraph, ParagraphFormat, TextAlignment};

fn main() -> openwrite::Result<()> {
    let mut document = Document::new();
    document.metadata_mut().title = Some("OpenWrite example".into());

    let mut intro =
        Paragraph::with_format(ParagraphFormat::default().with_alignment(TextAlignment::Center));
    intro.push_text(
        "OpenWrite",
        CharacterFormat::default()
            .with_bold(true)
            .with_font_size_pt(24.0),
    )?;
    document.push_paragraph(intro)?;

    let mut body = Paragraph::new();
    body.push_text("A ", CharacterFormat::default())?;
    body.push_text(
        "pure-Rust",
        CharacterFormat::default()
            .with_italic(true)
            .with_color(Color::rgb(0, 128, 255)),
    )?;
    body.push_text(" rich-text engine.", CharacterFormat::default())?;
    document.push_paragraph(body)?;

    println!("Plain text:\n{}\n", document.plain_text());
    println!("JSON:\n{}", openwrite::to_json_pretty(&document)?);

    Ok(())
}
