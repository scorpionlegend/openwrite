//! Media references.
//!
//! The engine stores references to media owned by the application. It never
//! stores decoded pixels, executable content or raw media payloads. A frontend
//! resolves a reference, decodes it and draws it through the rendering
//! backend.

use serde::{Deserialize, Serialize};

use crate::errors::{Error, Result};

/// Kind of media referenced by a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    /// A static image.
    #[default]
    Image,
    /// An animated image, such as a GIF.
    Animation,
    /// Audio.
    Audio,
    /// Video.
    Video,
    /// Another embedded object.
    Embedded,
}

/// A reference to application-owned media.
///
/// `source` is an opaque URL, path, content ID or store key. The application
/// decides how to resolve it. [`MediaRef::validate`] accepts relative paths,
/// `http`, `https`, `cid` and media-only `data:` URIs; other schemes are
/// rejected.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MediaRef {
    source: String,
    #[serde(default)]
    kind: MediaKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mime_type: Option<String>,
}
impl MediaRef {
    /// Creates a media reference.
    #[must_use]
    pub fn new(source: impl Into<String>, kind: MediaKind) -> Self {
        Self {
            source: source.into(),
            kind,
            mime_type: None,
        }
    }

    /// Creates an image reference.
    #[must_use]
    pub fn image(source: impl Into<String>) -> Self {
        Self::new(source, MediaKind::Image)
    }

    /// Sets the MIME type.
    #[must_use]
    pub fn with_mime_type(mut self, mime_type: impl Into<String>) -> Self {
        self.mime_type = Some(mime_type.into());
        self
    }

    /// The opaque resource reference.
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The kind of media.
    #[must_use]
    pub fn kind(&self) -> MediaKind {
        self.kind
    }

    /// The declared MIME type, if any.
    #[must_use]
    pub fn mime_type(&self) -> Option<&str> {
        self.mime_type.as_deref()
    }

    /// Checks that the reference is well-formed and uses a supported scheme.
    ///
    /// Relative paths, `http`, `https`, `cid` and media `data:` URIs are
    /// accepted. A declared MIME type must be a bare `type/subtype` matching
    /// the media kind.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDocument`] when the source or MIME type is
    /// empty, contains control characters, is too long, uses an unsupported
    /// scheme, or has an inconsistent MIME type.
    pub fn validate(&self) -> Result<()> {
        if self.source.trim().is_empty() {
            return Err(Error::InvalidDocument(
                "media source must not be empty".into(),
            ));
        }
        if self.source.len() > 4096 {
            return Err(Error::InvalidDocument(
                "media source exceeds 4096 bytes".into(),
            ));
        }
        if self.source.chars().any(char::is_control) {
            return Err(Error::InvalidDocument(
                "media source must not contain control characters".into(),
            ));
        }

        if let Some(mime_type) = &self.mime_type {
            if mime_type.len() > 255 {
                return Err(Error::InvalidDocument(
                    "media MIME type exceeds 255 bytes".into(),
                ));
            }
            validate_mime_type(mime_type, self.kind)?;
        }

        match source_scheme(&self.source) {
            None => {
                if self.source.trim_start().starts_with("//") {
                    return Err(Error::InvalidDocument(
                        "protocol-relative media URLs are not supported".into(),
                    ));
                }
            }
            Some(scheme) => {
                if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") {
                    let rest = self
                        .source
                        .trim()
                        .split_once("://")
                        .map_or("", |(_, rest)| rest);
                    if rest.is_empty() {
                        return Err(Error::InvalidDocument(
                            "HTTP media URL must include a host".into(),
                        ));
                    }
                } else if scheme.eq_ignore_ascii_case("cid") {
                    if self.source.trim().get(4..).unwrap_or("").is_empty() {
                        return Err(Error::InvalidDocument(
                            "content-ID media reference must not be empty".into(),
                        ));
                    }
                } else if scheme.eq_ignore_ascii_case("data") {
                    validate_data_uri(&self.source, self.kind)?;
                } else {
                    return Err(Error::InvalidDocument(format!(
                        "unsupported media scheme `{scheme}`"
                    )));
                }
            }
        }

        Ok(())
    }
}

