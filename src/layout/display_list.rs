//! GUI-independent display lists.
//!
//! A [`DisplayList`] is an ordered set of painting commands produced from a
//! [`DocumentLayout`]. Rendering backends (Slint, other GUI frameworks or
//! custom interfaces) translate commands into their own drawing APIs; the
//! engine stays free of GUI dependencies.

use std::ops::Range;

use crate::document::{BackgroundPosition, BackgroundRepeat, BackgroundSize, BorderStyle};
use crate::formatting::Color;
use crate::layout::{BlockBox, DocumentLayout, Rect};
use crate::media::{Animation, MediaRef};
use crate::typography::FontFaceId;

/// An ordered list of painting commands.
///
/// Text commands may carry the source text of the run they draw, aligned with
/// [`DisplayList::commands`]. Use [`DisplayList::iter_with_source`] to walk
/// commands and text together.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DisplayList {
    commands: Vec<DisplayCommand>,
    sources: Vec<Option<String>>,
    width: f32,
    height: f32,
}

impl DisplayList {
    pub(crate) fn new(
        commands: Vec<DisplayCommand>,
        sources: Vec<Option<String>>,
        width: f32,
        height: f32,
    ) -> Self {
        Self {
            commands,
            sources,
            width,
            height,
        }
    }

    /// Painting commands in back-to-front order.
    #[must_use]
    pub fn commands(&self) -> &[DisplayCommand] {
        &self.commands
    }

    /// Source text of the text command at `index`, if it has any.
    ///
    /// Non-text commands and text runs whose source is unknown return `None`.
    #[must_use]
    pub fn source_text(&self, index: usize) -> Option<&str> {
        self.sources.get(index).and_then(Option::as_deref)
    }

    /// Iterates commands together with their source text.
    ///
    /// The second item is `Some` for text commands whose source run is known,
    /// and `None` for other commands.
    pub fn iter_with_source(
        &self,
    ) -> impl ExactSizeIterator<Item = (&DisplayCommand, Option<&str>)> {
        self.commands
            .iter()
            .zip(self.sources.iter().map(Option::as_deref))
    }

    /// Width of the painted area in points.
    #[must_use]
    pub fn width(&self) -> f32 {
        self.width
    }

    /// Height of the painted area in points.
    #[must_use]
    pub fn height(&self) -> f32 {
        self.height
    }

    /// Whether there are no commands.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }
}

/// A single painting command.
///
/// The enum is non-exhaustive so more commands (images, selection highlights,
/// caret markers) can be added without breaking backends.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum DisplayCommand {
    /// Fill a rectangle with a solid color.
    FillRect {
        /// Rectangle to fill.
        rect: Rect,
        /// Fill color.
        color: Color,
    },
    /// Stroke a decorative border inside a rectangle.
    DrawBorder {
        /// Outer rectangle.
        rect: Rect,
        /// Line width in points.
        width: f32,
        /// Line color.
        color: Color,
        /// Line style.
        style: BorderStyle,
    },
    /// Draw a background image reference.
    DrawBackgroundImage {
        /// Area to cover.
        rect: Rect,
        /// Opaque image resource reference.
        source: String,
        /// Repeat mode.
        repeat: BackgroundRepeat,
        /// Sizing mode.
        size: BackgroundSize,
        /// Anchor point.
        position: BackgroundPosition,
    },
    /// Draw a media item.
    DrawMedia {
        /// Area occupied by the media.
        rect: Rect,
        /// Media reference for the renderer to resolve.
        media: MediaRef,
        /// Animation metadata for animated media.
        animation: Option<Animation>,
        /// Alternative text for accessibility.
        alternative_text: Option<String>,
    },
    /// Draw a positioned text run.
    DrawText(DisplayText),
    /// Restrict subsequent drawing to a rectangle.
    PushClip {
        /// Clip rectangle.
        rect: Rect,
    },
    /// Restore the previous clip.
    PopClip,
}

/// A positioned text run ready for a backend to draw.
#[derive(Debug, Clone, PartialEq)]
pub struct DisplayText {
    /// Font containing the glyphs.
    pub font: FontFaceId,
    /// Font size in points.
    pub size_pt: f32,
    /// Text color.
    pub color: Color,
    /// Whether to draw an underline.
    pub underline: bool,
    /// Whether to draw a strikethrough.
    pub strikethrough: bool,
    /// Hyperlink target, if the run is linked.
    pub hyperlink: Option<String>,
    /// Source text range.
    pub text_range: Range<usize>,
    /// Glyphs in visual order.
    pub glyphs: Vec<DisplayGlyph>,
}

