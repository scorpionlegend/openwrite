//! The layout engine.

use std::ops::Range;

use crate::document::{Block, Document, Inline, Paragraph};
use crate::errors::{Error, Result};
use crate::formatting::{CharacterFormat, LineSpacing, TextAlignment};
use crate::layout::{BlockBox, DocumentLayout, LineBox, PositionedGlyph, PositionedRun, Rect};
use crate::media::{MediaAlignment, MediaBlock, MediaWrap};
use crate::typography::{FontFaceId, FontRequest, ShapedGlyph, ShapedText, TextLine, TextShaper};

const MIN_WRAP_TEXT_WIDTH: f32 = 48.0;
const WRAP_GUTTER: f32 = 8.0;

/// Options controlling document layout.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutOptions {
    /// Content width in typographic points.
    pub width_pt: f32,
    /// Base font size in typographic points. Used when a run has no size.
    pub font_size_pt: f32,
    /// Preferred font for shaping.
    pub font: FontRequest,
    /// Space above the document content, in points.
    pub margin_top_pt: f32,
    /// Space to the right of the document content, in points.
    pub margin_right_pt: f32,
    /// Space below the document content, in points.
    pub margin_bottom_pt: f32,
    /// Space to the left of the document content, in points.
    pub margin_left_pt: f32,
}

impl LayoutOptions {
    /// Creates layout options with a 12pt base font and no margins.
    #[must_use]
    pub fn new(width_pt: f32) -> Self {
        Self {
            width_pt,
            font_size_pt: 12.0,
            font: FontRequest::default(),
            margin_top_pt: 0.0,
            margin_right_pt: 0.0,
            margin_bottom_pt: 0.0,
            margin_left_pt: 0.0,
        }
    }

    /// Sets the base font size.
    #[must_use]
    pub fn with_font_size_pt(mut self, font_size_pt: f32) -> Self {
        self.font_size_pt = font_size_pt;
        self
    }

    /// Sets the preferred font.
    #[must_use]
    pub fn with_font(mut self, font: FontRequest) -> Self {
        self.font = font;
        self
    }

    /// Sets equal margins on all sides.
    #[must_use]
    pub fn with_margin_pt(mut self, margin_pt: f32) -> Self {
        self.margin_top_pt = margin_pt;
        self.margin_right_pt = margin_pt;
        self.margin_bottom_pt = margin_pt;
        self.margin_left_pt = margin_pt;
        self
    }

    /// Sets individual margins in top, right, bottom, left order.
    #[must_use]
    pub fn with_margins_pt(
        mut self,
        top_pt: f32,
        right_pt: f32,
        bottom_pt: f32,
        left_pt: f32,
    ) -> Self {
        self.margin_top_pt = top_pt;
        self.margin_right_pt = right_pt;
        self.margin_bottom_pt = bottom_pt;
        self.margin_left_pt = left_pt;
        self
    }
}

