//! What the two sides of a remote display say to each other: a kind byte, the length of
//! the payload (u32, big endian) and the payload, whose numbers are big endian too.
//!
//! The first message of each side is its [`greeting`]; the framing and the greeting stay
//! the same in every version, so that two versions can at least say that they do not
//! match. Nothing that arrives is trusted: lengths are checked before anything is
//! allocated, and what does not fit ends the connection with a reason.

use std::fmt;
use std::io::{self, Read};

use noa_gpui_core::recording::{Step, parse_step_line, step_line};
use noa_gpui_core::{Appearance, Cursor, Event, ImeContext};
use noa_gpui_render_wgpu::{ImageRect, RgbaImage, Viewport};
use noa_gpui_scene::{Point, Rect};
use noa_gpui_text::Cluster;

use crate::files::{FileTransfer, FileTransferResult, OpenedFile};
use crate::screen::{AlertLevel, AlertRequest, AlertResult};

use super::codec::{self, Coder};
use super::moves::{self, Move};
use super::squeeze;

pub const VERSION: u32 = 1;
const MAGIC: &[u8] = b"noa-gpui display";

/// The most bytes of a file or of a clipboard's text.
pub const CONTENT_LIMIT: usize = 64 << 20;
/// The most bytes of any other message.
const SMALL_LIMIT: usize = 1 << 20;
/// What goes with the contents of files: names, titles, lengths.
const AROUND_CONTENT: usize = 1 << 20;
/// The most physical pixels along a side of a picture.
pub const SIDE_LIMIT: u32 = 16_384;
/// The most physical pixels of a picture (an 8K screen has 33 million). Read back from
/// the GPU they still fit the largest buffer every backend has.
pub const AREA_LIMIT: u64 = 48 << 20;
/// The most bytes a pixel is coded as.
const PIXEL_LIMIT: usize = 5;
const SCALES: std::ops::RangeInclusive<f32> = 0.25..=16.0;

const GREETING: u8 = 0;

/// Why a connection cannot go on.
#[derive(Debug)]
pub enum Broken {
    /// The line ended, or never was there.
    Line(io::Error),
    /// The other side sent something that it should not have.
    Peer(String),
}

impl fmt::Display for Broken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Broken::Line(e) => write!(f, "{e}"),
            Broken::Peer(reason) => write!(f, "{reason}"),
        }
    }
}

fn bad<T>(reason: impl Into<String>) -> Result<T, Broken> {
    Err(Broken::Peer(reason.into()))
}

/// How the viewer shows the app, sent at first and whenever it changes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub viewport: Viewport,
    pub appearance: Appearance,
    /// Seconds and logical pixels between the presses of a double click.
    pub multi_click: (f64, f32),
}

#[derive(Debug, Clone, PartialEq)]
pub enum FromViewer {
    View(View),
    /// Input at the viewer's time.
    Input(Step),
    /// Picture `n` arrived: the next one may come.
    Taken(u32),
    /// The answer to the clipboard question of this number.
    Clipboard(u32, Option<String>),
    File(FileTransferResult),
    Alert(AlertResult),
}

/// What the viewer needs besides the picture to answer as the screen would.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pointing {
    pub cursor: Cursor,
    pub text_input_area: Option<Rect>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FromHost {
    /// A picture as [`write_picture`] wrote it: read into the last one by
    /// [`read_picture`].
    Picture(Vec<u8>),
    Pointing(Pointing),
    Ime(Option<ImeContext>),
    WriteClipboard(String),
    ReadClipboard(u32),
    File(FileTransfer),
    Alert(AlertRequest),
    Title(String),
    Ended(Ended),
}

/// Why the host ends the connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    /// The app ended.
    Closed,
    /// A newer viewer took its place.
    Replaced,
    Refused(String),
}

// ---- writing -----------------------------------------------------------------------

/// A message being written.
struct Writer(Vec<u8>);

impl Writer {
    fn new(kind: u8) -> Self {
        Self(vec![kind, 0, 0, 0, 0])
    }

    fn done(mut self) -> Vec<u8> {
        let len = u32::try_from(self.0.len() - 5).expect("a message within its limit");
        self.0[1..5].copy_from_slice(&len.to_be_bytes());
        self.0
    }

    fn u8(&mut self, v: u8) -> &mut Self {
        self.0.push(v);
        self
    }

    fn u32(&mut self, v: u32) -> &mut Self {
        self.0.extend(v.to_be_bytes());
        self
    }

    fn f32(&mut self, v: f32) -> &mut Self {
        self.0.extend(v.to_be_bytes());
        self
    }

    fn f64(&mut self, v: f64) -> &mut Self {
        self.0.extend(v.to_be_bytes());
        self
    }

    fn bytes(&mut self, v: &[u8]) -> &mut Self {
        self.u32(v.len() as u32);
        self.0.extend_from_slice(v);
        self
    }

    fn text(&mut self, v: &str) -> &mut Self {
        self.bytes(v.as_bytes())
    }

    fn option<T>(&mut self, v: Option<T>, write: impl FnOnce(&mut Self, T)) -> &mut Self {
        self.u8(u8::from(v.is_some()));
        if let Some(v) = v {
            write(self, v);
        }
        self
    }

    fn rect(&mut self, r: Rect) -> &mut Self {
        self.f32(r.x).f32(r.y).f32(r.width).f32(r.height)
    }

    fn range(&mut self, r: &std::ops::Range<usize>) -> &mut Self {
        self.u32(r.start as u32).u32(r.end as u32)
    }

