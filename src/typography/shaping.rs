//! Unicode segmentation, shaping and font fallback.
//!
//! Text is segmented into grapheme clusters, grouped into runs by Unicode
//! script and by the first font that covers the run's characters, then shaped
//! with `rustybuzz` (a pure-Rust HarfBuzz port).
//!
//! Advances and offsets are reported in em units: divide by the font size to
//! get typographic points, or multiply by it. Bidirectional reordering is not
//! applied yet; runs stay in logical order and each run is shaped in its own
//! direction.

use std::collections::{BTreeSet, HashMap};
use std::ops::Range;

use unicode_script::{Script, UnicodeScript};
use unicode_segmentation::UnicodeSegmentation;

use crate::typography::{FontFaceId, FontFamily, FontManager, FontRequest};

/// A shaped glyph.
///
/// `cluster` is the UTF-8 byte offset of the source cluster in the original
/// text. Positioning values are in em units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShapedGlyph {
    /// Glyph identifier in the shaping font.
    pub glyph_id: u32,
    /// Source byte offset of the cluster that produced this glyph.
    pub cluster: usize,
    /// Horizontal advance in em units.
    pub x_advance: f32,
    /// Vertical advance in em units.
    pub y_advance: f32,
    /// Horizontal offset in em units.
    pub x_offset: f32,
    /// Vertical offset in em units.
    pub y_offset: f32,
}

/// A run of glyphs shaped with one font.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapedRun {
    /// Font used for the run.
    pub font: FontFaceId,
    /// Source byte range covered by the run.
    pub text_range: Range<usize>,
    /// Range of indices into [`ShapedText::glyphs`].
    pub glyph_range: Range<usize>,
}

/// The result of shaping a string.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ShapedText {
    glyphs: Vec<ShapedGlyph>,
    runs: Vec<ShapedRun>,
}

impl ShapedText {
    /// The shaped glyphs, in run and visual order.
    #[must_use]
    pub fn glyphs(&self) -> &[ShapedGlyph] {
        &self.glyphs
    }

    /// The font runs that produced the glyphs, in logical text order.
    #[must_use]
    pub fn runs(&self) -> &[ShapedRun] {
        &self.runs
    }

    /// Number of shaped glyphs.
    #[must_use]
    pub fn glyph_count(&self) -> usize {
        self.glyphs.len()
    }

    /// Whether shaping produced no glyphs.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.glyphs.is_empty()
    }

    /// Total horizontal advance in em units.
    #[must_use]
    pub fn width(&self) -> f32 {
        self.glyphs.iter().map(|glyph| glyph.x_advance).sum()
    }
}

/// Shapes text with a [`FontManager`], applying font fallback per cluster.
#[derive(Debug, Clone, Default)]
pub struct TextShaper {
    fonts: FontManager,
}

impl TextShaper {
    /// Creates a shaper over an existing font manager.
    #[must_use]
    pub fn new(fonts: FontManager) -> Self {
        Self { fonts }
    }

    /// Creates a shaper with the platform's system fonts loaded.
    #[must_use]
    pub fn with_system_fonts() -> Self {
        Self::new(FontManager::with_system_fonts())
    }

    /// The font manager used by this shaper.
    #[must_use]
    pub fn fonts(&self) -> &FontManager {
        &self.fonts
    }

    /// Mutable access to the font manager.
    pub fn fonts_mut(&mut self) -> &mut FontManager {
        &mut self.fonts
    }

    /// Shapes `text` using `request` as the preferred font.
    ///
    /// Characters missing from the preferred font fall back through the
    /// generic families and then every loaded face. Unresolvable characters
    /// are shaped with the preferred font and produce `.notdef` glyphs.
    #[must_use]
    pub fn shape(&self, text: &str, request: &FontRequest) -> ShapedText {
        if text.is_empty() || self.fonts.is_empty() {
            return ShapedText::default();
        }

        let mut candidates = Vec::new();
        let mut unresolved: BTreeSet<char> = text.chars().collect();
        let mut resolved: HashMap<char, FontFaceId> = HashMap::new();
        let mut processed = 0;

        if let Some(face) = self.fonts.find(request) {
            candidates.push(face.id);
        }
        self.resolve_chars(&candidates[processed..], &mut unresolved, &mut resolved);
        processed = candidates.len();

        if !unresolved.is_empty() {
            for family in [
                FontFamily::SansSerif,
                FontFamily::Serif,
                FontFamily::Monospace,
                FontFamily::Cursive,
                FontFamily::Fantasy,
            ] {
                if let Some(face) = self.fonts.find(&FontRequest::new(family)) {
                    if !candidates.contains(&face.id) {
                        candidates.push(face.id);
                    }
                }
            }
            self.resolve_chars(&candidates[processed..], &mut unresolved, &mut resolved);
            processed = candidates.len();
        }

        if !unresolved.is_empty() {
            for id in self.fonts.face_ids() {
                if !candidates.contains(&id) {
                    candidates.push(id);
                }
            }
            self.resolve_chars(&candidates[processed..], &mut unresolved, &mut resolved);
        }

        let Some(primary) = candidates.first().copied() else {
            return ShapedText::default();
        };

        let mut runs: Vec<PendingRun> = Vec::new();
        for (index, cluster) in text.grapheme_indices(true) {
            let script = cluster_script(cluster);
            let font = cluster_font(cluster, &resolved, primary);
            let end = index + cluster.len();

            match runs.last_mut() {
                Some(run) if run.font == font && run.script == script => run.end = end,
                _ => runs.push(PendingRun {
                    font,
                    script,
                    start: index,
                    end,
                }),
            }
        }

        let mut shaped = ShapedText::default();
        for run in runs {
            let glyph_start = shaped.glyphs.len();
            self.shape_run(&mut shaped.glyphs, text, &run);
            shaped.runs.push(ShapedRun {
                font: run.font,
                text_range: run.start..run.end,
                glyph_range: glyph_start..shaped.glyphs.len(),
            });
        }

        shaped
    }

