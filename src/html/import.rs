//! Sanitized HTML import.
//!
//! HTML is first sanitized with `ammonia` (an allowlist of tags, attributes
//! and URL schemes), then parsed with `scraper` (html5ever) and converted into
//! the document model.
//!
//! Supported: paragraphs, headings, block quotes, preformatted text, bold,
//! italic, underline, strikethrough, monospace, highlight, legacy `font`
//! attributes, inline CSS for common text/paragraph properties, hyperlinks,
//! images, ordered/unordered lists and `<br>`.
//!
//! Not supported: tables, CSS selectors or stylesheets, JavaScript, embedded
//! objects, inline image positioning, and arbitrary CSS. Unknown elements are
//! ignored while their text content is kept.

use std::collections::{HashMap, HashSet};

use ego_tree::NodeRef;
use scraper::node::Element;
use scraper::{Html, Node};

use crate::document::{Block, Document, Limits, Paragraph};
use crate::errors::{Error, Result};
use crate::formatting::{
    CharacterFormat, Color, LineSpacing, ListFormat, ParagraphFormat, TextAlignment,
};
use crate::media::{MediaAlignment, MediaBlock, MediaRef, MediaWrap};

const MAX_IMPORT_DEPTH: usize = 256;

/// Imports HTML using default [`Limits`].
///
/// # Errors
///
/// Returns an error when the input exceeds the limits or the resulting
/// document is invalid.
pub fn from_html(html: &str) -> Result<Document> {
    from_html_with_limits(html, &Limits::default())
}

/// Imports HTML using custom [`Limits`].
///
/// # Errors
///
/// Returns [`Error::LimitExceeded`] when the input is too large, or an error
/// when the resulting document is invalid.
pub fn from_html_with_limits(html: &str, limits: &Limits) -> Result<Document> {
    if html.len() > limits.max_serialized_bytes {
        return Err(Error::LimitExceeded(format!(
            "HTML input exceeds {} bytes",
            limits.max_serialized_bytes
        )));
    }

    let sanitized = sanitize(html);
    let parsed = Html::parse_document(&sanitized);
    let root = parsed.root_element();

    let mut state = ImportState::default();
    let context = Context::default();
    for child in root.children() {
        walk_node(child, &context, &mut state, 0)?;
    }

    let mut document = Document::new();
    for block in state.finish() {
        document.push_block(block)?;
    }
    document.validate_with(limits)?;
    Ok(document)
}

fn sanitize(html: &str) -> String {
    let mut builder = ammonia::Builder::default();
    builder
        .tags(HashSet::from([
            "a",
            "b",
            "blockquote",
            "br",
            "center",
            "code",
            "del",
            "div",
            "em",
            "font",
            "h1",
            "h2",
            "h3",
            "h4",
            "h5",
            "h6",
            "hr",
            "i",
            "img",
            "ins",
            "li",
            "mark",
            "ol",
            "p",
            "pre",
            "s",
            "small",
            "span",
            "strike",
            "strong",
            "sub",
            "sup",
            "title",
            "u",
            "ul",
        ]))
        .tag_attributes(HashMap::from([
            ("a", HashSet::from(["href", "title"])),
            ("img", HashSet::from(["src", "alt", "width", "height"])),
            ("font", HashSet::from(["color", "face", "size"])),
            ("ol", HashSet::from(["start", "type"])),
            ("li", HashSet::from(["value"])),
        ]))
        .generic_attributes(HashSet::from(["style", "align", "dir", "title"]))
        .url_schemes(HashSet::from(["http", "https", "mailto", "cid", "data"]))
        .link_rel(None);

    builder.clean(html).to_string()
}

#[derive(Debug, Clone, Default)]
struct Context {
    character: CharacterFormat,
    paragraph: ParagraphFormat,
    preformatted: bool,
    list_level: u8,
}

#[derive(Debug)]
struct ListState {
    ordered: bool,
    counter: u32,
}

#[derive(Debug, Default)]
struct ImportState {
    blocks: Vec<Block>,
    current: Paragraph,
    has_current: bool,
    pending_space: bool,
    lists: Vec<ListState>,
}

impl ImportState {
    fn ensure_paragraph(&mut self, context: &Context) {
        if !self.has_current {
            self.current = Paragraph::with_format(context.paragraph.clone());
            self.has_current = true;
            self.pending_space = false;
        }
    }

