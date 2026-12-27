//! Text in a fading group. glyphon applies an area's opacity neither to spans with a
//! color of their own nor to color glyphs (emoji), so such text is given to it with the
//! spans' colors faded and without the emoji, which are drawn as images.

use std::collections::HashMap;
use std::ops::RangeInclusive;

use glyphon::{AttrsList, Buffer, CacheKey, Color, FontSystem, SwashCache, SwashContent};

use crate::images::{GpuImage, ImageStore};

const COLOR_TABLES: [[u8; 4]; 3] = [*b"COLR", *b"sbix", *b"CBDT"];

/// The metadata of glyphs [`depth`] puts outside the clip volume.
const HIDDEN: usize = 1;

/// The depth glyphon draws a glyph with this metadata at.
pub(crate) fn depth(metadata: usize) -> f32 {
    if metadata == HIDDEN { 2.0 } else { 0.0 }
}

pub(crate) struct FadedText {
    /// The lines that show, placed as in the whole text.
    pub buffer: Buffer,
    pub emoji: Vec<PlacedEmoji>,
}

pub(crate) struct PlacedEmoji {
    pub key: CacheKey,
    /// Physical pixels.
    pub rect: [f32; 4],
}

struct Emoji {
    /// `None` for a glyph without colors.
    image: Option<EmojiImage>,
    used: bool,
}

struct EmojiImage {
    gpu: GpuImage,
    left: i32,
    top: i32,
}

/// Where a text is drawn, in physical pixels.
#[derive(Clone, Copy)]
pub(crate) struct Placement {
    pub left: f32,
    pub top: f32,
    pub scale: f32,
    /// The first and last pixel row that shows.
    pub rows: (i32, i32),
}

/// The images of color glyphs, kept from one frame to the next while they are drawn.
#[derive(Default)]
pub(crate) struct EmojiStore {
    emoji: HashMap<CacheKey, Emoji>,
}

pub(crate) struct Upload<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub layout: &'a wgpu::BindGroupLayout,
    pub images: &'a ImageStore,
}

impl EmojiStore {
    pub fn begin_frame(&mut self) {
        self.emoji.values_mut().for_each(|e| e.used = false);
    }

    pub fn end_frame(&mut self) {
        self.emoji.retain(|_, e| e.used);
    }

    /// # Panics
    /// If `key` is not of a [`PlacedEmoji`] of the current frame.
    pub fn bind_group(&self, key: &CacheKey) -> &wgpu::BindGroup {
        let image = self.emoji[key].image.as_ref();
        &image.expect("a placed emoji has an image").gpu.bind_group
    }

    fn image(
        &mut self,
        key: CacheKey,
        upload: &Upload<'_>,
        fonts: &mut FontSystem,
        swash: &mut SwashCache,
    ) -> Option<&EmojiImage> {
        let emoji = self.emoji.entry(key).or_insert_with(|| {
            let max = upload.device.limits().max_texture_dimension_2d;
            let image = swash
                .get_image_uncached(fonts, key)
                .filter(|image| image.content == SwashContent::Color)
                .filter(|image| (1..=max).contains(&image.placement.width))
                .filter(|image| (1..=max).contains(&image.placement.height))
                .map(|image| EmojiImage {
                    gpu: upload.images.upload(
                        upload.device,
                        upload.queue,
                        upload.layout,
                        image.placement.width,
                        image.placement.height,
                        &image.data,
                    ),
                    left: image.placement.left,
                    top: image.placement.top,
                });
            Emoji { image, used: true }
        });
        emoji.used = true;
        emoji.image.as_ref()
    }