    fn viewport(&mut self, v: Viewport) -> &mut Self {
        self.u32(v.width).u32(v.height).f32(v.scale_factor)
    }

    fn filters(&mut self, filters: &[(String, Vec<String>)]) -> &mut Self {
        self.u32(filters.len() as u32);
        for (name, extensions) in filters {
            self.text(name).u32(extensions.len() as u32);
            for extension in extensions {
                self.text(extension);
            }
        }
        self
    }
}

/// The first message of either side.
pub fn greeting(version: u32) -> Vec<u8> {
    let mut w = Writer::new(GREETING);
    w.0.extend_from_slice(MAGIC);
    w.u32(version);
    w.done()
}

mod viewer_kind {
    pub const VIEW: u8 = 1;
    pub const INPUT: u8 = 2;
    pub const TAKEN: u8 = 3;
    pub const CLIPBOARD: u8 = 4;
    pub const FILE: u8 = 5;
    pub const ALERT: u8 = 6;
}

/// Messages of the viewer that are only right as the answer to one of the host's.
pub const CLIPBOARD_ANSWER: u8 = viewer_kind::CLIPBOARD;
pub const FILE_ANSWER: u8 = viewer_kind::FILE;

impl FromViewer {
    /// `None` for an event that is not input.
    pub fn write(&self) -> Option<Vec<u8>> {
        use viewer_kind::*;
        let mut w;
        match self {
            FromViewer::View(view) => {
                w = Writer::new(VIEW);
                w.viewport(view.viewport)
                    .u8(u8::from(view.appearance == Appearance::Dark))
                    .f64(view.multi_click.0)
                    .f32(view.multi_click.1);
            }
            FromViewer::Input(step) => {
                w = Writer::new(INPUT);
                w.0.extend_from_slice(step_line(step)?.as_bytes());
            }
            FromViewer::Taken(number) => {
                w = Writer::new(TAKEN);
                w.u32(*number);
            }
            FromViewer::Clipboard(question, text) => {
                w = Writer::new(CLIPBOARD);
                w.u32(*question).option(text.as_ref(), |w, text| {
                    w.text(text);
                });
            }
            FromViewer::File(result) => {
                w = Writer::new(FILE);
                match result {
                    FileTransferResult::Cancelled => w.u8(0),
                    FileTransferResult::Failed(reason) => w.u8(1).text(reason),
                    // Where a file is on the viewer says nothing on the host.
                    FileTransferResult::Saved { name, .. } => w.u8(2).text(name),
                    FileTransferResult::Opened(files) => {
                        w.u8(3).u32(files.len() as u32);
                        for file in files {
                            w.text(&file.name).bytes(&file.contents);
                        }
                        &mut w
                    }
                };
            }
            FromViewer::Alert(result) => {
                w = Writer::new(ALERT);
                w.u8(u8::from(*result == AlertResult::Confirmed));
            }
        }
        Some(w.done())
    }
}

mod host_kind {
    pub const PICTURE: u8 = 1;
    pub const POINTING: u8 = 2;
    pub const IME: u8 = 3;
    pub const WRITE_CLIPBOARD: u8 = 4;
    pub const READ_CLIPBOARD: u8 = 5;
    pub const FILE: u8 = 6;
    pub const ALERT: u8 = 7;
    pub const TITLE: u8 = 8;
    pub const ENDED: u8 = 9;
}

const CURSORS: [Cursor; 14] = [
    Cursor::Default,
    Cursor::Pointer,
    Cursor::Text,
    Cursor::Crosshair,
    Cursor::Move,
    Cursor::Grab,
    Cursor::Grabbing,
    Cursor::NotAllowed,
    Cursor::EwResize,
    Cursor::NsResize,
    Cursor::NwseResize,
    Cursor::NeswResize,
    Cursor::ColResize,
    Cursor::RowResize,
];

const LEVELS: [AlertLevel; 3] = [AlertLevel::Info, AlertLevel::Warning, AlertLevel::Error];

fn index_of<T: PartialEq>(all: &[T], one: &T) -> u8 {
    all.iter().position(|v| v == one).unwrap_or(0) as u8
}

impl FromHost {
    pub fn write(&self) -> Vec<u8> {
        use host_kind::*;
        let mut w;
        match self {
            FromHost::Picture(payload) => {
                w = Writer::new(PICTURE);
                w.0.extend_from_slice(payload);
            }
            FromHost::Pointing(pointing) => {
                w = Writer::new(POINTING);
                w.u8(index_of(&CURSORS, &pointing.cursor)).option(
                    pointing.text_input_area,
                    |w, r| {
                        w.rect(r);
                    },
                );
            }
            FromHost::Ime(context) => {
                w = Writer::new(IME);
                w.option(context.as_ref(), |w, c| {
                    w.text(&c.text)
                        .u32(c.base as u32)
                        .range(&c.selection)
                        .option(c.composition.as_ref(), |w, r| {
                            w.range(r);
                        })
                        .rect(c.caret)
                        .u32(c.clusters.len() as u32);
                    for cluster in &c.clusters {
                        w.range(&cluster.bytes)
                            .rect(cluster.rect)
                            .u8(u8::from(cluster.rtl));
                    }
                });
            }
            FromHost::WriteClipboard(text) => {
                w = Writer::new(WRITE_CLIPBOARD);
                w.text(text);
            }
            FromHost::ReadClipboard(question) => {
                w = Writer::new(READ_CLIPBOARD);
                w.u32(*question);
            }
            FromHost::File(transfer) => {
                w = Writer::new(FILE);
                match transfer {
                    FileTransfer::Open {
                        title,
                        filters,
                        multiple,
                    } => w.u8(0).text(title).filters(filters).u8(u8::from(*multiple)),
                    FileTransfer::Save {
                        title,
                        file_name,
                        filters,
                        contents,
                    } => w
                        .u8(1)
                        .text(title)
                        .text(file_name)
                        .filters(filters)
                        .bytes(contents),
                };
            }
            FromHost::Alert(alert) => {
                w = Writer::new(ALERT);
                w.u8(index_of(&LEVELS, &alert.level))
                    .text(&alert.title)
                    .text(&alert.message)
                    .text(&alert.confirm)
                    .text(&alert.cancel);
            }
            FromHost::Title(title) => {
                w = Writer::new(TITLE);
                w.text(title);
            }
            FromHost::Ended(why) => {
                w = Writer::new(ENDED);
                match why {
                    Ended::Closed => w.u8(0),
                    Ended::Replaced => w.u8(1),
                    Ended::Refused(reason) => w.u8(2).text(reason),
                };
            }
        }
        w.done()
    }
}