impl Document {
    /// Lays the document out into positioned blocks, lines and glyphs.
    ///
    /// Paragraph indentation, first-line indent, list indentation, alignment,
    /// spacing before/after and line spacing are applied. Character formatting
    /// (font, size, color and other attributes) is preserved on positioned
    /// runs.
    ///
    /// Line breaking uses the base font size. Per-run font sizes affect glyph
    /// advances and line heights after breaking.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDocument`] when the layout width or font size
    /// is not finite and positive.
    pub fn layout(&self, shaper: &TextShaper, options: &LayoutOptions) -> Result<DocumentLayout> {
        if !options.width_pt.is_finite() || options.width_pt <= 0.0 {
            return Err(Error::InvalidDocument(
                "layout width must be finite and positive".into(),
            ));
        }
        if !options.font_size_pt.is_finite() || options.font_size_pt <= 0.0 {
            return Err(Error::InvalidDocument(
                "layout font size must be finite and positive".into(),
            ));
        }
        for (name, value) in [
            ("top", options.margin_top_pt),
            ("right", options.margin_right_pt),
            ("bottom", options.margin_bottom_pt),
            ("left", options.margin_left_pt),
        ] {
            if !value.is_finite() || value < 0.0 {
                return Err(Error::InvalidDocument(format!(
                    "layout {name} margin must be finite and non-negative"
                )));
            }
        }

        let border = self.border();
        let inset = border.map_or(0.0, |border| border.inset_pt());
        let content_left = options.margin_left_pt + inset;
        let content_width =
            options.width_pt - options.margin_left_pt - options.margin_right_pt - inset * 2.0;
        if content_width <= 0.0 {
            return Err(Error::InvalidDocument(
                "margins, border and padding leave no content width".into(),
            ));
        }

        let mut y = options.margin_top_pt + inset;
        let header = layout_blocks(
            self.header(),
            shaper,
            options,
            content_left,
            content_width,
            &mut y,
        )?;
        let blocks = layout_blocks(
            self.blocks(),
            shaper,
            options,
            content_left,
            content_width,
            &mut y,
        )?;
        let footer = layout_blocks(
            self.footer(),
            shaper,
            options,
            content_left,
            content_width,
            &mut y,
        )?;
        let height = y + inset + options.margin_bottom_pt;

        Ok(DocumentLayout::new(
            header,
            blocks,
            footer,
            source_texts(self.header()),
            source_texts(self.blocks()),
            source_texts(self.footer()),
            self.background().clone(),
            self.border().cloned(),
            options.width_pt,
            height,
        ))
    }
}

fn source_texts(blocks: &[Block]) -> Vec<String> {
    blocks
        .iter()
        .map(|block| match block {
            Block::Paragraph(paragraph) => paragraph.text(),
            Block::Media(_) => String::new(),
        })
        .collect()
}

fn layout_blocks(
    blocks: &[Block],
    shaper: &TextShaper,
    options: &LayoutOptions,
    left: f32,
    width: f32,
    y: &mut f32,
) -> Result<Vec<BlockBox>> {
    let mut output = Vec::new();
    let mut float: Option<Float> = None;

    for (index, block) in blocks.iter().enumerate() {
        match block {
            Block::Paragraph(paragraph) => {
                let format = paragraph.format();

                *y += format.space_before_pt.max(0.0);
                let block_top = *y;
                let lines = layout_paragraph_flow(
                    paragraph,
                    shaper,
                    options,
                    left,
                    width,
                    float.as_ref(),
                    y,
                )?;
                let block_height: f32 = lines.iter().map(|line| line.rect.height).sum();
                output.push(BlockBox {
                    block_index: index,
                    rect: Rect::new(left, block_top, width, block_height),
                    lines,
                    media: None,
                });
                *y += format.space_after_pt.max(0.0);

                if float.as_ref().is_some_and(|active| *y >= active.bottom()) {
                    float = None;
                }
            }
            Block::Media(media) => {
                if let Some(active) = float.take() {
                    *y = (*y).max(active.bottom());
                }

                let (media_width, media_height) = media_size(media, width, options.font_size_pt);
                let alignment = media.alignment();
                let x = media_x(alignment, left, width, media_width);

                let can_wrap = media.wrap() == MediaWrap::Square
                    && alignment != MediaAlignment::Center
                    && media_width + MIN_WRAP_TEXT_WIDTH < width;

                let rect = Rect::new(x, *y, media_width, media_height);
                output.push(BlockBox {
                    block_index: index,
                    rect,
                    lines: Vec::new(),
                    media: Some(media.clone()),
                });

                if can_wrap {
                    float = Some(Float {
                        side: alignment,
                        rect,
                    });
                } else {
                    *y += media_height;
                }
            }
        }
    }

    if let Some(active) = float {
        *y = (*y).max(active.bottom());
    }

    Ok(output)
}

struct Float {
    side: MediaAlignment,
    rect: Rect,
}

impl Float {
    fn bottom(&self) -> f32 {
        self.rect.bottom()
    }
}

