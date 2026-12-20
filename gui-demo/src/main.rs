//! Optional OpenWrite GUI demo built with egui/eframe.
//!
//! This crate is separate from the engine so the core library stays free of
//! GUI dependencies. Run it with:
//!
//! ```text
//! cd gui-demo
//! cargo run
//! ```
//!
//! Click the editing area, then type. Arrow keys move the caret, Shift extends
//! the selection, Ctrl+B/I/U toggle formatting, Ctrl+Z/Y undo and redo, and the
//! toolbar applies paragraph and character formatting.

use eframe::egui;

use openwrite::{
    Block, CharacterFormat, CharacterFormatChange, ClipboardContent, Color, Document, FontRequest,
    FontStyle, History, KeyboardCommand, LayoutOptions, ListFormat, ListKind, MediaBlock, MediaRef,
    Movement, ParagraphFormatChange, Position, Selection, TextAlignment, TextShaper, to_html,
};

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1100.0, 800.0]),
        ..Default::default()
    };
    eframe::run_native(
        "OpenWrite GUI Demo",
        options,
        Box::new(|cc| Ok(Box::new(DemoApp::new(cc)))),
    )
}

struct DemoApp {
    document: Document,
    selection: Selection,
    history: History,
    typing: CharacterFormat,
    clipboard: Option<ClipboardContent>,
    shaper: TextShaper,
    dragging: Option<Position>,
    editing: bool,
    has_italic_font: bool,
}