/// Picture `number` as a message: what makes `last`, if the viewer holds one of this
/// size, into `picture`. `None` if nothing does. `last` is of no use afterwards: what
/// moved is moved in it.
pub fn write_picture(
    number: u32,
    mut last: Option<&mut RgbaImage>,
    picture: &RgbaImage,
    scale: f32,
) -> Option<Vec<u8>> {
    let size = (picture.width, picture.height);
    last = last.filter(|last| (last.width, last.height) == size);
    let whole = last.is_none();
    let mut moved = None;
    let tiles = match last {
        Some(last) => {
            let tiles = codec::changed_tiles(last, picture);
            if tiles.is_empty() {
                return None;
            }
            let places: Vec<ImageRect> = (tiles.iter())
                .map(|&tile| codec::tile_rect(size, tile).expect("a tile of the picture"))
                .collect();
            moved = moves::find(last, picture, &places).filter(|moved| moved.apply(last));
            match moved {
                Some(_) => codec::changed_tiles(last, picture),
                None => tiles,
            }
        }
        None => {
            let (across, down) = codec::tiles(size.0, size.1);
            (0..across * down).collect()
        }
    };
    let mut w = Writer::new(host_kind::PICTURE);
    w.u32(number)
        .viewport(Viewport {
            width: size.0,
            height: size.1,
            scale_factor: scale,
        })
        .u8(u8::from(whole))
        .option(moved, |w, Move { to, up }| {
            w.u32(to.x).u32(to.y).u32(to.width).u32(to.height);
            w.0.extend(up.to_be_bytes());
        })
        .u32(tiles.len() as u32);
    for &tile in &tiles {
        w.u32(tile);
    }
    let (mut coder, mut coded) = (Coder::new(), Vec::new());
    for tile in tiles {
        let tile = codec::tile_rect(size, tile).expect("a tile of the picture");
        coder.encode(picture, tile, &mut coded);
    }
    w.u32(coded.len() as u32);
    let head = w.0.len();
    squeeze::squeeze(&coded, &mut w.0);
    // As many bytes as there were stand for themselves.
    if w.0.len() - head >= coded.len() {
        w.0.truncate(head);
        w.0.extend(coded);
    }
    Some(w.done())
}

/// What [`read_picture`] did to the picture it was given.
#[derive(Debug, Clone, PartialEq)]
pub struct Painted {
    pub number: u32,
    pub scale: f32,
    /// The parts that changed, or `None` for a whole new picture.
    pub parts: Option<Vec<ImageRect>>,
}

/// The number of the picture in `payload`.
pub fn picture_number(payload: &[u8]) -> Result<u32, Broken> {
    Reader(payload).u32()
}

/// Bring `shown` up to date with a picture's payload. `allowed` says whether a picture of
/// that size was asked for: none other is given memory.
pub fn read_picture(
    payload: &[u8],
    shown: &mut RgbaImage,
    allowed: impl Fn(Viewport) -> bool,
) -> Result<Painted, Broken> {
    let mut r = Reader(payload);
    let number = r.u32()?;
    let view = r.viewport()?;
    let whole = r.flag()?;
    let size = (view.width, view.height);
    if whole {
        if !allowed(view) {
            return bad("a picture of a size that was not asked for");
        }
        let len = size.0 as usize * size.1 as usize * 4;
        (shown.width, shown.height) = size;
        shown.pixels.clear();
        shown.pixels.shrink_to(len);
        shown.pixels.resize(len, 0);
    } else if (shown.width, shown.height) != size {
        return bad("a change to a picture that was never sent");
    }
    let mut parts = Vec::new();
    if r.flag()? {
        let to = ImageRect::new(r.u32()?, r.u32()?, r.u32()?, r.u32()?);
        let up = r.array().map(i32::from_be_bytes)?;
        if whole || !(Move { to, up }).apply(shown) {
            return bad("a move outside the picture");
        }
        parts.push(to);
    }
    let count = r.count(4)?;
    let mut tiles = Vec::with_capacity(count);
    for _ in 0..count {
        let index = r.u32()?;
        let Some(tile) = codec::tile_rect(size, index) else {
            return bad("a tile outside the picture");
        };
        // In reading order, each once: the coder counts on the row above.
        if tiles.last().is_some_and(|&(last, _)| last >= index) {
            return bad("tiles out of order");
        }
        tiles.push((index, tile));
    }
    let length = r.u32()? as usize;
    let pixels: usize = (tiles.iter())
        .map(|(_, tile)| tile.width as usize * tile.height as usize)
        .sum();
    if length > pixels * PIXEL_LIMIT {
        return bad("more bytes than the tiles have room for");
    }
    let expanded;
    let mut coded = r.0;
    if coded.len() != length {
        let Ok(bytes) = squeeze::expand(coded, length) else {
            return bad("tiles that cannot be expanded");
        };
        expanded = bytes;
        coded = &expanded;
    }
    let mut coder = Coder::new();
    for &(_, tile) in &tiles {
        if coder.decode(&mut coded, shown, tile).is_err() {
            return bad("a tile that cannot be read");
        }
    }
    Reader(coded).end()?;
    Ok(Painted {
        number,
        scale: view.scale_factor,
        parts: (!whole).then(|| {
            parts.extend(tiles.into_iter().map(|(_, tile)| tile));
            parts
        }),
    })
}

