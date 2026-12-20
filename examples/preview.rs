//! Renders a sample document in the terminal.
//!
//! Run with:
//!
//! ```text
//! cargo run --example preview
//! cargo run --example preview -- --plain
//! ```
//!
//! The default mode uses ANSI escape codes (supported by Windows Terminal,
//! modern conhost, and all common Unix terminals). `--plain` prints
//! Markdown/HTML-like formatting markers instead, which is useful when the
//! output is captured or the terminal does not understand ANSI.
//!
//! This is a demonstration of the document model, not a layout engine: it does
//! not wrap lines, shape text, or change font size.

use openwrite::{
    Block, CharacterFormat, Color, Document, Inline, ListFormat, ListKind, Paragraph,
    ParagraphFormat, TextAlignment,
};

const WIDTH: usize = 72;

#[derive(Clone, Copy)]
enum Mode {
    Ansi,
    Plain,
}

fn main() -> openwrite::Result<()> {
    let plain = std::env::args().skip(1).any(|arg| arg == "--plain");
    let mode = if plain { Mode::Plain } else { Mode::Ansi };
    let document = sample_document();

    println!(
        "OpenWrite terminal preview{}",
        if plain { " (plain mode)" } else { "" }
    );
    println!("{}", "─".repeat(WIDTH));
    render(&document, mode);
    println!("{}", "─".repeat(WIDTH));
    println!(
        "{} blocks · {} characters",
        document.block_count(),
        document.plain_text().chars().count()
    );

    Ok(())
}

fn render(document: &Document, mode: Mode) {
    let mut state = RenderState::default();

    for block in document.blocks() {
        match block {
            Block::Paragraph(paragraph) => render_paragraph(paragraph, &mut state, mode),
            Block::Media(media) => println!(
                "[media: {:?} {}]",
                media.media().kind(),
                media.media().source()
            ),
            _ => println!("[unsupported block]"),
        }
    }
}

#[derive(Default)]
struct RenderState {
    numbers: [u32; 10],
}

impl RenderState {
    fn list_marker(&mut self, list: &ListFormat) -> String {
        let level = usize::from(list.level).min(9);
        match list.kind {
            ListKind::Bulleted => "• ".to_string(),
            ListKind::Numbered => {
                if self.numbers[level] == 0 {
                    self.numbers[level] = list.start.unwrap_or(1);
                } else {
                    self.numbers[level] += 1;
                }
                for deeper in (level + 1)..self.numbers.len() {
                    self.numbers[deeper] = 0;
                }
                format!("{}. ", self.numbers[level])
            }
        }
    }
}

fn render_paragraph(paragraph: &Paragraph, state: &mut RenderState, mode: Mode) {
    let format = paragraph.format();

    for _ in 0..blank_lines(format.space_before_pt) {
        println!();
    }

    let mut styled = String::new();
    let mut visible = String::new();
    for inline in paragraph.content() {
        if let Inline::Text(run) = inline {
            styled.push_str(&style_text(run.text(), run.format(), mode));
            visible.push_str(run.text());
        }
    }

    let (marker, list_indent) = match &format.list {
        Some(list) => (
            state.list_marker(list),
            "  ".repeat(usize::from(list.level)),
        ),
        None => (String::new(), String::new()),
    };

    let line = if format.list.is_some() {
        format!("{list_indent}{marker}{styled}")
    } else {
        let indent = " ".repeat(columns(format.indent_start_pt));
        let used = indent.chars().count() + visible.chars().count();
        let padding = WIDTH.saturating_sub(used);

        match format.alignment {
            TextAlignment::Left | TextAlignment::Justify => format!("{indent}{styled}"),
            TextAlignment::Center => {
                let left = padding / 2;
                let right = padding - left;
                format!("{}{indent}{styled}{}", " ".repeat(left), " ".repeat(right))
            }
            TextAlignment::Right => format!("{}{indent}{styled}", " ".repeat(padding)),
        }
    };

    println!("{line}");

    for _ in 0..blank_lines(format.space_after_pt) {
        println!();
    }
}

fn style_text(text: &str, format: &CharacterFormat, mode: Mode) -> String {
    match mode {
        Mode::Ansi => ansi_text(text, format),
        Mode::Plain => plain_text(text, format),
    }
}

