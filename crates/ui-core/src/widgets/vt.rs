//! A VT100 / xterm screen covering what full-screen programs (vim, top, less) and
//! shells use: cursor movement, erasing, insert / delete of lines and characters,
//! scroll regions, the alternate screen, SGR colors (16, 256 and true color),
//! application cursor keys and the cursor position report. Other sequences are parsed
//! and ignored.

use std::collections::VecDeque;
use std::sync::OnceLock;

use unicode_segmentation::UnicodeSegmentation;

/// A color a program chose for text or a cell's background.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TermColor {
    /// The terminal's own text or background color.
    #[default]
    Default,
    /// One of the 256 xterm colors: 0–7 normal, 8–15 bright, then the 6×6×6 cube and
    /// the gray ramp.
    Indexed(u8),
    Rgb(u8, u8, u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct CellStyle {
    pub fg: TermColor,
    pub bg: TermColor,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    /// Swap the text and background colors.
    pub inverse: bool,
}

/// One character cell. The cell right of a wide character holds `'\0'`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalCell {
    pub ch: char,
    pub style: CellStyle,
}

/// The character of the second cell a wide (East Asian) character covers.
pub const WIDE_TAIL: char = '\0';

impl Default for TerminalCell {
    fn default() -> Self {
        Self {
            ch: ' ',
            style: CellStyle::default(),
        }
    }
}

type Line = Vec<TerminalCell>;

#[derive(Debug, Clone, Copy, Default)]
struct Cursor {
    col: usize,
    row: usize,
    style: CellStyle,
    /// DECSC / DECRC save and restore the origin mode with the cursor.
    origin_mode: bool,
    /// The last column was written: the next character goes to the next line.
    pending_wrap: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Ground,
    Escape,
    /// `ESC` and an intermediate byte (character set selection and the like): the
    /// next byte ends the sequence.
    EscapeIntermediate,
    Csi,
    /// A CSI with too many parameters: discard it through its final byte.
    CsiIgnore,
    /// An OSC, DCS or other string, up to BEL or ST.
    String,
    StringEscape,
}

/// The longest OSC kept (for the window title); longer strings are cut.
const MAX_STRING: usize = 4096;
/// Most CSI parameters kept; a sequence with more is discarded.
const MAX_PARAMS: usize = 64;

#[derive(Debug)]
pub(crate) struct VtScreen {
    cols: usize,
    rows: usize,
    lines: Vec<Line>,
    /// The main screen, its cursor and its saved cursor (DECSC) while the alternate
    /// screen is shown: each screen saves a cursor of its own, as in xterm.
    saved_main: Option<(Vec<Line>, Cursor, Cursor)>,
    scrollback: VecDeque<Line>,
    max_scrollback: usize,
    /// Lines that left the top of the main screen and are no longer in the scrollback.
    dropped_lines: usize,
    /// Where lines appeared between kept ones: a scroll region at the top of the screen
    /// scrolled, and the lines below it did not move. Each entry is the new line's
    /// number, counted from the first line ever shown.
    inserted_lines: Vec<usize>,
    cursor: Cursor,
    saved_cursor: Cursor,
    /// Scroll region, inclusive.
    top: usize,
    bottom: usize,
    autowrap: bool,
    insert_mode: bool,
    pub app_cursor_keys: bool,
    pub cursor_visible: bool,
    /// The program asked for pasted text to be bracketed (mode 2004).
    pub bracketed_paste: bool,
    pub title: String,
    state: State,
    params: Vec<u16>,
    /// Whether each of [`Self::params`] followed a colon: a sub-parameter of the one
    /// before it (`38:2::255:128:0`).
    sub_params: Vec<bool>,
    /// The parameter being read follows a colon.
    in_sub_param: bool,
    param: Option<u32>,
    private: Option<u8>,
    intermediate: Option<u8>,
    string: Vec<u8>,
    /// The string being read is an OSC (other strings, such as DCS, set nothing).
    osc: bool,
    /// The last character printed, for REP (`CSI Ps b`).
    last_char: Option<char>,
    utf8: Vec<u8>,
    /// Replies to the program (cursor position reports), to write to its input.
    responses: Vec<u8>,
}

impl VtScreen {
    pub fn new(cols: usize, rows: usize, max_scrollback: usize) -> Self {
        let (cols, rows) = (cols.max(1), rows.max(1));
        Self {
            cols,
            rows,
            lines: vec![blank_line(cols, CellStyle::default()); rows],
            saved_main: None,
            scrollback: VecDeque::new(),
            max_scrollback,
            dropped_lines: 0,
            inserted_lines: Vec::new(),
            cursor: Cursor::default(),
            saved_cursor: Cursor::default(),
            top: 0,
            bottom: rows - 1,
            autowrap: true,
            insert_mode: false,
            app_cursor_keys: false,
            cursor_visible: true,
            bracketed_paste: false,
            title: String::new(),
            state: State::Ground,
            params: Vec::new(),
            sub_params: Vec::new(),
            in_sub_param: false,
            param: None,
            private: None,
            intermediate: None,
            string: Vec::new(),
            osc: false,
            last_char: None,
            utf8: Vec::new(),
            responses: Vec::new(),
        }
    }

    pub fn size(&self) -> (usize, usize) {
        (self.cols, self.rows)
    }

    pub fn line(&self, row: usize) -> &[TerminalCell] {
        &self.lines[row]
    }

    pub fn scrollback(&self) -> &VecDeque<Line> {
        &self.scrollback
    }

    /// How many lines scrolled off the main screen without staying in the scrollback:
    /// the oldest line kept is this many lines after the first one ever shown.
    pub fn dropped_lines(&self) -> usize {
        self.dropped_lines
    }

