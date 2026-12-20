//! Interactive rich-text editing demo.
//!
//! A command-driven editor that exercises the engine: typing, caret/selection
//! movement, formatting, lists, undo/redo, clipboard content and media blocks.
//!
//! Run with:
//!
//! ```text
//! cargo run --example editor_demo
//! ```
//!
//! Type plain text to insert it at the caret. Lines starting with `/` are
//! commands; use `/help` for the list. `/quit` exits.

use std::io::{self, Write};

use openwrite::{
    Block, CharacterFormat, CharacterFormatChange, ClipboardContent, Color, Document, Error,
    History, KeyboardCommand, LineSpacing, ListFormat, ListKind, MediaBlock, MediaRef, Movement,
    ParagraphFormatChange, Position, Selection, TextAlignment, to_html, to_json_pretty,
};

fn main() -> openwrite::Result<()> {
    let mut demo = Demo::new();
    demo.render();

    let stdin = io::stdin();
    let mut line = String::new();

    loop {
        print!("edit> ");
        io::stdout().flush()?;
        line.clear();

        if stdin.read_line(&mut line)? == 0 {
            break;
        }

        let input = line.trim_end_matches(['\r', '\n']);
        if input.is_empty() {
            continue;
        }

        match demo.execute(input) {
            Ok(true) => demo.render(),
            Ok(false) => break,
            Err(error) => {
                println!("error: {error}");
                demo.render();
            }
        }
    }

    println!("bye");
    Ok(())
}

struct Demo {
    document: Document,
    selection: Selection,
    history: History,
    typing: CharacterFormat,
    clipboard: Option<ClipboardContent>,
}

impl Demo {
    fn new() -> Self {
        Self {
            document: Document::new(),
            selection: Selection::caret(Position::START),
            history: History::new(),
            typing: CharacterFormat::default(),
            clipboard: None,
        }
    }

    fn execute(&mut self, input: &str) -> openwrite::Result<bool> {
        if !input.starts_with('/') {
            return self.insert(input).map(|()| true);
        }

        let (name, argument) = input[1..]
            .split_once(' ')
            .map_or((&input[1..], ""), |(name, argument)| {
                (name, argument.trim())
            });

        match name {
            "quit" | "q" => return Ok(false),
            "help" => self.print_help(),
            "show" => {}
            "text" => println!("{}", self.document.plain_text()),
            "json" => println!("{}", to_json_pretty(&self.document)?),
            "html" => println!("{}", to_html(&self.document)?),

            "bold" => {
                self.typing.bold = !self.typing.bold;
                let value = self.typing.bold;
                self.character_format(CharacterFormatChange::Bold(value))?;
            }
            "italic" => {
                self.typing.italic = !self.typing.italic;
                let value = self.typing.italic;
                self.character_format(CharacterFormatChange::Italic(value))?;
            }
            "underline" => {
                self.typing.underline = !self.typing.underline;
                let value = self.typing.underline;
                self.character_format(CharacterFormatChange::Underline(value))?;
            }
            "strike" => {
                self.typing.strikethrough = !self.typing.strikethrough;
                let value = self.typing.strikethrough;
                self.character_format(CharacterFormatChange::Strikethrough(value))?;
            }
            "color" => {
                let color = parse_color(argument)?;
                self.typing.color = Some(color);
                self.character_format(CharacterFormatChange::Color(Some(color)))?;
            }
            "highlight" => {
                let color = parse_color(argument)?;
                self.typing.highlight = Some(color);
                self.character_format(CharacterFormatChange::Highlight(Some(color)))?;
            }
            "size" => {
                let size = parse_number(argument)?;
                self.typing.font_size_pt = Some(size);
                self.character_format(CharacterFormatChange::FontSize(Some(size)))?;
            }
            "font" => {
                if argument.is_empty() {
                    return Err(invalid("font name required"));
                }
                self.typing.font_family = Some(argument.to_string());
                self.character_format(CharacterFormatChange::FontFamily(Some(
                    argument.to_string(),
                )))?;
            }

            "align" => {
                let alignment = parse_alignment(argument)?;
                self.paragraph_format(ParagraphFormatChange::Alignment(alignment))?;
            }
            "bullet" => {
                let level = self.list_level();
                self.paragraph_format(ParagraphFormatChange::List(Some(ListFormat::bulleted(
                    level,
                ))))?;
            }
            "number" => {
                let level = self.list_level();
                self.paragraph_format(ParagraphFormatChange::List(Some(ListFormat::numbered(
                    level, 1,
                ))))?;
            }
            "no-list" => self.paragraph_format(ParagraphFormatChange::List(None))?,
            "indent" => {
                let points = parse_number(argument)?;
                self.paragraph_format(ParagraphFormatChange::IndentStartPt(points))?;
            }
            "spacing" => {
                let points = parse_number(argument)?;
                self.paragraph_format(ParagraphFormatChange::SpaceAfterPt(points))?;
            }
            "line" => {
                let points = parse_number(argument)?;
                self.paragraph_format(ParagraphFormatChange::LineSpacing(LineSpacing::Exact(
                    points,
                )))?;
            }

            "move" => {
                let movement = parse_movement(argument)?;
                self.keyboard(KeyboardCommand::Move(movement))?;
            }
            "extend" => {
                let movement = parse_movement(argument)?;
                self.keyboard(KeyboardCommand::Extend(movement))?;
            }
            "caret" => self.selection = Selection::caret(parse_position(argument)?),
            "select" => {
                let (start, end) = parse_selection(argument)?;
                self.selection = Selection::new(start, end);
            }
            "select-all" => self.keyboard(KeyboardCommand::SelectAll)?,

            "backspace" => self.keyboard(KeyboardCommand::Backspace)?,
            "delete" => self.keyboard(KeyboardCommand::Delete)?,
            "enter" => self.keyboard(KeyboardCommand::InsertParagraphBreak)?,
            "copy" => self.keyboard(KeyboardCommand::Copy)?,
            "cut" => self.keyboard(KeyboardCommand::Cut)?,
            "paste" => {
                if let Some(content) = self.clipboard.clone() {
                    self.keyboard(KeyboardCommand::Paste(content))?;
                }
            }
            "undo" => {
                if let Some(selection) = self.history.undo(&mut self.document)? {
                    self.selection = selection;
                }
            }
            "redo" => {
                if let Some(selection) = self.history.redo(&mut self.document)? {
                    self.selection = selection;
                }
            }

            "image" => self.insert_image(argument)?,

            other => println!("unknown command `/{other}` - try /help"),
        }

        Ok(true)
    }

