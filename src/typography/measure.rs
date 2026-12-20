//! Text measurement and line breaking.
//!
//! Text is shaped once with [`TextShaper::shape`], then measured in em units
//! (multiplied by the requested font size) and wrapped at Unicode line-break
//! opportunities from UAX #14. Overlong words are broken at grapheme
//! boundaries so every line makes progress.
//!
//! Line ranges are logical text ranges. Runs carry bidirectional levels for
//! display reordering via [`ShapedText::visual_run_order`].

use std::ops::Range;

use unicode_linebreak::{BreakOpportunity, linebreaks};
use unicode_segmentation::UnicodeSegmentation;

use crate::errors::{Error, Result};
use crate::typography::{FontRequest, ShapedGlyph, ShapedText, TextShaper};

/// Horizontal measurement of shaped text.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TextMetrics {
    /// Total advance width in typographic points.
    pub width: f32,
    /// Number of shaped glyphs.
    pub glyph_count: usize,
}

/// One laid-out line.
#[derive(Debug, Clone, PartialEq)]
pub struct TextLine {
    /// Source byte range covered by the line, excluding trailing whitespace.
    pub text_range: Range<usize>,
    /// Indices of the line's glyphs in [`LineLayout::shaped`].
    pub glyph_range: Range<usize>,
    /// Advance width in typographic points.
    pub width: f32,
}

/// The result of line breaking: shaped text plus its lines.
#[derive(Debug, Clone, PartialEq)]
pub struct LineLayout {
    shaped: ShapedText,
    lines: Vec<TextLine>,
    font_size_pt: f32,
}

impl LineLayout {
    /// The shaped glyphs shared by all lines.
    #[must_use]
    pub fn shaped(&self) -> &ShapedText {
        &self.shaped
    }

    /// The laid-out lines.
    #[must_use]
    pub fn lines(&self) -> &[TextLine] {
        &self.lines
    }

    /// Number of lines.
    #[must_use]
    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    /// Whether there are no lines.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Width of the widest line in typographic points.
    #[must_use]
    pub fn width(&self) -> f32 {
        self.lines.iter().map(|line| line.width).fold(0.0, f32::max)
    }

    /// Font size used for this layout, in typographic points.
    #[must_use]
    pub fn font_size_pt(&self) -> f32 {
        self.font_size_pt
    }
}

impl TextShaper {
    /// Measures shaped text in typographic points.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDocument`] when `font_size_pt` is not finite and
    /// positive.
    pub fn measure(
        &self,
        text: &str,
        request: &FontRequest,
        font_size_pt: f32,
    ) -> Result<TextMetrics> {
        validate_positive("font size", font_size_pt)?;
        let shaped = self.shape(text, request);
        Ok(TextMetrics {
            width: shaped.width() * font_size_pt,
            glyph_count: shaped.glyph_count(),
        })
    }

    /// Shapes and wraps text to `max_width_pt`.
    ///
    /// Breaks follow UAX #14. A word wider than the line is broken at grapheme
    /// boundaries. Trailing whitespace is excluded from line ranges and widths.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDocument`] when the font size or maximum width
    /// is not finite and positive.
    pub fn break_lines(
        &self,
        text: &str,
        request: &FontRequest,
        font_size_pt: f32,
        max_width_pt: f32,
    ) -> Result<LineLayout> {
        validate_positive("font size", font_size_pt)?;
        validate_positive("max width", max_width_pt)?;

        let shaped = self.shape(text, request);
        self.break_lines_shaped(text, shaped, font_size_pt, max_width_pt)
    }

