//! The areas that changed between two pictures, lossless, in the manner of QOI.
//!
//! A picture is cut into tiles of [`TILE`] pixels a side, and the tiles that differ from
//! the last picture are written in reading order. The pixels of a tile are written row by
//! row, each as one of:
//!
//! ```text
//! 00iiiiii                     the pixel at i in the table of pixels seen
//! 01rrggbb                     the pixel before, r, g and b each -2..1 away
//! 10gggggg rrrrbbbb            the pixel before, g -32..31 away, r and b -8..7 from that
//! 110nnnnn [more]              the pixel before, n + 1 times
//! 111nnnnn [more]  n < 30      the pixels in the row above, n + 1 of them
//! 11111110 r g b               a pixel of the same alpha as the one before
//! 11111111 r g b a             any pixel
//! ```
//!
//! The largest n of a repetition says that more follow (seven bits a byte, lowest first).
//! The table and the pixel before go on from tile to tile, and the row above a tile is
//! the picture's: tiles come in reading order, so the other side holds it already.

use noa_gpui_render_wgpu::{ImageRect, RgbaImage};

/// Physical pixels along a tile's side.
pub const TILE: u32 = 64;
const SIDE: usize = TILE as usize;

const DIFF: u8 = 0x40;
const LUMA: u8 = 0x80;
const RUN: u8 = 0xc0;
const ABOVE: u8 = 0xe0;
const RGB: u8 = 0xfe;
const RGBA: u8 = 0xff;
/// The largest n of a run of the pixel before, and of the pixels above.
const RUN_MORE: usize = 31;
const ABOVE_MORE: usize = 29;

type Pixel = [u8; 4];

/// What cannot be a tile [`Coder::encode`] wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BadTile;

/// What both sides know from the pixels before.
#[derive(Clone)]
pub struct Coder {
    seen: [Pixel; 64],
    before: Pixel,
    /// A tile's pixels after the row above it, in rows of the tile's width.
    rows: Vec<Pixel>,
}

impl Coder {
    pub fn new() -> Self {
        Self {
            seen: [[0; 4]; 64],
            before: [0, 0, 0, 255],
            rows: Vec::with_capacity(SIDE * (SIDE + 1)),
        }
    }

    /// Append the pixels of `tile` in `picture` to `out`.
    pub fn encode(&mut self, picture: &RgbaImage, tile: ImageRect, out: &mut Vec<u8>) {
        let width = tile.width as usize;
        self.rows.clear();
        self.take_row_above(picture, tile);
        for y in tile.y..tile.y + tile.height {
            let row = &picture.pixels[bytes(picture.width, tile.x, y, tile.width)];
            self.rows.extend_from_slice(row.as_chunks().0);
        }
        let rows = &self.rows[..];
        let mut at = width;
        while at < rows.len() {
            let pixel = rows[at];
            let runs = rows[at..].iter().take_while(|&&p| p == self.before).count();
            let above = (rows[at..].iter().zip(&rows[at - width..]))
                .take_while(|(p, above)| p == above)
                .count();
            if runs > 0 && runs >= above {
                repeat(RUN, RUN_MORE, runs, out);
                at += runs;
                continue;
            }
            // One pixel costs a byte either way, and the table remembers it.
            if above > 1 {
                repeat(ABOVE, ABOVE_MORE, above, out);
                at += above;
                self.before = rows[at - 1];
                continue;
            }
            let slot = slot(pixel);
            if self.seen[slot] == pixel {
                out.push(slot as u8);
            } else {
                self.seen[slot] = pixel;
                write_pixel(self.before, pixel, out);
            }
            self.before = pixel;
            at += 1;
        }
    }