    fn insert(&mut self, text: &str) -> openwrite::Result<()> {
        let command = KeyboardCommand::InsertText {
            text: text.to_string(),
            format: self.typing.clone(),
        };
        self.keyboard(command)
    }

    fn keyboard(&mut self, command: KeyboardCommand) -> openwrite::Result<()> {
        let result = self
            .history
            .apply_keyboard(&mut self.document, self.selection, command)?;
        self.selection = result.selection();
        if let Some(clipboard) = result.clipboard() {
            self.clipboard = Some(clipboard.clone());
        }
        Ok(())
    }

    fn character_format(&mut self, change: CharacterFormatChange) -> openwrite::Result<()> {
        if self.selection.is_collapsed() {
            return Ok(());
        }
        let selection = self.selection;
        self.history
            .transact(&mut self.document, selection, |document| {
                document.apply_character_format(selection, change)?;
                Ok(((), selection))
            })
    }

    fn paragraph_format(&mut self, change: ParagraphFormatChange) -> openwrite::Result<()> {
        let selection = self.selection;
        self.history
            .transact(&mut self.document, selection, |document| {
                document.apply_paragraph_format(selection, change)?;
                Ok(((), selection))
            })
    }

    fn insert_image(&mut self, argument: &str) -> openwrite::Result<()> {
        let (source, alt) = argument
            .split_once(' ')
            .map_or((argument, None), |(source, alt)| {
                (source, Some(alt.trim().to_string()))
            });
        if source.is_empty() {
            return Err(invalid("image source required"));
        }

        let mut media = MediaBlock::new(MediaRef::image(source));
        if let Some(alt) = alt {
            media = media.with_alternative_text(alt);
        }
        media.validate()?;

        let index = (self.selection.focus().block() + 1).min(self.document.block_count());
        let selection = self.selection;
        self.history
            .transact(&mut self.document, selection, |document| {
                document.insert_block(index, Block::Media(media))?;
                Ok(((), selection))
            })
    }

    fn list_level(&self) -> u8 {
        self.document
            .paragraph(self.selection.focus().block())
            .ok()
            .and_then(|paragraph| paragraph.format().list.as_ref())
            .map_or(0, |list| list.level)
    }