fn media_size(media: &MediaBlock, content_width: f32, fallback_height: f32) -> (f32, f32) {
    let aspect = media.aspect_ratio();
    let requested_width = media.width_pt();
    let requested_height = media.height_pt();

    let (mut width, mut height) = match (requested_width, requested_height, aspect) {
        (Some(width), Some(height), _) => (width, height),
        (Some(width), None, Some(aspect)) => (width, width / aspect),
        (None, Some(height), Some(aspect)) => (height * aspect, height),
        (Some(width), None, None) => (width, fallback_height),
        (None, Some(height), None) => (content_width, height),
        (None, None, Some(aspect)) => (content_width, content_width / aspect),
        (None, None, None) => (content_width, fallback_height),
    };

    width = width.clamp(0.0, content_width);
    if !height.is_finite() || height <= 0.0 {
        height = fallback_height;
    }
    (width, height)
}

fn media_x(alignment: MediaAlignment, left: f32, width: f32, media_width: f32) -> f32 {
    match alignment {
        MediaAlignment::Left => left,
        MediaAlignment::Center => left + (width - media_width) / 2.0,
        MediaAlignment::Right => left + width - media_width,
    }
}

#[allow(clippy::too_many_arguments)]
fn layout_paragraph_flow(
    paragraph: &Paragraph,
    shaper: &TextShaper,
    options: &LayoutOptions,
    left: f32,
    width: f32,
    float: Option<&Float>,
    y: &mut f32,
) -> Result<Vec<LineBox>> {
    let Some(float) = float.filter(|active| *y < active.bottom()) else {
        let lines = layout_paragraph(paragraph, *y, shaper, options, left, width)?;
        *y += lines.iter().map(|line| line.rect.height).sum::<f32>();
        return Ok(lines);
    };

    let mut lines = Vec::new();
    let mut remaining = paragraph.clone();
    let mut base = 0usize;

    while *y < float.bottom() && remaining.text_len_bytes() > 0 {
        let narrow_width = width - float.rect.width - WRAP_GUTTER;
        if narrow_width <= 1.0 {
            break;
        }

        let narrow_left = match float.side {
            MediaAlignment::Left => left + float.rect.width + WRAP_GUTTER,
            _ => left,
        };

        let chunk = layout_paragraph(&remaining, *y, shaper, options, narrow_left, narrow_width)?;
        let mut taken = 0usize;
        while taken < chunk.len() && *y < float.bottom() {
            let mut line = chunk[taken].clone();
            *y += line.rect.height;
            offset_line(&mut line, base);
            lines.push(line);
            taken += 1;
        }

        if taken == 0 {
            break;
        }

        let consumed = chunk.get(taken).map_or_else(
            || chunk[taken - 1].text_range.end,
            |next| next.text_range.start,
        );
        if consumed == 0 {
            break;
        }

        let len = remaining.text_len_bytes();
        if consumed >= len {
            base += consumed;
            remaining = Paragraph::new();
            break;
        }
        remaining = remaining.slice(consumed, len)?;
        base += consumed;
    }

    if *y < float.bottom() {
        *y = float.bottom();
    }

    if remaining.text_len_bytes() > 0 {
        let rest = layout_paragraph(&remaining, *y, shaper, options, left, width)?;
        for mut line in rest {
            offset_line(&mut line, base);
            *y += line.rect.height;
            lines.push(line);
        }
    }

    Ok(lines)
}

fn offset_line(line: &mut LineBox, delta: usize) {
    line.text_range = line.text_range.start + delta..line.text_range.end + delta;
    for run in &mut line.runs {
        run.text_range = run.text_range.start + delta..run.text_range.end + delta;
        for glyph in &mut run.glyphs {
            glyph.cluster += delta;
        }
    }
}