/// A glyph inside a display-list text run.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DisplayGlyph {
    /// Glyph identifier in the run's font.
    pub glyph_id: u32,
    /// Source byte offset of the glyph's cluster.
    pub cluster: usize,
    /// Absolute horizontal position.
    pub x: f32,
    /// Absolute baseline position.
    pub y: f32,
    /// Horizontal advance in points.
    pub advance: f32,
}

impl DocumentLayout {
    /// Builds a display list from this layout.
    ///
    /// The background is painted first, then the border, then clipped text
    /// runs from the header, body and footer.
    #[must_use]
    pub fn display_list(&self) -> DisplayList {
        let page = Rect::new(0.0, 0.0, self.width(), self.height());
        let mut commands = Vec::new();
        let mut sources = Vec::new();

        if let Some(color) = self.background().color {
            commands.push(DisplayCommand::FillRect { rect: page, color });
            sources.push(None);
        }
        if let Some(source) = &self.background().image {
            commands.push(DisplayCommand::DrawBackgroundImage {
                rect: page,
                source: source.clone(),
                repeat: self.background().repeat,
                size: self.background().size,
                position: self.background().position,
            });
            sources.push(None);
        }
        if let Some(border) = self.border() {
            commands.push(DisplayCommand::DrawBorder {
                rect: page,
                width: border.width_pt,
                color: border.color,
                style: border.style,
            });
            sources.push(None);
        }

        let content = match self.border() {
            Some(border) => {
                let inset = border.inset_pt();
                Rect::new(
                    inset,
                    inset,
                    (self.width() - inset * 2.0).max(0.0),
                    (self.height() - inset * 2.0).max(0.0),
                )
            }
            None => page,
        };
        commands.push(DisplayCommand::PushClip { rect: content });
        sources.push(None);

        for (blocks, texts) in [
            (self.header(), self.header_text()),
            (self.blocks(), self.body_text()),
            (self.footer(), self.footer_text()),
        ] {
            for block in blocks {
                push_block(&mut commands, &mut sources, block, texts);
            }
        }

        commands.push(DisplayCommand::PopClip);
        sources.push(None);
        DisplayList::new(commands, sources, self.width(), self.height())
    }
}

