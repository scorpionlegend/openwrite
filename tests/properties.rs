//! Property-based tests for invariants that example tests cannot cover.
//!
//! Run with `cargo test --test properties`.

use openwrite::{
    CharacterFormat, Document, DocumentTemplate, FontManager, History, KeyboardCommand,
    LayoutOptions, Movement, Paragraph, Position, Selection, TextShaper, from_html, from_json,
    to_json,
};
use proptest::prelude::*;

fn safe_text(max: usize) -> impl Strategy<Value = String> {
    proptest::collection::vec(any::<char>(), 0..max).prop_map(|chars| {
        chars
            .into_iter()
            .filter(|character| *character != '\0')
            .collect()
    })
}

fn simple_command() -> impl Strategy<Value = KeyboardCommand> {
    prop_oneof![
        safe_text(8).prop_map(|text| KeyboardCommand::InsertText {
            text,
            format: CharacterFormat::default(),
        }),
        Just(KeyboardCommand::Backspace),
        Just(KeyboardCommand::Delete),
        Just(KeyboardCommand::InsertParagraphBreak),
        Just(KeyboardCommand::Move(Movement::CharLeft)),
        Just(KeyboardCommand::Move(Movement::CharRight)),
        Just(KeyboardCommand::Move(Movement::WordLeft)),
        Just(KeyboardCommand::Extend(Movement::WordRight)),
        Just(KeyboardCommand::Move(Movement::ParagraphUp)),
        Just(KeyboardCommand::Move(Movement::ParagraphDown)),
        Just(KeyboardCommand::SelectAll),
    ]
}

proptest! {
    #[test]
    fn document_json_roundtrip(text in safe_text(200)) {
        let mut document = Document::new();
        let mut paragraph = Paragraph::new();
        paragraph.push_text(&text, CharacterFormat::default()).unwrap();
        document.push_paragraph(paragraph).unwrap();

        let json = to_json(&document).unwrap();
        let decoded = from_json(&json).unwrap();
        prop_assert_eq!(decoded, document);
    }

    #[test]
    fn arbitrary_json_input_never_panics(input in any::<String>()) {
        let _ = from_json(&input);
    }

    #[test]
    fn arbitrary_html_input_never_panics(input in any::<String>()) {
        let _ = from_html(&input);
    }

    #[test]
    fn arbitrary_template_json_never_panics(input in any::<String>()) {
        let _ = DocumentTemplate::from_json(&input);
    }

    #[test]
    fn keyboard_commands_keep_document_valid(
        text in safe_text(60),
        commands in prop::collection::vec(simple_command(), 0..30),
    ) {
        let mut document = Document::new();
        let mut paragraph = Paragraph::new();
        paragraph.push_text(&text, CharacterFormat::default()).unwrap();
        document.push_paragraph(paragraph).unwrap();

        let mut selection = Selection::caret(Position::START);
        let mut history = History::with_limit(16);
        for command in commands {
            if let Ok(result) = history.apply_keyboard(&mut document, selection, command) {
                selection = result.selection();
            }
        }

        prop_assert!(document.validate().is_ok());
    }

    #[test]
    fn layout_produces_finite_geometry(text in safe_text(100), width in 20.0f32..400.0) {
        let shaper = TextShaper::new(FontManager::new());
        let mut document = Document::new();
        let mut paragraph = Paragraph::new();
        paragraph.push_text(&text, CharacterFormat::default()).unwrap();
        document.push_paragraph(paragraph).unwrap();

        let layout = document.layout(&shaper, &LayoutOptions::new(width)).unwrap();
        prop_assert!(layout.height().is_finite());

        for block in layout.blocks() {
            prop_assert!(block.rect.height.is_finite());
            for line in &block.lines {
                prop_assert!(line.rect.y.is_finite());
                prop_assert!(line.rect.height.is_finite());
                prop_assert!(line.rect.width.is_finite());
                for run in &line.runs {
                    for glyph in &run.glyphs {
                        prop_assert!(glyph.x.is_finite());
                        prop_assert!(glyph.y.is_finite());
                    }
                }
            }
        }
    }

    #[test]
    fn insert_then_delete_restores_text(prefix in safe_text(60), inserted in safe_text(60)) {
        let mut paragraph = Paragraph::new();
        paragraph.push_text(&prefix, CharacterFormat::default()).unwrap();
        let offset = paragraph.text_len_bytes();

        paragraph
            .insert_text(
                offset,
                &inserted,
                CharacterFormat::default().with_bold(true),
            )
            .unwrap();
        paragraph.delete_range(offset, offset + inserted.len()).unwrap();

        prop_assert_eq!(paragraph.text(), prefix);
    }
}
