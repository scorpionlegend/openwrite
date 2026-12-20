//! Bidirectional text analysis.
//!
//! Uses the Unicode Bidirectional Algorithm to assign embedding levels. Even
//! levels are left-to-right, odd levels are right-to-left.

use std::ops::Range;

use unicode_bidi::{BidiInfo, Level};

/// Horizontal text direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextDirection {
    /// Left-to-right.
    LeftToRight,
    /// Right-to-left.
    RightToLeft,
}

impl TextDirection {
    /// Direction implied by a bidi embedding level.
    #[must_use]
    pub fn from_level(level: u8) -> Self {
        if level % 2 == 0 {
            Self::LeftToRight
        } else {
            Self::RightToLeft
        }
    }

    /// Whether this direction is right-to-left.
    #[must_use]
    pub fn is_rtl(self) -> bool {
        self == Self::RightToLeft
    }
}

/// A run of text with one bidirectional embedding level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BidiRun {
    /// UTF-8 byte range of the run.
    pub text_range: Range<usize>,
    /// Embedding level assigned by the Unicode Bidirectional Algorithm.
    pub level: u8,
    /// Direction implied by the level.
    pub direction: TextDirection,
}

/// Computes bidirectional runs for `text`.
///
/// `base` sets the paragraph base direction; `None` auto-detects it from the
/// first strong character. Runs are returned in logical order and cover the
/// text contiguously.
#[must_use]
pub fn bidi_runs(text: &str, base: Option<TextDirection>) -> Vec<BidiRun> {
    if text.is_empty() {
        return Vec::new();
    }

    let base_level = base.map(|direction| match direction {
        TextDirection::LeftToRight => Level::ltr(),
        TextDirection::RightToLeft => Level::rtl(),
    });
    let info = BidiInfo::new(text, base_level);

    let mut runs = Vec::new();
    for paragraph in &info.paragraphs {
        if paragraph.range.is_empty() {
            continue;
        }

        let mut run_start = paragraph.range.start;
        let mut current = info.levels[run_start].number();

        for (offset, _) in text[paragraph.range.clone()].char_indices().skip(1) {
            let index = paragraph.range.start + offset;
            let level = info.levels[index].number();
            if level != current {
                runs.push(BidiRun {
                    text_range: run_start..index,
                    level: current,
                    direction: TextDirection::from_level(current),
                });
                run_start = index;
                current = level;
            }
        }

        runs.push(BidiRun {
            text_range: run_start..paragraph.range.end,
            level: current,
            direction: TextDirection::from_level(current),
        });
    }

    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_text_has_no_runs() {
        assert!(bidi_runs("", None).is_empty());
    }

    #[test]
    fn latin_text_is_one_ltr_run() {
        let runs = bidi_runs("hello", None);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].text_range, 0..5);
        assert_eq!(runs[0].level, 0);
        assert_eq!(runs[0].direction, TextDirection::LeftToRight);
    }

    #[test]
    fn hebrew_text_is_rtl() {
        let runs = bidi_runs("אבג", None);
        assert_eq!(runs.len(), 1);
        assert!(runs[0].direction.is_rtl());
        assert_eq!(runs[0].level % 2, 1);
    }

    #[test]
    fn mixed_text_splits_into_directional_runs() {
        let text = "abc אבג def";
        let runs = bidi_runs(text, None);

        assert!(runs.len() >= 3);
        assert_eq!(runs.first().unwrap().text_range.start, 0);
        assert_eq!(runs.last().unwrap().text_range.end, text.len());
        assert_eq!(runs[0].direction, TextDirection::LeftToRight);
        assert!(runs.iter().any(|run| run.direction.is_rtl()));

        let mut next = 0;
        for run in &runs {
            assert_eq!(run.text_range.start, next);
            assert!(text.is_char_boundary(run.text_range.start));
            next = run.text_range.end;
        }
        assert_eq!(next, text.len());
    }

    #[test]
    fn base_direction_changes_levels() {
        let auto = bidi_runs("abc", None);
        let rtl = bidi_runs("abc", Some(TextDirection::RightToLeft));

        assert_eq!(auto[0].level, 0);
        assert_eq!(rtl[0].level, 2);
        assert_eq!(rtl[0].direction, TextDirection::LeftToRight);
    }
}
