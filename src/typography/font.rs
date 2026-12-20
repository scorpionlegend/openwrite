//! Font discovery and management.
//!
//! [`FontManager`] wraps a `fontdb` database. It can load the system fonts,
//! individual font files, font directories or in-memory font data, then query
//! them by family, weight and style. Font bytes stay behind the manager so
//! later shaping code can borrow them with [`FontManager::with_face_data`].

use std::collections::BTreeSet;
use std::path::Path;

use crate::errors::Result;

/// A CSS-like font family preference.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub enum FontFamily {
    /// A specific family name, for example `"DejaVu Sans"`.
    Named(String),
    /// The platform's generic serif family.
    Serif,
    /// The platform's generic sans-serif family.
    #[default]
    SansSerif,
    /// The platform's generic monospace family.
    Monospace,
    /// The platform's generic cursive family.
    Cursive,
    /// The platform's generic fantasy family.
    Fantasy,
}

impl From<&str> for FontFamily {
    fn from(name: &str) -> Self {
        Self::Named(name.to_string())
    }
}

impl From<String> for FontFamily {
    fn from(name: String) -> Self {
        Self::Named(name)
    }
}

/// A font weight from `1` to `1000`, following the CSS scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FontWeight(u16);

impl FontWeight {
    /// Thin weight (`100`).
    pub const THIN: Self = Self(100);
    /// Normal weight (`400`).
    pub const NORMAL: Self = Self(400);
    /// Medium weight (`500`).
    pub const MEDIUM: Self = Self(500);
    /// Semibold weight (`600`).
    pub const SEMIBOLD: Self = Self(600);
    /// Bold weight (`700`).
    pub const BOLD: Self = Self(700);
    /// Black weight (`900`).
    pub const BLACK: Self = Self(900);

    /// Creates a weight, clamped to the supported `1..=1000` range.
    #[must_use]
    pub fn new(value: u16) -> Self {
        Self(value.clamp(1, 1000))
    }

    /// The numeric weight value.
    #[must_use]
    pub fn value(self) -> u16 {
        self.0
    }
}

impl Default for FontWeight {
    fn default() -> Self {
        Self::NORMAL
    }
}

/// Font face style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FontStyle {
    /// Upright face.
    #[default]
    Normal,
    /// Italic face.
    Italic,
    /// Oblique face.
    Oblique,
}

/// A request for the best matching font face.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct FontRequest {
    /// Preferred family.
    pub family: FontFamily,
    /// Requested weight.
    pub weight: FontWeight,
    /// Requested style.
    pub style: FontStyle,
    /// BCP 47 language tag used during shaping, if known.
    pub language: Option<String>,
}

impl FontRequest {
    /// Creates a request for a family with normal weight and style.
    #[must_use]
    pub fn new(family: FontFamily) -> Self {
        Self {
            family,
            ..Self::default()
        }
    }

    /// Creates a request for a named family.
    #[must_use]
    pub fn family(name: impl Into<String>) -> Self {
        Self::new(FontFamily::Named(name.into()))
    }

    /// Sets the requested weight.
    #[must_use]
    pub fn with_weight(mut self, weight: FontWeight) -> Self {
        self.weight = weight;
        self
    }

    /// Sets the requested style.
    #[must_use]
    pub fn with_style(mut self, style: FontStyle) -> Self {
        self.style = style;
        self
    }

    /// Sets the shaping language tag.
    #[must_use]
    pub fn with_language(mut self, language: impl Into<String>) -> Self {
        self.language = Some(language.into());
        self
    }
}

/// An opaque handle to a font face inside a [`FontManager`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FontFaceId(fontdb::ID);

/// Vertical font metrics in em units.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FontMetrics {
    /// Distance from the baseline to the top of the line.
    pub ascent: f32,
    /// Distance from the baseline to the bottom of the line, as a positive
    /// value.
    pub descent: f32,
    /// Recommended extra space between lines.
    pub line_gap: f32,
}

impl FontMetrics {
    /// Natural line height: ascent + descent + line gap.
    #[must_use]
    pub fn line_height(&self) -> f32 {
        self.ascent + self.descent + self.line_gap
    }
}

