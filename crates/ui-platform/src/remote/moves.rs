//! Content that moved up or down between two pictures: a scrolled list changes almost
//! every tile, and yet all but a strip of it was there before.

use std::collections::HashMap;
use std::ops::Range;

use noa_gpui_render_wgpu::{ImageRect, RgbaImage};

use super::codec::{TILE, bytes};

/// A picture is compared in cells of this width and one pixel's height.
const CELL: u32 = TILE;
/// How many columns of cells are asked how far the content moved.
const ASKED: usize = 12;
/// Only one of so many rows is looked at where that says enough.
const STEP: usize = 4;
/// How many cells must say the same, and how many must be won by moving: about as much as
/// finding the move costs.
const VOTES: usize = 8;
const WORTH: i32 = 8 * TILE as i32;

/// The pixels of `to` were `up` pixels further down in the picture before (or further up,
/// if negative).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Move {
    pub to: ImageRect,
    pub up: i32,
}

impl Move {
    /// The rows the pixels come from, if they and `to` are inside a picture of `size` and
    /// not the same.
    fn from(&self, size: (u32, u32)) -> Option<Range<u32>> {
        let to = self.to;
        let inside = |start: u32, len: u32, end: u32| {
            len > 0 && start.checked_add(len).is_some_and(|reach| reach <= end)
        };
        let from = to.y.checked_add_signed(self.up)?;
        let fits = inside(to.x, to.width, size.0)
            && inside(to.y, to.height, size.1)
            && inside(from, to.height, size.1);
        (fits && self.up != 0).then(|| from..from + to.height)
    }

    /// Move the pixels within `picture`. Returns `false` and does nothing if the move
    /// reaches outside it.
    pub fn apply(&self, picture: &mut RgbaImage) -> bool {
        let Some(from) = self.from((picture.width, picture.height)) else {
            return false;
        };
        let to = self.to;
        let width = picture.width;
        let mut row = |n: u32| {
            let source = bytes(width, to.x, from.start + n, to.width);
            let start = bytes(width, to.x, to.y + n, to.width).start;
            picture.pixels.copy_within(source, start);
        };
        // Rows are read before they are written over.
        if self.up > 0 {
            (0..to.height).for_each(&mut row);
        } else {
            (0..to.height).rev().for_each(&mut row);
        }
        true
    }
}

/// What moved up or down from `old` to `new`, two pictures of the same size, if that
/// explains a good part of what changed in `tiles` (those that differ). It is only a guess
/// at what is worth moving: the tiles that differ afterwards are sent as well.
pub fn find(old: &RgbaImage, new: &RgbaImage, tiles: &[ImageRect]) -> Option<Move> {
    let size = (new.width, new.height);
    let left = tiles.iter().map(|t| t.x).min()? / CELL;
    let right = (tiles.iter().map(|t| t.x + t.width).max()?).div_ceil(CELL);
    let top = tiles.iter().map(|t| t.y).min()?;
    let bottom = tiles.iter().map(|t| t.y + t.height).max()?;
    let changed: u64 = (tiles.iter())
        .map(|t| u64::from(t.width.div_ceil(CELL)) * u64::from(t.height))
        .sum();
    if changed < WORTH as u64 {
        return None;
    }

    let columns = (right - left) as usize;
    let rows = (bottom - top) as usize;
    let asked: Vec<u32> = (left..right).step_by(columns.div_ceil(ASKED)).collect();
    let up = distance(old, new, &asked, top..bottom)?;

    // What a move wins in `columns` of a row: cells that changed would be right, those
    // that did not might be wrong, and the others stay as they are.
    let won = |row: usize, over: Range<usize>, wins: &mut dyn FnMut(usize, i32)| {
        let y = top + row as u32;
        let source = (y.checked_add_signed(up)).filter(|source| (top..bottom).contains(source));
        for at in over {
            let column = left + at as u32;
            let is = cell(new, column, y);
            let matches = source.is_some_and(|source| cell(old, column, source) == is);
            let stays = cell(old, column, y) == is;
            wins(
                at,
                i32::from(matches && !stays) - i32::from(!matches && stays),
            );
        }
    };
    let won_in = |row: usize, over: &Range<usize>| {
        let mut sum = 0;
        won(row, over.clone(), &mut |_, win| sum += win);
        sum
    };

    // Some of the rows say roughly where, ...
    let all = 0..columns;
    let some = rows.div_ceil(STEP);
    let (down, _) = best_run(some, |row| won_in(row * STEP, &all));
    let mut by_column = vec![0; columns];
    for row in down {
        won(row * STEP, all.clone(), &mut |at, win| by_column[at] += win);
    }
    let (across, _) = best_run(columns, |column| by_column[column]);
    let (down, worth) = best_run(some, |row| won_in(row * STEP, &across));
    if worth * (STEP as i32) < WORTH {
        return None;
    }
    // ... and those around both ends exactly where: a row left out costs all its tiles.
    let around = |row: usize| row.saturating_sub(STEP)..(row + STEP).min(rows);
    let (start, end) = (around(down.start * STEP), around(down.end * STEP));
    let starts = start.start + best_end(start.len(), |n| won_in(start.end - 1 - n, &across)).0;
    let first = start.start + start.end - starts;
    let last = end.start + best_end(end.len(), |n| won_in(end.start + n, &across)).0;
    // The rows that come from outside what was compared.
    let first = (first as i32).max(-up);
    let last = (last as i32).min(rows as i32 - up);
    if first >= last {
        return None;
    }
    let x = (left + across.start as u32) * CELL;
    let to = ImageRect::new(
        x,
        top + first as u32,
        ((left + across.end as u32) * CELL).min(size.0) - x,
        (last - first) as u32,
    );
    Some(Move { to, up })
}