fn source_scheme(source: &str) -> Option<&str> {
    let trimmed = source.trim();
    let (candidate, rest) = trimmed.split_once(':')?;

    if candidate.is_empty()
        || candidate.contains('/')
        || candidate.contains('\\')
        || !candidate
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.'))
    {
        return None;
    }

    // Windows drive letters, e.g. `C:\fonts\a.ttf`, are paths, not schemes.
    if candidate.len() == 1 && (rest.starts_with('\\') || rest.starts_with('/')) {
        return None;
    }

    Some(candidate)
}

fn validate_mime_type(mime_type: &str, kind: MediaKind) -> Result<()> {
    let trimmed = mime_type.trim();
    let Some((top, subtype)) = trimmed.split_once('/') else {
        return Err(Error::InvalidDocument(
            "media MIME type must be `type/subtype`".into(),
        ));
    };
    if top.is_empty()
        || subtype.is_empty()
        || subtype.contains('/')
        || !top.chars().all(is_mime_token_char)
        || !subtype.chars().all(is_mime_token_char)
    {
        return Err(Error::InvalidDocument(
            "media MIME type must be `type/subtype`".into(),
        ));
    }

    let top = top.to_ascii_lowercase();
    let matches_kind = match kind {
        MediaKind::Image | MediaKind::Animation => top == "image",
        MediaKind::Audio => top == "audio",
        MediaKind::Video => top == "video",
        MediaKind::Embedded => true,
    };
    if !matches_kind {
        return Err(Error::InvalidDocument(format!(
            "media MIME type `{trimmed}` does not match the media kind"
        )));
    }

    Ok(())
}

fn is_mime_token_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '!' | '#' | '$' | '&' | '^' | '_' | '.' | '+' | '-')
}

fn validate_data_uri(source: &str, kind: MediaKind) -> Result<()> {
    let trimmed = source.trim();
    let Some((metadata, _payload)) = trimmed.split_once(',') else {
        return Err(Error::InvalidDocument(
            "data URI must contain a payload".into(),
        ));
    };
    let media_type = metadata
        .split_once(':')
        .map_or("", |(_, rest)| rest)
        .split(';')
        .next()
        .unwrap_or("");

    validate_mime_type(media_type, kind)?;
    let top = media_type
        .split_once('/')
        .map_or("", |(top, _)| top)
        .to_ascii_lowercase();
    if !matches!(top.as_str(), "image" | "audio" | "video") {
        return Err(Error::InvalidDocument(
            "data URI media must be an image, audio or video type".into(),
        ));
    }

    Ok(())
}

/// A single animation frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnimationFrame {
    media: MediaRef,
    #[serde(default)]
    delay_ms: u16,
}

impl AnimationFrame {
    /// Creates a frame with a display duration.
    #[must_use]
    pub fn new(media: MediaRef, delay_ms: u16) -> Self {
        Self { media, delay_ms }
    }

    /// The frame's image reference.
    #[must_use]
    pub fn media(&self) -> &MediaRef {
        &self.media
    }

    /// Display duration in milliseconds.
    #[must_use]
    pub fn delay_ms(&self) -> u16 {
        self.delay_ms
    }

    /// Validates the frame's media reference.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDocument`] when the reference is invalid.
    pub fn validate(&self) -> Result<()> {
        self.media.validate()
    }
}

/// Maximum number of frames accepted in one animation.
pub const MAX_ANIMATION_FRAMES: usize = 10_000;

/// GIF-style animation metadata attached to a media block.
///
/// The engine stores frame references, delays and loop count. Decoding frames
/// and driving playback timers are integration responsibilities.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Animation {
    #[serde(default)]
    frames: Vec<AnimationFrame>,
    /// `0` means loop forever; otherwise the total number of plays.
    #[serde(default)]
    loop_count: u16,
}

impl Animation {
    /// Loop count value for infinite playback.
    pub const INFINITE: u16 = 0;

    /// Creates an animation from frames.
    #[must_use]
    pub fn new(frames: Vec<AnimationFrame>) -> Self {
        Self {
            frames,
            loop_count: Self::INFINITE,
        }
    }

    /// Sets the loop count (`0` = infinite).
    #[must_use]
    pub fn with_loop_count(mut self, loop_count: u16) -> Self {
        self.loop_count = loop_count;
        self
    }

    /// The animation frames.
    #[must_use]
    pub fn frames(&self) -> &[AnimationFrame] {
        &self.frames
    }