// ---- reading -----------------------------------------------------------------------

/// A message as it came, its length within its limit.
#[derive(Debug, PartialEq, Eq)]
pub struct Frame {
    pub kind: u8,
    pub payload: Vec<u8>,
}

/// Read one message. `limit` gives the most bytes a message of a kind may have; memory is
/// taken as they arrive, not as they are announced.
pub fn read_frame(from: &mut impl Read, limit: impl FnOnce(u8) -> usize) -> Result<Frame, Broken> {
    let frame = read_frame_if(from, limit, |_| true)?;
    Ok(frame.expect("every message is wanted"))
}

/// [`read_frame`], but read over a message of a kind that is not `wanted` when it comes,
/// keeping nothing of it.
pub fn read_frame_if(
    from: &mut impl Read,
    limit: impl FnOnce(u8) -> usize,
    wanted: impl FnOnce(u8) -> bool,
) -> Result<Option<Frame>, Broken> {
    let (kind, len) = read_head(from, limit)?;
    if !wanted(kind) {
        let passed = io::copy(&mut from.take(len as u64), &mut io::sink());
        return match passed.map_err(Broken::Line)? == len as u64 {
            true => Ok(None),
            false => Err(Broken::Line(io::ErrorKind::UnexpectedEof.into())),
        };
    }
    let mut payload = Vec::new();
    while payload.len() < len {
        let have = payload.len();
        let next = (len - have).min(have.max(64 << 10));
        payload.reserve_exact(next);
        payload.resize(have + next, 0);
        from.read_exact(&mut payload[have..])
            .map_err(Broken::Line)?;
    }
    Ok(Some(Frame { kind, payload }))
}

fn read_head(from: &mut impl Read, limit: impl FnOnce(u8) -> usize) -> Result<(u8, usize), Broken> {
    let mut head = [0; 5];
    from.read_exact(&mut head).map_err(Broken::Line)?;
    let [kind, len @ ..] = head;
    let len = u32::from_be_bytes(len) as usize;
    let limit = limit(kind);
    if len > limit {
        return bad(format!(
            "a message of {len} bytes, where at most {limit} may be"
        ));
    }
    Ok((kind, len))
}

/// Read the other side's first message and check that it speaks this version.
pub fn read_greeting(from: &mut impl Read) -> Result<(), Broken> {
    // Checked before the limit is: anything may have connected.
    let frame = read_frame(from, |_| 256)?;
    let version = (frame.payload.strip_prefix(MAGIC))
        .filter(|_| frame.kind == GREETING)
        .and_then(|rest| rest.try_into().ok())
        .map(u32::from_be_bytes);
    match version {
        Some(VERSION) => Ok(()),
        Some(other) => bad(format!(
            "this side speaks version {VERSION} of the display protocol, the other {other}"
        )),
        None => bad("the other side is not a noa-gpui display"),
    }
}

/// The limit of a message from the viewer.
pub fn viewer_limit(kind: u8) -> usize {
    match kind {
        viewer_kind::CLIPBOARD | viewer_kind::FILE => CONTENT_LIMIT + AROUND_CONTENT,
        _ => SMALL_LIMIT,
    }
}

/// The limit of a message from the host, `pixels` being those of the largest picture
/// asked for.
pub fn host_limit(kind: u8, pixels: u64) -> usize {
    match kind {
        host_kind::WRITE_CLIPBOARD | host_kind::FILE => CONTENT_LIMIT + AROUND_CONTENT,
        // Five bytes a pixel at worst, and the numbers of the tiles.
        host_kind::PICTURE => pixels.min(AREA_LIMIT) as usize * PIXEL_LIMIT + AROUND_CONTENT,
        _ => SMALL_LIMIT,
    }
}

/// Whether a viewer's view is one the host can draw.
pub fn drawable(view: Viewport) -> bool {
    let side = 1..=SIDE_LIMIT;
    side.contains(&view.width)
        && side.contains(&view.height)
        && u64::from(view.width) * u64::from(view.height) <= AREA_LIMIT
        && SCALES.contains(&view.scale_factor)
}