    fn resolve_chars(
        &self,
        candidates: &[FontFaceId],
        unresolved: &mut BTreeSet<char>,
        resolved: &mut HashMap<char, FontFaceId>,
    ) {
        for id in candidates {
            if unresolved.is_empty() {
                break;
            }
            self.fonts.with_face_data(*id, |data, index| {
                let Some(face) = rustybuzz::Face::from_slice(data, index) else {
                    return;
                };
                unresolved.retain(|ch| {
                    if ch.is_control() || face.glyph_index(*ch).is_some() {
                        resolved.insert(*ch, *id);
                        false
                    } else {
                        true
                    }
                });
            });
        }
    }

    fn shape_run(&self, glyphs: &mut Vec<ShapedGlyph>, text: &str, run: &PendingRun) {
        self.fonts.with_face_data(run.font, |data, index| {
            let Some(face) = rustybuzz::Face::from_slice(data, index) else {
                return;
            };

            let mut buffer = rustybuzz::UnicodeBuffer::new();
            buffer.push_str(&text[run.start..run.end]);
            buffer.guess_segment_properties();

            let output = rustybuzz::shape(&face, &[], buffer);
            let units_per_em = face.units_per_em().max(1) as f32;

            for (info, position) in output.glyph_infos().iter().zip(output.glyph_positions()) {
                glyphs.push(ShapedGlyph {
                    glyph_id: info.glyph_id,
                    cluster: run.start + info.cluster as usize,
                    x_advance: position.x_advance as f32 / units_per_em,
                    y_advance: position.y_advance as f32 / units_per_em,
                    x_offset: position.x_offset as f32 / units_per_em,
                    y_offset: position.y_offset as f32 / units_per_em,
                });
            }
        });
    }
}

struct PendingRun {
    font: FontFaceId,
    script: Script,
    start: usize,
    end: usize,
}

fn cluster_script(cluster: &str) -> Script {
    cluster
        .chars()
        .map(|ch| ch.script())
        .find(|script| !matches!(script, Script::Common | Script::Inherited | Script::Unknown))
        .unwrap_or(Script::Common)
}

fn cluster_font(
    cluster: &str,
    resolved: &HashMap<char, FontFaceId>,
    primary: FontFaceId,
) -> FontFaceId {
    let mut fonts = cluster.chars().filter_map(|ch| resolved.get(&ch).copied());
    let Some(first) = fonts.next() else {
        return primary;
    };
    if fonts.all(|font| font == first) {
        first
    } else {
        primary
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_shaper_produces_nothing() {
        let shaper = TextShaper::new(FontManager::new());
        assert!(shaper.shape("hello", &FontRequest::default()).is_empty());
    }

    #[test]
    fn empty_text_produces_nothing() {
        let shaper = TextShaper::with_system_fonts();
        assert!(shaper.shape("", &FontRequest::default()).is_empty());
    }

    #[test]
    fn cluster_script_skips_common_and_inherited() {
        assert_eq!(cluster_script("a"), Script::Latin);
        assert_eq!(cluster_script(" "), Script::Common);
        assert_eq!(cluster_script("é"), Script::Latin);
        assert_eq!(cluster_script("日"), Script::Han);
    }

    #[test]
    fn system_fonts_shape_latin_text() {
        let shaper = TextShaper::with_system_fonts();
        if shaper.fonts().is_empty() {
            return;
        }

        let text = "Hello, world!";
        let shaped = shaper.shape(text, &FontRequest::default());

        assert!(!shaped.is_empty());
        assert!(!shaped.runs().is_empty());
        assert!(shaped.width() > 0.0);
        assert_eq!(shaped.runs().first().unwrap().text_range.start, 0);
        assert_eq!(shaped.runs().last().unwrap().text_range.end, text.len());

        for glyph in shaped.glyphs() {
            assert!(glyph.cluster < text.len());
            assert!(glyph.x_advance.is_finite());
        }
    }

    #[test]
    fn system_fonts_shape_multilingual_text_without_panicking() {
        let shaper = TextShaper::with_system_fonts();
        if shaper.fonts().is_empty() {
            return;
        }

        let text = "Hello, 世界! Привет!";
        let shaped = shaper.shape(text, &FontRequest::default());

        assert!(!shaped.is_empty());
        for glyph in shaped.glyphs() {
            assert!(glyph.cluster < text.len());
        }

        let mut next = 0;
        for run in shaped.runs() {
            assert_eq!(run.text_range.start, next);
            next = run.text_range.end;
        }
        assert_eq!(next, text.len());
    }

    #[test]
    fn runs_and_glyph_ranges_are_consistent() {
        let shaper = TextShaper::with_system_fonts();
        if shaper.fonts().is_empty() {
            return;
        }

        let shaped = shaper.shape("abc", &FontRequest::default());
        let mut glyphs = 0;
        for run in shaped.runs() {
            assert_eq!(run.glyph_range.start, glyphs);
            glyphs = run.glyph_range.end;
        }
        assert_eq!(glyphs, shaped.glyph_count());
    }
}
