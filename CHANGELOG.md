# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/) and the project uses
[Semantic Versioning](https://semver.org/). Before 1.0, minor versions may
contain breaking changes.

## [0.1.1] - 2026-12-20

### Added

- Layout hit testing: `DocumentLayout::position_at` maps a point to a logical
  position respecting margins, line boxes and bidi visual order.
- IME composition: `Composition` tracks preedit text separately from the
  document, previews it with an underline, and commits atomically as one undo
  step.
- `Editor` convenience state bundling a document, selection and history with
  typing, navigation, formatting, clipboard, undo/redo and composition methods.
- Flat offset helpers: `Document::position_at_offset` and `Document::offset_of`.
- `ClipboardContent::to_plain_text` for OS clipboard round-trips.
- Display lists retain source text for text runs; `RenderBackend::draw_text`
  receives it without requiring backends to hold the document.

## [0.1.0] - 2026-12-20

### Added

- Rich-text document model with paragraphs, formatting runs, media blocks,
  headers/footers, backgrounds, borders and templates.
- Editing engine: positions, selections, insertion/deletion, navigation,
  clipboard integration points, keyboard commands and undo/redo transactions.
- Formatting commands for character and paragraph attributes, including
  hyperlinks and multiple formatting ranges.
- Typography: cross-platform font discovery, Unicode bidi, grapheme/script
  segmentation, font fallback, Rustybuzz shaping, measurement and UAX #14 line
  breaking.
- Layout engine: block/inline layout, floating media with text wrapping,
  header/footer layout, display lists and caret/selection geometry.
- Rendering interfaces: `DocumentView` and the `RenderBackend` trait.
- Media model: references, block media, animation metadata and playback.
- Sanitized HTML import and email-compatible HTML export.
- Versioned JSON serialization with validation and configurable limits.
- Optional egui GUI demo, terminal editor demo, property tests and fuzz
  targets.

[0.1.1]: https://github.com/scorpionlegend/openwrite/releases/tag/v0.1.1
[0.1.0]: https://github.com/scorpionlegend/openwrite/releases/tag/v0.1.0
