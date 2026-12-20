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
| 4 | Document layout and rendering interfaces | Done |
| 5 | Images and media | Done |
| 6 | HTML import and export | Done |
| 7 | Advanced customization and animation integration | Done |
| 8 | GUI demonstration application (optional) | Done |
| 9 | Documentation, testing, optimization, release | In progress |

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
- GUI backend interface (`RenderBackend`, `DocumentView`) with Slint integration notes
- Media references and block-level media for images, animations, audio, video and embedded objects
- GIF-style animation metadata (frames, delays, loop count) with a playback cursor
- Media alignment, aspect-ratio sizing, square text wrapping and alternative text
- Validated media references with a scheme allowlist, MIME/kind checks and safe data URIs
- Sanitized HTML import (`from_html`) with formatting, inline CSS, links, images and lists
- Email-compatible HTML export (`to_html`, `to_html_fragment`) with inline CSS, escaping, lists, media and document decorations
- Document templates and stationery (`DocumentTemplate`) with apply/instantiate and versioned JSON
- Background image placement (repeat, size, position) and configurable layout margins
- Animation playback controller (`AnimationPlayback`) with play/pause, rate, seek, loop tracking and frame selection
- Optional egui GUI demo in `gui-demo/` for live editing, formatting, lists and media (separate crate, not an engine dependency)
- Validation with configurable size and complexity limits
- Versioned JSON serialization and safe deserialization

### Not implemented yet

- Concrete GUI backends (Slint adapter)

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
cargo run --example render_commands
cargo run --example editor_demo
```

`preview` renders a sample document in the terminal using ANSI styling, or
Markdown/HTML-like markers with `--plain`. `render_commands` walks a
`DocumentView` display list with a console `RenderBackend`. `editor_demo` is an
interactive command-driven rich-text editor (type `/help` inside it).

The optional GUI demo lives in its own crate so the engine stays GUI-free:

```text
cd gui-demo
cargo run
```

## Architecture

```text
OpenWrite/
├── Cargo.toml
├── README.md
├── SECURITY.md
├── docs/
│   ├── architecture.md
│   ├── html.md
│   ├── performance.md
│   ├── rendering.md
│   └── security.md
├── examples/
│   ├── basic_document.rs
│   ├── editor_demo.rs
│   ├── preview.rs
│   └── render_commands.rs
├── gui-demo/            # optional egui desktop demo (separate crate)
│   ├── Cargo.toml
│   └── src/main.rs
├── fuzz/                # cargo-fuzz targets
│   ├── Cargo.toml
│   └── fuzz_targets/
├── src/
│   ├── lib.rs
│   ├── errors.rs
│   ├── document/       # Document, Block, Paragraph, Inline, TextRun, decorations, templates
│   ├── editing/        # positions, selections, edits, navigation, clipboard, history, formatting
│   ├── formatting/     # Character and paragraph formatting data
│   ├── html/           # Sanitized HTML import and email-compatible export
│   ├── layout/         # block/inline layout, display lists, caret and selection geometry
│   ├── media/          # media references, animation metadata and playback
│   ├── rendering/      # RenderBackend trait and DocumentView
│   ├── serialization/  # Versioned JSON format
│   └── typography/     # fonts, bidi, shaping, fallback, measurement, line breaking
└── tests/
    ├── document_model.rs
    └── properties.rs
```

The core engine is GUI-independent. Formatting is stored as data in the document model, layout produces positioned boxes and display lists, and rendering backends (Slint, other desktop frameworks or custom interfaces) consume those commands. See [docs/rendering.md](docs/rendering.md) for backend integration notes.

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
- [`ammonia`](https://crates.io/crates/ammonia) and [`scraper`](https://crates.io/crates/scraper) for sanitized HTML import
- [`csscolorparser`](https://crates.io/crates/csscolorparser) for inline CSS colors

Unicode segmentation, font discovery, shaping, bidi, line breaking, HTML
parsing/sanitization and color parsing use established Rust crates rather than
reimplementations.

## Testing

```text
cargo test
cargo test --doc
cargo test --test properties
cargo bench
cargo build --examples
```

Property-based tests live in `tests/properties.rs` and cover JSON round-trips,
arbitrary-input robustness, editing invariants and finite layout geometry.

Fuzz targets live in `fuzz/` and are excluded from the library build:

```text
cargo install cargo-fuzz
cargo +nightly fuzz run document_json
cargo +nightly fuzz run html_import
cargo +nightly fuzz run template_json
cargo +nightly fuzz run editing
```

## Security notes

- Deserialized input is size-limited before parsing and validated afterwards.
- The JSON envelope is checked for the OpenWrite format marker and a supported version.
- Documents are pure data: no executable content, scripts or embedded objects are accepted.
- Text is validated for NUL characters; formatting values must be finite and in range.
- HTML import is sanitized against a tag/attribute/URL allowlist before parsing.
- Hyperlinks and media references use scheme allowlists; HTML nesting depth is bounded.
- Unknown fields are currently ignored by `serde` for forward compatibility; unsupported format versions are rejected.

The full threat model, guarantees, limits and known gaps are in
[docs/security.md](docs/security.md). Report vulnerabilities privately as
described in [SECURITY.md](SECURITY.md).

## License

License choice is pending; the project is intended to be open source.