    pub fn cursor(&self) -> (usize, usize) {
        (self.cursor.col, self.cursor.row)
    }

    pub fn is_alternate_screen(&self) -> bool {
        self.saved_main.is_some()
    }

    /// The lines that appeared between kept ones since the last call, oldest first, as
    /// line numbers counted from the first line ever shown: every line that had that
    /// number or a later one is now one line further down.
    pub fn take_inserted_lines(&mut self) -> Vec<usize> {
        std::mem::take(&mut self.inserted_lines)
    }

    pub fn take_responses(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.responses)
    }

    /// Change the grid size. Lines that no longer fit above the cursor go to the
    /// scrollback; the scroll region resets to the whole screen.
    pub fn resize(&mut self, cols: usize, rows: usize) {
        let (cols, rows) = (cols.max(1), rows.max(1));
        if (cols, rows) == (self.cols, self.rows) {
            return;
        }
        let alternate = self.saved_main.is_some();
        for line in shorten(
            &mut self.lines,
            &mut self.cursor,
            &mut self.saved_cursor,
            rows,
        ) {
            if !alternate {
                push_bounded(
                    &mut self.scrollback,
                    &mut self.dropped_lines,
                    line,
                    self.max_scrollback,
                );
            }
        }
        fit(&mut self.lines, cols, rows);
        if let Some((main, cursor, saved)) = &mut self.saved_main {
            for line in shorten(main, cursor, saved, rows) {
                push_bounded(
                    &mut self.scrollback,
                    &mut self.dropped_lines,
                    line,
                    self.max_scrollback,
                );
            }
            fit(main, cols, rows);
            clamp_cursor(cursor, cols, rows);
            clamp_cursor(saved, cols, rows);
        }
        self.cols = cols;
        self.rows = rows;
        self.top = 0;
        self.bottom = rows - 1;
        clamp_cursor(&mut self.cursor, cols, rows);
        clamp_cursor(&mut self.saved_cursor, cols, rows);
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.byte(byte);
        }
    }

    fn byte(&mut self, byte: u8) {
        match self.state {
            State::Ground => self.ground(byte),
            State::Escape => self.escape(byte),
            State::EscapeIntermediate => match byte {
                // More intermediates; the final byte ends the sequence.
                0x20..=0x2f => {}
                0x1b => self.state = State::Escape,
                0x18 | 0x1a | 0x30..=0x7e => self.state = State::Ground,
                0x00..=0x1f => self.control(byte),
                _ => {}
            },
            State::Csi => self.csi_byte(byte),
            State::CsiIgnore => match byte {
                0x1b => self.state = State::Escape,
                0x18 | 0x1a | 0x40..=0x7e => self.state = State::Ground,
                0x00..=0x1f => self.control(byte),
                _ => {}
            },
            State::String => match byte {
                0x07 => self.end_string(),
                0x1b => self.state = State::StringEscape,
                0x18 | 0x1a => {
                    self.string.clear();
                    self.state = State::Ground;
                }
                _ if self.string.len() < MAX_STRING => self.string.push(byte),
                _ => {}
            },
            State::StringEscape => {
                self.end_string();
                if byte != b'\\' {
                    self.escape(byte);
                }
            }
        }
    }

    fn ground(&mut self, byte: u8) {
        if !self.utf8.is_empty() || byte >= 0x80 {
            self.utf8_byte(byte);
            return;
        }
        match byte {
            0x1b => self.state = State::Escape,
            0x20..=0x7e => self.print(byte as char),
            _ => self.control(byte),
        }
    }

    fn utf8_byte(&mut self, byte: u8) {
        let continuation = byte & 0xc0 == 0x80;
        if self.utf8.is_empty() && continuation {
            self.print(char::REPLACEMENT_CHARACTER);
            return;
        }
        if !self.utf8.is_empty() && !continuation {
            // A sequence cut short: show it as one bad character, then start over.
            self.utf8.clear();
            self.print(char::REPLACEMENT_CHARACTER);
            self.ground(byte);
            return;
        }
        self.utf8.push(byte);
        let expected = match self.utf8[0] {
            0xc0..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf7 => 4,
            _ => 1,
        };
        if self.utf8.len() >= expected {
            let c = std::str::from_utf8(&self.utf8)
                .ok()
                .and_then(|s| s.chars().next())
                .unwrap_or(char::REPLACEMENT_CHARACTER);
            self.utf8.clear();
            self.print(c);
        }
    }

    fn control(&mut self, byte: u8) {
        match byte {
            0x08 => {
                self.cursor.col = self.cursor.col.saturating_sub(1);
                self.cursor.pending_wrap = false;
            }
            0x09 => {
                let next = (self.cursor.col / 8 + 1) * 8;
                self.cursor.col = next.min(self.cols - 1);
                self.cursor.pending_wrap = false;
            }
            0x0a..=0x0c => self.linefeed(),
            0x0d => {
                self.cursor.col = 0;
                self.cursor.pending_wrap = false;
            }
            // BEL, shift in / out and the rest: nothing to draw.
            _ => {}
        }
    }

    fn escape(&mut self, byte: u8) {
        self.state = State::Ground;
        match byte {
            // ESC starts over; CAN and SUB cancel; other controls act inside it.
            0x1b => self.state = State::Escape,
            0x18 | 0x1a => {}
            0x00..=0x1f => {
                self.control(byte);
                self.state = State::Escape;
            }
            b'[' => {
                self.params.clear();
                self.sub_params.clear();
                self.in_sub_param = false;
                self.param = None;
                self.private = None;
                self.intermediate = None;
                self.state = State::Csi;
            }
            b']' | b'P' | b'X' | b'^' | b'_' => {
                self.string.clear();
                self.osc = byte == b']';
                self.state = State::String;
            }
            // Character set selection (`ESC ( B`), S7C1T (`ESC SP F`) and the like.
            0x20..=0x2f => self.state = State::EscapeIntermediate,
            b'7' => self.saved_cursor = self.cursor,
            b'8' => self.restore_cursor(),
            b'D' => self.linefeed(),
            b'E' => {
                self.cursor.col = 0;
                self.linefeed();
            }
            b'M' => self.reverse_index(),
            b'c' => {
                let (cols, rows, max) = (self.cols, self.rows, self.max_scrollback);
                let scrollback = std::mem::take(&mut self.scrollback);
                let dropped_lines = self.dropped_lines;
                let inserted_lines = std::mem::take(&mut self.inserted_lines);
                let responses = std::mem::take(&mut self.responses);
                *self = Self {
                    scrollback,
                    dropped_lines,
                    inserted_lines,
                    responses,
                    ..Self::new(cols, rows, max)
                };
            }
            _ => {}
        }
    }

    fn csi_byte(&mut self, byte: u8) {
        match byte {
            b'0'..=b'9' => {
                let digit = u32::from(byte - b'0');
                self.param = Some((self.param.unwrap_or(0) * 10 + digit).min(65_535));
            }
            b';' | b':' => {
                // A separator starts another parameter, even when it is empty.
                if self.params.len() < MAX_PARAMS - 1 {
                    self.params.push(self.param.take().unwrap_or(0) as u16);
                    self.sub_params.push(self.in_sub_param);
                    self.in_sub_param = byte == b':';
                } else {
                    self.params.clear();
                    self.sub_params.clear();
                    self.param = None;
                    self.state = State::CsiIgnore;
                }
            }
            b'?' | b'>' | b'=' | b'<' if self.params.is_empty() && self.param.is_none() => {
                self.private = Some(byte);
            }
            // A private marker after the parameters: not a sequence anything knows.
            b'?' | b'>' | b'=' | b'<' => self.state = State::CsiIgnore,
            0x20..=0x2f => self.intermediate = Some(byte),
            0x40..=0x7e => {
                let after_semicolon = !self.params.is_empty() && !self.in_sub_param;
                if self.param.is_some() || after_semicolon {
                    self.params.push(self.param.take().unwrap_or(0) as u16);
                    self.sub_params.push(self.in_sub_param);
                }
                self.state = State::Ground;
                self.csi(byte);
            }
            0x1b => self.state = State::Escape,
            0x18 | 0x1a => self.state = State::Ground,
            0x00..=0x1f => self.control(byte),
            // DEL is ignored anywhere.
            0x7f => {}
            _ => self.state = State::Ground,
        }
    }

    fn end_string(&mut self) {
        self.state = State::Ground;
        // OSC 0 and 2 set the window title (a DCS, SOS, PM or APC sets nothing).
        let text = String::from_utf8_lossy(&self.string);
        if self.osc
            && let Some(title) = text.strip_prefix("0;").or_else(|| text.strip_prefix("2;"))
        {
            self.title = title.to_owned();
        }
        self.string.clear();
    }

    /// Parameter `i`, with `default` for a missing or zero one.
    fn arg(&self, i: usize, default: usize) -> usize {
        match self.params.get(i) {
            Some(&p) if p != 0 => p as usize,
            _ => default,
        }
    }

    fn csi(&mut self, command: u8) {
        if self.intermediate.is_some() {
            // DECSCUSR (cursor shape) and other sequences with intermediates.
            return;
        }
        let private = self.private;
        let n = self.arg(0, 1);
        match (private, command) {
            (None, b'A') => self.move_up(n),
            (None, b'B' | b'e') => self.move_down(n),
            (None, b'C' | b'a') => self.goto(self.cursor.col + n, self.cursor.row),
            (None, b'D') => self.goto(self.cursor.col.saturating_sub(n), self.cursor.row),
            (None, b'E') => {
                self.move_down(n);
                self.cursor.col = 0;
            }
            (None, b'F') => {
                self.move_up(n);
                self.cursor.col = 0;
            }
            (None, b'G' | b'`') => self.goto(n - 1, self.cursor.row),
            (None, b'd') => {
                let row = self.origin_row(n - 1);
                self.goto(self.cursor.col, row);
            }
            (None, b'H' | b'f') => {
                let row = self.origin_row(self.arg(0, 1) - 1);
                self.goto(self.arg(1, 1) - 1, row);
            }
            (None | Some(b'?'), b'J') => self.erase_display(self.params.first().copied()),
            (None | Some(b'?'), b'K') => self.erase_line(self.params.first().copied()),
            (None, b'L') => self.insert_lines(n),
            (None, b'M') => self.delete_lines(n),
            (None, b'@') => self.insert_chars(n),
            (None, b'P') => self.delete_chars(n),
            (None, b'X') => {
                let (col, row) = (self.cursor.col, self.cursor.row);
                let end = (col + n).min(self.cols);
                let blank = self.blank();
                clear_cells(&mut self.lines[row], col, end, blank);
            }
            (None, b'b') => {
                // REP: ncurses uses it for runs of one character (xterm-256color's
                // `rep`). Never more than fills the screen.
                if let Some(c) = self.last_char {
                    for _ in 0..n.min(self.cols * self.rows) {
                        self.print(c);
                    }
                }
            }
            (None, b'S') => self.scroll_up(n),
            (None, b'T') => self.scroll_down(n),
            (None, b'r') => {
                let top = self.arg(0, 1) - 1;
                let bottom = self.arg(1, self.rows).min(self.rows) - 1;
                if top < bottom {
                    self.top = top;
                    self.bottom = bottom;
                    let row = if self.cursor.origin_mode { top } else { 0 };
                    self.goto(0, row);
                }
            }
            (None, b'm') => self.sgr(),
            (Some(b'?'), b'h') => self.private_modes(true),
            (Some(b'?'), b'l') => self.private_modes(false),
            (None, b'h' | b'l') => {
                if self.params.contains(&4) {
                    self.insert_mode = command == b'h';
                }
            }
            (None, b's') => self.saved_cursor = self.cursor,
            (None, b'u') => self.restore_cursor(),
            (None, b'n') => match self.params.first() {
                Some(5) => self.responses.extend_from_slice(b"\x1b[0n"),
                Some(6) => {
                    let row = if self.cursor.origin_mode {
                        self.cursor.row.saturating_sub(self.top)
                    } else {
                        self.cursor.row
                    };
                    let report = format!("\x1b[{};{}R", row + 1, self.cursor.col + 1);
                    self.responses.extend_from_slice(report.as_bytes());
                }
                _ => {}
            },
            (None, b'c') if self.arg(0, 0) == 0 => {
                // A VT100 with advanced video.
                self.responses.extend_from_slice(b"\x1b[?1;2c");
            }
            _ => {}
        }
    }

    fn private_modes(&mut self, on: bool) {
        for i in 0..self.params.len() {
            match self.params[i] {
                1 => self.app_cursor_keys = on,
                6 => {
                    self.cursor.origin_mode = on;
                    let row = if on { self.top } else { 0 };
                    self.goto(0, row);
                }
                7 => self.autowrap = on,
                25 => self.cursor_visible = on,
                47 | 1047 => self.alternate_screen(on, false),
                1049 => self.alternate_screen(on, true),
                2004 => self.bracketed_paste = on,
                _ => {}
            }
        }
    }

    fn alternate_screen(&mut self, on: bool, save_cursor: bool) {
        if on && self.saved_main.is_none() {
            if save_cursor {
                self.saved_cursor = self.cursor;
            }
            let blank = vec![blank_line(self.cols, CellStyle::default()); self.rows];
            let main = std::mem::replace(&mut self.lines, blank);
            self.saved_main = Some((main, self.cursor, self.saved_cursor));
        } else if !on && let Some((main, cursor, saved)) = self.saved_main.take() {
            // A cursor saved on the alternate screen stays there.
            self.lines = main;
            self.saved_cursor = saved;
            self.cursor = if save_cursor { saved } else { cursor };
        }
        self.top = 0;
        self.bottom = self.rows - 1;
    }

    fn restore_cursor(&mut self) {
        self.cursor = self.saved_cursor;
        // The scroll region may have changed since DECSC. In origin mode the
        // restored cursor must still lie inside the current region.
        if self.cursor.origin_mode {
            self.cursor.row = self.cursor.row.clamp(self.top, self.bottom);
        }
    }

    fn sgr(&mut self) {
        if self.params.is_empty() {
            self.cursor.style = CellStyle::default();
            return;
        }
        let style = &mut self.cursor.style;
        let mut i = 0;
        while i < self.params.len() {
            let p = self.params[i];
            // The sub-parameters after a colon belong to `p` alone (ITU T.416).
            let subs_end = (i + 1..self.params.len())
                .find(|&j| !self.sub_params.get(j).copied().unwrap_or(false))
                .unwrap_or(self.params.len());
            let subs = &self.params[i + 1..subs_end];
            match p {
                0 => *style = CellStyle::default(),
                1 => style.bold = true,
                2 => style.dim = true,
                3 => style.italic = true,
                // `4:0` is no underline; `4:1` to `4:5` are underline styles.
                4 => style.underline = subs.first() != Some(&0),
                7 => style.inverse = true,
                22 => {
                    style.bold = false;
                    style.dim = false;
                }
                23 => style.italic = false,
                24 => style.underline = false,
                27 => style.inverse = false,
                30..=37 => style.fg = TermColor::Indexed(p as u8 - 30),
                39 => style.fg = TermColor::Default,
                40..=47 => style.bg = TermColor::Indexed(p as u8 - 40),
                49 => style.bg = TermColor::Default,
                90..=97 => style.fg = TermColor::Indexed(p as u8 - 90 + 8),
                100..=107 => style.bg = TermColor::Indexed(p as u8 - 100 + 8),
                38 | 48 => {
                    let (color, used) = if subs.is_empty() {
                        // `38;5;n` and `38;2;r;g;b`: the color takes the next parameters.
                        match &self.params[i + 1..] {
                            [5, n, ..] => (Some(TermColor::Indexed(*n as u8)), 2),
                            [2, r, g, b, ..] => {
                                (Some(TermColor::Rgb(*r as u8, *g as u8, *b as u8)), 4)
                            }
                            rest => (None, rest.len()),
                        }
                    } else {
                        // `38:5:n`, `38:2:r:g:b`, and `38:2:id:r:g:b` with a color space.
                        let color = match subs {
                            [5, n, ..] => Some(TermColor::Indexed(*n as u8)),
                            [2, _, r, g, b, ..] | [2, r, g, b] => {
                                Some(TermColor::Rgb(*r as u8, *g as u8, *b as u8))
                            }
                            _ => None,
                        };
                        (color, subs.len())
                    };
                    if let Some(color) = color {
                        if p == 38 {
                            style.fg = color;
                        } else {
                            style.bg = color;
                        }
                    }
                    i += used;
                }
                _ => {}
            }
            i = (i + 1).max(subs_end);
        }
    }

    /// A blank cell in the current background (erasing keeps the background color).
    fn blank(&self) -> TerminalCell {
        TerminalCell {
            ch: ' ',
            style: CellStyle {
                bg: self.cursor.style.bg,
                ..CellStyle::default()
            },
        }
    }

    fn print(&mut self, c: char) {
        let width = char_width(c);
        if width == 0 {
            return;
        }
        self.last_char = Some(c);
        if self.cursor.pending_wrap && self.autowrap {
            self.cursor.col = 0;
            self.linefeed();
        }
        self.cursor.pending_wrap = false;
        if width == 2 && self.cursor.col + 1 >= self.cols {
            if !self.autowrap || self.cols < 2 {
                return;
            }
            // A wide character does not fit in the last column: it starts the next line.
            let blank = self.blank();
            let (col, row) = (self.cursor.col, self.cursor.row);
            clear_cells(&mut self.lines[row], col, self.cols, blank);
            self.cursor.col = 0;
            self.linefeed();
        }
        let (col, row) = (self.cursor.col, self.cursor.row);
        if self.insert_mode {
            self.insert_chars(width);
        }
        let blank = self.blank();
        clear_cells(&mut self.lines[row], col, col + width, blank);
        let style = self.cursor.style;
        self.lines[row][col] = TerminalCell { ch: c, style };
        if width == 2 {
            self.lines[row][col + 1] = TerminalCell {
                ch: WIDE_TAIL,
                style,
            };
        }
        if col + width >= self.cols {
            self.cursor.col = self.cols - 1;
            self.cursor.pending_wrap = true;
        } else {
            self.cursor.col = col + width;
        }
    }

    fn origin_row(&self, row: usize) -> usize {
        if self.cursor.origin_mode {
            (self.top + row).min(self.bottom)
        } else {
            row
        }
    }

    fn goto(&mut self, col: usize, row: usize) {
        self.cursor.col = col.min(self.cols - 1);
        self.cursor.row = row.min(self.rows - 1);
        self.cursor.pending_wrap = false;
    }

    fn move_up(&mut self, n: usize) {
        let limit = if self.cursor.row >= self.top {
            self.top
        } else {
            0
        };
        let row = self.cursor.row.saturating_sub(n).max(limit);
        self.goto(self.cursor.col, row);
    }

    fn move_down(&mut self, n: usize) {
        let limit = if self.cursor.row <= self.bottom {
            self.bottom
        } else {
            self.rows - 1
        };
        let row = (self.cursor.row + n).min(limit);
        self.goto(self.cursor.col, row);
    }

    fn linefeed(&mut self) {
        if self.cursor.row == self.bottom {
            self.scroll_up(1);
        } else if self.cursor.row + 1 < self.rows {
            self.cursor.row += 1;
        }
        self.cursor.pending_wrap = false;
    }

    fn reverse_index(&mut self) {
        if self.cursor.row == self.top {
            self.scroll_down(1);
        } else {
            self.cursor.row = self.cursor.row.saturating_sub(1);
        }
        self.cursor.pending_wrap = false;
    }

    /// Move the lines of the scroll region up by `n`; lines leaving the top of the
    /// main screen go to the scrollback.
    fn scroll_up(&mut self, n: usize) {
        let n = n.min(self.bottom - self.top + 1);
        let blank = blank_line(self.cols, self.blank().style);
        let keep = self.top == 0 && self.saved_main.is_none();
        for _ in 0..n {
            let line = self.lines.remove(self.top);
            if keep {
                push_bounded(
                    &mut self.scrollback,
                    &mut self.dropped_lines,
                    line,
                    self.max_scrollback,
                );
            }
            self.lines.insert(self.bottom, blank.clone());
            if keep && self.bottom + 1 < self.rows {
                self.inserted_lines
                    .push(self.dropped_lines + self.scrollback.len() + self.bottom);
            }
        }
    }

    fn scroll_down(&mut self, n: usize) {
        let n = n.min(self.bottom - self.top + 1);
        let blank = blank_line(self.cols, self.blank().style);
        for _ in 0..n {
            self.lines.remove(self.bottom);
            self.lines.insert(self.top, blank.clone());
        }
    }

    fn insert_lines(&mut self, n: usize) {
        let row = self.cursor.row;
        if row < self.top || row > self.bottom {
            return;
        }
        let blank = blank_line(self.cols, self.blank().style);
        for _ in 0..n.min(self.bottom - row + 1) {
            self.lines.remove(self.bottom);
            self.lines.insert(row, blank.clone());
        }
        self.cursor.col = 0;
        self.cursor.pending_wrap = false;
    }

    fn delete_lines(&mut self, n: usize) {
        let row = self.cursor.row;
        if row < self.top || row > self.bottom {
            return;
        }
        let blank = blank_line(self.cols, self.blank().style);
        for _ in 0..n.min(self.bottom - row + 1) {
            self.lines.remove(row);
            self.lines.insert(self.bottom, blank.clone());
        }
        self.cursor.col = 0;
        self.cursor.pending_wrap = false;
    }

    fn insert_chars(&mut self, n: usize) {
        let (col, row) = (self.cursor.col, self.cursor.row);
        let n = n.min(self.cols - col);
        if n == 0 {
            return;
        }
        let blank = self.blank();
        let line = &mut self.lines[row];
        // Neither the insertion point nor the right edge may split a wide cell.
        clear_split(line, col, blank);
        clear_split(line, self.cols - n, blank);
        line[col..].rotate_right(n);
        line[col..col + n].fill(blank);
        self.cursor.pending_wrap = false;
    }

    fn delete_chars(&mut self, n: usize) {
        let (col, row) = (self.cursor.col, self.cursor.row);
        let n = n.min(self.cols - col);
        if n == 0 {
            return;
        }
        let blank = self.blank();
        let line = &mut self.lines[row];
        clear_split(line, col, blank);
        clear_split(line, col + n, blank);
        line[col..].rotate_left(n);
        line[self.cols - n..].fill(blank);
        self.cursor.pending_wrap = false;
    }

    fn erase_display(&mut self, mode: Option<u16>) {
        let (col, row) = (self.cursor.col, self.cursor.row);
        let blank = self.blank();
        match mode.unwrap_or(0) {
            0 => {
                clear_cells(&mut self.lines[row], col, self.cols, blank);
                for line in &mut self.lines[row + 1..] {
                    line.fill(blank);
                }
            }
            1 => {
                clear_cells(&mut self.lines[row], 0, col + 1, blank);
                for line in &mut self.lines[..row] {
                    line.fill(blank);
                }
            }
            2 => {
                for line in &mut self.lines {
                    line.fill(blank);
                }
            }
            3 => {
                self.dropped_lines += self.scrollback.len();
                self.scrollback.clear();
            }
            _ => {}
        }
    }

    fn erase_line(&mut self, mode: Option<u16>) {
        let (col, row) = (self.cursor.col, self.cursor.row);
        let blank = self.blank();
        let line = &mut self.lines[row];
        match mode.unwrap_or(0) {
            0 => clear_cells(line, col, self.cols, blank),
            1 => clear_cells(line, 0, col + 1, blank),
            2 => line.fill(blank),
            _ => {}
        }
    }
}