/// The pixels of the cell in `column` of row `y`.
fn cell(picture: &RgbaImage, column: u32, y: u32) -> &[u8] {
    let x = column * CELL;
    &picture.pixels[bytes(picture.width, x, y, CELL.min(picture.width - x))]
}

/// A number for a cell, which another cell hardly ever has.
fn number(pixels: &[u8]) -> u64 {
    let mut number = 0xcbf2_9ce4_8422_2325_u64;
    let (eights, rest) = pixels.as_chunks::<8>();
    for &eight in eights {
        number = (number ^ u64::from_le_bytes(eight)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        number ^= number >> 32;
    }
    for &byte in rest {
        number = (number ^ u64::from(byte)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        number ^= number >> 32;
    }
    number
}

/// How far up most of the cells in `columns` moved that are there once before and once
/// after.
fn distance(old: &RgbaImage, new: &RgbaImage, columns: &[u32], rows: Range<u32>) -> Option<i32> {
    let mut votes: HashMap<i32, usize> = HashMap::new();
    let mut once: HashMap<u64, Option<u32>> = HashMap::new();
    for &column in columns {
        once.clear();
        for y in rows.clone() {
            (once.entry(number(cell(old, column, y))))
                .and_modify(|place| *place = None)
                .or_insert(Some(y));
        }
        for y in rows.clone().step_by(STEP) {
            // A second time it says nothing any more: lines look alike.
            if let Some(place) = once.get_mut(&number(cell(new, column, y)))
                && let Some(before) = place.take()
                && before != y
            {
                *votes.entry(before as i32 - y as i32).or_default() += 1;
            }
        }
    }
    // The shorter way of two that are as good, so that the answer is always the same.
    (votes.into_iter())
        .max_by_key(|&(up, votes)| (votes, -up.abs(), up))
        .filter(|&(_, votes)| votes >= VOTES)
        .map(|(up, _)| up)
}

/// How many of the first of `0..count` have the largest sum of `value`, and that sum.
fn best_end(count: usize, value: impl Fn(usize) -> i32) -> (usize, i32) {
    let (mut best, mut sum) = ((0, 0), 0);
    for at in 0..count {
        sum += value(at);
        if sum > best.1 {
            best = (at + 1, sum);
        }
    }
    best
}

/// The run of `0..count` with the largest sum of `value`, and that sum.
fn best_run(count: usize, value: impl Fn(usize) -> i32) -> (Range<usize>, i32) {
    let (mut best, mut most) = (0..0, 0);
    let (mut start, mut sum) = (0, 0);
    for at in 0..count {
        if sum <= 0 {
            (start, sum) = (at, 0);
        }
        sum += value(at);
        if sum > most {
            (best, most) = (start..at + 1, sum);
        }
    }
    (best, most)
}

#[cfg(test)]
mod tests {
    use super::super::codec::{changed_tiles, tile_rect};
    use super::*;

    /// A window of `width` by `height`: a header, a side bar and lines of a list scrolled
    /// by `offset`, with a scroll bar over them.
    fn window(width: u32, height: u32, offset: u32) -> RgbaImage {
        let mut pixels = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let pixel = if y < 30 || x < 100 {
                    [40, (x / 7 * 5) as u8, (y / 3) as u8, 255]
                } else if x > width - 9 && (offset..offset + 90).contains(&y) {
                    [90, 90, 90, 255]
                } else {
                    let line = (y + offset) / 24;
                    let ink = (x * 31 + line * 977).is_multiple_of(5) && (y + offset) % 24 > 12;
                    let shade = ((y + offset) % 24 * 3) as u8;
                    if ink {
                        [shade, 0, line as u8, 255]
                    } else {
                        [255; 4]
                    }
                };
                pixels.extend(pixel);
            }
        }
        RgbaImage {
            width,
            height,
            pixels,
        }
    }

    fn differing(old: &RgbaImage, new: &RgbaImage) -> Vec<ImageRect> {
        (changed_tiles(old, new).into_iter())
            .map(|tile| tile_rect((new.width, new.height), tile).unwrap())
            .collect()
    }

    #[test]
    fn a_scrolled_list_is_found_and_little_else_has_to_be_sent() {
        for (from, to) in [(0, 48), (48, 0), (100, 117), (10, 400)] {
            let (mut old, new) = (window(900, 700, from), window(900, 700, to));
            let tiles = differing(&old, &new);
            let found = find(&old, &new, &tiles).expect("the list moved");
            assert_eq!(found.up, to as i32 - from as i32);
            let came_in = from.saturating_sub(to);
            assert!(found.to.y <= 64 + came_in && found.to.x <= 128, "{found:?}");
            assert!(found.apply(&mut old));
            let left = differing(&old, &new).len();
            // The strip that came in, the scroll bar at the right, the list's edges.
            let strip = (to.abs_diff(from)).div_ceil(64) as usize + 1;
            assert!(
                left < 14 * strip + 2 * 11 + 14,
                "{left} tiles of {}",
                tiles.len()
            );
            assert!(left < tiles.len() * 3 / 4);
        }
    }

    #[test]
    fn what_did_not_move_is_left_alone() {
        let old = window(900, 700, 0);
        let mut other = old.clone();
        for (n, byte) in other.pixels.iter_mut().enumerate() {
            *byte = byte.wrapping_add(((n * 2_654_435_761) >> 7) as u8);
        }
        assert_eq!(find(&old, &other, &differing(&old, &other)), None);
        let mut typed = old.clone();
        typed.pixels[900 * 4 * 300 + 2000] ^= 0xff;
        assert_eq!(find(&old, &typed, &differing(&old, &typed)), None);
        assert_eq!(find(&old, &old, &[]), None);
    }

    #[test]
    fn a_move_outside_the_picture_does_nothing() {
        let picture = window(200, 100, 0);
        let places = [
            (ImageRect::new(0, 0, 200, 50), 51),
            (ImageRect::new(0, 50, 200, 50), -51),
            (ImageRect::new(0, 60, 200, 41), -1),
            (ImageRect::new(1, 0, 200, 50), 1),
            (ImageRect::new(0, 0, 0, 50), 1),
            (ImageRect::new(0, 0, 200, 50), 0),
            (ImageRect::new(u32::MAX, u32::MAX, 2, 2), i32::MAX),
            (ImageRect::new(0, 0, u32::MAX, u32::MAX), i32::MIN),
        ];
        for (to, up) in places {
            let mut moved = picture.clone();
            assert!(!Move { to, up }.apply(&mut moved), "{to:?} {up}");
            assert!(moved == picture);
        }
    }

    #[test]
    fn rows_that_overlap_move_whole_in_both_directions() {
        let picture = window(200, 100, 0);
        for (y, up) in [(0, 10), (10, -10)] {
            let mut moved = picture.clone();
            let to = ImageRect::new(20, y, 50, 90);
            assert!(Move { to, up }.apply(&mut moved));
            for row in 0..90 {
                let from = (y + row).checked_add_signed(up).unwrap();
                assert_eq!(moved.pixel(20, y + row), picture.pixel(20, from));
                assert_eq!(moved.pixel(69, y + row), picture.pixel(69, from));
                assert_eq!(moved.pixel(70, y + row), picture.pixel(70, y + row));
            }
        }
    }
}
