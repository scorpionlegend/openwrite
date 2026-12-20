//! Email-compatible HTML export.
//!
//! The exporter emits semantic HTML with inline CSS only: no stylesheets, no
//! scripts and no event handlers. Text and attribute values are escaped, and
//! the document is validated before export so unsafe hyperlinks or media
//! references are never written.

use crate::document::{
    BackgroundPosition, BackgroundRepeat, BackgroundSize, Block, Document, Paragraph,
};
use crate::errors::Result;
use crate::formatting::{
    CharacterFormat, Color, LineSpacing, ListKind, ParagraphFormat, TextAlignment,
};
use crate::media::{MediaAlignment, MediaBlock, MediaKind, MediaWrap};

/// Options controlling HTML export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HtmlExportOptions {
    /// Emit a complete HTML document instead of a fragment.
    pub full_document: bool,
    /// Document title. Falls back to document metadata, then a default.
    pub title: Option<String>,
}

impl Default for HtmlExportOptions {
    fn default() -> Self {
        Self {
            full_document: true,
            title: None,
        }
    }
}

impl HtmlExportOptions {
    /// Options for a body fragment.
    #[must_use]
    pub fn fragment() -> Self {
        Self {
            full_document: false,
            ..Self::default()
        }
    }

    /// Sets the document title.
    #[must_use]
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }
}

/// Exports a document as a complete email-compatible HTML document.
///
/// # Errors
///
/// Returns an error when the document is invalid.
pub fn to_html(document: &Document) -> Result<String> {
    to_html_with_options(document, &HtmlExportOptions::default())
}

/// Exports a document as an HTML fragment (no `html`, `head` or `body`).
///
/// # Errors
///
/// Returns an error when the document is invalid.
pub fn to_html_fragment(document: &Document) -> Result<String> {
    to_html_with_options(document, &HtmlExportOptions::fragment())
}

/// Exports a document as HTML with custom options.
///
/// # Errors
///
/// Returns an error when the document is invalid.
pub fn to_html_with_options(document: &Document, options: &HtmlExportOptions) -> Result<String> {
    document.validate()?;

    let mut body = String::new();
    export_header_footer(document.header(), &mut body, true);
    export_blocks(document.blocks(), &mut body);
    export_header_footer(document.footer(), &mut body, false);

    let wrapper = wrapper_style(document);
    let mut content = String::new();
    if wrapper.is_empty() {
        content.push_str(&body);
    } else {
        content.push_str(&format!(
            "<div style=\"{}\">{body}</div>",
            escape_attribute(&wrapper)
        ));
    }

    if !options.full_document {
        return Ok(content);
    }

    let title = options
        .title
        .clone()
        .or_else(|| document.metadata().title.clone())
        .unwrap_or_else(|| "OpenWrite Document".to_string());
    let language = document
        .metadata()
        .language
        .as_deref()
        .map(|language| format!(" lang=\"{}\"", escape_attribute(language)))
        .unwrap_or_default();

    Ok(format!(
        "<!DOCTYPE html>\n<html{language}>\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\">\n<title>{}</title>\n</head>\n<body style=\"margin: 0; padding: 0;\">\n{content}\n</body>\n</html>\n",
        escape_html(&title)
    ))
}

fn wrapper_style(document: &Document) -> String {
    let mut declarations = Vec::new();

    if let Some(color) = document.background().color {
        declarations.push(format!("background-color: {}", css_color(color)));
    }
    if let Some(image) = &document.background().image {
        declarations.push(format!("background-image: url({})", css_url(image)));
        declarations.push(format!(
            "background-repeat: {}",
            background_repeat_css(document.background().repeat)
        ));
        declarations.push(format!(
            "background-size: {}",
            background_size_css(document.background().size)
        ));
        declarations.push(format!(
            "background-position: {}",
            background_position_css(document.background().position)
        ));
    }
    if let Some(border) = document.border() {
        declarations.push(format!(
            "border: {}pt {} {}",
            border.width_pt,
            border_style(border.style),
            css_color(border.color)
        ));
        if border.padding_pt > 0.0 {
            declarations.push(format!("padding: {}pt", border.padding_pt));
        }
    }

    declarations.join("; ")
}