/// Descriptive information about a font face.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontFace {
    /// Handle used to query the face's data.
    pub id: FontFaceId,
    /// Family names, including localized names.
    pub families: Vec<String>,
    /// PostScript name.
    pub post_script_name: String,
    /// Face style.
    pub style: FontStyle,
    /// Face weight.
    pub weight: FontWeight,
    /// Whether the face is monospaced.
    pub monospaced: bool,
}

/// A font database with helpers for discovery and lookup.
///
/// The manager starts empty. Use [`FontManager::with_system_fonts`] or
/// [`FontManager::load_system_fonts`] to discover installed fonts, and
/// [`FontManager::load_font_file`] or [`FontManager::load_font_data`] for
/// application-provided fonts.
#[derive(Debug, Clone, Default)]
pub struct FontManager {
    database: fontdb::Database,
}

impl FontManager {
    /// Creates an empty font manager.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a font manager populated with the system fonts.
    #[must_use]
    pub fn with_system_fonts() -> Self {
        let mut manager = Self::new();
        manager.load_system_fonts();
        manager
    }

    /// Discovers and loads fonts installed on the platform.
    ///
    /// This is a no-op for an empty system font set.
    pub fn load_system_fonts(&mut self) {
        self.database.load_system_fonts();
    }

    /// Loads all faces from a font file or collection.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Io`] when the file cannot be read.
    pub fn load_font_file(&mut self, path: impl AsRef<Path>) -> Result<()> {
        self.database.load_font_file(path)?;
        Ok(())
    }

    /// Loads all font files in a directory recursively.
    ///
    /// Malformed fonts are skipped.
    pub fn load_fonts_dir(&mut self, path: impl AsRef<Path>) {
        self.database.load_fonts_dir(path);
    }

    /// Loads font data from memory.
    ///
    /// Malformed data is ignored.
    pub fn load_font_data(&mut self, data: Vec<u8>) {
        self.database.load_font_data(data);
    }

    /// Number of loaded font faces.
    #[must_use]
    pub fn len(&self) -> usize {
        self.database.len()
    }

    /// Whether no font faces are loaded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.database.is_empty()
    }

    /// All loaded faces.
    #[must_use]
    pub fn faces(&self) -> Vec<FontFace> {
        self.database.faces().map(face_from_info).collect()
    }

    /// IDs of all loaded faces.
    #[must_use]
    pub fn face_ids(&self) -> Vec<FontFaceId> {
        self.database
            .faces()
            .map(|info| FontFaceId(info.id))
            .collect()
    }

    /// Information about one face.
    #[must_use]
    pub fn face(&self, id: FontFaceId) -> Option<FontFace> {
        self.database.face(id.0).map(face_from_info)
    }

    /// Sorted, de-duplicated family names across all loaded faces.
    #[must_use]
    pub fn family_names(&self) -> Vec<String> {
        let mut names = BTreeSet::new();
        for face in self.database.faces() {
            for (name, _) in &face.families {
                names.insert(name.clone());
            }
        }
        names.into_iter().collect()
    }

    /// Finds the best matching face for a request.
    #[must_use]
    pub fn find(&self, request: &FontRequest) -> Option<FontFace> {
        let family = match &request.family {
            FontFamily::Named(name) => fontdb::Family::Name(name),
            FontFamily::Serif => fontdb::Family::Serif,
            FontFamily::SansSerif => fontdb::Family::SansSerif,
            FontFamily::Monospace => fontdb::Family::Monospace,
            FontFamily::Cursive => fontdb::Family::Cursive,
            FontFamily::Fantasy => fontdb::Family::Fantasy,
        };
        let families = [family];
        let query = fontdb::Query {
            families: &families,
            weight: fontdb::Weight(request.weight.value()),
            stretch: fontdb::Stretch::Normal,
            style: match request.style {
                FontStyle::Normal => fontdb::Style::Normal,
                FontStyle::Italic => fontdb::Style::Italic,
                FontStyle::Oblique => fontdb::Style::Oblique,
            },
        };

        let id = self.database.query(&query)?;
        self.face(FontFaceId(id))
    }

    /// Calls `reader` with a face's font bytes and face index.
    ///
    /// Returns `None` when the face is unknown or its data cannot be read.
    pub fn with_face_data<T>(
        &self,
        id: FontFaceId,
        reader: impl FnOnce(&[u8], u32) -> T,
    ) -> Option<T> {
        self.database.with_face_data(id.0, reader)
    }

    /// Vertical metrics of a face in em units.
    #[must_use]
    pub fn metrics(&self, id: FontFaceId) -> Option<FontMetrics> {
        self.with_face_data(id, |data, index| {
            let face = rustybuzz::ttf_parser::Face::parse(data, index).ok()?;
            let units_per_em = f32::from(face.units_per_em());
            if units_per_em <= 0.0 {
                return None;
            }
            Some(FontMetrics {
                ascent: f32::from(face.ascender()) / units_per_em,
                descent: (-f32::from(face.descender())).max(0.0) / units_per_em,
                line_gap: f32::from(face.line_gap()) / units_per_em,
            })
        })
        .flatten()
    }
}