/// Erase whole characters even when the requested range cuts through a wide one.
fn clear_cells(line: &mut [TerminalCell], start: usize, end: usize, blank: TerminalCell) {
    if start == end {
        return;
    }
    let start = if start > 0 && line[start].ch == WIDE_TAIL {
        start - 1
    } else {
        start
    };
    let end = if end < line.len() && line[end].ch == WIDE_TAIL {
        end + 1
    } else {
        end
    };
    line[start..end].fill(blank);
}

/// Blank a wide character crossing a boundary before shifting part of a line.
fn clear_split(line: &mut [TerminalCell], at: usize, blank: TerminalCell) {
    if at > 0 && at < line.len() && line[at].ch == WIDE_TAIL {
        line[at - 1..=at].fill(blank);
    }
}

fn blank_line(cols: usize, style: CellStyle) -> Line {
    vec![TerminalCell { ch: ' ', style }; cols]
}

fn push_bounded(scrollback: &mut VecDeque<Line>, dropped: &mut usize, line: Line, max: usize) {
    if max == 0 {
        *dropped += 1;
        return;
    }
    if scrollback.len() == max {
        scrollback.pop_front();
        *dropped += 1;
    }
    scrollback.push_back(line);
}

/// Take the lines off the top of a screen that leave no room for its cursor in `rows`
/// rows; the cursors stay on their lines.
fn shorten(
    lines: &mut Vec<Line>,
    cursor: &mut Cursor,
    saved: &mut Cursor,
    rows: usize,
) -> Vec<Line> {
    let shift = (cursor.row + 1).saturating_sub(rows);
    cursor.row -= shift;
    saved.row = saved.row.saturating_sub(shift);
    lines.drain(..shift).collect()
}