fn export_header_footer(blocks: &[Block], out: &mut String, header: bool) {
    if blocks.is_empty() {
        return;
    }

    let style = if header {
        "margin-bottom: 12pt; padding-bottom: 6pt; border-bottom: 1pt solid #dddddd;"
    } else {
        "margin-top: 12pt; padding-top: 6pt; border-top: 1pt solid #dddddd;"
    };
    out.push_str(&format!("<div style=\"{style}\">"));
    export_blocks(blocks, out);
    out.push_str("</div>");
}

fn export_blocks(blocks: &[Block], out: &mut String) {
    let mut list: Option<ListGroup> = None;

    for block in blocks {
        match block {
            Block::Paragraph(paragraph) if paragraph.format().list.is_some() => {
                let format = paragraph.format().list.as_ref().expect("checked above");
                let same = list
                    .as_ref()
                    .is_some_and(|group| group.kind == format.kind && group.level == format.level);
                if !same {
                    flush_list(&mut list, out);
                    list = Some(ListGroup {
                        kind: format.kind,
                        level: format.level,
                        start: format.start,
                        items: Vec::new(),
                    });
                }
                if let Some(group) = &mut list {
                    group.items.push(export_inline(paragraph));
                }
            }
            _ => {
                flush_list(&mut list, out);
                export_block(block, out);
            }
        }
    }

    flush_list(&mut list, out);
}

struct ListGroup {
    kind: ListKind,
    level: u8,
    start: Option<u32>,
    items: Vec<String>,
}

fn flush_list(list: &mut Option<ListGroup>, out: &mut String) {
    let Some(group) = list.take() else {
        return;
    };

    let tag = if group.kind == ListKind::Numbered {
        "ol"
    } else {
        "ul"
    };
    let margin = (f32::from(group.level) + 1.0) * 18.0;
    let start = if group.kind == ListKind::Numbered {
        group
            .start
            .filter(|start| *start != 1)
            .map(|start| format!(" start=\"{start}\""))
            .unwrap_or_default()
    } else {
        String::new()
    };

    out.push_str(&format!(
        "<{tag}{start} style=\"margin: 0 0 0 {margin}pt; padding-left: 18pt;\">"
    ));
    for item in group.items {
        out.push_str("<li>");
        out.push_str(&item);
        out.push_str("</li>");
    }
    out.push_str(&format!("</{tag}>"));
}

fn export_block(block: &Block, out: &mut String) {
    match block {
        Block::Paragraph(paragraph) => export_paragraph(paragraph, out),
        Block::Media(media) => export_media(media, out),
    }
}

fn export_paragraph(paragraph: &Paragraph, out: &mut String) {
    let style = escape_attribute(&paragraph_style(paragraph.format()));
    let inline = export_inline(paragraph);
    if inline.is_empty() {
        out.push_str(&format!("<p style=\"{style}\"><br></p>"));
    } else {
        out.push_str(&format!("<p style=\"{style}\">{inline}</p>"));
    }
}

fn export_inline(paragraph: &Paragraph) -> String {
    let mut html = String::new();
    for inline in paragraph.content() {
        let crate::document::Inline::Text(run) = inline;
        html.push_str(&export_run(run.text(), run.format()));
    }
    html
}

fn export_run(text: &str, format: &CharacterFormat) -> String {
    let mut html = escape_html(text);

    if let Some(style) = character_span_style(format) {
        html = format!("<span style=\"{}\">{html}</span>", escape_attribute(&style));
    }
    if format.strikethrough {
        html = format!("<s>{html}</s>");
    }
    if format.underline {
        html = format!("<u>{html}</u>");
    }
    if format.italic {
        html = format!("<em>{html}</em>");
    }
    if format.bold {
        html = format!("<strong>{html}</strong>");
    }
    if let Some(href) = &format.hyperlink {
        html = format!("<a href=\"{}\">{html}</a>", escape_attribute(href));
    }

    html
}

fn character_span_style(format: &CharacterFormat) -> Option<String> {
    let mut declarations = Vec::new();

    if let Some(family) = &format.font_family {
        declarations.push(format!("font-family: {}", css_font_family(family)));
    }
    if let Some(size) = format.font_size_pt {
        declarations.push(format!("font-size: {size}pt"));
    }
    if let Some(color) = format.color {
        declarations.push(format!("color: {}", css_color(color)));
    }
    if let Some(color) = format.highlight {
        declarations.push(format!("background-color: {}", css_color(color)));
    }

    if declarations.is_empty() {
        None
    } else {
        Some(declarations.join("; "))
    }
}