fn layout_paragraph(
    paragraph: &Paragraph,
    top: f32,
    shaper: &TextShaper,
    options: &LayoutOptions,
    left: f32,
    width: f32,
) -> Result<Vec<LineBox>> {
    let format = paragraph.format();
    let text = paragraph.text();
    let shaped = shaper.shape(&text, &options.font);

    let list_indent = format
        .list
        .as_ref()
        .map_or(0.0, |list| (list.level as f32 + 1.0) * 18.0);
    let content_width =
        (width - format.indent_start_pt - format.indent_end_pt - list_indent).max(1.0);

    let line_layout =
        shaper.break_lines_shaped(&text, shaped, options.font_size_pt, content_width)?;
    let shaped = line_layout.shaped();
    let source = source_runs(paragraph);
    let fallback = CharacterFormat::default();
    let default_metrics = shaper
        .fonts()
        .find(&options.font)
        .and_then(|face| shaper.fonts().metrics(face.id));

    let line_texts: Vec<TextLine> = if line_layout.lines().is_empty() {
        vec![TextLine {
            text_range: 0..0,
            glyph_range: 0..0,
            width: 0.0,
        }]
    } else {
        line_layout.lines().to_vec()
    };

    let mut lines = Vec::with_capacity(line_texts.len());
    let mut y = top;
    let mut metrics_cache: std::collections::HashMap<FontFaceId, Option<crate::FontMetrics>> =
        std::collections::HashMap::new();

    for (line_index, line) in line_texts.iter().enumerate() {
        let is_first = line_index == 0;
        let is_last = line_index + 1 == line_texts.len();
        let first_indent = if is_first {
            format.first_line_indent_pt
        } else {
            0.0
        };
        let base_x = left + format.indent_start_pt + list_indent + first_indent;
        let available = (left + width - base_x - format.indent_end_pt).max(1.0);

        let mut measured: Vec<MeasuredGlyph<'_>> = Vec::new();
        for index in line.glyph_range.clone() {
            let glyph = &shaped.glyphs()[index];
            let Some((font, level)) = run_for_glyph(shaped, index) else {
                continue;
            };
            let character_format = format_at_cluster(&source, glyph.cluster).unwrap_or(&fallback);
            let size_pt = character_format
                .font_size_pt
                .unwrap_or(options.font_size_pt);
            measured.push(MeasuredGlyph {
                glyph,
                font,
                level,
                format: character_format,
                size_pt,
                advance: glyph.x_advance * size_pt,
            });
        }

        let natural_width: f32 = measured.iter().map(|item| item.advance).sum();

        let mut ascent = 0.0f32;
        let mut descent = 0.0f32;
        let mut line_gap = 0.0f32;
        for item in &measured {
            let metrics = *metrics_cache
                .entry(item.font)
                .or_insert_with(|| shaper.fonts().metrics(item.font));
            match metrics {
                Some(metrics) => {
                    ascent = ascent.max(metrics.ascent * item.size_pt);
                    descent = descent.max(metrics.descent * item.size_pt);
                    line_gap = line_gap.max(metrics.line_gap * item.size_pt);
                }
                None => {
                    ascent = ascent.max(0.8 * item.size_pt);
                    descent = descent.max(0.2 * item.size_pt);
                }
            }
        }
        if measured.is_empty() {
            match default_metrics {
                Some(metrics) => {
                    ascent = metrics.ascent * options.font_size_pt;
                    descent = metrics.descent * options.font_size_pt;
                    line_gap = metrics.line_gap * options.font_size_pt;
                }
                None => {
                    ascent = 0.8 * options.font_size_pt;
                    descent = 0.2 * options.font_size_pt;
                }
            }
        }

        let natural_height = ascent + descent + line_gap;
        let height = match format.line_spacing {
            LineSpacing::Multiple(multiple) => natural_height * multiple,
            LineSpacing::Exact(points) => points,
        };
        let leading = (height - natural_height).max(0.0);
        let baseline = y + leading / 2.0 + ascent;

        if format.alignment == TextAlignment::Justify && !is_last {
            let extra = available - natural_width;
            let spaces = measured
                .iter()
                .filter(|item| is_space_at(&text, item.glyph.cluster))
                .count();
            if extra > 0.0 && spaces > 0 {
                let addition = extra / spaces as f32;
                for item in &mut measured {
                    if is_space_at(&text, item.glyph.cluster) {
                        item.advance += addition;
                    }
                }
            }
        }

        let line_width: f32 = measured.iter().map(|item| item.advance).sum();
        let x = match format.alignment {
            TextAlignment::Left | TextAlignment::Justify => base_x,
            TextAlignment::Center => base_x + (available - line_width) / 2.0,
            TextAlignment::Right => base_x + available - line_width,
        };

        let mut runs: Vec<PositionedRun> = Vec::new();
        let mut pen = x;
        for item in measured {
            let needs_run = match runs.last() {
                Some(run) => {
                    run.font != item.font || run.format != *item.format || run.level != item.level
                }
                None => true,
            };
            if needs_run {
                runs.push(PositionedRun {
                    font: item.font,
                    format: item.format.clone(),
                    size_pt: item.size_pt,
                    level: item.level,
                    text_range: item.glyph.cluster..item.glyph.cluster,
                    glyphs: Vec::new(),
                });
            }

            let char_len = text
                .get(item.glyph.cluster..)
                .and_then(|rest| rest.chars().next())
                .map_or(0, |ch| ch.len_utf8());
            if let Some(run) = runs.last_mut() {
                if run.glyphs.is_empty() {
                    run.text_range = item.glyph.cluster..item.glyph.cluster + char_len;
                } else {
                    run.text_range.start = run.text_range.start.min(item.glyph.cluster);
                    run.text_range.end = run.text_range.end.max(item.glyph.cluster + char_len);
                }
                run.glyphs.push(PositionedGlyph {
                    glyph_id: item.glyph.glyph_id,
                    cluster: item.glyph.cluster,
                    x: pen + item.glyph.x_offset * item.size_pt,
                    y: baseline,
                    advance: item.advance,
                    x_offset: item.glyph.x_offset * item.size_pt,
                    y_offset: item.glyph.y_offset * item.size_pt,
                });
            }
            pen += item.advance;
        }

        lines.push(LineBox {
            rect: Rect::new(left, y, width, height),
            baseline,
            text_range: line.text_range.clone(),
            runs,
        });
        y += height;
    }

    Ok(lines)
}