fn ansi_text(text: &str, format: &CharacterFormat) -> String {
    let mut codes: Vec<String> = Vec::new();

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

fn plain_text(text: &str, format: &CharacterFormat) -> String {
    let mut out = text.to_string();

    if format.strikethrough {
        out = format!("~~{out}~~");
    }
    if format.underline {
        out = format!("<u>{out}</u>");
    }
    if format.italic {
        out = format!("_{out}_");
    }
    if format.bold {
        out = format!("**{out}**");
    }
    if let Some(color) = format.highlight {
        out = format!("<bg {}>{out}</bg>", hex(color));
    }
    if let Some(color) = format.color {
        out = format!("<color {}>{out}</color>", hex(color));
    }

    out
}

fn hex(color: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", color.red, color.green, color.blue)
}

/// Roughly converts typographic points to terminal columns.
fn columns(points: f32) -> usize {
    ((points / 6.0).round() as usize).min(40)
}

/// Roughly converts typographic points to blank lines.
fn blank_lines(points: f32) -> usize {
    ((points / 12.0).round() as usize).min(4)
}

fn sample_document() -> Document {
    let mut document = Document::new();
    document.metadata_mut().title = Some("OpenWrite terminal preview".into());

    let mut title = Paragraph::with_format(
        ParagraphFormat::default()
            .with_alignment(TextAlignment::Center)
            .with_space_after_pt(6.0),
    );
    title
        .push_text(
            "OpenWrite",
            CharacterFormat::default()
                .with_bold(true)
                .with_font_size_pt(24.0)
                .with_color(Color::rgb(30, 90, 200)),
        )
        .unwrap();
    document.push_paragraph(title).unwrap();

    let mut subtitle = Paragraph::with_format(
        ParagraphFormat::default()
            .with_alignment(TextAlignment::Center)
            .with_space_after_pt(18.0),
    );
    subtitle
        .push_text(
            "a pure-Rust rich-text engine",
            CharacterFormat::default().with_italic(true),
        )
        .unwrap();
    document.push_paragraph(subtitle).unwrap();

    let mut body = Paragraph::new();
    body.push_text("Formatting lives in the ", CharacterFormat::default())
        .unwrap();
    body.push_text("document model", CharacterFormat::default().with_bold(true))
        .unwrap();
    body.push_text(", not in a GUI: ", CharacterFormat::default())
        .unwrap();
    body.push_text("bold", CharacterFormat::default().with_bold(true))
        .unwrap();
    body.push_text(", ", CharacterFormat::default()).unwrap();
    body.push_text("italic", CharacterFormat::default().with_italic(true))
        .unwrap();
    body.push_text(", ", CharacterFormat::default()).unwrap();
    body.push_text("underline", CharacterFormat::default().with_underline(true))
        .unwrap();
    body.push_text(", ", CharacterFormat::default()).unwrap();
    body.push_text(
        "strike",
        CharacterFormat::default().with_strikethrough(true),
    )
    .unwrap();
    body.push_text(", ", CharacterFormat::default()).unwrap();
    body.push_text(
        "color",
        CharacterFormat::default().with_color(Color::rgb(200, 40, 40)),
    )
    .unwrap();
    body.push_text(" and ", CharacterFormat::default()).unwrap();
    body.push_text(
        "highlight",
        CharacterFormat::default().with_highlight(Color::rgb(255, 235, 120)),
    )
    .unwrap();
    body.push_text(".", CharacterFormat::default()).unwrap();
    document.push_paragraph(body).unwrap();

    let mut heading = Paragraph::with_format(ParagraphFormat::default().with_space_before_pt(18.0));
    heading
        .push_text(
            "Phase 1 capabilities",
            CharacterFormat::default().with_bold(true),
        )
        .unwrap();
    document.push_paragraph(heading).unwrap();

    for item in [
        "GUI-independent document model and formatting",
        "Versioned JSON serialization with validation",
        "Bounded input for untrusted documents",
    ] {
        let mut paragraph =
            Paragraph::with_format(ParagraphFormat::default().with_list(ListFormat::bulleted(0)));
        paragraph
            .push_text(item, CharacterFormat::default())
            .unwrap();
        document.push_paragraph(paragraph).unwrap();
    }

    for item in ["Document model", "Formatted runs", "Safe deserialization"] {
        let mut paragraph = Paragraph::with_format(
            ParagraphFormat::default().with_list(ListFormat::numbered(0, 1)),
        );
        paragraph
            .push_text(item, CharacterFormat::default())
            .unwrap();
        document.push_paragraph(paragraph).unwrap();
    }

    let mut indented = Paragraph::with_format(
        ParagraphFormat::default()
            .with_indent_start_pt(24.0)
            .with_first_line_indent_pt(-12.0)
            .with_space_before_pt(18.0),
    );
    indented
        .push_text(
            "Hanging indent: ",
            CharacterFormat::default().with_bold(true),
        )
        .unwrap();
    indented
        .push_text(
            "paragraph formatting is data too.",
            CharacterFormat::default(),
        )
        .unwrap();
    document.push_paragraph(indented).unwrap();

    document
}