fn paragraph_style(format: &ParagraphFormat) -> String {
    let mut declarations = vec![format!(
        "margin: {}pt 0 {}pt 0",
        format.space_before_pt, format.space_after_pt
    )];

    if format.alignment != TextAlignment::Left {
        declarations.push(format!("text-align: {}", alignment_css(format.alignment)));
    }
    match format.line_spacing {
        LineSpacing::Multiple(value) => declarations.push(format!("line-height: {value}")),
        LineSpacing::Exact(value) => declarations.push(format!("line-height: {value}pt")),
    }
    if format.indent_start_pt != 0.0 {
        declarations.push(format!("margin-left: {}pt", format.indent_start_pt));
    }
    if format.indent_end_pt != 0.0 {
        declarations.push(format!("margin-right: {}pt", format.indent_end_pt));
    }
    if format.first_line_indent_pt != 0.0 {
        declarations.push(format!("text-indent: {}pt", format.first_line_indent_pt));
    }

    declarations.join("; ")
}

fn export_media(media: &MediaBlock, out: &mut String) {
    let reference = media.media();
    let style = escape_attribute(&media_style(media));
    let alt = escape_attribute(media.alternative_text().unwrap_or(""));

    match reference.kind() {
        MediaKind::Image | MediaKind::Animation => {
            let width = media
                .width_pt()
                .map(|width| format!(" width=\"{:.0}\"", width / 0.75))
                .unwrap_or_default();
            let height = media
                .height_pt()
                .map(|height| format!(" height=\"{:.0}\"", height / 0.75))
                .unwrap_or_default();

            if media.alignment() == MediaAlignment::Center {
                out.push_str("<div style=\"text-align: center;\">");
            }
            out.push_str(&format!(
                "<img src=\"{}\" alt=\"{alt}\"{width}{height} style=\"{style}\">",
                escape_attribute(reference.source())
            ));
            if media.alignment() == MediaAlignment::Center {
                out.push_str("</div>");
            }
        }
        _ => {
            let label = media
                .alternative_text()
                .map(str::to_string)
                .unwrap_or_else(|| reference.source().to_string());
            out.push_str(&format!(
                "<p style=\"margin: 6pt 0;\"><a href=\"{}\">{}</a></p>",
                escape_attribute(reference.source()),
                escape_html(&label)
            ));
        }
    }
}

fn media_style(media: &MediaBlock) -> String {
    let mut declarations = Vec::new();

    if let Some(width) = media.width_pt() {
        declarations.push(format!("width: {width}pt"));
    }
    if let Some(height) = media.height_pt() {
        declarations.push(format!("height: {height}pt"));
    }

    match (media.wrap(), media.alignment()) {
        (MediaWrap::Square, MediaAlignment::Left) => {
            declarations.push("float: left".to_string());
            declarations.push("margin: 0 8pt 8pt 0".to_string());
        }
        (MediaWrap::Square, MediaAlignment::Right) => {
            declarations.push("float: right".to_string());
            declarations.push("margin: 0 0 8pt 8pt".to_string());
        }
        (_, MediaAlignment::Center) => {
            declarations.push("display: block".to_string());
            declarations.push("margin-left: auto".to_string());
            declarations.push("margin-right: auto".to_string());
        }
        (_, MediaAlignment::Right) => {
            declarations.push("display: block".to_string());
            declarations.push("margin-left: auto".to_string());
        }
        _ => declarations.push("display: block".to_string()),
    }

    declarations.join("; ")
}

fn alignment_css(alignment: TextAlignment) -> &'static str {
    match alignment {
        TextAlignment::Left => "left",
        TextAlignment::Right => "right",
        TextAlignment::Center => "center",
        TextAlignment::Justify => "justify",
    }
}

fn border_style(style: crate::document::BorderStyle) -> &'static str {
    use crate::document::BorderStyle;
    match style {
        BorderStyle::Solid => "solid",
        BorderStyle::Dashed => "dashed",
        BorderStyle::Dotted => "dotted",
        BorderStyle::Double => "double",
    }
}

fn background_repeat_css(repeat: BackgroundRepeat) -> &'static str {
    match repeat {
        BackgroundRepeat::Repeat => "repeat",
        BackgroundRepeat::NoRepeat => "no-repeat",
        BackgroundRepeat::RepeatX => "repeat-x",
        BackgroundRepeat::RepeatY => "repeat-y",
    }
}