    /// The loop count (`0` = infinite).
    #[must_use]
    pub fn loop_count(&self) -> u16 {
        self.loop_count
    }

    /// Total duration of one play-through in milliseconds.
    #[must_use]
    pub fn duration_ms(&self) -> u64 {
        self.frames
            .iter()
            .map(|frame| u64::from(frame.delay_ms))
            .sum()
    }

    /// The frame visible at `elapsed_ms`, cycling through the animation.
    ///
    /// Returns `None` for an animation without frames.
    #[must_use]
    pub fn frame_index_at(&self, elapsed_ms: u64) -> Option<usize> {
        if self.frames.is_empty() {
            return None;
        }
        let duration = self.duration_ms();
        if duration == 0 {
            return Some(0);
        }

        let position = elapsed_ms % duration;
        let mut cursor = 0u64;
        for (index, frame) in self.frames.iter().enumerate() {
            cursor += u64::from(frame.delay_ms);
            if position < cursor {
                return Some(index);
            }
        }
        Some(self.frames.len() - 1)
    }

    /// Whether finite playback has completed at `elapsed_ms`.
    ///
    /// Always false for infinite animations.
    #[must_use]
    pub fn is_finished_at(&self, elapsed_ms: u64) -> bool {
        if self.loop_count == 0 || self.frames.is_empty() {
            return false;
        }
        let duration = self.duration_ms();
        duration > 0 && elapsed_ms >= duration.saturating_mul(u64::from(self.loop_count))
    }

    /// Validates frames, references and limits.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDocument`] when the animation has no frames, too
    /// many frames, or an invalid frame reference.
    pub fn validate(&self) -> Result<()> {
        if self.frames.is_empty() {
            return Err(Error::InvalidDocument(
                "animation must contain at least one frame".into(),
            ));
        }
        if self.frames.len() > MAX_ANIMATION_FRAMES {
            return Err(Error::InvalidDocument(format!(
                "animation has more than {MAX_ANIMATION_FRAMES} frames"
            )));
        }
        for frame in &self.frames {
            frame.validate()?;
        }
        Ok(())
    }
}

/// A playback cursor for an [`Animation`].
///
/// A frontend advances it from a timer and asks for the current frame. The
/// engine does not start timers or decode frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct AnimationPlayer {
    elapsed_ms: u64,
}

impl AnimationPlayer {
    /// Creates a player at time zero.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Elapsed playback time in milliseconds.
    #[must_use]
    pub fn elapsed_ms(&self) -> u64 {
        self.elapsed_ms
    }

    /// Rewinds to the first frame.
    pub fn reset(&mut self) {
        self.elapsed_ms = 0;
    }

    /// Advances playback and returns the frame index to display.
    pub fn advance(&mut self, animation: &Animation, delta_ms: u64) -> Option<usize> {
        self.elapsed_ms = self.elapsed_ms.saturating_add(delta_ms);
        animation.frame_index_at(self.elapsed_ms)
    }

    /// The frame at the current time without advancing.
    #[must_use]
    pub fn frame_index(&self, animation: &Animation) -> Option<usize> {
        animation.frame_index_at(self.elapsed_ms)
    }

    /// Whether finite playback has completed.
    #[must_use]
    pub fn is_finished(&self, animation: &Animation) -> bool {
        animation.is_finished_at(self.elapsed_ms)
    }
}

/// The frame selected by an [`AnimationPlayback`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlaybackFrame {
    /// Frame index within the animation.
    pub frame_index: usize,
    /// Zero-based loop iteration.
    pub loop_index: u32,
    /// Whether finite playback has completed.
    pub finished: bool,
}

/// Stateful animation playback for frontend timers.
///
/// A GUI schedules ticks (for example every 16 ms), calls [`Self::tick`] with
/// elapsed time, and draws the returned frame. The engine owns no timers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimationPlayback {
    elapsed_ms: u64,
    playing: bool,
    rate: f32,
}

impl Default for AnimationPlayback {
    fn default() -> Self {
        Self {
            elapsed_ms: 0,
            playing: true,
            rate: 1.0,
        }
    }
}

impl AnimationPlayback {
    /// Creates playback at time zero, playing at normal speed.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Elapsed playback time in milliseconds.
    #[must_use]
    pub fn elapsed_ms(&self) -> u64 {
        self.elapsed_ms
    }