    fn flush(&mut self) {
        if self.has_current {
            self.blocks
                .push(Block::Paragraph(std::mem::take(&mut self.current)));
            self.has_current = false;
            self.pending_space = false;
        }
    }

    fn append_text(
        &mut self,
        text: &str,
        context: &Context,
        format: &CharacterFormat,
    ) -> Result<()> {
        if context.preformatted {
            if !text.is_empty() {
                self.ensure_paragraph(context);
                self.current.push_text(text, format.clone())?;
            }
            return Ok(());
        }

        let mut word = String::new();
        for ch in text.chars() {
            if ch.is_whitespace() {
                if !word.is_empty() {
                    self.push_word(&word, context, format)?;
                    word.clear();
                }
                self.pending_space = true;
            } else {
                word.push(ch);
            }
        }
        if !word.is_empty() {
            self.push_word(&word, context, format)?;
        }
        Ok(())
    }

    fn push_word(&mut self, word: &str, context: &Context, format: &CharacterFormat) -> Result<()> {
        self.ensure_paragraph(context);
        if self.pending_space && !self.current.is_empty() {
            self.current.push_text(" ", format.clone())?;
        }
        self.pending_space = false;
        self.current.push_text(word, format.clone())
    }

    fn finish(mut self) -> Vec<Block> {
        self.flush();
        self.blocks
    }
}

fn walk_node(
    node: NodeRef<'_, Node>,
    context: &Context,
    state: &mut ImportState,
    depth: usize,
) -> Result<()> {
    if depth > MAX_IMPORT_DEPTH {
        return Ok(());
    }

    match node.value() {
        Node::Element(element) => handle_element(element, node, context, state, depth),
        Node::Text(text) => state.append_text(&text.text, context, &context.character),
        _ => Ok(()),
    }
}

fn walk_children(
    node: NodeRef<'_, Node>,
    context: &Context,
    state: &mut ImportState,
    depth: usize,
) -> Result<()> {
    for child in node.children() {
        walk_node(child, context, state, depth + 1)?;
    }
    Ok(())
}

fn handle_element(
    element: &Element,
    node: NodeRef<'_, Node>,
    context: &Context,
    state: &mut ImportState,
    depth: usize,
) -> Result<()> {
    let name = element.name();

    match name {
        "head" | "title" | "meta" | "link" | "script" | "style" => Ok(()),

        "br" => {
            state.ensure_paragraph(context);
            state.pending_space = false;
            state.current.push_text("\n", context.character.clone())
        }

        "img" => {
            state.flush();
            if let Some(media) = media_from_element(element) {
                state.blocks.push(Block::Media(media));
            }
            Ok(())
        }

        "hr" => {
            state.flush();
            Ok(())
        }

        "ul" | "ol" => {
            state.flush();
            let start = if name == "ol" {
                element
                    .attr("start")
                    .and_then(|value| value.trim().parse::<u32>().ok())
                    .unwrap_or(1)
            } else {
                1
            };
            state.lists.push(ListState {
                ordered: name == "ol",
                counter: start.saturating_sub(1),
            });

            let mut next = context.clone();
            next.list_level = next.list_level.saturating_add(1);
            walk_children(node, &next, state, depth + 1)?;

            state.lists.pop();
            state.flush();
            Ok(())
        }

        "li" => {
            state.flush();
            let mut next = context.clone();
            if let Some(list) = state.lists.last_mut() {
                let level = next.list_level.saturating_sub(1);
                if list.ordered {
                    list.counter = list.counter.saturating_add(1);
                    next.paragraph.list = Some(ListFormat::numbered(level, list.counter));
                } else {
                    next.paragraph.list = Some(ListFormat::bulleted(level));
                }
            }
            walk_children(node, &next, state, depth + 1)?;
            state.flush();
            Ok(())
        }

        "p" | "div" | "section" | "article" | "header" | "footer" | "main" | "aside" | "center"
        | "address" | "figure" | "figcaption" | "blockquote" | "pre" | "h1" | "h2" | "h3"
        | "h4" | "h5" | "h6" => {
            state.flush();
            let mut next = context.clone();
            apply_block_element(name, element, &mut next);
            walk_children(node, &next, state, depth + 1)?;
            state.flush();
            Ok(())
        }

        _ => {
            let mut next = context.clone();
            apply_inline_element(name, element, &mut next);
            apply_character_css(element.attr("style"), &mut next.character);
            walk_children(node, &next, state, depth + 1)
        }
    }
}