fn fit(lines: &mut Vec<Line>, cols: usize, rows: usize) {
    lines.truncate(rows);
    for line in lines.iter_mut() {
        line.resize(cols, TerminalCell::default());
        // A wide character cut in half leaves a blank.
        if line.last().is_some_and(|c| char_width(c.ch) == 2) {
            *line.last_mut().expect("not empty") = TerminalCell::default();
        }
    }
    while lines.len() < rows {
        lines.push(blank_line(cols, CellStyle::default()));
    }
}

fn clamp_cursor(cursor: &mut Cursor, cols: usize, rows: usize) {
    cursor.col = cursor.col.min(cols - 1);
    cursor.row = cursor.row.min(rows - 1);
    cursor.pending_wrap = false;
}

/// Columns a character takes: 0 for combining marks and controls, 2 for East Asian
/// wide and fullwidth characters and emoji, 1 otherwise.
pub(crate) fn char_width(c: char) -> usize {
    let u = c as u32;
    match u {
        0 => 1,
        0x01..=0x1f | 0x7f..=0x9f => 0,
        0x1160..=0x11ff | 0xd7b0..=0xd7fb => 0,
        0x200b..=0x200f | 0x202a..=0x202e | 0x2060..=0x206f | 0xfeff => 0,
        0x302a..=0x302d | 0x3099..=0x309a => 0,
        0x1100..=0x115f
        | 0x2e80..=0x303e
        | 0x3041..=0x33ff
        | 0x3400..=0x4dbf
        | 0x4e00..=0x9fff
        | 0xa000..=0xa4cf
        | 0xac00..=0xd7a3
        | 0xf900..=0xfaff
        | 0xfe30..=0xfe4f
        | 0xff00..=0xff60
        | 0xffe0..=0xffe6
        | 0x20000..=0x3fffd => 2,
        // Emoji that Unicode makes East Asian wide (as wcwidth counts them) outside
        // the blocks above.
        0x231a..=0x231b
        | 0x2329..=0x232a
        | 0x23e9..=0x23ec
        | 0x23f0
        | 0x23f3
        | 0x25fd..=0x25fe
        | 0x2614..=0x2615
        | 0x2648..=0x2653
        | 0x267f
        | 0x2693
        | 0x26a1
        | 0x26aa..=0x26ab
        | 0x26bd..=0x26be
        | 0x26c4..=0x26c5
        | 0x26ce
        | 0x26d4
        | 0x26ea
        | 0x26f2..=0x26f3
        | 0x26f5
        | 0x26fa
        | 0x26fd
        | 0x2705
        | 0x270a..=0x270b
        | 0x2728
        | 0x274c
        | 0x274e
        | 0x2753..=0x2755
        | 0x2757
        | 0x2795..=0x2797
        | 0x27b0
        | 0x27bf
        | 0x2b1b..=0x2b1c
        | 0x2b50
        | 0x2b55
        | 0x1f004
        | 0x1f0cf
        | 0x1f18e
        | 0x1f191..=0x1f19a
        | 0x1f200..=0x1f202
        | 0x1f210..=0x1f23b
        | 0x1f240..=0x1f248
        | 0x1f250..=0x1f251
        | 0x1f260..=0x1f265
        // The emoji blocks hold symbols of text width too (🌡 U+1F321, 🛠 U+1F6E0):
        // only the wide subranges.
        | 0x1f300..=0x1f320
        | 0x1f32d..=0x1f335
        | 0x1f337..=0x1f37c
        | 0x1f37e..=0x1f393
        | 0x1f3a0..=0x1f3ca
        | 0x1f3cf..=0x1f3d3
        | 0x1f3e0..=0x1f3f0
        | 0x1f3f4
        | 0x1f3f8..=0x1f43e
        | 0x1f440
        | 0x1f442..=0x1f4fc
        | 0x1f4ff..=0x1f53d
        | 0x1f54b..=0x1f54e
        | 0x1f550..=0x1f567
        | 0x1f57a
        | 0x1f595..=0x1f596
        | 0x1f5a4
        | 0x1f5fb..=0x1f64f
        | 0x1f680..=0x1f6c5
        | 0x1f6cc
        | 0x1f6d0..=0x1f6d2
        | 0x1f6d5..=0x1f6d7
        | 0x1f6dc..=0x1f6df
        | 0x1f6eb..=0x1f6ec
        | 0x1f6f4..=0x1f6fc
        | 0x1f7e0..=0x1f7eb
        | 0x1f7f0
        | 0x1f90c..=0x1f93a
        | 0x1f93c..=0x1f945
        | 0x1f947..=0x1f9ff
        | 0x1fa70..=0x1fa7c
        | 0x1fa80..=0x1fa89
        | 0x1fa8f..=0x1fac6
        | 0x1face..=0x1fadc
        | 0x1fadf..=0x1fae9
        | 0x1faf0..=0x1faf8 => 2,
        0x0300.. if is_nonspacing_mark(c) => 0,
        _ => 1,
    }
}

