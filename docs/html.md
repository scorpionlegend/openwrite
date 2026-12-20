# HTML support

OpenWrite imports and exports HTML through the `html` module. Neither direction tries to represent arbitrary HTML perfectly; the supported subset is listed here.

## Import

`from_html(html)` sanitizes with `ammonia`, parses with `scraper` (html5ever), and converts the tree into the document model.

### Elements

- Block: `p`, `div`, `section`, `article`, `header`, `footer`, `main`, `aside`, `center`, `address`, `figure`, `figcaption`, `blockquote`, `pre`, `h1`–`h6`, `ul`, `ol`, `li`, `hr`
- Inline: `span`, `strong`, `b`, `em`, `i`, `u`, `ins`, `s`, `strike`, `del`, `mark`, `code`, `small`, `sub`, `sup`, `a`, `img`, `font`, `br`

### Inline CSS

- Text: `color`, `background-color`, `font-family`, `font-size`, `font-weight`, `font-style`, `text-decoration`, `text-decoration-line`
- Paragraph: `text-align`, `margin-top`, `margin-bottom`, `margin`, `line-height`, `padding-left`, `margin-left`, `text-indent`
- Lengths: `pt`, `px`, `in`; font sizes also accept `em`, `rem` and `%`
- Colors: any format accepted by `csscolorparser`

### Attributes

- `a[href]`, `img[src,alt,width,height]`, `font[color,face,size]`, `ol[start]`
- Generic: `style`, `align`, `dir`, `title`

### Other behavior

- `<img>` becomes a media block; inline image positioning is not reproduced.
- `<br>` becomes a newline inside the paragraph.
- Nested lists increase the list level.
- Ordered lists honor `start`.
- Whitespace collapses outside `<pre>`.
- Malformed HTML is handled by the HTML5 parser.
- Input size, document limits and nesting depth are bounded.

## Export

`to_html(document)` emits a complete email-compatible document; `to_html_fragment(document)` emits only the body content.

- Semantic tags plus inline CSS, never stylesheets or scripts
- Escaped text and attribute values
- Paragraph margins, alignment, line spacing and indentation
- Bold, italic, underline, strikethrough, font family/size, color, highlight and hyperlinks
- Grouped ordered/unordered lists
- Images as `<img>`; audio, video and embedded media as links
- Header, footer, background color/image and borders
- Document title and language metadata
- Media dimensions in both CSS points and HTML pixel attributes

## Unsupported

- CSS stylesheets (`<style>`) and external CSS
- JavaScript, event-handler attributes, forms, frames and embedded objects
- Tables and table layout
- SVG, canvas and MathML
- Full CSS cascade, selectors, inheritance or layout (`display`, `position`, `flex`, `grid`, and similar)
- Inline image objects inside a text run
- Reproducing the original HTML byte-for-byte

Unsupported elements are ignored while their text content is kept. Unsupported CSS declarations are ignored.

## Security

- HTML is sanitized against a tag, attribute and URL-scheme allowlist before parsing.
- Hyperlinks and media references are validated by the document model; unsafe schemes such as `javascript:` and `vbscript:` are rejected.
- Export validates the document first and escapes all text and attributes.
- No HTML is ever executed by the engine.