struct SourceRun {
    range: Range<usize>,
    format: CharacterFormat,
}

struct MeasuredGlyph<'a> {
    glyph: &'a ShapedGlyph,
    font: FontFaceId,
    level: u8,
    format: &'a CharacterFormat,
    size_pt: f32,
    advance: f32,
}

fn source_runs(paragraph: &Paragraph) -> Vec<SourceRun> {
    let mut offset = 0;
    let mut runs = Vec::new();
    for inline in paragraph.content() {
        let Inline::Text(run) = inline;
        let end = offset + run.text().len();
        runs.push(SourceRun {
            range: offset..end,
            format: run.format().clone(),
        });
        offset = end;
    }
    runs
}

fn format_at_cluster(runs: &[SourceRun], cluster: usize) -> Option<&CharacterFormat> {
    if let Some(run) = runs.iter().find(|run| run.range.contains(&cluster)) {
        return Some(&run.format);
    }
    runs.iter()
        .rev()
        .find(|run| run.range.start <= cluster)
        .map(|run| &run.format)
}

fn run_for_glyph(shaped: &ShapedText, index: usize) -> Option<(FontFaceId, u8)> {
    shaped
        .runs()
        .iter()
        .find(|run| run.glyph_range.contains(&index))
        .map(|run| (run.font, run.level))
}

