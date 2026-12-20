# Security model

OpenWrite is a document engine, not a sandbox. This page describes what the
library validates, what it deliberately does not do, and where applications
must add their own controls.

## Trust boundaries

The engine treats these inputs as untrusted data:

- Document JSON (`from_json`, `from_json_with_limits`)
- Template JSON (`DocumentTemplate::from_json`)
- HTML (`from_html`, `from_html_with_limits`)
- Media references and hyperlink targets stored in documents
- Text, formatting values and dimensions in a deserialized document

The engine does not fetch URLs, open files, decode media, run scripts or start
processes. Applications resolve media and links, so they own the network,
filesystem and process boundaries.

## Guarantees

- The `openwrite` crate is `#![forbid(unsafe_code)]`.
- Documents and templates are pure data. Scripts, event handlers, executable
  objects and embedded code are not representable in the document format.
- JSON input is size-checked before parsing, version-checked, then validated.
- HTML is sanitized against a tag/attribute/URL allowlist before parsing, and
  the conversion only accepts known elements and attributes.
- Hyperlinks allow `http`, `https`, `mailto`, `tel` and `#fragment`.
- Media references allow relative paths, `http`, `https`, `cid`, and media-only
  `data:` URIs. Other schemes are rejected.
- Text offsets are UTF-8 character boundaries.
- Formatting values (font size, spacing, indentation, aspect ratio, media
  dimensions) must be finite and in range.
- Document, template and HTML structures are bounded by configurable limits.

## Default limits

`Limits` (see `src/document/limits.rs`) bounds:

| Field | Default |
| --- | --- |
| Blocks | 100,000 |
| Runs per paragraph | 100,000 |
| Total text | 64 MiB |
| Metadata field | 64 KiB |
| Serialized input/output | 256 MiB |

Additional bounds:

- HTML import nesting depth: 256
- Animation frames: 10,000
- Media source: 4,096 bytes; MIME type: 255 bytes
- Alternative text: 4,096 bytes
- Hyperlink, font family, template name: bounded strings

Applications handling untrusted input should pass tighter `Limits` where
appropriate.

## Known limitations

- **No sandbox for resolved media.** A backend that loads `http`, `file` or
  `data:` resources must apply its own policy.
- **Background image references** are opaque strings validated for length and
  control characters, not by the media scheme rules.
- **No signature or integrity checking.** Documents are not signed or
  authenticated.
- **No resource accounting for layout cost.** Large documents can be expensive
  to shape and lay out; limits bound size, not time.
- **History stores document snapshots.** A bounded number of large snapshots
  can use significant memory.
- **Forward compatibility.** Unknown JSON fields are ignored, so a newer
  document loaded by older code may silently lose data; unsupported format
  versions are rejected.
- **Dependencies are trusted.** Every dependency is a Rust crate, but
  `cargo audit` / supply-chain review is an application or release-process
  responsibility.
- **The GUI demo is not hardened.** It is a local demonstration, not a
  security boundary.
- **Bidirectional and complex-script rendering** is implemented through
  established crates, but visual correctness is not a security guarantee.

## Reporting

Please report suspected vulnerabilities privately through GitHub's security
advisory feature for this repository rather than in a public issue.