fn apply_block_element(name: &str, element: &Element, context: &mut Context) {
    match name {
        "h1" => heading(context, 24.0),
        "h2" => heading(context, 20.0),
        "h3" => heading(context, 18.0),
        "h4" => heading(context, 16.0),
        "h5" => heading(context, 14.0),
        "h6" => heading(context, 12.0),
        "blockquote" => context.paragraph.indent_start_pt += 24.0,
        "pre" => {
            context.preformatted = true;
            context.character.font_family = Some("monospace".into());
        }
        "center" => context.paragraph.alignment = TextAlignment::Center,
        _ => {}
    }

    if let Some(align) = element.attr("align").and_then(parse_alignment) {
        context.paragraph.alignment = align;
    }

    let font_size = context.character.font_size_pt.unwrap_or(12.0);
    apply_paragraph_css(element.attr("style"), &mut context.paragraph, font_size);
    apply_character_css(element.attr("style"), &mut context.character);
}

fn heading(context: &mut Context, size_pt: f32) {
    context.character.bold = true;
    context.character.font_size_pt = Some(size_pt);
    context.paragraph.space_before_pt = (size_pt * 0.75).max(6.0);
    context.paragraph.space_after_pt = (size_pt * 0.35).max(3.0);
}

fn apply_inline_element(name: &str, element: &Element, context: &mut Context) {
    match name {
        "b" | "strong" => context.character.bold = true,
        "i" | "em" => context.character.italic = true,
        "u" | "ins" => context.character.underline = true,
        "s" | "strike" | "del" => context.character.strikethrough = true,
        "mark" => context.character.highlight = Some(Color::rgb(255, 255, 0)),
        "code" => context.character.font_family = Some("monospace".into()),
        "small" => {
            let size = context.character.font_size_pt.unwrap_or(12.0);
            context.character.font_size_pt = Some(size * 0.8);
        }
        "sub" | "sup" => {
            let size = context.character.font_size_pt.unwrap_or(12.0);
            context.character.font_size_pt = Some(size * 0.75);
        }
        "a" => {
            if let Some(href) = element.attr("href") {
                let mut candidate = context.character.clone();
                candidate.hyperlink = Some(href.to_string());
                if candidate.validate().is_ok() {
                    context.character = candidate;
                }
            }
        }
        "font" => apply_font_element(element, context),
        _ => {}
    }
}

fn apply_font_element(element: &Element, context: &mut Context) {
    if let Some(color) = element.attr("color").and_then(parse_css_color) {
        context.character.color = Some(color);
    }
    if let Some(face) = element.attr("face") {
        let family = face.split(',').next().unwrap_or("").trim();
        if !family.is_empty() {
            context.character.font_family = Some(family.to_string());
        }
    }
    if let Some(size) = element
        .attr("size")
        .and_then(|value| value.trim().parse::<u8>().ok())
    {
        const SIZES: [f32; 7] = [10.0, 13.0, 16.0, 18.0, 24.0, 32.0, 48.0];
        if (1..=7).contains(&size) {
            context.character.font_size_pt = Some(SIZES[usize::from(size - 1)]);
        }
    }
}

fn media_from_element(element: &Element) -> Option<MediaBlock> {
    let source = element.attr("src")?.trim();
    if source.is_empty() {
        return None;
    }

    let mut block = MediaBlock::new(MediaRef::image(source));
    if let Some(alt) = element.attr("alt") {
        block = block.with_alternative_text(alt);
    }

    let mut width = element.attr("width").and_then(parse_html_length_pt);
    let mut height = element.attr("height").and_then(parse_html_length_pt);
    let mut alignment = MediaAlignment::Left;
    let mut wrap = MediaWrap::TopAndBottom;

    for (name, value) in parse_declarations(element.attr("style").unwrap_or("")) {
        match name.as_str() {
            "width" => width = parse_length_pt(&value).or(width),
            "height" => height = parse_length_pt(&value).or(height),
            "float" => match value.to_ascii_lowercase().as_str() {
                "left" => {
                    alignment = MediaAlignment::Left;
                    wrap = MediaWrap::Square;
                }
                "right" => {
                    alignment = MediaAlignment::Right;
                    wrap = MediaWrap::Square;
                }
                _ => {}
            },
            "text-align" => {
                if let Some(align) = parse_alignment(&value) {
                    alignment = match align {
                        TextAlignment::Center => MediaAlignment::Center,
                        TextAlignment::Right => MediaAlignment::Right,
                        _ => MediaAlignment::Left,
                    };
                }
            }
            _ => {}
        }
    }

    if let Some(width) = width {
        block = block.with_width_pt(width);
    }
    if let Some(height) = height {
        block = block.with_height_pt(height);
    }
    block = block.with_alignment(alignment).with_wrap(wrap);

    if block.validate().is_ok() {
        Some(block)
    } else {
        None
    }
}