    /// Wraps text that has already been shaped.
    ///
    /// This avoids shaping twice when a caller already has a [`ShapedText`],
    /// for example during document layout.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDocument`] when the font size or maximum width
    /// is not finite and positive.
    pub fn break_lines_shaped(
        &self,
        text: &str,
        shaped: ShapedText,
        font_size_pt: f32,
        max_width_pt: f32,
    ) -> Result<LineLayout> {
        validate_positive("font size", font_size_pt)?;
        validate_positive("max width", max_width_pt)?;

        let glyphs = shaped.glyphs();
        let widths = WidthIndex::new(glyphs);
        let mut ranges: Vec<Range<usize>> = Vec::new();

        if !text.is_empty() {
            let breaks: Vec<(usize, BreakOpportunity)> = linebreaks(text).collect();
            let allowed: Vec<usize> = breaks
                .iter()
                .filter(|(_, opportunity)| *opportunity == BreakOpportunity::Allowed)
                .map(|(offset, _)| *offset)
                .collect();

            let mut segment_start = 0;
            for (offset, opportunity) in breaks {
                if opportunity == BreakOpportunity::Mandatory {
                    wrap_segment(
                        text,
                        &widths,
                        font_size_pt,
                        max_width_pt,
                        segment_start,
                        offset,
                        &allowed,
                        &mut ranges,
                    );
                    segment_start = offset;
                }
            }
            if segment_start < text.len() {
                wrap_segment(
                    text,
                    &widths,
                    font_size_pt,
                    max_width_pt,
                    segment_start,
                    text.len(),
                    &allowed,
                    &mut ranges,
                );
            }
        }

        let mut lines = Vec::with_capacity(ranges.len());
        for range in ranges {
            // Glyph clusters are monotonic for LTR runs but descend inside
            // RTL runs, so collect matching glyphs instead of scanning once.
            let mut glyph_start = None;
            let mut glyph_end = 0;
            for (index, glyph) in glyphs.iter().enumerate() {
                if glyph.cluster >= range.start && glyph.cluster < range.end {
                    glyph_start.get_or_insert(index);
                    glyph_end = index + 1;
                }
            }
            lines.push(TextLine {
                width: widths.width(range.start, range.end) * font_size_pt,
                text_range: range,
                glyph_range: glyph_start.map_or(0..0, |start| start..glyph_end),
            });
        }

        Ok(LineLayout {
            shaped,
            lines,
            font_size_pt,
        })
    }
}