impl DemoApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let shaper = TextShaper::with_system_fonts();
        let has_italic_font = install_italic_font(cc, &shaper);

        let mut document = Document::new();
        let mut paragraph = openwrite::Paragraph::new();
        paragraph
            .push_text("Welcome to the OpenWrite GUI demo. ", CharacterFormat::default())
            .unwrap();
        paragraph
            .push_text(
                "Click here and type.",
                CharacterFormat::default().with_bold(true),
            )
            .unwrap();
        document.push_paragraph(paragraph).unwrap();

        Self {
            document,
            selection: Selection::caret(Position::START),
            history: History::new(),
            typing: CharacterFormat::default(),
            clipboard: None,
            shaper,
            dragging: None,
            editing: true,
            has_italic_font,
        }
    }

    fn apply_keyboard(&mut self, command: KeyboardCommand) {
        if let Ok(result) =
            self.history
                .apply_keyboard(&mut self.document, self.selection, command)
        {
            self.selection = result.selection();
            if let Some(clipboard) = result.clipboard() {
                self.clipboard = Some(clipboard.clone());
            }
        }
    }

    fn insert_text(&mut self, text: &str) {
        self.apply_keyboard(KeyboardCommand::InsertText {
            text: text.to_string(),
            format: self.typing.clone(),
        });
    }

    fn undo(&mut self) {
        if let Ok(Some(selection)) = self.history.undo(&mut self.document) {
            self.selection = selection;
        }
    }

    fn redo(&mut self) {
        if let Ok(Some(selection)) = self.history.redo(&mut self.document) {
            self.selection = selection;
        }
    }

    fn toggle_bold(&mut self) {
        self.typing.bold = !self.typing.bold;
        let bold = self.typing.bold;
        self.apply_character(CharacterFormatChange::Bold(bold));
    }

    fn toggle_italic(&mut self) {
        self.typing.italic = !self.typing.italic;
        let italic = self.typing.italic;
        self.apply_character(CharacterFormatChange::Italic(italic));
    }

    fn toggle_underline(&mut self) {
        self.typing.underline = !self.typing.underline;
        let underline = self.typing.underline;
        self.apply_character(CharacterFormatChange::Underline(underline));
    }

    fn apply_character(&mut self, change: CharacterFormatChange) {
        if self.selection.is_collapsed() {
            return;
        }
        let selection = self.selection;
        let _ = self
            .history
            .transact(&mut self.document, selection, |document| {
                document.apply_character_format(selection, change)?;
                Ok(((), selection))
            });
    }

    fn apply_paragraph(&mut self, change: ParagraphFormatChange) {
        let selection = self.selection;
        let _ = self
            .history
            .transact(&mut self.document, selection, |document| {
                document.apply_paragraph_format(selection, change)?;
                Ok(((), selection))
            });
    }

    fn handle_input(&mut self, ui: &egui::Ui) {
        let events = ui.input(|input| input.events.clone());

        for event in events {
            match event {
                egui::Event::Text(text) => self.insert_text(&text),
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    let extend = modifiers.shift;
                    let command = match key {
                        egui::Key::Backspace => Some(KeyboardCommand::Backspace),
                        egui::Key::Delete => Some(KeyboardCommand::Delete),
                        egui::Key::Enter => Some(KeyboardCommand::InsertParagraphBreak),
                        egui::Key::ArrowLeft if modifiers.command => {
                            Some(move_command(Movement::WordLeft, extend))
                        }
                        egui::Key::ArrowLeft => Some(move_command(Movement::CharLeft, extend)),
                        egui::Key::ArrowRight if modifiers.command => {
                            Some(move_command(Movement::WordRight, extend))
                        }
                        egui::Key::ArrowRight => Some(move_command(Movement::CharRight, extend)),
                        egui::Key::ArrowUp => Some(move_command(Movement::ParagraphUp, extend)),
                        egui::Key::ArrowDown => {
                            Some(move_command(Movement::ParagraphDown, extend))
                        }
                        egui::Key::Home if modifiers.command => {
                            Some(move_command(Movement::DocumentStart, extend))
                        }
                        egui::Key::Home => Some(move_command(Movement::ParagraphStart, extend)),
                        egui::Key::End if modifiers.command => {
                            Some(move_command(Movement::DocumentEnd, extend))
                        }
                        egui::Key::End => Some(move_command(Movement::ParagraphEnd, extend)),
                        egui::Key::A if modifiers.command => Some(KeyboardCommand::SelectAll),
                        egui::Key::C if modifiers.command => Some(KeyboardCommand::Copy),
                        egui::Key::X if modifiers.command => Some(KeyboardCommand::Cut),
                        egui::Key::V if modifiers.command => self
                            .clipboard
                            .clone()
                            .map(KeyboardCommand::Paste),
                        egui::Key::Z if modifiers.command && modifiers.shift => {
                            self.redo();
                            None
                        }
                        egui::Key::Z if modifiers.command => {
                            self.undo();
                            None
                        }
                        egui::Key::Y if modifiers.command => {
                            self.redo();
                            None
                        }
                        egui::Key::B if modifiers.command => {
                            self.toggle_bold();
                            None
                        }
                        egui::Key::I if modifiers.command => {
                            self.toggle_italic();
                            None
                        }
                        egui::Key::U if modifiers.command => {
                            self.toggle_underline();
                            None
                        }
                        _ => None,
                    };

                    if let Some(command) = command {
                        self.apply_keyboard(command);
                    }
                }
                _ => {}
            }
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.selectable_label(self.typing.bold, "Bold").clicked() {
                self.toggle_bold();
            }
            if ui.selectable_label(self.typing.italic, "Italic").clicked() {
                self.toggle_italic();
            }
            if ui
                .selectable_label(self.typing.underline, "Underline")
                .clicked()
            {
                self.toggle_underline();
            }
            if ui
                .selectable_label(self.typing.strikethrough, "Strike")
                .clicked()
            {
                self.typing.strikethrough = !self.typing.strikethrough;
                let value = self.typing.strikethrough;
                self.apply_character(CharacterFormatChange::Strikethrough(value));
            }

            ui.separator();
            if ui.button("Left").clicked() {
                self.apply_paragraph(ParagraphFormatChange::Alignment(TextAlignment::Left));
            }
            if ui.button("Center").clicked() {
                self.apply_paragraph(ParagraphFormatChange::Alignment(TextAlignment::Center));
            }
            if ui.button("Right").clicked() {
                self.apply_paragraph(ParagraphFormatChange::Alignment(TextAlignment::Right));
            }
            if ui.button("Justify").clicked() {
                self.apply_paragraph(ParagraphFormatChange::Alignment(TextAlignment::Justify));
            }

            ui.separator();
            if ui.button("Bullet").clicked() {
                self.apply_paragraph(ParagraphFormatChange::List(Some(
                    ListFormat::bulleted(0),
                )));
            }
            if ui.button("Number").clicked() {
                self.apply_paragraph(ParagraphFormatChange::List(Some(
                    ListFormat::numbered(0, 1),
                )));
            }
            if ui.button("No list").clicked() {
                self.apply_paragraph(ParagraphFormatChange::List(None));
            }

            ui.separator();
            if ui.button("Image").clicked() {
                let index =
                    (self.selection.focus().block() + 1).min(self.document.block_count());
                let media = MediaBlock::new(MediaRef::image(
                    "https://example.com/image.png",
                ))
                .with_alternative_text("Example image");
                let selection = self.selection;
                let _ = self.history.transact(
                    &mut self.document,
                    selection,
                    |document| {
                        document.insert_block(index, Block::Media(media))?;
                        Ok(((), selection))
                    },
                );
            }

            ui.separator();
            if ui.button("Undo").clicked() {
                self.undo();
            }
            if ui.button("Redo").clicked() {
                self.redo();
            }

            ui.separator();
            let mut size = self.typing.font_size_pt.unwrap_or(16.0);
            let size_response = ui.add(
                egui::DragValue::new(&mut size)
                    .range(6.0..=96.0)
                    .suffix(" pt"),
            );
            if size_response.gained_focus() {
                self.editing = false;
            }
            if size_response.changed() {
                self.typing.font_size_pt = Some(size);
                self.apply_character(CharacterFormatChange::FontSize(Some(size)));
            }

            if ui.button("HTML").clicked()
                && let Ok(html) = to_html(&self.document)
            {
                println!("{html}");
            }
        });
    }

    fn editor(&mut self, ui: &mut egui::Ui) {
        let width = ui.available_width().max(1.0);

        let options = LayoutOptions::new(width).with_font_size_pt(16.0);
        let layout = match self.document.layout(&self.shaper, &options) {
            Ok(layout) => layout,
            Err(error) => {
                ui.colored_label(egui::Color32::RED, format!("layout error: {error}"));
                return;
            }
        };

        let height = layout.height().max(24.0);
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click_and_drag());

        let pointer_position = response
            .interact_pointer_pos()
            .and_then(|pointer| position_at(&layout, pointer - rect.min));

        if response.clicked() {
            response.request_focus();
            self.editing = true;
            if let Some(position) = pointer_position {
                self.selection = Selection::caret(position);
            }
        }
        if response.drag_started() {
            response.request_focus();
            self.editing = true;
            if let Some(position) = pointer_position {
                self.dragging = Some(position);
                self.selection = Selection::caret(position);
            }
        }
        if response.dragged()
            && let (Some(anchor), Some(position)) = (self.dragging, pointer_position)
        {
            self.selection = Selection::new(anchor, position);
        }
        if response.drag_stopped() {
            self.dragging = None;
        }
        if self.editing {
            self.handle_input(ui);
        }

        self.paint_document(ui, &layout, rect);

        if let Some(caret) = layout.caret_rect(self.selection.focus()) {
            let caret = egui::Rect::from_min_size(
                rect.min + egui::vec2(caret.x, caret.y),
                egui::vec2(caret.width.max(2.0), caret.height),
            );
            ui.scroll_to_rect(caret.expand(12.0), Some(egui::Align::Center));
        }
    }

    fn paint_document(
        &self,
        ui: &egui::Ui,
        layout: &openwrite::DocumentLayout,
        rect: egui::Rect,
    ) {
        let painter = ui.painter();
        let origin = rect.min;
        let mut counters = [0u32; 10];

        for highlight in layout.selection_rects(self.selection) {
            painter.rect_filled(
                egui::Rect::from_min_size(
                    origin + egui::vec2(highlight.x, highlight.y),
                    egui::vec2(highlight.width, highlight.height),
                ),
                egui::CornerRadius::ZERO,
                egui::Color32::from_rgba_unmultiplied(80, 140, 255, 90),
            );
        }

        for block in layout.blocks() {
            if let Some(media) = &block.media {
                counters = [0; 10];
                let media_rect = egui::Rect::from_min_size(
                    origin + egui::vec2(block.rect.x, block.rect.y),
                    egui::vec2(block.rect.width, block.rect.height),
                );
                painter.rect_filled(
                    media_rect,
                    egui::CornerRadius::ZERO,
                    egui::Color32::from_rgb(235, 235, 235),
                );
                painter.text(
                    media_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("[media] {}", media.media().source()),
                    egui::FontId::proportional(14.0),
                    egui::Color32::DARK_GRAY,
                );
                continue;
            }

            let Ok(paragraph) = self.document.paragraph(block.block_index) else {
                continue;
            };
            let text = paragraph.text();

            if let Some(list) = &paragraph.format().list {
                let level = usize::from(list.level).min(9);
                let marker = match list.kind {
                    ListKind::Bulleted => "•".to_string(),
                    ListKind::Numbered => {
                        counters[level] += 1;
                        format!("{}.", counters[level])
                    }
                };
                for counter in counters.iter_mut().skip(level + 1) {
                    *counter = 0;
                }
                if let Some(line) = block.lines.first() {
                    painter.text(
                        origin + egui::vec2(line.rect.x + level as f32 * 18.0, line.baseline),
                        egui::Align2::LEFT_BOTTOM,
                        marker,
                        egui::FontId::proportional(16.0),
                        egui::Color32::GRAY,
                    );
                }
            } else {
                counters = [0; 10];
            }

            for line in &block.lines {
                for run in &line.runs {
                    let Some(slice) = text.get(run.text_range.clone()) else {
                        continue;
                    };
                    if slice.is_empty() || run.glyphs.is_empty() {
                        continue;
                    }

                    let min_x = run
                        .glyphs
                        .iter()
                        .map(|glyph| glyph.x)
                        .fold(f32::INFINITY, f32::min);
                    let max_x = run
                        .glyphs
                        .iter()
                        .map(|glyph| glyph.x + glyph.advance)
                        .fold(f32::NEG_INFINITY, f32::max);
                    let baseline = run.glyphs[0].y;
                    let color = run
                        .format
                        .color
                        .map(to_color32)
                        .unwrap_or(egui::Color32::BLACK);
                    let family = if run.format.italic && self.has_italic_font {
                        egui::FontFamily::Name("italic".into())
                    } else {
                        egui::FontFamily::Proportional
                    };
                    let font = egui::FontId::new(run.size_pt, family);
                    let position = origin + egui::vec2(min_x, baseline);
                    let text_origin = position + egui::vec2(0.0, run.size_pt * 0.2);

                    painter.text(
                        text_origin,
                        egui::Align2::LEFT_BOTTOM,
                        slice,
                        font.clone(),
                        color,
                    );
                    if run.format.bold {
                        painter.text(
                            text_origin + egui::vec2(0.7, 0.0),
                            egui::Align2::LEFT_BOTTOM,
                            slice,
                            font,
                            color,
                        );
                    }
                    if run.format.underline {
                        painter.line_segment(
                            [
                                origin + egui::vec2(min_x, baseline + 2.0),
                                origin + egui::vec2(max_x, baseline + 2.0),
                            ],
                            egui::Stroke::new(1.0_f32, color),
                        );
                    }
                    if run.format.strikethrough {
                        let y = baseline - run.size_pt * 0.3;
                        painter.line_segment(
                            [
                                origin + egui::vec2(min_x, y),
                                origin + egui::vec2(max_x, y),
                            ],
                            egui::Stroke::new(1.0_f32, color),
                        );
                    }
                }
            }
        }

        if let Some(caret) = layout.caret_rect(self.selection.focus()) {
            painter.rect_filled(
                egui::Rect::from_min_size(
                    origin + egui::vec2(caret.x, caret.y),
                    egui::vec2(caret.width.max(1.5), caret.height),
                ),
                egui::CornerRadius::ZERO,
                ui.visuals().text_color(),
            );
        }
    }
}