    /// Whether time advances on tick.
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// Playback rate multiplier.
    #[must_use]
    pub fn rate(&self) -> f32 {
        self.rate
    }

    /// Sets the playback rate. Non-finite or non-positive values are ignored.
    pub fn set_rate(&mut self, rate: f32) {
        if rate.is_finite() && rate > 0.0 {
            self.rate = rate;
        }
    }

    /// Resumes playback.
    pub fn play(&mut self) {
        self.playing = true;
    }

    /// Pauses playback.
    pub fn pause(&mut self) {
        self.playing = false;
    }

    /// Rewinds and resumes playback.
    pub fn reset(&mut self) {
        self.elapsed_ms = 0;
        self.playing = true;
    }

    /// Jumps to an absolute elapsed time.
    pub fn seek(&mut self, elapsed_ms: u64) {
        self.elapsed_ms = elapsed_ms;
    }

    /// Advances by `delta_ms` (scaled by the rate) and returns the current
    /// frame.
    ///
    /// Returns `None` for an animation without frames.
    pub fn tick(&mut self, animation: &Animation, delta_ms: u64) -> Option<PlaybackFrame> {
        if animation.frames().is_empty() {
            return None;
        }
        if self.playing {
            let scaled = (delta_ms as f64 * f64::from(self.rate)).round() as u64;
            self.elapsed_ms = self.elapsed_ms.saturating_add(scaled);
        }
        self.status(animation)
    }

    /// The current playback frame without advancing.
    #[must_use]
    pub fn status(&self, animation: &Animation) -> Option<PlaybackFrame> {
        let count = animation.frames().len();
        if count == 0 {
            return None;
        }

        let duration = animation.duration_ms();
        let finished = animation.is_finished_at(self.elapsed_ms);
        let loop_index = self
            .elapsed_ms
            .checked_div(duration)
            .unwrap_or(0)
            .min(u64::from(u32::MAX)) as u32;
        let frame_index = if finished {
            count - 1
        } else {
            animation.frame_index_at(self.elapsed_ms).unwrap_or(0)
        };

        Some(PlaybackFrame {
            frame_index,
            loop_index,
            finished,
        })
    }

    /// The current frame, if the animation has frames.
    #[must_use]
    pub fn current_frame<'a>(&self, animation: &'a Animation) -> Option<&'a AnimationFrame> {
        let status = self.status(animation)?;
        animation.frames().get(status.frame_index)
    }

    /// Delay of the current frame in milliseconds.
    #[must_use]
    pub fn frame_delay_ms(&self, animation: &Animation) -> Option<u16> {
        self.current_frame(animation).map(AnimationFrame::delay_ms)
    }
}

/// Horizontal placement of a media block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaAlignment {
    /// Align to the left (or inline start).
    #[default]
    Left,
    /// Center.
    Center,
    /// Align to the right (or inline end).
    Right,
}

/// How text flows around a media block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaWrap {
    /// Text starts below the media.
    #[default]
    TopAndBottom,
    /// Text wraps beside the media when it is aligned left or right.
    Square,
}

/// A block-level media item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaBlock {
    media: MediaRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    width_pt: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    height_pt: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    aspect_ratio: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    animation: Option<Animation>,
    #[serde(default, skip_serializing_if = "is_default_alignment")]
    alignment: MediaAlignment,
    #[serde(default, skip_serializing_if = "is_default_wrap")]
    wrap: MediaWrap,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    alternative_text: Option<String>,
}

fn is_default_alignment(value: &MediaAlignment) -> bool {
    *value == MediaAlignment::default()
}

fn is_default_wrap(value: &MediaWrap) -> bool {
    *value == MediaWrap::default()
}

impl MediaBlock {
    /// Creates a media block from a reference.
    #[must_use]
    pub fn new(media: MediaRef) -> Self {
        Self {
            media,
            width_pt: None,
            height_pt: None,
            aspect_ratio: None,
            animation: None,
            alignment: MediaAlignment::default(),
            wrap: MediaWrap::default(),
            alternative_text: None,
        }
    }

    /// Attaches animation metadata.
    #[must_use]
    pub fn with_animation(mut self, animation: Animation) -> Self {
        self.animation = Some(animation);
        self
    }

    /// Sets the requested width in points.
    #[must_use]
    pub fn with_width_pt(mut self, width_pt: f32) -> Self {
        self.width_pt = Some(width_pt);
        self
    }