    /// Read a tile off the front of `input` into `picture`.
    pub fn decode(
        &mut self,
        input: &mut &[u8],
        picture: &mut RgbaImage,
        tile: ImageRect,
    ) -> Result<(), BadTile> {
        let width = tile.width as usize;
        self.rows.clear();
        self.take_row_above(picture, tile);
        let end = width * (tile.height as usize + 1);
        while self.rows.len() < end {
            let left = end - self.rows.len();
            let tag = take(input)?;
            let pixel = match tag {
                RGB => {
                    let [r, g, b] = [take(input)?, take(input)?, take(input)?];
                    [r, g, b, self.before[3]]
                }
                RGBA => [take(input)?, take(input)?, take(input)?, take(input)?],
                ABOVE.. => {
                    let count = repeated(usize::from(tag - ABOVE), ABOVE_MORE, left, input)?;
                    for _ in 0..count {
                        self.rows.push(self.rows[self.rows.len() - width]);
                    }
                    self.before = self.rows[self.rows.len() - 1];
                    continue;
                }
                RUN.. => {
                    let count = repeated(usize::from(tag - RUN), RUN_MORE, left, input)?;
                    self.rows.resize(self.rows.len() + count, self.before);
                    continue;
                }
                LUMA.. => {
                    let g = (tag & 0x3f).wrapping_sub(32);
                    let rb = take(input)?;
                    let [r0, g0, b0, a] = self.before;
                    [
                        r0.wrapping_add(g).wrapping_add(rb >> 4).wrapping_sub(8),
                        g0.wrapping_add(g),
                        b0.wrapping_add(g).wrapping_add(rb & 15).wrapping_sub(8),
                        a,
                    ]
                }
                DIFF.. => {
                    let [r, g, b, a] = self.before;
                    let by = |shift: u8| (tag >> shift & 3).wrapping_sub(2);
                    [
                        r.wrapping_add(by(4)),
                        g.wrapping_add(by(2)),
                        b.wrapping_add(by(0)),
                        a,
                    ]
                }
                slot => self.seen[usize::from(slot)],
            };
            self.seen[slot(pixel)] = pixel;
            self.before = pixel;
            self.rows.push(pixel);
        }
        for (y, row) in (tile.y..).zip(self.rows[width..].chunks_exact(width)) {
            picture.pixels[bytes(picture.width, tile.x, y, tile.width)]
                .copy_from_slice(row.as_flattened());
        }
        Ok(())
    }

    fn take_row_above(&mut self, picture: &RgbaImage, tile: ImageRect) {
        if tile.y == 0 {
            self.rows.resize(tile.width as usize, [0; 4]);
        } else {
            let row = &picture.pixels[bytes(picture.width, tile.x, tile.y - 1, tile.width)];
            self.rows.extend_from_slice(row.as_chunks().0);
        }
    }
}

fn slot([r, g, b, a]: Pixel) -> usize {
    let sum = usize::from(r) * 3 + usize::from(g) * 5 + usize::from(b) * 7 + usize::from(a) * 11;
    sum % 64
}

fn write_pixel(before: Pixel, pixel: Pixel, out: &mut Vec<u8>) {
    let [r, g, b, a] = pixel;
    if a != before[3] {
        out.extend([RGBA, r, g, b, a]);
        return;
    }
    let [dr, dg, db] = [0, 1, 2].map(|i| pixel[i].wrapping_sub(before[i]));
    let small = [dr, dg, db].map(|d| d.wrapping_add(2));
    if small.iter().all(|&d| d < 4) {
        out.push(DIFF | small[0] << 4 | small[1] << 2 | small[2]);
        return;
    }
    let green = dg.wrapping_add(32);
    let [red, blue] = [dr, db].map(|d| d.wrapping_sub(dg).wrapping_add(8));
    if green < 64 && red < 16 && blue < 16 {
        out.extend([LUMA | green, red << 4 | blue]);
    } else {
        out.extend([RGB, r, g, b]);
    }
}

fn repeat(tag: u8, more: usize, count: usize, out: &mut Vec<u8>) {
    let n = count - 1;
    out.push(tag | n.min(more) as u8);
    if n >= more {
        let mut rest = n - more;
        while rest >= 0x80 {
            out.push(rest as u8 | 0x80);
            rest >>= 7;
        }
        out.push(rest as u8);
    }
}