impl eframe::App for DemoApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.add_space(4.0);
            self.toolbar(ui);
            ui.add_space(4.0);
        });

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            let alignment = self
                .document
                .paragraph(self.selection.focus().block())
                .map(|paragraph| paragraph.format().alignment)
                .unwrap_or(TextAlignment::Left);
            let flags = [
                ("B", self.typing.bold),
                ("I", self.typing.italic),
                ("U", self.typing.underline),
                ("S", self.typing.strikethrough),
            ]
            .iter()
            .filter(|(_, enabled)| *enabled)
            .map(|(name, _)| *name)
            .collect::<Vec<_>>()
            .join("");

            ui.label(format!(
                "caret {}:{}   selection {}:{} - {}:{}   typing [{flags}]   align {alignment:?}",
                self.selection.focus().block(),
                self.selection.focus().offset(),
                self.selection.start().block(),
                self.selection.start().offset(),
                self.selection.end().block(),
                self.selection.end().offset(),
            ));
            ui.label("Click and drag to select · Shift+arrows extend · Ctrl+B/I/U format · Ctrl+Z/Y undo/redo");
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| self.editor(ui));
        });
    }
}

fn move_command(movement: Movement, extend: bool) -> KeyboardCommand {
    if extend {
        KeyboardCommand::Extend(movement)
    } else {
        KeyboardCommand::Move(movement)
    }
}