fn validate_positive(name: &str, value: f32) -> Result<()> {
    if !value.is_finite() || value <= 0.0 {
        return Err(Error::InvalidDocument(format!(
            "{name} must be finite and positive"
        )));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn wrap_segment(
    text: &str,
    widths: &WidthIndex,
    font_size_pt: f32,
    max_width_pt: f32,
    start: usize,
    end: usize,
    allowed: &[usize],
    lines: &mut Vec<Range<usize>>,
) {
    if start >= end {
        lines.push(start..start);
        return;
    }

    let mut segment_breaks: Vec<usize> = allowed
        .iter()
        .copied()
        .filter(|offset| *offset > start && *offset <= end)
        .collect();
    if segment_breaks.last() != Some(&end) {
        segment_breaks.push(end);
    }

    let mut line_start = start;
    while line_start < end {
        let mut chosen = None;
        for &offset in &segment_breaks {
            if offset <= line_start {
                continue;
            }
            if widths.width(line_start, offset) * font_size_pt <= max_width_pt {
                chosen = Some(offset);
            } else {
                break;
            }
        }

        let line_end = chosen.unwrap_or_else(|| {
            furthest_grapheme(text, widths, font_size_pt, line_start, end, max_width_pt)
        });

        lines.push(line_start..trim_end(text, line_start, line_end));

        let next = if line_end > line_start {
            line_end
        } else {
            next_grapheme_end(text, line_start, end)
        };
        line_start = if next == start {
            next
        } else {
            skip_spaces(text, next, end)
        };
    }
}

/// Prefix sums of glyph advances ordered by source cluster.
///
/// Glyph clusters are monotonic for LTR runs but descend inside RTL runs, so
/// sorting once lets width queries use binary search instead of a linear scan.
struct WidthIndex {
    clusters: Vec<usize>,
    prefix: Vec<f32>,
}

impl WidthIndex {
    fn new(glyphs: &[ShapedGlyph]) -> Self {
        let mut entries: Vec<(usize, f32)> = glyphs
            .iter()
            .map(|glyph| (glyph.cluster, glyph.x_advance))
            .collect();
        entries.sort_by_key(|(cluster, _)| *cluster);

        let mut clusters = Vec::with_capacity(entries.len());
        let mut prefix = Vec::with_capacity(entries.len() + 1);
        prefix.push(0.0);
        for (cluster, advance) in entries {
            clusters.push(cluster);
            let previous = prefix[prefix.len() - 1];
            prefix.push(previous + advance);
        }

        Self { clusters, prefix }
    }

    fn width(&self, start: usize, end: usize) -> f32 {
        if start >= end {
            return 0.0;
        }
        let low = self.clusters.partition_point(|cluster| *cluster < start);
        let high = self.clusters.partition_point(|cluster| *cluster < end);
        self.prefix[high] - self.prefix[low]
    }
}

fn furthest_grapheme(
    text: &str,
    widths: &WidthIndex,
    font_size_pt: f32,
    start: usize,
    limit: usize,
    max_width_pt: f32,
) -> usize {
    let mut best = start;
    for (index, grapheme) in text[start..limit].grapheme_indices(true) {
        let end = start + index + grapheme.len();
        if widths.width(start, end) * font_size_pt <= max_width_pt {
            best = end;
        } else {
            break;
        }
    }

    if best == start {
        text[start..limit]
            .graphemes(true)
            .next()
            .map_or(limit, |grapheme| start + grapheme.len())
    } else {
        best
    }
}

fn next_grapheme_end(text: &str, start: usize, limit: usize) -> usize {
    text[start..limit]
        .graphemes(true)
        .next()
        .map_or(limit, |grapheme| start + grapheme.len())
}

fn trim_end(text: &str, start: usize, end: usize) -> usize {
    let mut trimmed = end;
    while trimmed > start {
        let Some(ch) = text[..trimmed].chars().next_back() else {
            break;
        };
        if ch.is_whitespace() {
            trimmed -= ch.len_utf8();
        } else {
            break;
        }
    }
    trimmed
}

fn skip_spaces(text: &str, mut offset: usize, limit: usize) -> usize {
    while offset < limit {
        let Some(ch) = text[offset..limit].chars().next() else {
            break;
        };
        if ch == ' ' || ch == '\t' {
            offset += ch.len_utf8();
        } else {
            break;
        }
    }
    offset
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typography::FontManager;

    #[test]
    fn empty_text_measures_zero() {
        let shaper = TextShaper::new(FontManager::new());
        let metrics = shaper.measure("", &FontRequest::default(), 12.0).unwrap();
        assert_eq!(metrics.width, 0.0);
        assert_eq!(metrics.glyph_count, 0);
    }

    #[test]
    fn empty_text_has_no_lines() {
        let shaper = TextShaper::new(FontManager::new());
        let layout = shaper
            .break_lines("", &FontRequest::default(), 12.0, 100.0)
            .unwrap();
        assert!(layout.is_empty());
    }

    #[test]
    fn invalid_measurement_parameters_are_rejected() {
        let shaper = TextShaper::new(FontManager::new());
        assert!(shaper.measure("x", &FontRequest::default(), 0.0).is_err());
        assert!(
            shaper
                .break_lines("x", &FontRequest::default(), 12.0, f32::NAN)
                .is_err()
        );
    }

    #[test]
    fn text_without_fonts_still_forms_lines() {
        let shaper = TextShaper::new(FontManager::new());
        let layout = shaper
            .break_lines("hello world", &FontRequest::default(), 12.0, 100.0)
            .unwrap();
        assert_eq!(layout.line_count(), 1);
        assert_eq!(layout.lines()[0].text_range, 0..11);
        assert_eq!(layout.lines()[0].width, 0.0);
    }

    #[test]
    fn system_fonts_measure_positive_width() {
        let shaper = TextShaper::with_system_fonts();
        if shaper.fonts().is_empty() {
            return;
        }
        let metrics = shaper
            .measure("Hello", &FontRequest::default(), 12.0)
            .unwrap();
        assert!(metrics.width > 0.0);
        assert!(metrics.glyph_count > 0);
    }

    #[test]
    fn wide_width_keeps_one_line() {
        let shaper = TextShaper::with_system_fonts();
        if shaper.fonts().is_empty() {
            return;
        }
        let layout = shaper
            .break_lines(
                "the quick brown fox",
                &FontRequest::default(),
                12.0,
                10_000.0,
            )
            .unwrap();
        assert_eq!(layout.line_count(), 1);
        assert_eq!(layout.lines()[0].text_range, 0..19);
    }

    #[test]
    fn narrow_width_wraps_at_word_boundaries() {
        let shaper = TextShaper::with_system_fonts();
        if shaper.fonts().is_empty() {
            return;
        }
        let text = "the quick brown fox jumps over the lazy dog";
        let max_width = shaper
            .measure("quick", &FontRequest::default(), 12.0)
            .unwrap()
            .width;

        let layout = shaper
            .break_lines(text, &FontRequest::default(), 12.0, max_width)
            .unwrap();

        assert!(layout.line_count() > 1);
        assert_eq!(layout.lines().first().unwrap().text_range.start, 0);
        assert!(layout.lines().last().unwrap().text_range.end <= text.len());

        let mut previous_end = 0;
        for line in layout.lines() {
            assert!(line.text_range.start >= previous_end);
            assert!(line.text_range.start < line.text_range.end);
            assert!(line.width <= max_width + 0.001);
            previous_end = line.text_range.end;
        }
    }

    #[test]
    fn overlong_word_is_broken_at_graphemes() {
        let shaper = TextShaper::with_system_fonts();
        if shaper.fonts().is_empty() {
            return;
        }
        let text = "abcdefghij";
        let max_width = shaper
            .measure("abc", &FontRequest::default(), 12.0)
            .unwrap()
            .width;

        let layout = shaper
            .break_lines(text, &FontRequest::default(), 12.0, max_width)
            .unwrap();

        assert!(layout.line_count() > 1);
        assert_eq!(layout.lines().first().unwrap().text_range.start, 0);
        assert!(layout.lines().last().unwrap().text_range.end <= text.len());
        for line in layout.lines() {
            assert!(!line.text_range.is_empty());
        }
    }

    #[test]
    fn explicit_newline_starts_a_new_line() {
        let shaper = TextShaper::with_system_fonts();
        if shaper.fonts().is_empty() {
            return;
        }
        let layout = shaper
            .break_lines("a\nb", &FontRequest::default(), 12.0, 10_000.0)
            .unwrap();
        assert_eq!(layout.line_count(), 2);
        assert_eq!(layout.lines()[0].text_range, 0..1);
        assert_eq!(layout.lines()[1].text_range, 2..3);
    }

    #[test]
    fn glyph_ranges_follow_line_ranges() {
        let shaper = TextShaper::with_system_fonts();
        if shaper.fonts().is_empty() {
            return;
        }
        let layout = shaper
            .break_lines("hello world", &FontRequest::default(), 12.0, 10_000.0)
            .unwrap();
        let line = &layout.lines()[0];
        assert_eq!(line.glyph_range.start, 0);
        assert_eq!(line.glyph_range.end, layout.shaped().glyph_count());
    }

    #[test]
    fn width_index_matches_linear_scan() {
        let glyph = |cluster, advance| ShapedGlyph {
            glyph_id: 0,
            cluster,
            x_advance: advance,
            y_advance: 0.0,
            x_offset: 0.0,
            y_offset: 0.0,
        };
        let glyphs = vec![glyph(5, 1.5), glyph(0, 2.0), glyph(5, 0.5), glyph(2, 1.0)];
        let index = WidthIndex::new(&glyphs);

        for start in 0..8 {
            for end in start..8 {
                let expected: f32 = glyphs
                    .iter()
                    .filter(|glyph| glyph.cluster >= start && glyph.cluster < end)
                    .map(|glyph| glyph.x_advance)
                    .sum();
                assert!(
                    (index.width(start, end) - expected).abs() < 1e-6,
                    "{start}..{end}"
                );
            }
        }
    }
}