impl Frame {
    pub fn read_from_viewer(self) -> Result<FromViewer, Broken> {
        use viewer_kind::*;
        let mut r = Reader(&self.payload);
        let message = match self.kind {
            VIEW => {
                let viewport = r.viewport()?;
                let dark = r.flag()?;
                let multi_click = (r.f64()?, r.f32()?);
                if !multi_click.0.is_finite() || !multi_click.1.is_finite() {
                    return bad("a double click that is not a number");
                }
                FromViewer::View(View {
                    viewport,
                    appearance: if dark {
                        Appearance::Dark
                    } else {
                        Appearance::Light
                    },
                    multi_click,
                })
            }
            INPUT => {
                let Ok(line) = std::str::from_utf8(std::mem::take(&mut r.0)) else {
                    return bad("input that is not text");
                };
                match parse_step_line(line) {
                    Ok(step) if is_possible(&step) => FromViewer::Input(step),
                    Ok(_) => return bad("input that is not a number"),
                    Err(e) => return bad(format!("input that cannot be read: {}", e.message)),
                }
            }
            TAKEN => FromViewer::Taken(r.u32()?),
            CLIPBOARD => {
                let question = r.u32()?;
                let text = if r.flag()? { Some(r.text()?) } else { None };
                FromViewer::Clipboard(question, text)
            }
            FILE => FromViewer::File(match r.u8()? {
                0 => FileTransferResult::Cancelled,
                1 => FileTransferResult::Failed(r.text()?),
                2 => FileTransferResult::Saved {
                    name: r.text()?,
                    path: None,
                },
                3 => {
                    let count = r.few(8, 10_000)?;
                    let mut files = Vec::with_capacity(count);
                    for _ in 0..count {
                        files.push(OpenedFile {
                            name: r.text()?,
                            path: None,
                            contents: r.bytes()?.to_vec(),
                        });
                    }
                    FileTransferResult::Opened(files)
                }
                _ => return bad("an unknown end of a file transfer"),
            }),
            ALERT => FromViewer::Alert(if r.flag()? {
                AlertResult::Confirmed
            } else {
                AlertResult::Cancelled
            }),
            kind => return bad(format!("an unknown message ({kind})")),
        };
        r.end()?;
        Ok(message)
    }

    pub fn read_from_host(self) -> Result<FromHost, Broken> {
        use host_kind::*;
        if self.kind == PICTURE {
            return Ok(FromHost::Picture(self.payload));
        }
        let mut r = Reader(&self.payload);
        let message = match self.kind {
            POINTING => {
                let cursor = usize::from(r.u8()?);
                let Some(&cursor) = CURSORS.get(cursor) else {
                    return bad("an unknown pointer shape");
                };
                FromHost::Pointing(Pointing {
                    cursor,
                    text_input_area: if r.flag()? { Some(r.rect()?) } else { None },
                })
            }
            IME => FromHost::Ime(if r.flag()? { Some(r.ime()?) } else { None }),
            WRITE_CLIPBOARD => FromHost::WriteClipboard(r.text()?),
            READ_CLIPBOARD => FromHost::ReadClipboard(r.u32()?),
            FILE => FromHost::File(if r.flag()? {
                FileTransfer::Save {
                    title: r.text()?,
                    file_name: r.text()?,
                    filters: r.filters()?,
                    contents: r.bytes()?.to_vec(),
                }
            } else {
                FileTransfer::Open {
                    title: r.text()?,
                    filters: r.filters()?,
                    multiple: r.flag()?,
                }
            }),
            ALERT => {
                let level = usize::from(r.u8()?);
                let Some(&level) = LEVELS.get(level) else {
                    return bad("an unknown kind of alert");
                };
                FromHost::Alert(AlertRequest {
                    level,
                    title: r.text()?,
                    message: r.text()?,
                    confirm: r.text()?,
                    cancel: r.text()?,
                })
            }
            TITLE => FromHost::Title(r.text()?),
            ENDED => FromHost::Ended(match r.u8()? {
                0 => Ended::Closed,
                1 => Ended::Replaced,
                2 => Ended::Refused(r.text()?),
                _ => return bad("an unknown end"),
            }),
            kind => return bad(format!("an unknown message ({kind})")),
        };
        r.end()?;
        Ok(message)
    }
}

/// Whether every number of `step` is one a window could have given.
fn is_possible(step: &Step) -> bool {
    let point = |p: &Point| p.x.is_finite() && p.y.is_finite();
    // Decades: more would leave no room for the parts of a second that count.
    step.at.abs() < 1e9
        && match &step.event {
            Event::PointerMove { pos }
            | Event::PointerDown { pos, .. }
            | Event::PointerUp { pos, .. } => point(pos),
            Event::Wheel { pos, delta, .. } => point(pos) && point(delta),
            Event::Magnify { pos, delta } => point(pos) && delta.is_finite(),
            _ => true,
        }
}