fn install_italic_font(cc: &eframe::CreationContext<'_>, shaper: &TextShaper) -> bool {
    let Some(face) = shaper
        .fonts()
        .find(&FontRequest::default().with_style(FontStyle::Italic))
    else {
        return false;
    };
    let Some((index, data)) = shaper
        .fonts()
        .with_face_data(face.id, |data, index| (index, data.to_vec()))
    else {
        return false;
    };
    if index != 0 {
        return false;
    }

    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "openwrite-italic".into(),
        std::sync::Arc::new(egui::FontData::from_owned(data)),
    );
    let mut family = fonts
        .families
        .get(&egui::FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    family.insert(0, "openwrite-italic".into());
    fonts
        .families
        .insert(egui::FontFamily::Name("italic".into()), family);
    cc.egui_ctx.set_fonts(fonts);
    true
}

fn to_color32(color: Color) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(color.red, color.green, color.blue, color.alpha)
}

fn position_at(
    layout: &openwrite::DocumentLayout,
    point: egui::Vec2,
) -> Option<Position> {
    for block in layout.blocks() {
        for line in &block.lines {
            if point.y >= line.rect.y && point.y < line.rect.bottom() {
                let mut best = line.text_range.start;
                for run in &line.runs {
                    for glyph in &run.glyphs {
                        if glyph.x <= point.x {
                            best = glyph.cluster;
                        } else {
                            break;
                        }
                    }
                }
                return Some(Position::new(block.block_index, best));
            }
        }
    }
    None
}