    /// Sets the requested height in points.
    #[must_use]
    pub fn with_height_pt(mut self, height_pt: f32) -> Self {
        self.height_pt = Some(height_pt);
        self
    }

    /// Sets the intrinsic aspect ratio (width / height).
    #[must_use]
    pub fn with_aspect_ratio(mut self, aspect_ratio: f32) -> Self {
        self.aspect_ratio = Some(aspect_ratio);
        self
    }

    /// Sets horizontal alignment.
    #[must_use]
    pub fn with_alignment(mut self, alignment: MediaAlignment) -> Self {
        self.alignment = alignment;
        self
    }

    /// Sets text wrapping.
    #[must_use]
    pub fn with_wrap(mut self, wrap: MediaWrap) -> Self {
        self.wrap = wrap;
        self
    }

    /// Sets alternative text.
    #[must_use]
    pub fn with_alternative_text(mut self, text: impl Into<String>) -> Self {
        self.alternative_text = Some(text.into());
        self
    }

    /// The media reference.
    #[must_use]
    pub fn media(&self) -> &MediaRef {
        &self.media
    }

    /// Requested width in points.
    #[must_use]
    pub fn width_pt(&self) -> Option<f32> {
        self.width_pt
    }

    /// Requested height in points.
    #[must_use]
    pub fn height_pt(&self) -> Option<f32> {
        self.height_pt
    }

    /// Animation metadata, if this media is animated.
    #[must_use]
    pub fn animation(&self) -> Option<&Animation> {
        self.animation.as_ref()
    }

    /// Intrinsic aspect ratio (width / height), if known.
    #[must_use]
    pub fn aspect_ratio(&self) -> Option<f32> {
        self.aspect_ratio
    }

    /// Horizontal alignment.
    #[must_use]
    pub fn alignment(&self) -> MediaAlignment {
        self.alignment
    }

    /// Text wrapping mode.
    #[must_use]
    pub fn wrap(&self) -> MediaWrap {
        self.wrap
    }

    /// Alternative text for accessibility and plain-text export.
    #[must_use]
    pub fn alternative_text(&self) -> Option<&str> {
        self.alternative_text.as_deref()
    }