fn push_block(
    commands: &mut Vec<DisplayCommand>,
    sources: &mut Vec<Option<String>>,
    block: &BlockBox,
    texts: &[String],
) {
    if let Some(block_media) = &block.media {
        commands.push(DisplayCommand::DrawMedia {
            rect: block.rect,
            media: block_media.media().clone(),
            animation: block_media.animation().cloned(),
            alternative_text: block_media.alternative_text().map(str::to_string),
        });
        sources.push(None);
        return;
    }

    let text = texts.get(block.block_index).map_or("", String::as_str);
    for line in &block.lines {
        for run in &line.runs {
            if run.glyphs.is_empty() {
                continue;
            }
            let source = text
                .get(run.text_range.clone())
                .filter(|slice| !slice.is_empty())
                .map(str::to_string);
            commands.push(DisplayCommand::DrawText(DisplayText {
                font: run.font,
                size_pt: run.size_pt,
                color: run.format.color.unwrap_or(Color::BLACK),
                underline: run.format.underline,
                strikethrough: run.format.strikethrough,
                hyperlink: run.format.hyperlink.clone(),
                text_range: run.text_range.clone(),
                glyphs: run
                    .glyphs
                    .iter()
                    .map(|glyph| DisplayGlyph {
                        glyph_id: glyph.glyph_id,
                        cluster: glyph.cluster,
                        x: glyph.x,
                        y: glyph.y,
                        advance: glyph.advance,
                    })
                    .collect(),
            }));
            sources.push(source);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Border, CharacterFormat, Color, Document, FontManager, LayoutOptions, MediaBlock, MediaRef,
        Paragraph, TextShaper,
    };

    fn paragraph(text: &str) -> Paragraph {
        let mut paragraph = Paragraph::new();
        paragraph
            .push_text(text, CharacterFormat::default())
            .unwrap();
        paragraph
    }

    #[test]
    fn empty_layout_still_has_page_clip() {
        let layout = DocumentLayout::default();
        let list = layout.display_list();

        assert_eq!(list.commands().len(), 2);
        assert!(matches!(
            list.commands()[0],
            DisplayCommand::PushClip { .. }
        ));
        assert_eq!(list.commands()[1], DisplayCommand::PopClip);
    }

    #[test]
    fn background_border_and_image_are_emitted_in_order() {
        let shaper = TextShaper::new(FontManager::new());
        let mut document = Document::new();
        document.push_paragraph(paragraph("text")).unwrap();
        document.background_mut().color = Some(Color::rgb(1, 2, 3));
        document.background_mut().image = Some("paper.png".into());
        document
            .set_border(Some(Border::new(2.0).with_padding_pt(4.0)))
            .unwrap();

        let layout = document
            .layout(&shaper, &LayoutOptions::new(200.0))
            .unwrap();
        let list = layout.display_list();

        assert!(matches!(
            list.commands()[0],
            DisplayCommand::FillRect { .. }
        ));
        assert!(matches!(
            list.commands()[1],
            DisplayCommand::DrawBackgroundImage { .. }
        ));
        assert!(matches!(
            list.commands()[2],
            DisplayCommand::DrawBorder { .. }
        ));
        assert!(matches!(
            list.commands()[3],
            DisplayCommand::PushClip { .. }
        ));
        assert_eq!(list.commands().last(), Some(&DisplayCommand::PopClip));
    }

    #[test]
    fn clip_is_inset_by_border_and_padding() {
        let shaper = TextShaper::new(FontManager::new());
        let mut document = Document::new();
        document.push_paragraph(paragraph("text")).unwrap();
        document
            .set_border(Some(Border::new(2.0).with_padding_pt(4.0)))
            .unwrap();

        let layout = document
            .layout(&shaper, &LayoutOptions::new(200.0))
            .unwrap();
        let list = layout.display_list();

        let clip = list
            .commands()
            .iter()
            .find_map(|command| match command {
                DisplayCommand::PushClip { rect } => Some(*rect),
                _ => None,
            })
            .unwrap();
        assert_eq!(clip.x, 6.0);
        assert_eq!(clip.y, 6.0);
        assert_eq!(clip.width, 188.0);
    }

    #[test]
    fn text_runs_become_text_commands() {
        let shaper = TextShaper::with_system_fonts();
        if shaper.fonts().is_empty() {
            return;
        }

        let mut document = Document::new();
        let mut formatted = Paragraph::new();
        formatted
            .push_text(
                "link",
                CharacterFormat::default()
                    .with_underline(true)
                    .with_strikethrough(true)
                    .with_color(Color::rgb(10, 20, 30))
                    .with_hyperlink("https://example.com"),
            )
            .unwrap();
        document.push_paragraph(formatted).unwrap();

        let layout = document
            .layout(&shaper, &LayoutOptions::new(300.0))
            .unwrap();
        let list = layout.display_list();

        let text = list
            .commands()
            .iter()
            .find_map(|command| match command {
                DisplayCommand::DrawText(text) => Some(text),
                _ => None,
            })
            .expect("text command");

        assert_eq!(text.color, Color::rgb(10, 20, 30));
        assert!(text.underline);
        assert!(text.strikethrough);
        assert_eq!(text.hyperlink.as_deref(), Some("https://example.com"));
        assert!(text.size_pt > 0.0);
        assert!(!text.glyphs.is_empty());

        let (_, source) = list
            .iter_with_source()
            .find(|(command, _)| matches!(command, DisplayCommand::DrawText(_)))
            .expect("text command");
        assert_eq!(source, Some("link"));
        assert_eq!(list.source_text(0), None);
    }

    #[test]
    fn media_blocks_become_draw_media_commands() {
        let shaper = TextShaper::new(FontManager::new());
        let mut document = Document::new();
        document
            .push_media(
                MediaBlock::new(MediaRef::image("logo.png"))
                    .with_width_pt(50.0)
                    .with_height_pt(20.0),
            )
            .unwrap();

        let layout = document
            .layout(&shaper, &LayoutOptions::new(200.0))
            .unwrap();
        let list = layout.display_list();

        let (rect, media) = list
            .commands()
            .iter()
            .find_map(|command| match command {
                DisplayCommand::DrawMedia { rect, media, .. } => Some((*rect, media)),
                _ => None,
            })
            .expect("media command");

        assert_eq!(rect.width, 50.0);
        assert_eq!(rect.height, 20.0);
        assert_eq!(media.source(), "logo.png");
    }
}