/// How many pixels a repetition stands for: at most `left`.
fn repeated(n: usize, more: usize, left: usize, input: &mut &[u8]) -> Result<usize, BadTile> {
    let mut count = n + 1;
    if n == more {
        // A tile has fewer than 2^14 pixels.
        let low = take(input)?;
        count += usize::from(low & 0x7f);
        if low & 0x80 != 0 {
            count += usize::from(take(input)?) << 7;
        }
    }
    (count <= left).then_some(count).ok_or(BadTile)
}

fn take(input: &mut &[u8]) -> Result<u8, BadTile> {
    let (&first, rest) = input.split_first().ok_or(BadTile)?;
    *input = rest;
    Ok(first)
}

/// Where `len` pixels from `x`, `y` are in a picture `width` pixels wide.
pub fn bytes(width: u32, x: u32, y: u32, len: u32) -> std::ops::Range<usize> {
    let start = (y as usize * width as usize + x as usize) * 4;
    start..start + len as usize * 4
}

/// How many tiles a picture has, across and down.
pub fn tiles(width: u32, height: u32) -> (u32, u32) {
    (width.div_ceil(TILE), height.div_ceil(TILE))
}

/// Tile `index` of a picture, counted in reading order; those at the right and bottom
/// edge may be smaller.
pub fn tile_rect((width, height): (u32, u32), index: u32) -> Option<ImageRect> {
    let (across, down) = tiles(width, height);
    if across == 0 || index / across >= down {
        return None;
    }
    let (x, y) = (index % across * TILE, index / across * TILE);
    Some(ImageRect {
        x,
        y,
        width: TILE.min(width - x),
        height: TILE.min(height - y),
    })
}

