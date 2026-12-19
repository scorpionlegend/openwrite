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
└── blocks: Vec<Block>
    └── Block::Paragraph(Paragraph)
        ├── ParagraphFormat
        └── content: Vec<Inline>
            └── Inline::Text(TextRun)
                ├── text: String
                └── CharacterFormat
```

Design choices:

- **Blocks are an enum.** Paragraphs are the only block type today. Images, tables and other blocks can be added as variants; the enum is `#[non_exhaustive]` so downstream matches remain source-compatible.
- **Inline content is an enum.** Only text runs exist today; hyperlinks and inline images will be added as variants.
- **Formatting is stored per run.** A formatting range is a sequence of adjacent runs. `Paragraph::push_text` merges equal-format neighbors and `Paragraph::normalize` compacts the run list. This represents multiple, overlapping formatting ranges without a separate interval structure, and it maps naturally to HTML spans and GUI text layout.
- **Fields that need invariants are private.** `Document` and `Paragraph` expose read accessors and checked mutation methods rather than public vectors.
- **Formatting structs are public data.** `CharacterFormat` and `ParagraphFormat` are plain structs with builder helpers; they are validated at document boundaries.
- **Units are typographic points** for font sizes, spacing and indentation. Layout code will convert points to device-independent pixels.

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

## Errors

A single non-exhaustive `Error` enum with a `Result<T>` alias covers the engine today. Later subsystems can add variants without breaking downstream matches.

## Planned subsystems

| Module | Phase | Purpose |
| --- | --- | --- |
| `editing` | 2 | Cursor, selection, insert/delete, undo/redo |
| `typography` | 3 | Font management, shaping, Unicode, fallback |
| `layout` | 4 | Line breaking, block layout, headers/footers, decorations |
| `rendering` | 4 | GUI-independent display lists and backend interfaces |
| `media` | 5 | Images, GIF animation data, sizing, wrapping, alt text |
| `html` | 6 | Sanitized HTML import/export with inline CSS |
| `document` | 7 | Templates, backgrounds, stationery |

## Testing strategy

- Unit tests next to each module for model invariants, formatting validation and serialization.
- Integration tests against the public API in `tests/`.
- Doc tests for public examples.
- Later phases add property tests for editing operations and round-trip tests for HTML.
