//! Criterion benchmarks for core engine operations.
//!
//! Run with `cargo bench`.

use std::hint::black_box;

use criterion::{BatchSize, Criterion, criterion_group, criterion_main};

use openwrite::{
    CharacterFormat, Document, FontRequest, LayoutOptions, Paragraph, Position, Selection,
    TextShaper, from_html, from_json, to_html, to_json,
};

fn sample_document() -> Document {
    let mut document = Document::new();
    for index in 0..20 {
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text(&format!("Paragraph {index}: "), CharacterFormat::default())
            .unwrap();
        paragraph
            .push_text(
                "the quick brown fox jumps over the lazy dog. ",
                CharacterFormat::default().with_bold(true),
            )
            .unwrap();
        paragraph
            .push_text(
                "Sphinx of black quartz, judge my vow.",
                CharacterFormat::default().with_italic(true),
            )
            .unwrap();
        document.push_paragraph(paragraph).unwrap();
    }
    document
}

fn bench_shaping(criterion: &mut Criterion) {
    let shaper = TextShaper::with_system_fonts();
    if shaper.fonts().is_empty() {
        return;
    }

    let text = "The quick brown fox jumps over the lazy dog. ".repeat(10);
    let request = FontRequest::default();
    criterion.bench_function("shape 450 chars", |bencher| {
        bencher.iter(|| shaper.shape(black_box(&text), black_box(&request)))
    });
}

fn bench_line_breaking(criterion: &mut Criterion) {
    let shaper = TextShaper::with_system_fonts();
    if shaper.fonts().is_empty() {
        return;
    }

    let text = "The quick brown fox jumps over the lazy dog. ".repeat(20);
    criterion.bench_function("break 900 chars at 400pt", |bencher| {
        bencher.iter(|| {
            shaper
                .break_lines(black_box(&text), &FontRequest::default(), 12.0, 400.0)
                .unwrap()
        })
    });
}

fn bench_layout(criterion: &mut Criterion) {
    let shaper = TextShaper::with_system_fonts();
    if shaper.fonts().is_empty() {
        return;
    }

    let document = sample_document();
    criterion.bench_function("layout 20 paragraphs", |bencher| {
        bencher.iter(|| {
            document
                .layout(black_box(&shaper), &LayoutOptions::new(600.0))
                .unwrap()
        })
    });
}

fn bench_editing(criterion: &mut Criterion) {
    let document = sample_document();
    criterion.bench_function("delete across paragraphs", |bencher| {
        bencher.iter_batched(
            || document.clone(),
            |mut document| {
                let end = Position::new(5, 10).clamp_to(&document);
                document.delete_range(Position::new(2, 5), end).unwrap();
                document
            },
            BatchSize::SmallInput,
        )
    });

    let selection = Selection::new(Position::new(2, 5), Position::new(5, 10));
    criterion.bench_function("copy multi-paragraph selection", |bencher| {
        bencher.iter(|| document.copy_selection(black_box(selection)).unwrap())
    });
}

fn bench_html(criterion: &mut Criterion) {
    let document = sample_document();
    let html = to_html(&document).unwrap();

    criterion.bench_function("html export 20 paragraphs", |bencher| {
        bencher.iter(|| to_html(black_box(&document)).unwrap())
    });
    criterion.bench_function("html import 20 paragraphs", |bencher| {
        bencher.iter(|| from_html(black_box(&html)).unwrap())
    });
}

fn bench_json(criterion: &mut Criterion) {
    let document = sample_document();
    let json = to_json(&document).unwrap();

    criterion.bench_function("json export 20 paragraphs", |bencher| {
        bencher.iter(|| to_json(black_box(&document)).unwrap())
    });
    criterion.bench_function("json import 20 paragraphs", |bencher| {
        bencher.iter(|| from_json(black_box(&json)).unwrap())
    });
}

criterion_group!(
    benches,
    bench_shaping,
    bench_line_breaking,
    bench_layout,
    bench_editing,
    bench_html,
    bench_json
);
criterion_main!(benches);