    /// Validates the reference and dimensions.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidDocument`] for an invalid reference or a
    /// non-positive, non-finite dimension.
    pub fn validate(&self) -> Result<()> {
        self.media.validate()?;
        for (name, value) in [("width", self.width_pt), ("height", self.height_pt)] {
            if let Some(value) = value {
                if !value.is_finite() || value <= 0.0 {
                    return Err(Error::InvalidDocument(format!(
                        "media {name} must be finite and positive"
                    )));
                }
            }
        }
        if let Some(animation) = &self.animation {
            animation.validate()?;
        }
        if let Some(ratio) = self.aspect_ratio {
            if !ratio.is_finite() || ratio <= 0.0 {
                return Err(Error::InvalidDocument(
                    "media aspect ratio must be finite and positive".into(),
                ));
            }
        }
        if let Some(text) = &self.alternative_text {
            if text.len() > 4096 {
                return Err(Error::InvalidDocument(
                    "media alternative text exceeds 4096 bytes".into(),
                ));
            }
            if text.contains('\0') {
                return Err(Error::InvalidDocument(
                    "media alternative text must not contain NUL".into(),
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_reference_roundtrips_through_json() {
        let media = MediaRef::new("assets/logo.png", MediaKind::Image).with_mime_type("image/png");
        let json = serde_json::to_string(&media).unwrap();
        assert_eq!(serde_json::from_str::<MediaRef>(&json).unwrap(), media);
    }

    #[test]
    fn missing_kind_defaults_to_image() {
        let media: MediaRef = serde_json::from_str(r#"{"source":"assets/logo.png"}"#).unwrap();
        assert_eq!(media.kind(), MediaKind::Image);
    }

    #[test]
    fn media_reference_validation() {
        assert!(MediaRef::image("assets/logo.png").validate().is_ok());
        assert!(MediaRef::image("").validate().is_err());
        assert!(MediaRef::image("   ").validate().is_err());
        assert!(MediaRef::image("a\0b").validate().is_err());
        assert!(MediaRef::image("x".repeat(5000)).validate().is_err());
        assert!(
            MediaRef::image("logo.png")
                .with_mime_type("")
                .validate()
                .is_err()
        );
    }

    #[test]
    fn media_block_roundtrips_and_validates() {
        let block = MediaBlock::new(MediaRef::image("logo.png"))
            .with_width_pt(120.0)
            .with_height_pt(80.0);
        let json = serde_json::to_string(&block).unwrap();
        assert_eq!(serde_json::from_str::<MediaBlock>(&json).unwrap(), block);
        assert!(block.validate().is_ok());
        assert!(
            MediaBlock::new(MediaRef::image("logo.png"))
                .validate()
                .is_ok()
        );
    }

    #[test]
    fn media_block_rejects_invalid_dimensions() {
        for value in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert!(
                MediaBlock::new(MediaRef::image("logo.png"))
                    .with_width_pt(value)
                    .validate()
                    .is_err()
            );
            assert!(
                MediaBlock::new(MediaRef::image("logo.png"))
                    .with_height_pt(value)
                    .validate()
                    .is_err()
            );
            assert!(
                MediaBlock::new(MediaRef::image("logo.png"))
                    .with_aspect_ratio(value)
                    .validate()
                    .is_err()
            );
        }
    }

    #[test]
    fn media_reference_scheme_validation() {
        for allowed in [
            "assets/logo.png",
            "C:\\fonts\\logo.ttf",
            "https://example.com/a.png",
            "http://example.com/a.png",
            "cid:image1",
            "data:image/png;base64,AAAA",
        ] {
            assert!(
                MediaRef::image(allowed).validate().is_ok(),
                "expected {allowed} to be accepted"
            );
        }

        for rejected in [
            "javascript:alert(1)",
            "vbscript:msgbox(1)",
            "file:///etc/passwd",
            "ftp://example.com/a.png",
            "//example.com/a.png",
            "data:text/html,<script>alert(1)</script>",
        ] {
            assert!(
                MediaRef::image(rejected).validate().is_err(),
                "expected {rejected} to be rejected"
            );
        }
    }

    #[test]
    fn media_mime_type_must_match_kind() {
        assert!(
            MediaRef::image("x.png")
                .with_mime_type("image/png")
                .validate()
                .is_ok()
        );
        assert!(
            MediaRef::image("x.png")
                .with_mime_type("audio/mpeg")
                .validate()
                .is_err()
        );
        assert!(
            MediaRef::new("x.mp4", MediaKind::Video)
                .with_mime_type("video/mp4")
                .validate()
                .is_ok()
        );
        assert!(
            MediaRef::new("x.wav", MediaKind::Audio)
                .with_mime_type("audio/wav")
                .validate()
                .is_ok()
        );
        assert!(
            MediaRef::image("x")
                .with_mime_type("not-a-mime")
                .validate()
                .is_err()
        );
    }

    #[test]
    fn media_block_layout_attributes() {
        let block = MediaBlock::new(MediaRef::image("logo.png"))
            .with_aspect_ratio(1.5)
            .with_alignment(MediaAlignment::Right)
            .with_wrap(MediaWrap::Square)
            .with_alternative_text("A logo");

        assert_eq!(block.aspect_ratio(), Some(1.5));
        assert_eq!(block.alignment(), MediaAlignment::Right);
        assert_eq!(block.wrap(), MediaWrap::Square);
        assert_eq!(block.alternative_text(), Some("A logo"));
        assert!(block.validate().is_ok());
    }

    #[test]
    fn media_block_rejects_invalid_alternative_text() {
        assert!(
            MediaBlock::new(MediaRef::image("logo.png"))
                .with_alternative_text("x".repeat(5000))
                .validate()
                .is_err()
        );
        assert!(
            MediaBlock::new(MediaRef::image("logo.png"))
                .with_alternative_text("a\0b")
                .validate()
                .is_err()
        );
    }

    #[test]
    fn animation_timing_and_looping() {
        let animation = Animation::new(vec![
            AnimationFrame::new(MediaRef::image("0.png"), 100),
            AnimationFrame::new(MediaRef::image("1.png"), 50),
        ]);

        assert_eq!(animation.duration_ms(), 150);
        assert_eq!(animation.frame_index_at(0), Some(0));
        assert_eq!(animation.frame_index_at(99), Some(0));
        assert_eq!(animation.frame_index_at(100), Some(1));
        assert_eq!(animation.frame_index_at(149), Some(1));
        assert_eq!(animation.frame_index_at(150), Some(0));
        assert!(!animation.is_finished_at(1_000_000));

        let once = animation.clone().with_loop_count(1);
        assert!(!once.is_finished_at(149));
        assert!(once.is_finished_at(150));
    }

    #[test]
    fn animation_validation() {
        assert!(Animation::default().validate().is_err());
        assert!(
            Animation::new(vec![AnimationFrame::new(MediaRef::image("0.png"), 100)])
                .validate()
                .is_ok()
        );
        assert!(
            Animation::new(vec![AnimationFrame::new(MediaRef::image(""), 100)])
                .validate()
                .is_err()
        );
    }

    #[test]
    fn animation_player_advances_and_resets() {
        let animation = Animation::new(vec![
            AnimationFrame::new(MediaRef::image("0.png"), 100),
            AnimationFrame::new(MediaRef::image("1.png"), 100),
        ]);
        let mut player = AnimationPlayer::new();

        assert_eq!(player.advance(&animation, 50), Some(0));
        assert_eq!(player.advance(&animation, 60), Some(1));
        assert_eq!(player.elapsed_ms(), 110);

        player.reset();
        assert_eq!(player.elapsed_ms(), 0);
        assert_eq!(player.frame_index(&animation), Some(0));
    }

    #[test]
    fn animated_media_block_roundtrips() {
        let block = MediaBlock::new(
            MediaRef::new("anim.gif", MediaKind::Animation).with_mime_type("image/gif"),
        )
        .with_animation(
            Animation::new(vec![
                AnimationFrame::new(MediaRef::image("0.png"), 100),
                AnimationFrame::new(MediaRef::image("1.png"), 100),
            ])
            .with_loop_count(3),
        );

        assert!(block.validate().is_ok());
        let json = serde_json::to_string(&block).unwrap();
        assert_eq!(serde_json::from_str::<MediaBlock>(&json).unwrap(), block);
    }

    fn animation() -> Animation {
        Animation::new(vec![
            AnimationFrame::new(MediaRef::image("0.png"), 100),
            AnimationFrame::new(MediaRef::image("1.png"), 100),
        ])
    }

    #[test]
    fn playback_advances_and_tracks_loops() {
        let animation = animation();
        let mut playback = AnimationPlayback::new();

        assert_eq!(playback.tick(&animation, 50).unwrap().frame_index, 0);
        assert_eq!(playback.tick(&animation, 60).unwrap().frame_index, 1);

        let status = playback.tick(&animation, 100).unwrap();
        assert_eq!(status.frame_index, 0);
        assert_eq!(status.loop_index, 1);
        assert!(!status.finished);
    }

    #[test]
    fn paused_playback_does_not_advance() {
        let animation = animation();
        let mut playback = AnimationPlayback::new();
        playback.tick(&animation, 150);
        playback.pause();

        assert!(!playback.is_playing());
        let status = playback.tick(&animation, 1000).unwrap();
        assert_eq!(playback.elapsed_ms(), 150);
        assert_eq!(status.frame_index, 1);
        playback.play();
        assert!(playback.is_playing());
    }

    #[test]
    fn rate_scales_time() {
        let animation = animation();
        let mut playback = AnimationPlayback::new();
        playback.set_rate(2.0);
        playback.tick(&animation, 50);
        assert_eq!(playback.elapsed_ms(), 100);

        playback.set_rate(0.0);
        assert_eq!(playback.rate(), 2.0);
    }

    #[test]
    fn seek_and_finished_state() {
        let animation = animation().with_loop_count(1);
        let mut playback = AnimationPlayback::new();
        playback.seek(250);

        let status = playback.status(&animation).unwrap();
        assert!(status.finished);
        assert_eq!(status.frame_index, 1);

        playback.reset();
        assert_eq!(playback.elapsed_ms(), 0);
        assert_eq!(playback.current_frame(&animation).unwrap().delay_ms(), 100);
        assert_eq!(playback.frame_delay_ms(&animation), Some(100));
    }

    #[test]
    fn empty_animation_has_no_playback() {
        let animation = Animation::default();
        let mut playback = AnimationPlayback::new();

        assert!(playback.tick(&animation, 16).is_none());
        assert!(playback.status(&animation).is_none());
        assert!(playback.current_frame(&animation).is_none());
    }
}