fn background_size_css(size: BackgroundSize) -> &'static str {
    match size {
        BackgroundSize::Auto => "auto",
        BackgroundSize::Cover => "cover",
        BackgroundSize::Contain => "contain",
    }
}

fn background_position_css(position: BackgroundPosition) -> &'static str {
    match position {
        BackgroundPosition::TopLeft => "left top",
        BackgroundPosition::Top => "center top",
        BackgroundPosition::TopRight => "right top",
        BackgroundPosition::Left => "left center",
        BackgroundPosition::Center => "center center",
        BackgroundPosition::Right => "right center",
        BackgroundPosition::BottomLeft => "left bottom",
        BackgroundPosition::Bottom => "center bottom",
        BackgroundPosition::BottomRight => "right bottom",
    }
}

fn css_color(color: Color) -> String {
    if color.alpha == u8::MAX {
        format!("#{:02x}{:02x}{:02x}", color.red, color.green, color.blue)
    } else {
        format!(
            "rgba({}, {}, {}, {:.3})",
            color.red,
            color.green,
            color.blue,
            f32::from(color.alpha) / 255.0
        )
    }
}

fn css_font_family(family: &str) -> String {
    let family: String = family.chars().filter(|ch| !ch.is_control()).collect();
    let escaped = family.replace('\\', "\\\\").replace('\'', "\\'");
    format!("'{escaped}', sans-serif")
}

