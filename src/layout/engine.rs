//! The layout engine.

use std::ops::Range;

use crate::document::{Block, Document, Inline, Paragraph};
use crate::errors::{Error, Result};
use crate::formatting::{CharacterFormat, LineSpacing, TextAlignment};
use crate::layout::{BlockBox, DocumentLayout, LineBox, PositionedGlyph, PositionedRun, Rect};
use crate::typography::{FontFaceId, FontRequest, ShapedGlyph, ShapedText, TextLine, TextShaper};

/// Options controlling document layout.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutOptions {
    /// Content width in typographic points.
    pub width_pt: f32,
    /// Base font size in typographic points. Used when a run has no size.
    pub font_size_pt: f32,
    /// Preferred font for shaping.
    pub font: FontRequest,
}

impl LayoutOptions {
    /// Creates layout options with a 12pt base font.
    #[must_use]
    pub fn new(width_pt: f32) -> Self {
        Self {
            width_pt,
            font_size_pt: 12.0,
            font: FontRequest::default(),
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

        let border = self.border();
        let inset = border.map_or(0.0, |border| border.inset_pt());
        let content_width = options.width_pt - inset * 2.0;
        if content_width <= 0.0 {
            return Err(Error::InvalidDocument(
                "border and padding leave no content width".into(),
            ));
        }

        let mut y = inset;
        let header = layout_blocks(self.header(), shaper, options, inset, content_width, &mut y)?;
        let blocks = layout_blocks(self.blocks(), shaper, options, inset, content_width, &mut y)?;
        let footer = layout_blocks(self.footer(), shaper, options, inset, content_width, &mut y)?;
        let height = y + inset;

        Ok(DocumentLayout::new(
            header,
            blocks,
            footer,
            self.background().clone(),
            self.border().cloned(),
            options.width_pt,
            height,
        ))
    }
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
    for (index, block) in blocks.iter().enumerate() {
        match block {
            Block::Paragraph(paragraph) => {
                let format = paragraph.format();

                *y += format.space_before_pt.max(0.0);
                let block_top = *y;
                let lines = layout_paragraph(paragraph, block_top, shaper, options, left, width)?;
                let block_height: f32 = lines.iter().map(|line| line.rect.height).sum();
                output.push(BlockBox {
                    block_index: index,
                    rect: Rect::new(left, block_top, width, block_height),
                    lines,
                    media: None,
                });
                *y += block_height + format.space_after_pt.max(0.0);
            }
            Block::Media(media) => {
                let media_width = media.width_pt().unwrap_or(width).min(width).max(0.0);
                let media_height = media.height_pt().unwrap_or(options.font_size_pt).max(0.0);
                output.push(BlockBox {
                    block_index: index,
                    rect: Rect::new(left, *y, media_width, media_height),
                    lines: Vec::new(),
                    media: Some(media.media().clone()),
                });
                *y += media_height;
            }
        }
    }
    Ok(output)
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
            match shaper.fonts().metrics(item.font) {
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

            let char_len = text[item.glyph.cluster..]
                .chars()
                .next()
                .map_or(0, |ch| ch.len_utf8());
            let run = runs.last_mut().expect("run was just pushed");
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
        Border, CharacterFormat, Color, Document, FontManager, Paragraph, ParagraphFormat,
        TextAlignment, TextShaper,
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
}
