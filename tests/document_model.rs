//! Integration tests for the public document API.

use openwrite::{
    Block, CharacterFormat, Color, Document, Error, Limits, Paragraph, ParagraphFormat,
    TextAlignment, from_json, to_json,
};

#[test]
fn build_edit_serialize_and_reload() -> openwrite::Result<()> {
    let mut document = Document::new();
    document.metadata_mut().title = Some("Integration".into());

    let mut heading =
        Paragraph::with_format(ParagraphFormat::default().with_alignment(TextAlignment::Center));
    heading.push_text(
        "Heading",
        CharacterFormat::default()
            .with_bold(true)
            .with_font_size_pt(18.0),
    )?;
    document.push_paragraph(heading)?;

    let mut body = Paragraph::new();
    body.push_text("Colored ", CharacterFormat::default())?;
    body.push_text(
        "text",
        CharacterFormat::default().with_color(Color::rgb(200, 0, 0)),
    )?;
    document.push_paragraph(body)?;

    // Structural edit: insert before the body paragraph.
    document.insert_block(1, Block::from(Paragraph::new()))?;
    assert_eq!(document.block_count(), 3);
    document.remove_block(1)?;
    assert_eq!(document.block_count(), 2);

    // Mutate a paragraph through the public accessor.
    document
        .paragraph_mut(1)?
        .push_text("!", CharacterFormat::default().with_underline(true))?;

    let json = to_json(&document)?;
    let reloaded = from_json(&json)?;

    assert_eq!(reloaded, document);
    assert_eq!(reloaded.plain_text(), "Heading\nColored text!");
    Ok(())
}

#[test]
fn invalid_indices_return_errors() {
    let mut document = Document::new();
    assert!(matches!(
        document.block(0),
        Err(Error::IndexOutOfBounds { index: 0, len: 0 })
    ));
    assert!(document.remove_block(3).is_err());
    assert!(document.paragraph(1).is_err());
}

#[test]
fn custom_limits_are_enforced() {
    let limits = Limits {
        max_runs_per_paragraph: 1,
        ..Limits::default()
    };

    let mut paragraph = Paragraph::new();
    paragraph
        .push_text("one", CharacterFormat::default())
        .unwrap();
    paragraph
        .push_text("two", CharacterFormat::default().with_bold(true))
        .unwrap();

    let document = Document::from_blocks(vec![Block::from(paragraph)]).unwrap();
    assert!(document.validate_with(&limits).is_err());
}

#[test]
fn malformed_html_is_not_silently_accepted() {
    // Placeholder for the HTML engine: JSON is the only supported format today,
    // so HTML input is rejected with a JSON parse error rather than guessed at.
    assert!(from_json("<p>hello</p>").is_err());
}