    fn print_help(&self) {
        println!(
            "\
Commands:
  text                         insert text at the caret
  /bold /italic /underline /strike
  /color RRGGBB  /highlight RRGGBB  /size PT  /font NAME
  /align left|center|right|justify  /bullet  /number  /no-list
  /indent PT  /spacing PT  /line PT
  /move NAME  /extend NAME      word-left, word-right, home, end, up, down,
                               doc-start, doc-end
  /caret B:O  /select B:O B:O  /select-all
  /backspace /delete /enter /undo /redo /copy /cut /paste
  /image SRC [ALT]
  /text /json /html /show /help /quit"
        );
    }

    fn render(&self) {
        print!("\x1b[2J\x1b[H");
        println!("OpenWrite editor demo  ·  /help for commands");
        println!("{}", "─".repeat(72));

        let mut counters = [0u32; 10];
        for (index, block) in self.document.blocks().iter().enumerate() {
            match block {
                Block::Paragraph(paragraph) => {
                    let mut prefix = String::new();
                    if let Some(list) = &paragraph.format().list {
                        let level = usize::from(list.level).min(9);
                        prefix.push_str(&"  ".repeat(level));
                        match list.kind {
                            ListKind::Bulleted => prefix.push_str("• "),
                            ListKind::Numbered => {
                                counters[level] += 1;
                                prefix.push_str(&format!("{}. ", counters[level]));
                            }
                        }
                        for counter in counters.iter_mut().skip(level + 1) {
                            *counter = 0;
                        }
                    }
                    println!(
                        "{prefix}{}",
                        render_paragraph(paragraph, index, self.selection)
                    );
                }
                Block::Media(media) => {
                    println!(
                        "\x1b[2m[media: {:?} {}{}]\x1b[0m",
                        media.media().kind(),
                        media.media().source(),
                        media
                            .alternative_text()
                            .map(|alt| format!(" - {alt}"))
                            .unwrap_or_default()
                    );
                }
                _ => println!("[unsupported block]"),
            }
        }

        println!("{}", "─".repeat(72));
        println!(
            "caret {}:{}  selection {}:{} - {}:{}",
            self.selection.focus().block(),
            self.selection.focus().offset(),
            self.selection.start().block(),
            self.selection.start().offset(),
            self.selection.end().block(),
            self.selection.end().offset()
        );
    }
}

fn render_paragraph(
    paragraph: &openwrite::Paragraph,
    block: usize,
    selection: Selection,
) -> String {
    let mut output = String::new();
    let mut offset = 0;
    let start = selection.start();
    let end = selection.end();

    for inline in paragraph.content() {
        let Some(run) = inline.as_text() else {
            continue;
        };
        let text = run.text();
        let run_start = offset;
        let run_end = offset + text.len();
        offset = run_end;

        let selected_start = if block == start.block() {
            start.offset().max(run_start)
        } else if block > start.block() {
            run_start
        } else {
            run_end
        };
        let selected_end = if block == end.block() {
            end.offset().min(run_end)
        } else if block < end.block() {
            run_end
        } else {
            run_start
        };

        let local_start = selected_start.saturating_sub(run_start).min(text.len());
        let local_end = selected_end.saturating_sub(run_start).min(text.len());

        if local_start >= local_end {
            output.push_str(&style_text(text, run.format(), false));
        } else {
            output.push_str(&style_text(&text[..local_start], run.format(), false));
            output.push_str(&style_text(
                &text[local_start..local_end],
                run.format(),
                true,
            ));
            output.push_str(&style_text(&text[local_end..], run.format(), false));
        }
    }

    output
}

fn style_text(text: &str, format: &CharacterFormat, selected: bool) -> String {
    if text.is_empty() {
        return String::new();
    }

    let mut codes: Vec<String> = Vec::new();
    if selected {
        codes.push("7".into());
    }
    if format.bold {
        codes.push("1".into());
    }
    if format.italic {
        codes.push("3".into());
    }
    if format.underline {
        codes.push("4".into());
    }
    if format.strikethrough {
        codes.push("9".into());
    }
    if let Some(color) = format.color {
        codes.push(format!("38;2;{};{};{}", color.red, color.green, color.blue));
    }
    if let Some(color) = format.highlight {
        codes.push(format!("48;2;{};{};{}", color.red, color.green, color.blue));
    }

    if codes.is_empty() {
        text.to_string()
    } else {
        format!("\x1b[{}m{text}\x1b[0m", codes.join(";"))
    }
}