const MARK_BLOCK: usize = 256;
/// The nonspacing marks of the first planes, a bit each, a block found when a character
/// of it is first asked for: a grapheme segmentation per character printed and per cell
/// painted costs several times the rest of the work.
static MARK_BLOCKS: [OnceLock<[u64; MARK_BLOCK / 64]>; 0x20000 / MARK_BLOCK] =
    [const { OnceLock::new() }; 0x20000 / MARK_BLOCK];

fn is_nonspacing_mark(c: char) -> bool {
    let at = c as usize;
    let Some(block) = MARK_BLOCKS.get(at / MARK_BLOCK) else {
        return joins_the_character_before(c);
    };
    let marks = block.get_or_init(|| {
        let first = at / MARK_BLOCK * MARK_BLOCK;
        let mut marks = [0; MARK_BLOCK / 64];
        for i in 0..MARK_BLOCK {
            let mark = char::from_u32((first + i) as u32).is_some_and(joins_the_character_before);
            marks[i / 64] |= u64::from(mark) << (i % 64);
        }
        marks
    });
    marks[at % MARK_BLOCK / 64] >> (at % 64) & 1 == 1
}

fn joins_the_character_before(c: char) -> bool {
    let spacing_but_extends_its_cluster = matches!(
        u32::from(c),
        0x09be | 0x09d7 | 0x0b3e | 0x0b57 | 0x0bbe | 0x0bd7
        | 0x0cc0 | 0x0cc2 | 0x0cc7..=0x0ccb | 0x0cd5..=0x0cd6 | 0x0d3e | 0x0d57 | 0x0dcf | 0x0ddf
        | 0x1b35 | 0x1b3b | 0x1b3d | 0x1b43..=0x1b44 | 0x1baa | 0x1bf2..=0x1bf3 | 0xa953 | 0xa9c0
        | 0xff9e..=0xff9f
        | 0x1133e | 0x1134d | 0x11357 | 0x114b0 | 0x114bd | 0x115af | 0x116b6
        | 0x11930 | 0x1193d | 0x1d165..=0x1d166 | 0x1d16d..=0x1d172
    );
    !spacing_but_extends_its_cluster
        && ["a", c.encode_utf8(&mut [0; 4])]
            .concat()
            .graphemes(false)
            .count()
            == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unfinished_csi_parameters_have_bounded_storage() {
        let mut screen = VtScreen::new(10, 3, 0);
        screen.feed(b"\x1b[31");
        for _ in 0..100 {
            screen.feed(&[b';'; 1024]);
            assert!(screen.params.len() <= 64);
            assert!(screen.params.capacity() <= 64);
        }
        screen.feed(b"mX");
        assert_eq!(screen.line(0)[0].ch, 'X');
        assert_eq!(screen.line(0)[0].style, CellStyle::default());
    }

    #[test]
    fn edits_never_leave_half_of_a_wide_character() {
        for cols in 1..=8 {
            for col in 0..cols {
                for count in 1..=cols + 1 {
                    for command in ["@", "P", "X", "K", "J", "h"] {
                        let mut screen = VtScreen::new(cols, 3, 0);
                        screen.feed("日a本b語".as_bytes());
                        screen.feed(format!("\x1b[1;{}H", col + 1).as_bytes());
                        if command == "h" {
                            screen.feed(b"\x1b[4h");
                            screen.feed("日x".as_bytes());
                        } else {
                            screen.feed(format!("\x1b[{count}{command}").as_bytes());
                        }
                        for row in 0..3 {
                            let line = screen.line(row);
                            for (i, cell) in line.iter().enumerate() {
                                if cell.ch == WIDE_TAIL {
                                    assert!(i > 0 && char_width(line[i - 1].ch) == 2);
                                    assert_eq!(cell.style, line[i - 1].style);
                                } else if char_width(cell.ch) == 2 {
                                    assert!(i + 1 < cols && line[i + 1].ch == WIDE_TAIL);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    fn text(screen: &VtScreen, row: usize) -> String {
        screen
            .line(row)
            .iter()
            .filter(|c| c.ch != WIDE_TAIL)
            .map(|c| c.ch)
            .collect::<String>()
            .trim_end()
            .to_owned()
    }

    #[test]
    fn leaving_the_alternate_screen_restores_the_main_screens_saved_cursor() {
        let mut screen = VtScreen::new(10, 6, 0);
        // A program that saves the cursor on the alternate screen (tmux, less).
        screen.feed(b"abc\x1b[?1049h\x1b[5;5H\x1b7\x1b[?1049l");
        assert_eq!(screen.cursor(), (3, 0));
        // DECSC on the main screen is still what DECRC restores there.
        screen.feed(b"\x1b[2;2H\x1b7\x1b[?1049h\x1b[4;4H\x1b7\x1b[?1049l\x1b[6;6H\x1b8");
        assert_eq!(screen.cursor(), (1, 1));
    }

    #[test]
    fn emoji_take_two_columns() {
        for c in ['🚀', '✅', '⚡', '⭐', '⌚', '🟢', '🫠', '🀄', '😀', '🤖'] {
            assert_eq!(char_width(c), 2, "{c}");
        }
        // Symbols of text width in the emoji blocks (wcwidth gives them one).
        for c in [
            'a',
            'é',
            '→',
            '★',
            '✓',
            '\u{1f6e0}',
            '\u{1f321}',
            '\u{1f549}',
            '\u{1f6f0}',
        ] {
            assert_eq!(char_width(c), 1, "{c}");
        }
        let mut screen = VtScreen::new(10, 2, 0);
        screen.feed("🚀x".as_bytes());
        assert_eq!(screen.line(0)[1].ch, WIDE_TAIL);
        assert_eq!(screen.line(0)[2].ch, 'x');
    }

    #[test]
    fn spacing_vowel_signs_and_halfwidth_sound_marks_take_a_column() {
        for c in ['\u{9be}', '\u{bbe}', 'ﾞ', 'ﾟ'] {
            assert_eq!(char_width(c), 1, "{}", c.escape_unicode());
        }
    }

    #[test]
    fn remembered_marks_are_those_segmentation_finds() {
        let codes = (0..0x20100_u32).chain(0xe0000..0xe0200);
        for c in codes.filter_map(char::from_u32) {
            let found = joins_the_character_before(c);
            assert_eq!(is_nonspacing_mark(c), found, "{}", c.escape_unicode());
        }
    }

    #[test]
    fn colon_separated_sgr_parameters_belong_to_their_attribute() {
        let mut screen = VtScreen::new(10, 2, 0);
        screen.feed(b"\x1b[1;38:2::255:128:0mX");
        let style = screen.line(0)[0].style;
        assert_eq!(style.fg, TermColor::Rgb(255, 128, 0));
        assert!(style.bold);
        screen.feed(b"\x1b[0;48:2:1:2:3;4mY");
        let style = screen.line(0)[1].style;
        assert_eq!(style.bg, TermColor::Rgb(1, 2, 3));
        assert!(style.underline);
        screen.feed(b"\x1b[0;1;4:0mZ\x1b[4:3mW\x1b[38:5:200mV");
        let line = screen.line(0);
        assert!(line[2].style.bold && !line[2].style.underline);
        assert!(line[3].style.bold && line[3].style.underline);
        assert_eq!(line[4].style.fg, TermColor::Indexed(200));
        // The semicolon forms still work.
        screen.feed(b"\x1b[0;38;2;9;8;7;1mU");
        let style = screen.line(0)[5].style;
        assert_eq!(style.fg, TermColor::Rgb(9, 8, 7));
        assert!(style.bold);
    }

    #[test]
    fn rep_repeats_the_last_character() {
        let mut screen = VtScreen::new(10, 2, 0);
        screen.feed(b"-\x1b[4b|");
        assert_eq!(text(&screen, 0), "-----|");
        screen.feed(b"\r\n\x1b[3b");
        assert_eq!(text(&screen, 1), "|||");
    }

    #[test]
    fn only_osc_0_and_2_set_the_title() {
        let mut screen = VtScreen::new(10, 2, 0);
        for string in [
            &b"\x1bP0;1|17/41\x1b\\"[..],
            b"\x1bX2;sos\x1b\\",
            b"\x1b_0;apc\x07",
        ] {
            screen.feed(string);
            assert_eq!(screen.title, "");
        }
        screen.feed(b"\x1b]2;shell\x07");
        assert_eq!(screen.title, "shell");
        assert_eq!(text(&screen, 0), "");
    }

    #[test]
    fn escape_sequences_are_not_printed() {
        let mut screen = VtScreen::new(10, 2, 0);
        // S7C1T, an intermediate run, ESC ESC, a misplaced private marker, DEL in a CSI.
        screen.feed(b"\x1b G\x1b-A\x1b\x1b[1C\x1b[1?h\x1b[1\x7fCx");
        assert_eq!(text(&screen, 0), "  x");
    }
}