fn parse_html_length_pt(value: &str) -> Option<f32> {
    let value = value.trim();
    if value.ends_with('%') {
        return None;
    }
    if let Some(number) = value.strip_suffix("px") {
        return number
            .trim()
            .parse::<f32>()
            .ok()
            .filter(|value| value.is_finite() && *value > 0.0)
            .map(|value| value * 0.75);
    }
    value
        .parse::<f32>()
        .ok()
        .filter(|value| value.is_finite() && *value > 0.0)
        .map(|value| value * 0.75)
}

fn parse_declarations(style: &str) -> Vec<(String, String)> {
    style
        .split(';')
        .filter_map(|declaration| {
            let (name, value) = declaration.split_once(':')?;
            let name = name.trim().to_ascii_lowercase();
            let value = value.trim();
            if name.is_empty() || value.is_empty() {
                None
            } else {
                Some((name, value.to_string()))
            }
        })
        .collect()
}

fn apply_character_css(style: Option<&str>, format: &mut CharacterFormat) {
    let Some(style) = style else {
        return;
    };

    for (name, value) in parse_declarations(style) {
        match name.as_str() {
            "color" => {
                if let Some(color) = parse_css_color(&value) {
                    format.color = Some(color);
                }
            }
            "background-color" => {
                if let Some(color) = parse_css_color(&value) {
                    format.highlight = Some(color);
                }
            }
            "font-family" => {
                let family = value
                    .split(',')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .trim_matches(['"', '\'']);
                if !family.is_empty() {
                    format.font_family = Some(family.to_string());
                }
            }
            "font-size" => {
                let base = format.font_size_pt.unwrap_or(12.0);
                if let Some(size) = parse_font_size_pt(&value, base) {
                    format.font_size_pt = Some(size);
                }
            }
            "font-weight" => {
                if let Some(bold) = parse_font_weight(&value) {
                    format.bold = bold;
                }
            }
            "font-style" => {
                if value.eq_ignore_ascii_case("italic") || value.eq_ignore_ascii_case("oblique") {
                    format.italic = true;
                } else if value.eq_ignore_ascii_case("normal") {
                    format.italic = false;
                }
            }
            "text-decoration" | "text-decoration-line" => {
                let value = value.to_ascii_lowercase();
                if value.contains("underline") {
                    format.underline = true;
                }
                if value.contains("line-through") {
                    format.strikethrough = true;
                }
            }
            _ => {}
        }
    }
}

fn apply_paragraph_css(style: Option<&str>, format: &mut ParagraphFormat, font_size_pt: f32) {
    let Some(style) = style else {
        return;
    };

    for (name, value) in parse_declarations(style) {
        match name.as_str() {
            "text-align" => {
                if let Some(alignment) = parse_alignment(&value) {
                    format.alignment = alignment;
                }
            }
            "margin-top" => {
                if let Some(points) = parse_length_pt(&value) {
                    format.space_before_pt = points;
                }
            }
            "margin-bottom" => {
                if let Some(points) = parse_length_pt(&value) {
                    format.space_after_pt = points;
                }
            }
            "margin" => {
                if let Some(first) = value.split_whitespace().next() {
                    if let Some(points) = parse_length_pt(first) {
                        format.space_before_pt = points;
                        format.space_after_pt = points;
                    }
                }
            }
            "line-height" => {
                if let Some(spacing) = parse_line_height(&value, font_size_pt) {
                    format.line_spacing = spacing;
                }
            }
            "padding-left" | "margin-left" => {
                if let Some(points) = parse_length_pt(&value) {
                    format.indent_start_pt = points;
                }
            }
            "text-indent" => {
                if let Some(points) = parse_length_pt(&value) {
                    format.first_line_indent_pt = points;
                }
            }
            _ => {}
        }
    }
}

