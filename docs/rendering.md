# Rendering backends

OpenWrite has no GUI dependency. Applications connect a framework through the `rendering` module:

```text
Document
   │  Document::layout(&TextShaper, &LayoutOptions)
   ▼
DocumentLayout ── caret_rect / selection_rects
   │  DocumentLayout::display_list()
   ▼
DisplayList ── Vec<DisplayCommand>
   │  render(&DisplayList, &mut backend)
   ▼
RenderBackend implementation (Slint, egui, iced, custom, export)
```

## The backend contract

`RenderBackend` has one required method and one optional text hook:

```rust
pub trait RenderBackend {
    type Error;

    fn draw(&mut self, command: &DisplayCommand) -> Result<(), Self::Error>;

    // Defaults to forwarding a DrawText command to `draw`.
    fn draw_text(&mut self, text: &DisplayText, source: &str) -> Result<(), Self::Error> {
        self.draw(&DisplayCommand::DrawText(text.clone()))
    }
}
```

`render` pairs each command with the source text retained by the display list
and calls `draw_text` for text commands whose source is known. Backends that
lay out or rasterize text themselves can override `draw_text` and use the
source string directly; existing backends keep working through the default
implementation.

`DisplayCommand` is non-exhaustive, so a backend should include a wildcard arm for commands it does not understand yet. Current commands:

| Command | Meaning |
| --- | --- |
| `FillRect` | Fill a rectangle with a solid color |
| `DrawBorder` | Stroke a decorative border (`Solid`, `Dashed`, `Dotted`, `Double`) |
| `DrawBackgroundImage` | Cover a rectangle with an image resource reference |
| `DrawText` | Draw a positioned glyph run with font, size, color, decorations and optional hyperlink; `render` delivers its source text through `draw_text` |
| `PushClip` / `PopClip` | Restrict subsequent drawing to a rectangle |

`DocumentView` bundles the layout and display list and forwards `caret_rect` and `selection_rects`.

## Slint

Slint is an application-side adapter, not an engine dependency. A Slint backend typically maps commands onto a canvas of Slint items:

| Display command | Slint mapping |
| --- | --- |
| `FillRect` | `Rectangle { background: color; }` |
| `DrawBorder` | `Rectangle` with `border-width` / `border-color`, or `Path` for dashed/dotted styles |
| `DrawBackgroundImage` | `Image` with `source` from the media resolver |
| `DrawText` | A `Text` item when the source substring and font are available; otherwise rasterize glyphs into an `Image` and draw it at the run origin |
| `PushClip` / `PopClip` | `clip: true` on a container, or the `clip` property of an item |
| Caret | Thin `Rectangle` at `DocumentView::caret_rect` |
| Selection | `Rectangle`s at `DocumentView::selection_rects` |

Sketch of the Rust side:

```rust
struct SlintBackend {
    window: slint::Weak<EditorWindow>,
}

impl RenderBackend for SlintBackend {
    type Error = slint::PlatformError;

    fn draw(&mut self, command: &DisplayCommand) -> Result<(), Self::Error> {
        // Match the command and push an item into the Slint model backing
        // the editor canvas. Text runs with glyph IDs need a glyph atlas or
        // a rasterizer such as fontdue or swash turned into an Image.
        Ok(())
    }
}
```

## Other frameworks

- **egui**: map commands to `Painter::rect_filled`, `rect_stroke`, `galley` or a custom mesh for shaped glyphs, and `clip_rect`.
- **iced**: emit `canvas::Action`s or build a `Canvas` program that consumes the display list.
- **Custom/export**: implement the same trait to write SVG, PDF, or a test recorder.

## Interaction

The layout tree provides the geometry needed for hit testing and caret placement:

- `DocumentLayout::position_at(x, y)` maps a point to the nearest logical `Position`, respecting margins, line boxes and bidi visual order.
- `DocumentLayout::caret_rect(position)` gives the caret rectangle.
- `DocumentLayout::selection_rects(selection)` gives highlight rectangles.
- `Document::offset_of` and `Document::position_at_offset` convert between positions and flat plain-text offsets.

`Editor` bundles document, selection and history, including IME composition
(`Composition`) whose preedit is previewed separately from the document. An
application can keep using it directly or keep its own interaction state; the
document model stays GUI-independent.