/// The tiles in which `new` differs from `old`, a picture of the same size.
pub fn changed_tiles(old: &RgbaImage, new: &RgbaImage) -> Vec<u32> {
    let (across, _) = tiles(new.width, new.height);
    let row_bytes = new.width as usize * 4;
    let mut found = Vec::new();
    if row_bytes == 0 {
        return found;
    }
    let bands = |image: &'_ RgbaImage| -> std::ops::Range<usize> {
        0..image.pixels.len().div_ceil(row_bytes * SIDE)
    };
    for band in bands(new) {
        let from = band * row_bytes * SIDE;
        let to = (from + row_bytes * SIDE).min(new.pixels.len());
        let (old, new) = (&old.pixels[from..to], &new.pixels[from..to]);
        if old == new {
            continue;
        }
        let mut differs = vec![false; across as usize];
        for (old, new) in old.chunks_exact(row_bytes).zip(new.chunks_exact(row_bytes)) {
            if old == new {
                continue;
            }
            let cells = old.chunks(SIDE * 4).zip(new.chunks(SIDE * 4));
            for (differs, (old, new)) in differs.iter_mut().zip(cells) {
                *differs = *differs || old != new;
            }
        }
        let first = band as u32 * across;
        found.extend((first..).zip(differs).filter_map(|(i, d)| d.then_some(i)));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reproducible sequence of numbers.
    pub struct Random(pub u64);

    impl Random {
        pub fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
    }

    fn picture(width: u32, height: u32, mut pixel: impl FnMut(u32, u32) -> Pixel) -> RgbaImage {
        let mut pixels = Vec::new();
        for y in 0..height {
            for x in 0..width {
                pixels.extend(pixel(x, y));
            }
        }
        RgbaImage {
            width,
            height,
            pixels,
        }
    }

    /// Pictures that use every way to write a pixel.
    fn pictures(width: u32, height: u32) -> Vec<RgbaImage> {
        let mut random = Random(0x2545_f491_4f6c_dd1d);
        vec![
            picture(width, height, |_, _| [30, 30, 32, 255]),
            picture(width, height, |x, y| [x as u8, y as u8, (x + y) as u8, 255]),
            picture(width, height, |x, y| {
                [(x * 9) as u8, (x * 9 + y) as u8, 7, 255]
            }),
            picture(width, height, |x, _| [(x * 37) as u8, 0, 255, 200]),
            picture(width, height, |x, y| {
                if x / 3 % 5 == 0 || y % 17 == 0 {
                    [255, 255, 255, 255]
                } else {
                    [0, 0, 0, 0]
                }
            }),
            picture(width, height, |_, _| (random.next() as u32).to_be_bytes()),
            picture(width, height, |_, _| {
                [[250, 1, 2, 255], [3, 2, 1, 255], [0, 0, 0, 9]][random.next() as usize % 3]
            }),
        ]
    }

    fn sent(old: &RgbaImage, new: &RgbaImage) -> (Vec<u32>, Vec<u8>) {
        let tiles = changed_tiles(old, new);
        let (mut coder, mut out) = (Coder::new(), Vec::new());
        for &index in &tiles {
            let tile = tile_rect((new.width, new.height), index).unwrap();
            coder.encode(new, tile, &mut out);
        }
        (tiles, out)
    }

    #[test]
    fn the_changed_tiles_make_the_old_picture_into_the_new_one() {
        for (width, height) in [(1, 1), (64, 64), (65, 130), (200, 63)] {
            let pictures = pictures(width, height);
            for old in &pictures {
                for new in &pictures {
                    let (tiles, out) = sent(old, new);
                    let mut shown = old.clone();
                    let (mut coder, mut input) = (Coder::new(), &out[..]);
                    for index in tiles {
                        let tile = tile_rect((width, height), index).unwrap();
                        coder.decode(&mut input, &mut shown, tile).unwrap();
                    }
                    assert!(input.is_empty());
                    assert!(shown == *new, "{width}x{height}");
                }
            }
        }
    }

    #[test]
    fn only_tiles_that_differ_are_found_also_at_the_edges() {
        let old = picture(130, 70, |_, _| [9; 4]);
        assert!(changed_tiles(&old, &old).is_empty());
        for (at, tile) in [((0, 0), 0), ((129, 0), 2), ((64, 69), 4), ((129, 69), 5)] {
            let mut new = old.clone();
            new.pixels[bytes(130, at.0, at.1, 1)][2] = 8;
            assert_eq!(changed_tiles(&old, &new), [tile], "{at:?}");
        }
        assert_eq!(tile_rect((130, 70), 5), Some(ImageRect::new(128, 64, 2, 6)));
        assert_eq!(tile_rect((130, 70), 6), None);
        assert_eq!(tile_rect((0, 0), 0), None);
    }

    #[test]
    fn plain_areas_cost_a_few_bytes_a_tile() {
        let blank = picture(640, 640, |_, _| [0; 4]);
        let plain = picture(640, 640, |_, _| [245, 245, 247, 255]);
        let (tiles, out) = sent(&blank, &plain);
        assert_eq!(tiles.len(), 100);
        assert!(out.len() <= 100 * 4 + 4, "{} bytes", out.len());
        // Columns, as the edges of panes and the stems of letters are, cost little too.
        let columns = picture(640, 640, |x, _| [(x % 7 * 30) as u8, 9, 9, 255]);
        let (_, out) = sent(&blank, &columns);
        assert!(out.len() < 100 * 80, "{} bytes", out.len());
    }

    #[test]
    fn any_bytes_are_read_or_refused_without_a_panic() {
        let mut random = Random(88_172_645_463_325_252);
        let tile = ImageRect::new(0, 0, 64, 64);
        for round in 0..4000 {
            let bytes: Vec<u8> = (0..round % 300).map(|_| random.next() as u8).collect();
            let mut shown = picture(64, 64, |_, _| [0; 4]);
            let _ = Coder::new().decode(&mut &bytes[..], &mut shown, tile);
        }
        // A repetition past the end of the tile.
        let mut shown = picture(64, 64, |_, _| [0; 4]);
        for tag in [RUN | RUN_MORE as u8, ABOVE | ABOVE_MORE as u8] {
            let long = [tag, 0xff, 0xff];
            let read = Coder::new().decode(&mut &long[..], &mut shown, tile);
            assert_eq!(read, Err(BadTile));
        }
    }
}