fn css_url(url: &str) -> String {
    let url: String = url.chars().filter(|ch| !ch.is_control()).collect();
    let escaped = url.replace('\\', "\\\\").replace('\'', "\\'");
    format!("'{escaped}'")
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn escape_attribute(value: &str) -> String {
    escape_html(value).replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CharacterFormat, Document, ListFormat, Paragraph, ParagraphFormat, TextAlignment};

    fn paragraph(text: &str) -> Paragraph {
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text(text, CharacterFormat::default())
            .unwrap();
        paragraph
    }

    #[test]
    fn exports_character_formatting() {
        let mut document = Document::new();
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text("Hello ", CharacterFormat::default())
            .unwrap();
        paragraph
            .push_text(
                "world",
                CharacterFormat::default()
                    .with_bold(true)
                    .with_italic(true)
                    .with_underline(true)
                    .with_strikethrough(true),
            )
            .unwrap();
        document.push_paragraph(paragraph).unwrap();

        let html = to_html(&document).unwrap();
        assert!(html.contains("Hello "));
        assert!(html.contains("<strong><em><u><s>world</s></u></em></strong>"));
    }

    #[test]
    fn exports_inline_css() {
        let mut document = Document::new();
        let mut paragraph = paragraph("styled");
        paragraph.set_format(ParagraphFormat::default().with_alignment(TextAlignment::Center));
        document.push_paragraph(paragraph).unwrap();

        let html = to_html(&document).unwrap();
        assert!(html.contains("text-align: center"));
        assert!(html.contains("style="));
        assert!(!html.contains("<style"));
    }

    #[test]
    fn exports_complete_document() {
        let mut document = Document::new();
        document.metadata_mut().title = Some("Title".into());
        document.metadata_mut().language = Some("en-US".into());
        document.push_paragraph(paragraph("body")).unwrap();

        let html = to_html(&document).unwrap();
        assert!(html.starts_with("<!DOCTYPE html>"));
        assert!(html.contains("<meta charset=\"utf-8\">"));
        assert!(html.contains("<title>Title</title>"));
        assert!(html.contains("lang=\"en-US\""));
    }

    #[test]
    fn exports_fragment() {
        let mut document = Document::new();
        document.push_paragraph(paragraph("body")).unwrap();

        let html = to_html_fragment(&document).unwrap();
        assert!(!html.contains("<!DOCTYPE html>"));
        assert!(!html.contains("<body"));
        assert!(html.contains("<p"));
    }

    #[test]
    fn escapes_text_and_attributes() {
        let mut document = Document::new();
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text(
                "<script>alert(\"x\")</script>",
                CharacterFormat::default().with_hyperlink("https://example.com/?a=1&b=2"),
            )
            .unwrap();
        document.push_paragraph(paragraph).unwrap();

        let html = to_html(&document).unwrap();
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;"));
        assert!(html.contains("href=\"https://example.com/?a=1&amp;b=2\""));
    }

    #[test]
    fn exports_lists_grouped_by_kind() {
        let mut document = Document::new();
        for (text, format) in [
            ("one", ListFormat::bulleted(0)),
            ("two", ListFormat::bulleted(0)),
            ("three", ListFormat::numbered(0, 3)),
        ] {
            let mut paragraph = paragraph(text);
            paragraph.set_format(ParagraphFormat::default().with_list(format));
            document.push_paragraph(paragraph).unwrap();
        }

        let html = to_html_fragment(&document).unwrap();
        assert_eq!(html.matches("<ul").count(), 1);
        assert_eq!(html.matches("<ol").count(), 1);
        assert_eq!(html.matches("<li>").count(), 3);
        assert!(html.contains("<ol start=\"3\""));
    }

    #[test]
    fn exports_media() {
        let mut document = Document::new();
        document
            .push_media(
                crate::MediaBlock::new(crate::MediaRef::image("https://example.com/a.png"))
                    .with_alternative_text("A")
                    .with_width_pt(75.0)
                    .with_height_pt(50.0),
            )
            .unwrap();
        document
            .push_media(crate::MediaBlock::new(crate::MediaRef::new(
                "https://example.com/a.mp4",
                crate::MediaKind::Video,
            )))
            .unwrap();

        let html = to_html_fragment(&document).unwrap();
        assert!(html.contains("<img src=\"https://example.com/a.png\" alt=\"A\""));
        assert!(html.contains("width=\"100\""));
        assert!(html.contains("<a href=\"https://example.com/a.mp4\">"));
    }

    #[test]
    fn exports_background_and_border() {
        let mut document = Document::new();
        document.push_paragraph(paragraph("x")).unwrap();
        document.background_mut().color = Some(Color::rgb(1, 2, 3));
        document.background_mut().image = Some("paper.png".into());
        document.background_mut().repeat = crate::BackgroundRepeat::NoRepeat;
        document.background_mut().size = crate::BackgroundSize::Cover;
        document.background_mut().position = crate::BackgroundPosition::Center;
        document
            .set_border(Some(
                crate::Border::new(2.0)
                    .with_padding_pt(4.0)
                    .with_style(crate::BorderStyle::Dashed),
            ))
            .unwrap();

        let html = to_html_fragment(&document).unwrap();
        assert!(html.contains("background-color: #010203"));
        assert!(html.contains("background-image: url('paper.png')"));
        assert!(html.contains("background-repeat: no-repeat"));
        assert!(html.contains("background-size: cover"));
        assert!(html.contains("background-position: center center"));
        assert!(html.contains("border: 2pt dashed #000000"));
        assert!(html.contains("padding: 4pt"));
    }

    #[test]
    fn preserves_empty_paragraphs() {
        let mut document = Document::new();
        document.push_paragraph(Paragraph::new()).unwrap();
        let html = to_html_fragment(&document).unwrap();
        assert!(html.contains("<br></p>"));
    }

    #[test]
    fn invalid_document_is_rejected() {
        let mut document = Document::new();
        document
            .push_media(crate::MediaBlock::new(crate::MediaRef::image(
                "javascript:alert(1)",
            )))
            .unwrap();

        assert!(to_html(&document).is_err());
    }

    #[test]
    fn alpha_colors_export_as_rgba() {
        let mut document = Document::new();
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text(
                "x",
                CharacterFormat::default().with_color(Color::rgba(1, 2, 3, 128)),
            )
            .unwrap();
        document.push_paragraph(paragraph).unwrap();

        let html = to_html_fragment(&document).unwrap();
        assert!(html.contains("rgba(1, 2, 3, 0.502)"));
    }

    #[test]
    fn exported_html_roundtrips_through_import() {
        let mut document = Document::new();
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text("plain ", CharacterFormat::default())
            .unwrap();
        paragraph
            .push_text(
                "bold",
                CharacterFormat::default()
                    .with_bold(true)
                    .with_hyperlink("https://example.com"),
            )
            .unwrap();
        document.push_paragraph(paragraph).unwrap();

        let html = to_html(&document).unwrap();
        let imported = crate::from_html(&html).unwrap();
        assert_eq!(imported.plain_text(), "plain bold");
        assert!(imported.format_at(crate::Position::new(0, 7)).unwrap().bold);
        assert_eq!(
            imported
                .format_at(crate::Position::new(0, 7))
                .unwrap()
                .hyperlink
                .as_deref(),
            Some("https://example.com")
        );
    }
}
