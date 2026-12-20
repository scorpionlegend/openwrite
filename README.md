# OpenWrite

OpenWrite is an independent, open-source, pure-Rust rich-text editing engine. It provides the document model, formatting, editing, typography, layout, media and HTML facilities needed to build rich-text applications, without requiring a GUI framework, JavaScript or a web view.

The engine is designed to be reusable by any Rust application. Its first planned integration target is SparkPC Mail, but OpenWrite contains no SparkPC Mail-specific code.

## Status

The project is being built in phases. **Phase 1 is implemented:** the project foundation and core document model.

| Phase | Scope | Status |
| --- | --- | --- |
| 1 | Project foundation and core document model | Done |
| 2 | Text editing, cursor, selection, undo/redo | Done |
| 3 | Formatting and typography | Done |
| 4 | Document layout and rendering interfaces | In progress |
| 5 | Images and media | Planned |
| 6 | HTML import and export | Planned |
| 7 | Advanced customization and animation integration | Planned |
| 8 | GUI demonstration application (optional) | Planned |
| 9 | Documentation, testing, optimization, release | Planned |

### What works today

- `Document` with metadata and an ordered list of blocks
- Paragraphs containing formatted text runs
- Character formatting: bold, italic, underline, strikethrough, font family, font size, color, highlight
- Paragraph formatting: alignment, spacing before/after, line spacing, indentation, bulleted/numbered lists
- Bounds-checked structural edits (insert/remove blocks, access paragraphs)
- Cursor and selection positions (`Position`, `Selection`) with UTF-8 boundary checks and clamping
- Word and paragraph navigation with Unicode word boundaries
- Clipboard payload with copy, cut, paste and plain-text paste integration points
- Keyboard command layer for typing, Backspace/Delete, paragraph breaks, movement, select-all and clipboard operations
- Undo/redo with grouped transactions and bounded history
- Multiple formatting ranges with range introspection and attribute-level updates
- Formatting commands for every character and paragraph attribute, including validated hyperlinks
- Font discovery and management (`FontManager`) for system fonts, font files, directories and in-memory data
- Grapheme/script segmentation and font-fallback shaping with `TextShaper` (Rustybuzz)
- Text measurement and UAX #14 line breaking with grapheme-safe overflow handling
- Bidirectional text analysis with run levels, visual run ordering and language-aware shaping
- Block and inline layout (`Document::layout`) producing positioned blocks, lines, runs and glyphs
- Headers and footers, background color/image references and decorative borders in document layout
- GUI-independent display lists (`DocumentLayout::display_list`) with background, border, clipping and positioned text commands
- Selection and caret geometry (`DocumentLayout::caret_rect`, `selection_rects`)
- Validation with configurable size and complexity limits
- Versioned JSON serialization and safe deserialization

### Not implemented yet

- Rendering backends
- Images, GIFs and other media
- HTML import/export
- Document templates and custom stationery
- A GUI demonstration application

These are tracked as later phases; nothing in the list above is claimed to work.

## Quick start

```rust
use openwrite::{CharacterFormat, Document, Paragraph};

fn main() -> openwrite::Result<()> {
    let mut document = Document::new();

    let mut paragraph = Paragraph::new();
    paragraph.push_text("Hello, ", CharacterFormat::default())?;
    paragraph.push_text("world", CharacterFormat::default().with_bold(true))?;
    document.push_paragraph(paragraph)?;

    let json = openwrite::to_json_pretty(&document)?;
    println!("{json}");

    let reloaded = openwrite::from_json(&json)?;
    assert_eq!(reloaded, document);
    Ok(())
}
```

Run the bundled examples:

```text
cargo run --example basic_document
cargo run --example preview
cargo run --example preview -- --plain
```

`preview` renders a sample document in the terminal using ANSI styling, or
Markdown/HTML-like markers with `--plain`.

## Architecture

```text
OpenWrite/
├── Cargo.toml
├── README.md
├── docs/
│   └── architecture.md
├── examples/
│   └── basic_document.rs
├── src/
│   ├── lib.rs
│   ├── errors.rs
│   ├── document/       # Document, Block, Paragraph, Inline, TextRun, Limits
│   ├── formatting/     # Character and paragraph formatting data
│   └── serialization/  # Versioned JSON format
└── tests/
    └── document_model.rs
```

The core engine is GUI-independent. Formatting is stored as data in the document model, and rendering backends (future Slint integration, other desktop frameworks or custom interfaces) consume that data. Planned modules for editing, typography, layout, media, HTML and rendering will be added as their phases are implemented rather than as empty placeholders.

See [docs/architecture.md](docs/architecture.md) for design decisions and the rationale behind the document model.

## Dependencies

OpenWrite keeps its dependency set small:

- [`serde`](https://crates.io/crates/serde) with `derive` for the document data model
- [`serde_json`](https://crates.io/crates/serde_json) for the versioned JSON format
- [`thiserror`](https://crates.io/crates/thiserror) for error types
- [`unicode-segmentation`](https://crates.io/crates/unicode-segmentation) for Unicode word boundaries
- [`fontdb`](https://crates.io/crates/fontdb) for cross-platform font discovery
- [`rustybuzz`](https://crates.io/crates/rustybuzz) for text shaping
- [`unicode-script`](https://crates.io/crates/unicode-script) for script segmentation
- [`unicode-linebreak`](https://crates.io/crates/unicode-linebreak) for UAX #14 line-break opportunities
- [`unicode-bidi`](https://crates.io/crates/unicode-bidi) for bidirectional text analysis

Later phases will evaluate established Rust libraries for Unicode segmentation, font discovery, shaping and layout rather than reimplementing them.

## Testing

```text
cargo test
cargo test --doc
cargo build --examples
```

## Security notes

- Deserialized input is size-limited before parsing and validated afterwards.
- The JSON envelope is checked for the OpenWrite format marker and a supported version.
- Documents are pure data: no executable content, scripts or embedded objects are accepted.
- Text is validated for NUL characters; formatting values must be finite and in range.
- Unknown fields are currently ignored by `serde` for forward compatibility; unsupported format versions are rejected.

OpenWrite is not yet hardened against every adversarial input. Malformed HTML handling, media reference validation and a full security review are planned with the HTML and media phases.

## License

License choice is pending; the project is intended to be open source.