    /// `buffer` as glyphon draws it at `opacity`. `None` when it draws the text itself
    /// right.
    pub fn fade(
        &mut self,
        buffer: &Buffer,
        opacity: f32,
        at: Placement,
        upload: &Upload<'_>,
        fonts: &mut FontSystem,
        swash: &mut SwashCache,
    ) -> Option<FadedText> {
        if opacity >= 1.0 {
            return None;
        }
        let mut emoji = Vec::new();
        let mut hidden = Vec::new();
        let mut shown: Option<(RangeInclusive<usize>, f32)> = None;
        let mut line = (usize::MAX, 0.0);
        let mut font = None;
        for run in buffer.layout_runs() {
            if run.line_i != line.0 {
                line = (run.line_i, run.line_top);
            }
            let top = at.top + run.line_top * at.scale;
            if top > at.rows.1 as f32 + 1.0 {
                break;
            }
            if top + run.line_height * at.scale < at.rows.0 as f32 - 1.0 {
                continue;
            }
            shown = Some(match shown {
                Some((lines, top)) => (*lines.start()..=run.line_i, top),
                None => (run.line_i..=run.line_i, line.1),
            });
            for glyph in run.glyphs {
                let id = (glyph.font_id, glyph.font_weight);
                let in_color = match font {
                    Some((last, in_color)) if last == id => in_color,
                    _ => {
                        let in_color = has_color_glyphs(fonts, id);
                        font = Some((id, in_color));
                        in_color
                    }
                };
                if !in_color {
                    continue;
                }
                let glyph_at = glyph.physical((at.left, at.top), at.scale);
                let Some(image) = self.image(glyph_at.cache_key, upload, fonts, swash) else {
                    continue;
                };
                let baseline = (run.line_y * at.scale).round() as i32 + glyph_at.y;
                emoji.push(PlacedEmoji {
                    key: glyph_at.cache_key,
                    rect: [
                        (glyph_at.x + image.left) as f32,
                        (baseline - image.top) as f32,
                        image.gpu.width as f32,
                        image.gpu.height as f32,
                    ],
                });
                hidden.push((run.line_i, glyph.start..glyph.end));
            }
        }
        let (lines, top) = shown?;
        let first = *lines.start();
        let source = &buffer.lines[lines];
        let colored = (source.iter())
            .flat_map(|line| line.attrs_list().spans_iter())
            .any(|(_, attrs)| attrs.color_opt.is_some());
        if !colored && hidden.is_empty() {
            return None;
        }

        let mut faded = Buffer::new_empty(buffer.metrics());
        let (width, height) = buffer.size();
        faded.set_size(width, height);
        faded.set_wrap(buffer.wrap());
        faded.set_ellipsize(buffer.ellipsize());
        faded.set_hinting(buffer.hinting());
        faded.set_monospace_width(buffer.monospace_width());
        faded.set_tab_width(buffer.tab_width());
        faded.lines = source.to_vec();
        for (i, line) in faded.lines.iter_mut().enumerate() {
            let mut attrs_list = AttrsList::new(&line.attrs_list().defaults());
            for (range, attrs) in line.attrs_list().spans_iter() {
                let mut attrs = attrs.as_attrs();
                attrs.color_opt = attrs.color_opt.map(|color| {
                    let [r, g, b, a] = color.as_rgba();
                    Color::rgba(r, g, b, (f32::from(a) * opacity).round() as u8)
                });
                attrs_list.add_span(range.clone(), &attrs);
            }
            for (_, range) in hidden.iter().filter(|(line, _)| *line == first + i) {
                let attrs = line.attrs_list().get_span(range.start).metadata(HIDDEN);
                attrs_list.add_span(range.clone(), &attrs);
            }
            line.set_attrs_list(attrs_list);
        }
        faded.shape_until_scroll(fonts, false);
        let mut scroll = faded.scroll();
        scroll.vertical = -top;
        faded.set_scroll(scroll);
        Some(FadedText {
            buffer: faded,
            emoji,
        })
    }
}

fn has_color_glyphs(
    fonts: &mut FontSystem,
    (id, weight): (glyphon::fontdb::ID, glyphon::Weight),
) -> bool {
    fonts.get_font(id, weight).is_some_and(|font| {
        let font = font.as_swash();
        COLOR_TABLES
            .iter()
            .any(|tag| font.table(u32::from_be_bytes(*tag)).is_some())
    })
}
