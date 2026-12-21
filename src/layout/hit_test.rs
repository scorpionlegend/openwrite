//! Point-to-position hit testing.
//!
//! Maps pointer coordinates onto logical [`Position`] values using the line
//! boxes, positioned runs and glyphs produced by layout. The mapping respects
//! margins, line boxes and the visual order of bidirectional runs.

use crate::editing::Position;
use crate::layout::{DocumentLayout, LineBox};
use crate::typography::TextDirection;

impl DocumentLayout {
    /// The logical position nearest to a point.
    ///
    /// `x` and `y` are in the same typographic point space as the layout
    /// geometry. The nearest line is used when `y` is above or below the
    /// content, and the nearest caret stop is used when `x` is past a line
    /// edge. Glyph clusters are mapped back through their run's visual order,
    /// so clicks on right-to-left text return logical offsets.
    ///
    /// Returns `None` when the layout has no body lines (an empty document or
    /// a document containing only media) or when a coordinate is not finite.
    #[must_use]
    pub fn position_at(&self, x: f32, y: f32) -> Option<Position> {
        if !x.is_finite() || !y.is_finite() {
            return None;
        }

        let (block, line) = self.nearest_line(y)?;
        Some(Position::new(block, offset_at_x(line, x)))
    }

    fn nearest_line(&self, y: f32) -> Option<(usize, &LineBox)> {
        let mut best: Option<(usize, &LineBox, f32)> = None;

        for block in self.blocks() {
            for line in &block.lines {
                let top = line.rect.y;
                let bottom = line.rect.bottom();
                let distance = if y < top {
                    top - y
                } else if y > bottom {
                    y - bottom
                } else {
                    0.0
                };

                if best
                    .as_ref()
                    .is_none_or(|(_, _, best_distance)| distance <= *best_distance)
                {
                    best = Some((block.block_index, line, distance));
                }
            }
        }

        best.map(|(block, line, _)| (block, line))
    }
}

