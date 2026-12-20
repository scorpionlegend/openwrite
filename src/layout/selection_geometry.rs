//! Selection and caret geometry.
//!
//! Positions and selections are mapped onto the laid-out glyph coordinates
//! produced by [`DocumentLayout`](crate::DocumentLayout).

use crate::editing::{Position, Selection};
use crate::layout::{BlockBox, DocumentLayout, LineBox, PositionedRun, Rect};
use crate::typography::TextDirection;

const CARET_WIDTH: f32 = 1.0;

impl DocumentLayout {
    /// The caret rectangle for a body position.
    ///
    /// Returns `None` when the position's block is not present in the layout.
    #[must_use]
    pub fn caret_rect(&self, position: Position) -> Option<Rect> {
        let line = self.line_at(position)?;
        let x = caret_x(line, position.offset());
        Some(Rect::new(x, line.rect.y, CARET_WIDTH, line.rect.height))
    }

    /// Highlight rectangles for a selection, one per run segment per line.
    ///
    /// A collapsed selection produces no rectangles.
    #[must_use]
    pub fn selection_rects(&self, selection: Selection) -> Vec<Rect> {
        if selection.is_collapsed() {
            return Vec::new();
        }

        let start = selection.start();
        let end = selection.end();
        let mut rects = Vec::new();

        for block in self.blocks() {
            if block.block_index < start.block() || block.block_index > end.block() {
                continue;
            }
            for line in &block.lines {
                let from = if block.block_index == start.block() {
                    start.offset().max(line.text_range.start)
                } else {
                    line.text_range.start
                };
                let to = if block.block_index == end.block() {
                    end.offset().min(line.text_range.end)
                } else {
                    line.text_range.end
                };
                if from >= to {
                    continue;
                }

                for run in &line.runs {
                    if run.glyphs.is_empty() {
                        continue;
                    }
                    let run_from = from.max(run.text_range.start);
                    let run_to = to.min(run.text_range.end);
                    if run_from >= run_to {
                        continue;
                    }

                    let x1 = run_caret_x(run, run_from);
                    let x2 = run_caret_x(run, run_to);
                    let (left, right) = if x1 <= x2 { (x1, x2) } else { (x2, x1) };
                    if right > left {
                        rects.push(Rect::new(left, line.rect.y, right - left, line.rect.height));
                    }
                }
            }
        }

        rects
    }

    fn block_box(&self, index: usize) -> Option<&BlockBox> {
        self.blocks()
            .iter()
            .find(|block| block.block_index == index)
    }

    fn line_at(&self, position: Position) -> Option<&LineBox> {
        let block = self.block_box(position.block())?;
        let offset = position.offset();

        block
            .lines
            .iter()
            .find(|line| offset >= line.text_range.start && offset <= line.text_range.end)
            .or_else(|| {
                block
                    .lines
                    .iter()
                    .rev()
                    .find(|line| line.text_range.start <= offset)
            })
            .or_else(|| block.lines.first())
    }
}

fn caret_x(line: &LineBox, offset: usize) -> f32 {
    let run = line
        .runs
        .iter()
        .find(|run| run.text_range.contains(&offset))
        .or_else(|| line.runs.iter().find(|run| run.text_range.start >= offset))
        .or_else(|| line.runs.last());

    match run {
        Some(run) if !run.glyphs.is_empty() => run_caret_x(run, offset),
        _ => line.rect.x,
    }
}