fn parse_css_color(value: &str) -> Option<Color> {
    let color = csscolorparser::parse(value).ok()?;
    Some(Color::rgba(
        (color.r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (color.g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (color.b.clamp(0.0, 1.0) * 255.0).round() as u8,
        (color.a.clamp(0.0, 1.0) * 255.0).round() as u8,
    ))
}

fn parse_length_pt(value: &str) -> Option<f32> {
    let value = value.trim().to_ascii_lowercase();
    let points = if let Some(number) = value.strip_suffix("pt") {
        number.trim().parse::<f32>().ok()?
    } else if let Some(number) = value.strip_suffix("px") {
        number.trim().parse::<f32>().ok()? * 0.75
    } else {
        let number = value.strip_suffix("in")?;
        number.trim().parse::<f32>().ok()? * 72.0
    };

    if points.is_finite() && (0.0..=100_000.0).contains(&points) {
        Some(points)
    } else {
        None
    }
}

fn parse_font_size_pt(value: &str, base: f32) -> Option<f32> {
    let value = value.trim().to_ascii_lowercase();
    let size = if let Some(number) = value.strip_suffix("rem") {
        number.trim().parse::<f32>().ok()? * 16.0
    } else if let Some(number) = value.strip_suffix("em") {
        number.trim().parse::<f32>().ok()? * base
    } else if let Some(number) = value.strip_suffix('%') {
        number.trim().parse::<f32>().ok()? * base / 100.0
    } else {
        parse_length_pt(&value)?
    };

    if size.is_finite() && size > 0.0 && size <= 10_000.0 {
        Some(size)
    } else {
        None
    }
}

fn parse_font_weight(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "bold" | "bolder" => Some(true),
        "normal" | "lighter" => Some(false),
        numeric => numeric.parse::<u16>().ok().map(|weight| weight >= 600),
    }
}

fn parse_line_height(value: &str, font_size_pt: f32) -> Option<LineSpacing> {
    let value = value.trim();
    if let Ok(multiple) = value.parse::<f32>() {
        return (multiple.is_finite() && multiple > 0.0).then_some(LineSpacing::Multiple(multiple));
    }
    parse_length_pt(value)
        .map(LineSpacing::Exact)
        .or_else(|| parse_font_size_pt(value, font_size_pt).map(LineSpacing::Exact))
}

fn parse_alignment(value: &str) -> Option<TextAlignment> {
    match value.trim().to_ascii_lowercase().as_str() {
        "left" | "start" => Some(TextAlignment::Left),
        "right" | "end" => Some(TextAlignment::Right),
        "center" => Some(TextAlignment::Center),
        "justify" => Some(TextAlignment::Justify),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_basic_markup() {
        let document = from_html("<p>Hello <b>world</b></p>").unwrap();
        assert_eq!(document.plain_text(), "Hello world");
        assert_eq!(document.block_count(), 1);
    }

    #[test]
    fn imports_headings_and_paragraphs() {
        let document = from_html("<h1>Title</h1><p>Body</p>").unwrap();
        assert_eq!(document.plain_text(), "Title\nBody");
        assert_eq!(document.block_count(), 2);

        let heading = document.paragraph(0).unwrap();
        let run = heading.content()[0].as_text().unwrap();
        assert!(run.format().bold);
        assert!(run.format().font_size_pt.unwrap() > 12.0);
    }

    #[test]
    fn imports_character_formatting() {
        let document = from_html("<p><strong><em><u><s>all</s></u></em></strong></p>").unwrap();
        let run = document.paragraph(0).unwrap().content()[0]
            .as_text()
            .unwrap();
        assert!(run.format().bold);
        assert!(run.format().italic);
        assert!(run.format().underline);
        assert!(run.format().strikethrough);
    }

    #[test]
    fn imports_inline_css() {
        let document = from_html(
            r#"<p style="text-align: center"><span style="color: #ff0000; font-size: 18px; font-family: 'Open Sans', sans-serif; font-weight: bold">styled</span></p>"#,
        )
        .unwrap();

        let paragraph = document.paragraph(0).unwrap();
        assert_eq!(paragraph.format().alignment, TextAlignment::Center);
        let run = paragraph.content()[0].as_text().unwrap();
        assert_eq!(run.format().color, Some(Color::rgb(255, 0, 0)));
        assert_eq!(run.format().font_size_pt, Some(13.5));
        assert_eq!(run.format().font_family.as_deref(), Some("Open Sans"));
        assert!(run.format().bold);
    }

    #[test]
    fn imports_links_and_drops_unsafe_ones() {
        let document = from_html(
            r#"<p><a href="https://example.com">safe</a> <a href="javascript:alert(1)">unsafe</a></p>"#,
        )
        .unwrap();

        assert_eq!(document.plain_text(), "safe unsafe");
        let runs: Vec<_> = document
            .paragraph(0)
            .unwrap()
            .content()
            .iter()
            .filter_map(|inline| inline.as_text())
            .collect();
        assert_eq!(
            runs[0].format().hyperlink.as_deref(),
            Some("https://example.com")
        );
        assert!(
            !runs
                .iter()
                .any(|run| run.format().hyperlink.as_deref() == Some("javascript:alert(1)"))
        );
    }

    #[test]
    fn imports_images_as_media_blocks() {
        let document = from_html(
            r#"<p>before<img src="https://example.com/a.png" alt="A" width="100" height="50">after</p>"#,
        )
        .unwrap();

        assert_eq!(document.plain_text(), "before\nA\nafter");
        assert_eq!(document.block_count(), 3);
        let media = document.media(1).unwrap();
        assert_eq!(media.media().source(), "https://example.com/a.png");
        assert_eq!(media.alternative_text(), Some("A"));
        assert_eq!(media.width_pt(), Some(75.0));
        assert_eq!(media.height_pt(), Some(37.5));
    }

    #[test]
    fn unsafe_image_sources_are_dropped() {
        let document = from_html(r#"<img src="javascript:alert(1)">"#).unwrap();
        assert_eq!(document.block_count(), 0);
    }

    #[test]
    fn imports_lists() {
        let document = from_html("<ul><li>one</li><li>two</li></ul>").unwrap();
        assert_eq!(document.plain_text(), "one\ntwo");

        let first = document.paragraph(0).unwrap();
        assert_eq!(first.format().list, Some(ListFormat::bulleted(0)));
        assert_eq!(
            document.paragraph(1).unwrap().format().list,
            Some(ListFormat::bulleted(0))
        );
    }

    #[test]
    fn ordered_lists_honor_start() {
        let document = from_html(r#"<ol start="3"><li>three</li><li>four</li></ol>"#).unwrap();
        assert_eq!(
            document.paragraph(0).unwrap().format().list,
            Some(ListFormat::numbered(0, 3))
        );
        assert_eq!(
            document.paragraph(1).unwrap().format().list,
            Some(ListFormat::numbered(0, 4))
        );
    }

    #[test]
    fn nested_lists_increase_level() {
        let document = from_html("<ul><li>outer<ul><li>inner</li></ul></li></ul>").unwrap();
        let levels: Vec<_> = (0..document.block_count())
            .map(|index| {
                document
                    .paragraph(index)
                    .unwrap()
                    .format()
                    .list
                    .as_ref()
                    .unwrap()
                    .level
            })
            .collect();
        assert!(levels.contains(&0));
        assert!(levels.contains(&1));
    }

    #[test]
    fn br_becomes_a_line_break() {
        let document = from_html("<p>a<br>b</p>").unwrap();
        assert_eq!(document.paragraph(0).unwrap().text(), "a\nb");
    }

    #[test]
    fn scripts_are_sanitized() {
        let document = from_html("<script>alert(1)</script><style>p{}</style><p>safe</p>").unwrap();
        assert_eq!(document.plain_text(), "safe");
    }

    #[test]
    fn malformed_html_is_handled() {
        let document = from_html("<p>unclosed <b>bold").unwrap();
        assert_eq!(document.plain_text(), "unclosed bold");
    }

    #[test]
    fn deeply_nested_html_is_bounded() {
        let html = format!("{}x{}", "<div>".repeat(2000), "</div>".repeat(2000));
        let document = from_html(&html).unwrap();
        assert!(document.validate().is_ok());
    }

    #[test]
    fn legacy_font_attributes_are_imported() {
        let document =
            from_html(r#"<p><font color="red" face="Arial" size="5">x</font></p>"#).unwrap();
        let run = document.paragraph(0).unwrap().content()[0]
            .as_text()
            .unwrap();
        assert_eq!(run.format().color, Some(Color::rgb(255, 0, 0)));
        assert_eq!(run.format().font_family.as_deref(), Some("Arial"));
        assert_eq!(run.format().font_size_pt, Some(24.0));
    }

    #[test]
    fn empty_and_whitespace_input_produce_empty_documents() {
        assert!(from_html("").unwrap().is_empty());
        assert!(from_html("   \n\t ").unwrap().is_empty());
    }

    #[test]
    fn oversized_input_is_rejected() {
        let limits = Limits {
            max_serialized_bytes: 8,
            ..Limits::default()
        };
        assert!(from_html_with_limits("<p>hello</p>", &limits).is_err());
    }
}
