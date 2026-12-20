# OpenWrite architecture

This document records the design decisions for the engine's foundation. It is updated as phases are implemented.

## Goals

- Pure Rust, edition 2024, no JavaScript and no web view requirement.
- GUI-independent: the document model and formatting are data, not widgets.
- Reusable as a library by any Rust application.
- Cross-platform: Windows, macOS and Linux.
- Safe handling of untrusted documents.

## Layering

```text
application / GUI backend
        │
        ▼
rendering interfaces (planned)
        │
        ▼
layout · typography · media · HTML (planned)
        │
        ▼
editing (planned) ── formatting
        │
        ▼
document model ── serialization
```

Dependencies point downward. The document model does not know about GUIs, rendering or HTML.

## Document model

```text
Document
├── DocumentMetadata (title, author, subject, language, timestamps)
├── Background / optional Border
├── header / footer: Vec<Block>
└── blocks: Vec<Block>
    ├── Block::Paragraph(Paragraph)
    │   ├── ParagraphFormat
    │   └── content: Vec<Inline>
    │       └── Inline::Text(TextRun)
    │           ├── text: String
    │           └── CharacterFormat
    └── Block::Media(MediaBlock)
        ├── MediaRef (source, kind, MIME type)
        ├── optional width / height / aspect ratio
        └── optional Animation
```

Design choices:

- **Blocks are an enum.** Paragraphs and media blocks exist today; the enum is `#[non_exhaustive]` so more block types can be added.
- **Inline content is an enum.** Only text runs exist today. Hyperlinks are a character-format attribute; inline media objects are not modeled yet.
- **Formatting is stored per run.** A formatting range is a sequence of adjacent runs. `Paragraph::push_text` merges equal-format neighbors and `Paragraph::normalize` compacts the run list. This represents multiple, overlapping formatting ranges without a separate interval structure, and it maps naturally to HTML spans and GUI text layout.
- **Fields that need invariants are private.** `Document` and `Paragraph` expose read accessors and checked mutation methods rather than public vectors.
- **Formatting structs are public data.** `CharacterFormat` and `ParagraphFormat` are plain structs with builder helpers; they are validated at document boundaries.
- **Units are typographic points** for font sizes, spacing and indentation. Layout reports points directly; rendering backends map them to device pixels.

## Validation and limits

`Document::validate_with(&Limits)` checks:

- maximum block count and runs per paragraph
- total UTF-8 text bytes
- metadata field sizes
- no NUL characters in text or metadata
- non-empty text runs
- finite, in-range font sizes, spacing, indentation and line spacing
- valid list nesting and numbering

Default limits are generous but bounded. Applications handling untrusted input should pass tighter limits.

## Serialization

The JSON format is versioned with an envelope:

```json
{
  "format": "openwrite",
  "version": 1,
  "document": {
    "metadata": {},
    "blocks": []
  }
}
```

- The format marker and exact version are checked before accepting a document.
- Input size is checked before parsing.
- The document is validated after parsing.
- Unknown fields are ignored for forward compatibility; structural changes require a new version.
- No executable content is representable in the format.

Future formats (for example a binary format) will live under `serialization` alongside JSON.

## API stability

OpenWrite is pre-1.0 (`0.x`), so minor releases may contain breaking API
changes. Practices that reduce churn:

- Public enums expected to grow are marked `#[non_exhaustive]`.
- JSON document and template formats are versioned; unsupported versions are
  rejected rather than guessed at.
- Formatting structs are plain data and may gain fields only in a breaking
  release.
- The minimum supported Rust version is 1.88 (Rust 2024 and let chains).
- The crate is `#![forbid(unsafe_code)]`.

## Errors

A single non-exhaustive `Error` enum with a `Result<T>` alias covers the engine today. Later subsystems can add variants without breaking downstream matches.

## Subsystems

All core subsystems are implemented:

| Module | Phase | Purpose |
| --- | --- | --- |
| `editing` | 2 | Cursor, selection, insert/delete, navigation, clipboard, history, formatting |
| `typography` | 3 | Fonts, bidi, shaping, fallback, measurement, line breaking |
| `layout` | 4 | Block/inline layout, display lists, caret and selection geometry |
| `rendering` | 4 | `DocumentView` and the `RenderBackend` interface |
| `media` | 5 | Media references, animation metadata and playback |
| `html` | 6 | Sanitized HTML import and email-compatible export |
| `document` | 7 | Templates, backgrounds, borders, headers and footers |

Security boundaries are documented in [security.md](security.md).

## Testing strategy

- Unit tests next to each module for model invariants, formatting validation, layout geometry and serialization.
- Integration tests against the public API in `tests/`.
- Doc tests for public examples.
- Property-based tests in `tests/properties.rs` for JSON round-trips, arbitrary-input robustness, editing invariants and finite layout geometry.
- Fuzz targets in `fuzz/` for document JSON, HTML import, template JSON and editing (`cargo fuzz`).
- Criterion benchmarks in `benches/engine.rs`; see [performance.md](performance.md).
- The optional GUI demo compiles and lints separately.
- Release work still adds API stabilization and release tooling.