fn parse_color(value: &str) -> openwrite::Result<Color> {
    let value = value.trim().trim_start_matches('#');
    if value.len() != 6 || !value.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return Err(invalid("color must be RRGGBB"));
    }
    let channel = |index: usize| u8::from_str_radix(&value[index..index + 2], 16).unwrap();
    Ok(Color::rgb(channel(0), channel(2), channel(4)))
}

fn parse_number(value: &str) -> openwrite::Result<f32> {
    let number: f32 = value
        .trim()
        .parse()
        .map_err(|_| invalid("number required"))?;
    if !number.is_finite() || number < 0.0 {
        return Err(invalid("number must be finite and non-negative"));
    }
    Ok(number)
}

fn parse_alignment(value: &str) -> openwrite::Result<TextAlignment> {
    match value.trim().to_ascii_lowercase().as_str() {
        "left" => Ok(TextAlignment::Left),
        "center" => Ok(TextAlignment::Center),
        "right" => Ok(TextAlignment::Right),
        "justify" => Ok(TextAlignment::Justify),
        _ => Err(invalid("alignment must be left, center, right or justify")),
    }
}

fn parse_movement(value: &str) -> openwrite::Result<Movement> {
    match value.trim().to_ascii_lowercase().as_str() {
        "word-left" => Ok(Movement::WordLeft),
        "word-right" => Ok(Movement::WordRight),
        "home" => Ok(Movement::ParagraphStart),
        "end" => Ok(Movement::ParagraphEnd),
        "up" => Ok(Movement::ParagraphUp),
        "down" => Ok(Movement::ParagraphDown),
        "doc-start" => Ok(Movement::DocumentStart),
        "doc-end" => Ok(Movement::DocumentEnd),
        _ => Err(invalid("unknown movement")),
    }
}

fn parse_position(value: &str) -> openwrite::Result<Position> {
    let (block, offset) = value
        .trim()
        .split_once(':')
        .ok_or_else(|| invalid("position must be BLOCK:OFFSET"))?;
    Ok(Position::new(
        block.trim().parse().map_err(|_| invalid("invalid block"))?,
        offset
            .trim()
            .parse()
            .map_err(|_| invalid("invalid offset"))?,
    ))
}

fn parse_selection(value: &str) -> openwrite::Result<(Position, Position)> {
    let mut parts = value.split_whitespace();
    let start = parse_position(parts.next().unwrap_or(""))?;
    let end = parse_position(parts.next().unwrap_or(""))?;
    Ok((start, end))
}

fn invalid(message: &str) -> Error {
    Error::InvalidDocument(message.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_and_bold_formatting() {
        let mut demo = Demo::new();
        demo.execute("hello").unwrap();
        demo.execute("/bold").unwrap();
        demo.execute(" world").unwrap();

        let paragraph = demo.document.paragraph(0).unwrap();
        assert_eq!(paragraph.text(), "hello world");
        assert!(
            paragraph
                .content()
                .iter()
                .filter_map(|inline| inline.as_text())
                .any(|run| run.format().bold && run.text().contains("world"))
        );
    }

    #[test]
    fn undo_and_redo_restore_text() {
        let mut demo = Demo::new();
        demo.execute("abc").unwrap();
        demo.execute("/undo").unwrap();
        assert_eq!(demo.document.plain_text(), "");

        demo.execute("/redo").unwrap();
        assert_eq!(demo.document.plain_text(), "abc");
    }

    #[test]
    fn paragraph_commands_apply() {
        let mut demo = Demo::new();
        demo.execute("item").unwrap();
        demo.execute("/bullet").unwrap();
        demo.execute("/align center").unwrap();

        let paragraph = demo.document.paragraph(0).unwrap();
        assert!(paragraph.format().list.is_some());
        assert_eq!(paragraph.format().alignment, TextAlignment::Center);
    }

    #[test]
    fn media_blocks_are_inserted() {
        let mut demo = Demo::new();
        demo.execute("before").unwrap();
        demo.execute("/image https://example.com/a.png A logo")
            .unwrap();

        assert_eq!(demo.document.block_count(), 2);
        assert_eq!(
            demo.document.media(1).unwrap().alternative_text(),
            Some("A logo")
        );
    }

    #[test]
    fn invalid_commands_report_errors() {
        let mut demo = Demo::new();
        assert!(demo.execute("/color nope").is_err());
        assert!(demo.execute("/align sideways").is_err());
    }
}