fn face_from_info(info: &fontdb::FaceInfo) -> FontFace {
    FontFace {
        id: FontFaceId(info.id),
        families: info.families.iter().map(|(name, _)| name.clone()).collect(),
        post_script_name: info.post_script_name.clone(),
        style: match info.style {
            fontdb::Style::Normal => FontStyle::Normal,
            fontdb::Style::Italic => FontStyle::Italic,
            fontdb::Style::Oblique => FontStyle::Oblique,
        },
        weight: FontWeight::new(info.weight.0),
        monospaced: info.monospaced,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;

    #[test]
    fn empty_manager_has_no_fonts() {
        let manager = FontManager::new();
        assert!(manager.is_empty());
        assert_eq!(manager.len(), 0);
        assert!(manager.family_names().is_empty());
        assert!(manager.faces().is_empty());
        assert!(manager.find(&FontRequest::default()).is_none());
    }

    #[test]
    fn loading_a_missing_file_fails() {
        let mut manager = FontManager::new();
        assert!(matches!(
            manager.load_font_file("definitely-not-a-font.ttf"),
            Err(Error::Io(_))
        ));
    }

    #[test]
    fn invalid_font_data_is_ignored() {
        let mut manager = FontManager::new();
        manager.load_font_data(vec![0, 1, 2, 3]);
        assert!(manager.is_empty());
    }

    #[test]
    fn weight_is_clamped() {
        assert_eq!(FontWeight::new(0).value(), 1);
        assert_eq!(FontWeight::new(5000).value(), 1000);
        assert_eq!(FontWeight::new(700), FontWeight::BOLD);
    }

    #[test]
    fn family_conversions() {
        assert_eq!(FontFamily::from("Arial"), FontFamily::Named("Arial".into()));
        assert_eq!(
            FontFamily::from("Arial".to_string()),
            FontFamily::Named("Arial".into())
        );
        assert_eq!(FontFamily::default(), FontFamily::SansSerif);
    }

    #[test]
    fn system_fonts_are_discoverable_when_available() {
        let manager = FontManager::with_system_fonts();
        if manager.is_empty() {
            return;
        }

        assert!(!manager.family_names().is_empty());
        let face = manager
            .find(&FontRequest::default())
            .expect("a generic sans-serif face");
        assert!(
            manager
                .with_face_data(face.id, |data, index| (data.len(), index))
                .is_some()
        );
        assert!(manager.face(face.id).is_some());
    }

    #[test]
    fn metrics_are_available_for_system_faces() {
        let manager = FontManager::with_system_fonts();
        if manager.is_empty() {
            return;
        }

        let face = manager.find(&FontRequest::default()).expect("face");
        let metrics = manager.metrics(face.id).expect("metrics");
        assert!(metrics.ascent > 0.0);
        assert!(metrics.descent >= 0.0);
        assert!(metrics.line_height() > 0.0);
    }
}