/// What is left of a payload.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], Broken> {
        let Some((taken, rest)) = self.0.split_at_checked(len) else {
            return bad("a message that ends too early");
        };
        self.0 = rest;
        Ok(taken)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], Broken> {
        Ok(self.take(N)?.try_into().expect("as many as asked for"))
    }

    fn end(&self) -> Result<(), Broken> {
        if self.0.is_empty() {
            Ok(())
        } else {
            bad("a message with something after its end")
        }
    }

    fn u8(&mut self) -> Result<u8, Broken> {
        Ok(self.array::<1>()?[0])
    }

    fn flag(&mut self) -> Result<bool, Broken> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => bad("neither yes nor no"),
        }
    }

    fn u32(&mut self) -> Result<u32, Broken> {
        self.array().map(u32::from_be_bytes)
    }

    fn f32(&mut self) -> Result<f32, Broken> {
        self.array().map(f32::from_be_bytes)
    }

    fn f64(&mut self) -> Result<f64, Broken> {
        self.array().map(f64::from_be_bytes)
    }

    /// How many things follow, each of at least `size` bytes: never more than fit in what
    /// is left, so that room can be made for them.
    fn count(&mut self, size: usize) -> Result<usize, Broken> {
        let count = self.u32()? as usize;
        if count > self.0.len() / size {
            return bad("more things announced than there are");
        }
        Ok(count)
    }

    /// As [`Reader::count`], and never more than `most`: an empty one takes more memory
    /// here than it took on the way.
    fn few(&mut self, size: usize, most: usize) -> Result<usize, Broken> {
        let count = self.count(size)?;
        if count > most {
            return bad(format!("{count} things, where at most {most} may be"));
        }
        Ok(count)
    }

    fn bytes(&mut self) -> Result<&'a [u8], Broken> {
        let len = self.u32()? as usize;
        if len > CONTENT_LIMIT {
            return bad(format!("contents of more than {CONTENT_LIMIT} bytes"));
        }
        self.take(len)
    }

    fn text(&mut self) -> Result<String, Broken> {
        match std::str::from_utf8(self.bytes()?) {
            Ok(text) => Ok(text.to_owned()),
            Err(_) => bad("text that is not UTF-8"),
        }
    }

    fn rect(&mut self) -> Result<Rect, Broken> {
        let r = Rect::new(self.f32()?, self.f32()?, self.f32()?, self.f32()?);
        if [r.x, r.y, r.width, r.height].iter().all(|v| v.is_finite()) {
            Ok(r)
        } else {
            bad("a place that is not a number")
        }
    }

    fn viewport(&mut self) -> Result<Viewport, Broken> {
        let view = Viewport {
            width: self.u32()?,
            height: self.u32()?,
            scale_factor: self.f32()?,
        };
        if drawable(view) {
            Ok(view)
        } else {
            bad(format!(
                "a picture of {}x{} pixels at scale {}: at most {SIDE_LIMIT} along a side \
                 and {AREA_LIMIT} in all",
                view.width, view.height, view.scale_factor
            ))
        }
    }

    fn filters(&mut self) -> Result<Vec<(String, Vec<String>)>, Broken> {
        let count = self.few(8, 100)?;
        let mut filters = Vec::with_capacity(count);
        for _ in 0..count {
            let name = self.text()?;
            let extensions = self.few(4, 1000)?;
            let extensions = (0..extensions)
                .map(|_| self.text())
                .collect::<Result<_, _>>()?;
            filters.push((name, extensions));
        }
        Ok(filters)
    }

    fn ime(&mut self) -> Result<ImeContext, Broken> {
        let text = self.text()?;
        let base = self.u32()? as usize;
        // The input method cuts the text at these: they must be places in it.
        let range = |r: &mut Self| {
            let (start, end) = (r.u32()? as usize, r.u32()? as usize);
            if start <= end && text.is_char_boundary(start) && text.is_char_boundary(end) {
                Ok(start..end)
            } else {
                bad("a range outside its text")
            }
        };
        let selection = range(self)?;
        let composition = if self.flag()? {
            Some(range(self)?)
        } else {
            None
        };
        let caret = self.rect()?;
        let count = self.count(25)?;
        let mut clusters = Vec::with_capacity(count);
        for _ in 0..count {
            clusters.push(Cluster {
                bytes: range(self)?,
                rect: self.rect()?,
                rtl: self.flag()?,
            });
        }
        Ok(ImeContext {
            text,
            base,
            selection,
            composition,
            clusters,
            caret,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noa_gpui_core::{Key, Modifiers, PointerButton};

    fn view(width: u32, height: u32, scale_factor: f32) -> Viewport {
        Viewport {
            width,
            height,
            scale_factor,
        }
    }

    fn from_viewer() -> Vec<FromViewer> {
        let pos = Point::new(12.5, -3.0);
        let input = |event| FromViewer::Input(Step { at: 1.25, event });
        vec![
            FromViewer::View(View {
                viewport: view(2560, 1720, 2.0),
                appearance: Appearance::Dark,
                multi_click: (0.5, 4.0),
            }),
            input(Event::PointerMove { pos }),
            input(Event::PointerDown {
                pos,
                button: PointerButton::Secondary,
            }),
            input(Event::KeyDown {
                key: Key::Char(' '),
                modifiers: Modifiers::default(),
            }),
            input(Event::Text("山\n\"田\"".into())),
            input(Event::Composition {
                text: "やま".into(),
                cursor: Some((0, 6)),
            }),
            FromViewer::Taken(7),
            FromViewer::Clipboard(3, None),
            FromViewer::Clipboard(4, Some("表\t1".into())),
            FromViewer::File(FileTransferResult::Cancelled),
            FromViewer::File(FileTransferResult::Failed("no".into())),
            FromViewer::File(FileTransferResult::Saved {
                name: "a.csv".into(),
                path: None,
            }),
            FromViewer::File(FileTransferResult::Opened(vec![OpenedFile {
                name: "b.bin".into(),
                path: None,
                contents: vec![0, 255, 1],
            }])),
            FromViewer::Alert(AlertResult::Confirmed),
            FromViewer::Alert(AlertResult::Cancelled),
        ]
    }

    fn from_host() -> Vec<FromHost> {
        let rect = Rect::new(1.0, 2.5, 3.0, 4.0);
        let filters = vec![("CSV".to_owned(), vec!["csv".to_owned(), "tsv".to_owned()])];
        let mut all = vec![
            FromHost::Pointing(Pointing {
                cursor: Cursor::RowResize,
                text_input_area: Some(rect),
            }),
            FromHost::Pointing(Pointing::default()),
            FromHost::Ime(None),
            FromHost::Ime(Some(ImeContext {
                text: "山田です".into(),
                base: 9,
                selection: 3..6,
                composition: Some(0..6),
                clusters: vec![Cluster {
                    bytes: 0..3,
                    rect,
                    rtl: true,
                }],
                caret: rect,
            })),
            FromHost::WriteClipboard("x".into()),
            FromHost::ReadClipboard(9),
            FromHost::File(FileTransfer::Open {
                title: "Open".into(),
                filters: filters.clone(),
                multiple: true,
            }),
            FromHost::File(FileTransfer::Save {
                title: "Save".into(),
                file_name: "a.csv".into(),
                filters,
                contents: vec![1, 2, 3],
            }),
            FromHost::Title("Tasks".into()),
            FromHost::Ended(Ended::Closed),
            FromHost::Ended(Ended::Replaced),
            FromHost::Ended(Ended::Refused("why".into())),
        ];
        all.extend(LEVELS.map(|level| {
            FromHost::Alert(AlertRequest {
                level,
                title: "Delete?".into(),
                message: "For good.".into(),
                confirm: "Delete".into(),
                cancel: "Cancel".into(),
            })
        }));
        all
    }

    fn read_from_viewer(mut bytes: &[u8]) -> Result<FromViewer, Broken> {
        read_frame(&mut bytes, viewer_limit)?.read_from_viewer()
    }

    fn read_from_host(mut bytes: &[u8]) -> Result<FromHost, Broken> {
        read_frame(&mut bytes, |kind| host_limit(kind, 1 << 20))?.read_from_host()
    }

    #[test]
    fn every_message_arrives_as_it_was_sent() {
        for message in from_viewer() {
            let bytes = message.write().unwrap();
            assert_eq!(read_from_viewer(&bytes).unwrap(), message);
        }
        for message in from_host() {
            assert_eq!(read_from_host(&message.write()).unwrap(), message);
        }
        for cursor in CURSORS {
            let message = FromHost::Pointing(Pointing {
                cursor,
                text_input_area: None,
            });
            assert_eq!(read_from_host(&message.write()).unwrap(), message);
        }
    }

    #[test]
    fn a_message_cut_short_or_followed_by_more_is_refused() {
        let viewer = from_viewer().into_iter().filter_map(|m| m.write());
        let host = from_host().into_iter().map(|m| m.write());
        let refused = |bytes: &[u8], of_viewer: bool| {
            let payload = bytes[5..].to_vec();
            let frame = Frame {
                kind: bytes[0],
                payload,
            };
            if of_viewer {
                frame.read_from_viewer().is_err()
            } else {
                frame.read_from_host().is_err()
            }
        };
        for (bytes, of_viewer) in viewer.map(|b| (b, true)).chain(host.map(|b| (b, false))) {
            // A line of input cut short can be another line of input.
            let is_line = of_viewer && bytes[0] == viewer_kind::INPUT;
            for end in 5..bytes.len() {
                let refused = refused(&bytes[..end], of_viewer);
                assert!(refused || is_line, "{:?} cut at {end}", &bytes[..end]);
            }
            if !is_line {
                let mut longer = bytes.clone();
                longer.push(0);
                assert!(refused(&longer, of_viewer), "{longer:?}");
            }
        }
    }

    #[test]
    fn memory_is_taken_as_bytes_arrive_and_never_over_the_limit() {
        let head = |kind: u8, len: usize| {
            let mut bytes = vec![kind];
            bytes.extend((len as u32).to_be_bytes());
            bytes
        };
        let small = [viewer_kind::INPUT, viewer_kind::VIEW, 200];
        for kind in small {
            let refused = read_from_viewer(&head(kind, SMALL_LIMIT + 1)).unwrap_err();
            assert!(matches!(refused, Broken::Peer(_)), "{refused}");
        }
        let much = CONTENT_LIMIT + AROUND_CONTENT;
        for kind in [viewer_kind::CLIPBOARD, viewer_kind::FILE] {
            let refused = read_from_viewer(&head(kind, much + 1)).unwrap_err();
            assert!(matches!(refused, Broken::Peer(_)), "{refused}");
            // Announced, within the limit, and not sent.
            let cut = read_from_viewer(&head(kind, much)).unwrap_err();
            assert!(matches!(cut, Broken::Line(_)), "{cut}");
        }
        assert!(host_limit(host_kind::PICTURE, 100) < 2 * AROUND_CONTENT);
        assert!(host_limit(host_kind::PICTURE, u64::MAX) <= AREA_LIMIT as usize * 6);

        // A text over the limit inside a message that is within it.
        let mut text = Writer::new(viewer_kind::CLIPBOARD);
        text.u32(1).u8(1).bytes(&vec![b'x'; CONTENT_LIMIT + 1]);
        let refused = read_from_viewer(&text.done()).unwrap_err();
        assert!(refused.to_string().contains("more than"), "{refused}");
        // Empty things that take more room here than on the way.
        let mut files = Writer::new(viewer_kind::FILE);
        files.u8(3).u32(1_000_000).0.resize(8_000_100, 0);
        let refused = read_from_viewer(&files.done()).unwrap_err();
        assert!(refused.to_string().contains("at most"), "{refused}");
    }

    #[test]
    fn a_view_the_host_cannot_draw_is_refused() {
        let sent = |viewport| {
            let view = FromViewer::View(View {
                viewport,
                appearance: Appearance::Light,
                multi_click: (0.4, 4.0),
            });
            read_from_viewer(&view.write().unwrap()).is_ok()
        };
        assert!(sent(view(SIDE_LIMIT, 1, 1.0)));
        assert!(sent(view(7680, 4320, 2.0)));
        for refused in [
            view(SIDE_LIMIT + 1, 1, 1.0),
            view(1, u32::MAX, 1.0),
            view(0, 10, 1.0),
            view(SIDE_LIMIT, SIDE_LIMIT, 1.0),
            view(10, 10, 0.0),
            view(10, 10, f32::NAN),
            view(10, 10, 1e9),
        ] {
            assert!(!sent(refused), "{refused:?}");
        }
    }

    #[test]
    fn input_with_places_that_are_no_numbers_is_refused() {
        for line in [
            "NaN move 1 2",
            "1 move inf 2",
            "1 wheel 1 2 NaN 4",
            "1 magnify 1 2 inf",
            "1 move 1",
            "",
            "1 jump",
            "1 compose \"x",
        ] {
            let mut w = Writer::new(viewer_kind::INPUT);
            w.0.extend_from_slice(line.as_bytes());
            assert!(read_from_viewer(&w.done()).is_err(), "{line}");
        }
    }

    #[test]
    fn another_version_or_program_is_told_apart() {
        assert!(read_greeting(&mut &greeting(VERSION)[..]).is_ok());
        let other = read_greeting(&mut &greeting(VERSION + 1)[..]).unwrap_err();
        assert_eq!(
            other.to_string(),
            format!(
                "this side speaks version {VERSION} of the display protocol, the other {}",
                VERSION + 1
            )
        );
        for stranger in [&b"GET / HTTP/1.1\r\n\r\n"[..], b"\0\0\0\0\x03abc"] {
            let refused = read_greeting(&mut &stranger[..]).unwrap_err();
            assert!(matches!(refused, Broken::Peer(_)), "{refused}");
        }
    }

    fn image(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> RgbaImage {
        RgbaImage {
            width,
            height,
            pixels: (0..height)
                .flat_map(|y| (0..width).map(move |x| (x, y)))
                .flat_map(|(x, y)| pixel(x, y))
                .collect(),
        }
    }

    fn payload(message: Vec<u8>) -> Vec<u8> {
        message[5..].to_vec()
    }

    #[test]
    fn a_picture_arrives_whole_at_first_and_then_by_its_changes() {
        let empty = RgbaImage {
            width: 0,
            height: 0,
            pixels: Vec::new(),
        };
        let first = image(150, 90, |x, y| [x as u8, y as u8, 3, 255]);
        let mut second = first.clone();
        second.pixels[codec::bytes(150, 100, 70, 1)][0] ^= 1;
        let smaller = image(70, 90, |_, _| [1, 2, 3, 255]);
        let mut shown = empty;
        let all = |_| true;

        let sent = write_picture(1, None, &first, 2.0).unwrap();
        let painted = read_picture(&payload(sent), &mut shown, all).unwrap();
        assert_eq!((painted.number, painted.scale), (1, 2.0));
        assert_eq!(painted.parts, None);
        assert!(shown == first);

        assert!(write_picture(2, Some(&mut first.clone()), &first, 2.0).is_none());
        let sent = write_picture(2, Some(&mut first.clone()), &second, 2.0).unwrap();
        let change = payload(sent);
        let painted = read_picture(&change, &mut shown, all).unwrap();
        assert_eq!(painted.parts, Some(vec![ImageRect::new(64, 64, 64, 26)]));
        assert!(shown == second);

        let sent = payload(write_picture(3, Some(&mut second.clone()), &smaller, 1.0).unwrap());
        let refused = read_picture(&sent, &mut shown, |v| v.width == 150);
        assert!(refused.is_err(), "not the size asked for");
        assert!(shown == second, "and nothing was made of it");
        read_picture(&sent, &mut shown, all).unwrap();
        assert!(shown == smaller);
        assert!(
            read_picture(&change, &mut shown, all).is_err(),
            "a change to a picture of another size"
        );
    }

    #[test]
    fn any_bytes_end_in_a_message_or_a_reason() {
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut random = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let first = image(150, 90, |x, y| [x as u8, y as u8, 3, 255]);
        let picture = write_picture(1, None, &first, 2.0).unwrap();
        let viewer: Vec<_> = from_viewer().iter().filter_map(|m| m.write()).collect();
        let mut host: Vec<_> = from_host().iter().map(|m| m.write()).collect();
        host.push(picture);
        for round in 0..20_000 {
            let of_viewer = round % 2 == 0;
            let source = if of_viewer { &viewer } else { &host };
            let mut bytes = source[random() as usize % source.len()].clone();
            // A few bytes changed in a message that was right, or nothing but noise.
            if round % 5 == 0 {
                bytes = (0..random() % 200).map(|_| random() as u8).collect();
            }
            for _ in 0..random() % 4 {
                if !bytes.is_empty() {
                    let at = random() as usize % bytes.len();
                    bytes[at] = random() as u8;
                }
            }
            if of_viewer {
                let _ = read_from_viewer(&bytes);
            } else if let Ok(FromHost::Picture(payload)) = read_from_host(&bytes) {
                let mut shown = first.clone();
                let _ = read_picture(&payload, &mut shown, |v| v.width == 150 && v.height == 90);
                assert_eq!(shown.pixels.len(), first.pixels.len());
            }
            let _ = read_greeting(&mut &bytes[..]);
        }
    }
}
