#![no_main]

use libfuzzer_sys::fuzz_target;
use openwrite::{
    CharacterFormat, Document, History, KeyboardCommand, Movement, Paragraph, Position, Selection,
};

fuzz_target!(|data: &[u8]| {
    let Ok(input) = std::str::from_utf8(data) else {
        return;
    };
    let text: String = input.chars().take(4096).filter(|ch| *ch != '\0').collect();

    let mut document = Document::new();
    let mut paragraph = Paragraph::new();
    for ch in text.chars() {
        let _ = paragraph.push_text(&ch.to_string(), CharacterFormat::default());
    }
    let _ = document.push_paragraph(paragraph);

    let mut selection = Selection::caret(Position::START);
    let mut history = History::with_limit(8);
    for command in [
        KeyboardCommand::Backspace,
        KeyboardCommand::Delete,
        KeyboardCommand::Move(Movement::CharLeft),
        KeyboardCommand::Move(Movement::CharRight),
        KeyboardCommand::Extend(Movement::WordRight),
        KeyboardCommand::InsertParagraphBreak,
    ] {
        if let Ok(result) = history.apply_keyboard(&mut document, selection, command) {
            selection = result.selection();
        }
    }

    let _ = document.validate();
});