fn offset_at_x(line: &LineBox, x: f32) -> usize {
    let mut stops: Vec<(f32, usize)> = Vec::new();

    for run in &line.runs {
        if run.glyphs.is_empty() {
            continue;
        }

        let rtl = run.direction() == TextDirection::RightToLeft;
        let mut clusters: Vec<usize> = run.glyphs.iter().map(|glyph| glyph.cluster).collect();
        clusters.sort_unstable();
        clusters.dedup();

        for (index, cluster) in clusters.iter().copied().enumerate() {
            let next = clusters
                .get(index + 1)
                .copied()
                .unwrap_or(run.text_range.end);

            let mut left = f32::INFINITY;
            let mut right = f32::NEG_INFINITY;
            for glyph in run.glyphs.iter().filter(|glyph| glyph.cluster == cluster) {
                left = left.min(glyph.x);
                right = right.max(glyph.x + glyph.advance);
            }
            if !left.is_finite() || !right.is_finite() || right < left {
                continue;
            }

            if rtl {
                stops.push((left, next));
                stops.push((right, cluster));
            } else {
                stops.push((left, cluster));
                stops.push((right, next));
            }
        }
    }

    let Some(first) = stops.first().copied() else {
        return line.text_range.start;
    };

    let mut best = first;
    for stop in stops.iter().skip(1).copied() {
        if (stop.0 - x).abs() < (best.0 - x).abs() {
            best = stop;
        }
    }

    best.1.clamp(line.text_range.start, line.text_range.end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        CharacterFormat, Document, LayoutOptions, MediaBlock, MediaRef, Paragraph, TextShaper,
    };

    fn shaper() -> TextShaper {
        TextShaper::with_system_fonts()
    }

    fn document(text: &str) -> Document {
        let mut document = Document::new();
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text(text, CharacterFormat::default())
            .unwrap();
        document.push_paragraph(paragraph).unwrap();
        document
    }

    #[test]
    fn empty_layout_has_no_position() {
        assert!(DocumentLayout::default().position_at(0.0, 0.0).is_none());

        let mut document = Document::new();
        document
            .push_media(MediaBlock::new(MediaRef::image("x.png")))
            .unwrap();
        let shaper = TextShaper::with_system_fonts();
        let layout = document
            .layout(&shaper, &LayoutOptions::new(200.0))
            .unwrap();
        assert!(layout.position_at(10.0, 10.0).is_none());
    }

    #[test]
    fn ltr_multiline_maps_points_to_the_clicked_line() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let document = document("the quick brown fox jumps over the lazy dog");
        let layout = document.layout(&shaper, &LayoutOptions::new(60.0)).unwrap();
        let lines = &layout.blocks()[0].lines;
        assert!(lines.len() > 1);

        for line in lines {
            let y = line.rect.y + line.rect.height / 2.0;
            let position = layout.position_at(line.rect.x, y).unwrap();
            assert_eq!(position.block(), 0);
            assert!(position.offset() >= line.text_range.start);
            assert!(position.offset() <= line.text_range.end);
        }
    }

    #[test]
    fn clicks_outside_a_line_clamp_to_its_edges() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let document = document("Hello world");
        let layout = document
            .layout(&shaper, &LayoutOptions::new(300.0))
            .unwrap();
        let line = &layout.blocks()[0].lines[0];
        let y = line.rect.y + line.rect.height / 2.0;

        assert_eq!(
            layout.position_at(-100.0, y).unwrap(),
            Position::new(0, line.text_range.start)
        );
        assert_eq!(
            layout.position_at(line.rect.right() + 100.0, y).unwrap(),
            Position::new(0, line.text_range.end)
        );
    }

    #[test]
    fn clicks_above_and_below_content_use_the_nearest_line() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let document = document("the quick brown fox jumps over the lazy dog");
        let layout = document.layout(&shaper, &LayoutOptions::new(60.0)).unwrap();
        let lines = &layout.blocks()[0].lines;

        let above = layout.position_at(10.0, -100.0).unwrap();
        assert_eq!(above.block(), 0);
        assert!(above.offset() <= lines[0].text_range.end);

        let below = layout.position_at(10.0, layout.height() + 100.0).unwrap();
        let last = lines.last().unwrap();
        assert_eq!(below.block(), 0);
        assert!(below.offset() >= last.text_range.start);
    }

    #[test]
    fn empty_space_inside_a_line_clamps_to_a_grapheme_boundary() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let mut document = Document::new();
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text("aé日", CharacterFormat::default())
            .unwrap();
        document.push_paragraph(paragraph).unwrap();
        let layout = document
            .layout(&shaper, &LayoutOptions::new(300.0))
            .unwrap();
        let line = &layout.blocks()[0].lines[0];
        let y = line.rect.y + line.rect.height / 2.0;

        for x in [-50.0, 5000.0] {
            let position = layout.position_at(x, y).unwrap();
            assert!(
                document
                    .paragraph(0)
                    .unwrap()
                    .is_char_boundary(position.offset())
            );
        }
    }

    #[test]
    fn rtl_clicks_map_through_visual_order() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let document = document("אבג");
        let layout = document
            .layout(&shaper, &LayoutOptions::new(300.0))
            .unwrap();
        let line = &layout.blocks()[0].lines[0];
        let y = line.rect.y + line.rect.height / 2.0;
        let len = document.paragraph(0).unwrap().text_len_bytes();

        // RTL text starts at the right edge, so the far left is the logical end.
        assert_eq!(layout.position_at(-100.0, y).unwrap().offset(), len);
        assert_eq!(
            layout
                .position_at(line.rect.right() + 100.0, y)
                .unwrap()
                .offset(),
            0
        );

        let middle = layout
            .position_at(line.rect.x + line.rect.width / 2.0, y)
            .unwrap();
        assert!(
            document
                .paragraph(0)
                .unwrap()
                .is_char_boundary(middle.offset())
        );
        assert!(middle.offset() <= len);
    }

    #[test]
    fn clicks_select_the_right_paragraph() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let mut document = document("first");
        let mut second = Paragraph::new();
        second
            .push_text("second", CharacterFormat::default())
            .unwrap();
        document.push_paragraph(second).unwrap();

        let layout = document
            .layout(&shaper, &LayoutOptions::new(300.0))
            .unwrap();
        let line = &layout.blocks()[1].lines[0];
        let y = line.rect.y + line.rect.height / 2.0;

        let position = layout.position_at(line.rect.x, y).unwrap();
        assert_eq!(position.block(), 1);
        assert_eq!(position.offset(), line.text_range.start);
    }

    #[test]
    fn margins_are_respected() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let document = document("text");
        let layout = document
            .layout(
                &shaper,
                &LayoutOptions::new(300.0).with_margins_pt(10.0, 10.0, 10.0, 40.0),
            )
            .unwrap();
        let line = &layout.blocks()[0].lines[0];
        let y = line.rect.y + line.rect.height / 2.0;

        let at_margin = layout.position_at(40.0, y).unwrap();
        assert_eq!(at_margin.offset(), line.text_range.start);

        let before_margin = layout.position_at(0.0, y).unwrap();
        assert_eq!(before_margin.offset(), line.text_range.start);
    }

    #[test]
    fn non_finite_coordinates_return_none() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }
        let layout = document("text")
            .layout(&shaper, &LayoutOptions::new(300.0))
            .unwrap();

        assert!(layout.position_at(f32::NAN, 0.0).is_none());
        assert!(layout.position_at(0.0, f32::INFINITY).is_none());
    }
}