fn run_caret_x(run: &PositionedRun, offset: usize) -> f32 {
    let offset = offset.clamp(run.text_range.start, run.text_range.end);

    match run.direction() {
        TextDirection::LeftToRight => {
            for glyph in &run.glyphs {
                if glyph.cluster >= offset {
                    return glyph.x;
                }
            }
            run.glyphs
                .last()
                .map_or(0.0, |glyph| glyph.x + glyph.advance)
        }
        TextDirection::RightToLeft => {
            if offset >= run.text_range.end {
                return run
                    .glyphs
                    .iter()
                    .map(|glyph| glyph.x)
                    .fold(f32::INFINITY, f32::min);
            }
            for glyph in &run.glyphs {
                if glyph.cluster <= offset {
                    return glyph.x + glyph.advance;
                }
            }
            run.glyphs
                .iter()
                .map(|glyph| glyph.x)
                .fold(f32::INFINITY, f32::min)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CharacterFormat, Document, LayoutOptions, Paragraph, TextShaper};

    fn document(text: &str) -> Document {
        let mut document = Document::new();
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text(text, CharacterFormat::default())
            .unwrap();
        document.push_paragraph(paragraph).unwrap();
        document
    }

    fn shaper() -> TextShaper {
        TextShaper::with_system_fonts()
    }

    #[test]
    fn caret_moves_across_a_line() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let layout = document("Hello world")
            .layout(&shaper, &LayoutOptions::new(300.0))
            .unwrap();

        let start = layout.caret_rect(Position::new(0, 0)).unwrap();
        let middle = layout.caret_rect(Position::new(0, 6)).unwrap();
        let end = layout.caret_rect(Position::new(0, 11)).unwrap();

        assert!(start.x < middle.x);
        assert!(middle.x < end.x);
        assert_eq!(start.y, end.y);
        assert!(start.height > 0.0);
    }

    #[test]
    fn caret_in_missing_block_is_none() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }
        let layout = document("text")
            .layout(&shaper, &LayoutOptions::new(300.0))
            .unwrap();
        assert!(layout.caret_rect(Position::new(9, 0)).is_none());
    }

    #[test]
    fn selection_rectangles_cover_the_range() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let layout = document("Hello world")
            .layout(&shaper, &LayoutOptions::new(300.0))
            .unwrap();
        let rects =
            layout.selection_rects(Selection::new(Position::new(0, 0), Position::new(0, 5)));

        assert_eq!(rects.len(), 1);
        assert!(rects[0].width > 0.0);
        assert_eq!(
            rects[0].x,
            layout.caret_rect(Position::new(0, 0)).unwrap().x
        );
    }

    #[test]
    fn reversed_selection_produces_the_same_rectangles() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let layout = document("Hello world")
            .layout(&shaper, &LayoutOptions::new(300.0))
            .unwrap();
        let forward =
            layout.selection_rects(Selection::new(Position::new(0, 2), Position::new(0, 8)));
        let backward =
            layout.selection_rects(Selection::new(Position::new(0, 8), Position::new(0, 2)));
        assert_eq!(forward, backward);
    }

    #[test]
    fn selection_across_paragraphs_spans_blocks() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let mut document = Document::new();
        document
            .push_paragraph({
                let mut paragraph = Paragraph::new();
                paragraph
                    .push_text("First", CharacterFormat::default())
                    .unwrap();
                paragraph
            })
            .unwrap();
        document
            .push_paragraph({
                let mut paragraph = Paragraph::new();
                paragraph
                    .push_text("Second", CharacterFormat::default())
                    .unwrap();
                paragraph
            })
            .unwrap();

        let layout = document
            .layout(&shaper, &LayoutOptions::new(300.0))
            .unwrap();
        let rects =
            layout.selection_rects(Selection::new(Position::new(0, 2), Position::new(1, 3)));

        assert!(rects.len() >= 2);
        assert!(rects.first().unwrap().y < rects.last().unwrap().y);
    }

    #[test]
    fn wrapped_selection_has_rectangles_on_multiple_lines() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let mut document = Document::new();
        document
            .push_paragraph({
                let mut paragraph = Paragraph::new();
                paragraph
                    .push_text(
                        "the quick brown fox jumps over the lazy dog",
                        CharacterFormat::default(),
                    )
                    .unwrap();
                paragraph
            })
            .unwrap();

        let layout = document.layout(&shaper, &LayoutOptions::new(60.0)).unwrap();
        let end = Position::end_of(&document);
        let rects = layout.selection_rects(Selection::new(Position::START, end));

        assert!(rects.len() > 1);
        let first_y = rects.first().unwrap().y;
        assert!(rects.iter().any(|rect| rect.y > first_y));
    }

    #[test]
    fn empty_paragraph_has_caret_geometry() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let mut document = Document::new();
        document.push_paragraph(Paragraph::new()).unwrap();
        let layout = document
            .layout(&shaper, &LayoutOptions::new(300.0))
            .unwrap();

        let caret = layout.caret_rect(Position::START).unwrap();
        assert!(caret.height > 0.0);
    }

    #[test]
    fn rtl_caret_positions_are_finite() {
        let shaper = shaper();
        if shaper.fonts().is_empty() {
            return;
        }

        let layout = document("אבג abc")
            .layout(&shaper, &LayoutOptions::new(300.0))
            .unwrap();
        for offset in [0, 4, 8] {
            if let Some(caret) = layout.caret_rect(Position::new(0, offset)) {
                assert!(caret.x.is_finite());
                assert!(caret.y.is_finite());
            }
        }
    }
}