fn is_space_at(text: &str, cluster: usize) -> bool {
    text[cluster..]
        .chars()
        .next()
        .is_some_and(char::is_whitespace)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Border, CharacterFormat, Color, Document, FontManager, MediaRef, Paragraph,
        ParagraphFormat, TextAlignment, TextShaper,
    };

    fn shaper() -> TextShaper {
        TextShaper::with_system_fonts()
    }

    fn paragraph(text: &str) -> Paragraph {
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text(text, CharacterFormat::default())
            .unwrap();
        paragraph
    }

    #[test]
    fn empty_document_lays_out_nothing() {
        let document = Document::new();
        let shaper = TextShaper::new(FontManager::new());
        let layout = document
            .layout(&shaper, &LayoutOptions::new(200.0))
            .unwrap();

        assert!(layout.is_empty());
        assert_eq!(layout.width(), 200.0);
        assert_eq!(layout.height(), 0.0);
    }

    #[test]
    fn invalid_options_are_rejected() {
        let document = Document::new();
        let shaper = TextShaper::new(FontManager::new());

        assert!(document.layout(&shaper, &LayoutOptions::new(0.0)).is_err());
        assert!(
            document
                .layout(
                    &shaper,
                    &LayoutOptions {
                        font_size_pt: 0.0,
                        ..LayoutOptions::new(100.0)
                    }
                )
                .is_err()
        );
    }

    #[test]
    fn paragraph_lays_out_lines_and_glyphs() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let mut document = Document::new();
        document.push_paragraph(paragraph("Hello world")).unwrap();

        let layout = document
            .layout(&shaper, &LayoutOptions::new(300.0))
            .unwrap();

        assert_eq!(layout.blocks().len(), 1);
        let block = &layout.blocks()[0];
        assert_eq!(block.lines.len(), 1);
        let line = &block.lines[0];
        assert_eq!(line.text_range, 0..11);
        assert!(!line.runs.is_empty());
        assert!(line.baseline > line.rect.y);
        assert!(layout.height() > 0.0);

        let mut previous = f32::NEG_INFINITY;
        for run in &line.runs {
            for glyph in &run.glyphs {
                assert!(glyph.x >= previous);
                previous = glyph.x;
            }
        }
    }

    #[test]
    fn narrow_width_produces_multiple_lines() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let mut document = Document::new();
        document
            .push_paragraph(paragraph("the quick brown fox jumps"))
            .unwrap();

        let layout = document.layout(&shaper, &LayoutOptions::new(60.0)).unwrap();
        let lines = &layout.blocks()[0].lines;

        assert!(lines.len() > 1);
        for pair in lines.windows(2) {
            assert!(pair[1].rect.y >= pair[0].rect.bottom() - 0.001);
        }
    }

    #[test]
    fn spacing_before_and_after_affects_height() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let mut plain = Document::new();
        plain.push_paragraph(paragraph("text")).unwrap();
        let plain_height = plain
            .layout(&shaper, &LayoutOptions::new(300.0))
            .unwrap()
            .height();

        let mut spaced = Document::new();
        let mut spaced_paragraph = paragraph("text");
        spaced_paragraph.set_format(
            ParagraphFormat::default()
                .with_space_before_pt(10.0)
                .with_space_after_pt(20.0),
        );
        spaced.push_paragraph(spaced_paragraph).unwrap();
        let spaced_height = spaced
            .layout(&shaper, &LayoutOptions::new(300.0))
            .unwrap()
            .height();

        assert!((spaced_height - plain_height - 30.0).abs() < 0.001);
    }

    #[test]
    fn center_alignment_offsets_glyphs() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let mut left = Document::new();
        left.push_paragraph(paragraph("centered")).unwrap();
        let left_x = left
            .layout(&shaper, &LayoutOptions::new(400.0))
            .unwrap()
            .blocks()[0]
            .lines[0]
            .runs[0]
            .glyphs[0]
            .x;

        let mut centered = Document::new();
        let mut centered_paragraph = paragraph("centered");
        centered_paragraph
            .set_format(ParagraphFormat::default().with_alignment(TextAlignment::Center));
        centered.push_paragraph(centered_paragraph).unwrap();
        let center_x = centered
            .layout(&shaper, &LayoutOptions::new(400.0))
            .unwrap()
            .blocks()[0]
            .lines[0]
            .runs[0]
            .glyphs[0]
            .x;

        assert!(center_x > left_x);
    }

    #[test]
    fn indentation_shifts_glyphs() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let mut document = Document::new();
        let mut indented = paragraph("indented");
        indented.set_format(ParagraphFormat::default().with_indent_start_pt(24.0));
        document.push_paragraph(indented).unwrap();

        let layout = document
            .layout(&shaper, &LayoutOptions::new(300.0))
            .unwrap();
        assert!(layout.blocks()[0].lines[0].runs[0].glyphs[0].x >= 24.0);
    }

    #[test]
    fn exact_line_spacing_sets_line_height() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let mut document = Document::new();
        let mut spaced = paragraph("text");
        spaced.set_format(ParagraphFormat::default().with_line_spacing(LineSpacing::Exact(30.0)));
        document.push_paragraph(spaced).unwrap();

        let layout = document
            .layout(&shaper, &LayoutOptions::new(300.0))
            .unwrap();
        assert!((layout.blocks()[0].lines[0].rect.height - 30.0).abs() < 0.001);
    }

    #[test]
    fn larger_font_size_increases_line_height() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let mut small = Document::new();
        small.push_paragraph(paragraph("text")).unwrap();
        let small_height = small
            .layout(&shaper, &LayoutOptions::new(300.0))
            .unwrap()
            .height();

        let mut large = Document::new();
        let mut large_paragraph = Paragraph::new();
        large_paragraph
            .push_text("text", CharacterFormat::default().with_font_size_pt(36.0))
            .unwrap();
        large.push_paragraph(large_paragraph).unwrap();
        let large_height = large
            .layout(&shaper, &LayoutOptions::new(300.0))
            .unwrap()
            .height();

        assert!(large_height > small_height);
    }

    #[test]
    fn rtl_text_lays_out_without_panicking() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let mut document = Document::new();
        document.push_paragraph(paragraph("אבג abc")).unwrap();

        let layout = document
            .layout(&shaper, &LayoutOptions::new(300.0))
            .unwrap();
        assert!(!layout.blocks()[0].lines.is_empty());
        for line in &layout.blocks()[0].lines {
            for run in &line.runs {
                for glyph in &run.glyphs {
                    assert!(glyph.x.is_finite());
                    assert!(glyph.y.is_finite());
                }
            }
        }
    }

    #[test]
    fn header_and_footer_are_laid_out() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let mut body_only = Document::new();
        body_only.push_paragraph(paragraph("body")).unwrap();
        let body_height = body_only
            .layout(&shaper, &LayoutOptions::new(300.0))
            .unwrap()
            .height();

        let mut document = Document::new();
        document.push_paragraph(paragraph("body")).unwrap();
        document
            .set_header(vec![paragraph("header").into()])
            .unwrap();
        document
            .set_footer(vec![paragraph("footer").into()])
            .unwrap();

        let layout = document
            .layout(&shaper, &LayoutOptions::new(300.0))
            .unwrap();

        assert_eq!(layout.header().len(), 1);
        assert_eq!(layout.footer().len(), 1);
        assert_eq!(layout.blocks().len(), 1);
        assert!(layout.height() > body_height);
    }

    #[test]
    fn background_and_border_are_exposed() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let mut document = Document::new();
        document.push_paragraph(paragraph("text")).unwrap();
        document.background_mut().color = Some(Color::rgb(1, 2, 3));
        document
            .set_border(Some(Border::new(2.0).with_padding_pt(6.0)))
            .unwrap();

        let layout = document
            .layout(&shaper, &LayoutOptions::new(300.0))
            .unwrap();

        assert_eq!(layout.background().color, Some(Color::rgb(1, 2, 3)));
        assert_eq!(layout.border().unwrap().width_pt, 2.0);
        assert!(layout.blocks()[0].rect.x >= 8.0);
        assert!(layout.blocks()[0].lines[0].rect.x >= 8.0);
        assert!(layout.height() >= 16.0);
    }

    #[test]
    fn oversized_border_is_rejected() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let mut document = Document::new();
        document.push_paragraph(paragraph("text")).unwrap();
        document.set_border(Some(Border::new(60.0))).unwrap();

        assert!(
            document
                .layout(&shaper, &LayoutOptions::new(100.0))
                .is_err()
        );
    }

    #[test]
    fn invalid_border_is_rejected_when_set() {
        let mut document = Document::new();
        assert!(document.set_border(Some(Border::new(f32::NAN))).is_err());
    }

    #[test]
    fn media_alignment_positions_block() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        for (alignment, expected_x) in [
            (MediaAlignment::Left, 0.0),
            (MediaAlignment::Center, 75.0),
            (MediaAlignment::Right, 150.0),
        ] {
            let mut document = Document::new();
            document
                .push_media(
                    MediaBlock::new(MediaRef::image("x.png"))
                        .with_width_pt(50.0)
                        .with_height_pt(20.0)
                        .with_alignment(alignment),
                )
                .unwrap();

            let layout = document
                .layout(&shaper, &LayoutOptions::new(200.0))
                .unwrap();
            let media = layout
                .blocks()
                .iter()
                .find(|block| block.media.is_some())
                .unwrap();
            assert!((media.rect.x - expected_x).abs() < 0.001);
        }
    }

    #[test]
    fn media_aspect_ratio_sizes_height() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let mut document = Document::new();
        document
            .push_media(
                MediaBlock::new(MediaRef::image("x.png"))
                    .with_width_pt(100.0)
                    .with_aspect_ratio(2.0),
            )
            .unwrap();

        let layout = document
            .layout(&shaper, &LayoutOptions::new(200.0))
            .unwrap();
        let media = layout
            .blocks()
            .iter()
            .find(|block| block.media.is_some())
            .unwrap();
        assert!((media.rect.width - 100.0).abs() < 0.001);
        assert!((media.rect.height - 50.0).abs() < 0.001);
    }

    #[test]
    fn square_wrap_narrows_lines_beside_media() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let mut document = Document::new();
        document
            .push_media(
                MediaBlock::new(MediaRef::image("x.png"))
                    .with_width_pt(80.0)
                    .with_height_pt(40.0)
                    .with_wrap(MediaWrap::Square),
            )
            .unwrap();
        document
            .push_paragraph(paragraph(
                &"the quick brown fox jumps over the lazy dog ".repeat(3),
            ))
            .unwrap();

        let layout = document
            .layout(&shaper, &LayoutOptions::new(200.0))
            .unwrap();
        let lines = &layout.blocks()[1].lines;

        assert!(
            lines
                .iter()
                .any(|line| line.rect.x > 0.0 && line.rect.width < 200.0)
        );
        assert!(
            lines
                .iter()
                .any(|line| line.rect.x == 0.0 && line.rect.width == 200.0)
        );
    }

    #[test]
    fn media_alt_text_appears_in_plain_text() {
        let mut document = Document::new();
        document
            .push_media(MediaBlock::new(MediaRef::image("x.png")).with_alternative_text("A logo"))
            .unwrap();

        assert_eq!(document.plain_text(), "A logo");
    }

    #[test]
    fn margins_shift_and_narrow_content() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let mut document = Document::new();
        document.push_paragraph(paragraph("text")).unwrap();

        let plain = document
            .layout(&shaper, &LayoutOptions::new(200.0))
            .unwrap();
        let margined = document
            .layout(
                &shaper,
                &LayoutOptions::new(200.0).with_margins_pt(10.0, 20.0, 30.0, 40.0),
            )
            .unwrap();

        assert_eq!(margined.blocks()[0].rect.x, 40.0);
        assert_eq!(margined.blocks()[0].lines[0].rect.x, 40.0);
        assert_eq!(margined.blocks()[0].lines[0].rect.width, 140.0);
        assert!((margined.height() - plain.height() - 40.0).abs() < 0.001);
    }

    #[test]
    fn invalid_margins_are_rejected() {
        let document = Document::new();
        let shaper = TextShaper::new(FontManager::new());

        assert!(
            document
                .layout(&shaper, &LayoutOptions::new(100.0).with_margin_pt(-1.0))
                .is_err()
        );
        assert!(
            document
                .layout(&shaper, &LayoutOptions::new(100.0).with_margin_pt(f32::NAN))
                .is_err()
        );
        assert!(
            document
                .layout(
                    &shaper,
                    &LayoutOptions::new(100.0).with_margins_pt(0.0, 60.0, 0.0, 60.0)
                )
                .is_err()
        );
    }
}
