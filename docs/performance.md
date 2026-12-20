# Performance

Benchmarks use [Criterion](https://crates.io/crates/criterion) and live in
`benches/engine.rs`.

```text
cargo bench
cargo bench --bench engine -- --sample-size 10 --measurement-time 1
```

## What is measured

- Shaping a 450-character Latin paragraph
- Line breaking 900 characters at a 400pt width
- Laying out a 20-paragraph document at 600pt
- Deleting a multi-paragraph range
- Copying a multi-paragraph selection
- HTML import and export of a 20-paragraph document
- JSON import and export of a 20-paragraph document

## Optimizations

Three hotspots were found and fixed during the Phase 9 review:

1. **Line-break width queries.** Glyph advances are now indexed by source
   cluster with prefix sums, so each candidate width is a pair of binary
   searches instead of a scan over every glyph.

2. **Script-run fragmentation.** Spaces and punctuation are `Common` script and
   were starting a new shaping run after every word. Neutral clusters now join
   the surrounding run. This also avoids re-opening font data per run.
   Shaping 450 characters went from ~192 ms to ~2.2 ms.

3. **Font metrics per glyph.** Layout looked up ascent/descent for every glyph,
   re-opening the font each time. Metrics are now cached per font face for the
   paragraph. Layout of 20 paragraphs went from ~737 ms to ~60 ms.

## Representative results

Windows desktop, release build, Criterion with a small sample size:

| Benchmark | Time |
| --- | --- |
| Shape 450 chars | ~2.2 ms |
| Break 900 chars at 400pt | ~2.5 ms |
| Layout 20 paragraphs | ~60 ms |
| Delete across paragraphs | ~8.7 µs |
| Copy multi-paragraph selection | ~5.8 µs |
| HTML export 20 paragraphs | ~98 µs |
| HTML import 20 paragraphs | ~562 µs |
| JSON export 20 paragraphs | ~16.7 µs |
| JSON import 20 paragraphs | ~51.7 µs |

These numbers are machine-dependent and are a regression baseline, not a
guarantee.

## Known remaining costs

- Selection geometry and line glyph-range mapping still scan glyphs per line.
- HTML import is dominated by html5ever and the sanitizer.
- Layout cost grows with document size; history stores document snapshots.
