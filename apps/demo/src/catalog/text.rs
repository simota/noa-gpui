use noa_gpui_core::widgets::{
    Button, ButtonClicked, ComboBox, Container, FindBar, Label, LogLine, LogView, SearchField,
    SearchSubmitted, SecureTextField, SelectionChanged, Terminal, TerminalInput, TextChanged,
    TextField, TextSubmitted, TextView, TokenField, TokensChanged, Truncation, WebView,
    WebViewEvent, drive_find,
};
use noa_gpui_core::{
    Appearance, MeasureCx, MeasureInput, Message, Paint, PaintCx, Role, Style, UiTree, Widget,
    WidgetId,
};
use noa_gpui_scene::{Color, Size, TextLayoutId};
use noa_gpui_text::{TextAlign, TextSpan, TextStore, TextStyle};

use super::kit::{Kit, fluid_width, result_label, row_style, set_result};
use super::{Demo, DemoCx, SectionSpec};

pub const SECTIONS: [SectionSpec; 11] = [
    SectionSpec {
        title: "Label",
        lead: "Static text, single-line by default: wrap(true) wraps at the available width and \
               max_lines limits it. A single line that does not fit can be truncated at the end, \
               middle or start; selectable labels can be selected and copied.",
        guide: &[],
        build: label,
    },
    SectionSpec {
        title: "Text field",
        lead: "Single-line input with IME composition, grapheme-aware editing, selection, undo \
               and the clipboard; long text scrolls sideways. Can be read-only or disabled.",
        guide: &[
            ("[Return]", "Emits TextSubmitted."),
            ("Emits", "TextChanged."),
        ],
        build: text_field,
    },
    SectionSpec {
        title: "Secure field",
        lead: "Password input: a bullet per character, no copy or cut, and the IME kept off as \
               with macOS secure input.",
        guide: &[],
        build: secure,
    },
    SectionSpec {
        title: "Search field",
        lead: "A magnifying glass with recent searches, and a clear button.",
        guide: &[
            ("Type", "Emits TextChanged."),
            (
                "[Return]",
                "Emits SearchSubmitted and remembers the search.",
            ),
            ("[Escape]", "Clears the field."),
        ],
        build: search,
    },
    SectionSpec {
        title: "Token field",
        lead: "A text field whose text turns into tokens.",
        guide: &[
            ("[Return] or [,]", "Turns the text into a token."),
            (
                "[Backspace] or [Left] at the start",
                "Selects the last token.",
            ),
            ("[Backspace] / [Delete]", "Remove the selected token."),
            ("Emits", "TokensChanged."),
        ],
        build: tokens,
    },
    SectionSpec {
        title: "Combo box",
        lead: "Free text with a list of suggestions.",
        guide: &[
            ("Type", "Completes a matching item."),
            ("The arrow, or [Down]", "Opens the list."),
            ("Emits", "TextChanged and SelectionChanged."),
        ],
        build: combo,
    },
    SectionSpec {
        title: "Text view",
        lead: "Multi-line plain-text editing with a fixed height: wraps, follows the caret and \
               scrolls with the wheel.",
        guide: &[],
        build: text_view,
    },
    SectionSpec {
        title: "Rich text",
        lead: "One layout with spans of their own color, weight, slant, background and underline \
               (TextStore::create_rich), drawn with PaintCx::rich_text: a line of highlighted \
               code shaped once.",
        guide: &[],
        build: rich_text,
    },
    SectionSpec {
        title: "Log view",
        lead: "Many monospaced lines that keep coming, laid out only while on screen; lines can \
               have their own color and background. A FindBar searches it through drive_find.",
        guide: &[
            (
                "Scroll up",
                "Stops following; otherwise it stays at the bottom as lines arrive.",
            ),
            ("Click, [Shift] click or drag", "Selects lines."),
            ("[Cmd+C]", "Copies them."),
        ],
        build: log_view,
    },
    SectionSpec {
        title: "Terminal",
        lead: "A VT100 / xterm screen for a program in a pseudo-terminal (on desktop, \
               noa_gpui_platform::Pty): colors, cursor movement and the alternate screen of \
               full-screen programs. Here a tiny line editor answers instead of a shell.",
        guide: &[
            (
                "Type",
                "Keys become the bytes a program reads (TerminalInput).",
            ),
            ("Wheel", "Scrolls the scrollback."),
            ("Drag", "Selects."),
            (
                "[Cmd+C|Ctrl+Shift+C]",
                "Copies: Cmd+C on a Mac, Ctrl+Shift+C elsewhere.",
            ),
            (
                "[Cmd+V|Ctrl+Shift+V]",
                "Pastes: Cmd+V on a Mac, Ctrl+Shift+V elsewhere.",
            ),
        ],
        build: terminal,
    },
    SectionSpec {
        title: "Web view",
        lead: "A web page in the OS's web view or an <iframe> on the Web. The page sits above \
               everything the window draws, menus included.",
        guide: &[
            (
                "OS web view",
                "WKWebView on macOS, WebView2 on Windows, WebKitGTK on Linux X11 with the \
                 webview-linux feature.",
            ),
            (
                "Placement",
                "The platform layer places the native view over the part of the WebView widget \
                 that shows and keeps it there as the catalog scrolls, hides it with the widget \
                 and destroys it when the widget goes; the widget itself paints only a \
                 placeholder.",
            ),
            ("Emits", "WebViewEvent for navigation and title changes."),
        ],
        build: web_view,
    },
];

#[derive(Default)]
struct Echo {
    items: Vec<(WidgetId, WidgetId)>,
}

impl Echo {
    fn watch(&mut self, kit: &mut Kit, parent: WidgetId, source: WidgetId) {
        let label = result_label(kit.tree, parent, "Last event", "—");
        self.items.push((source, label));
    }
}

impl Demo for Echo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        let Some(&(_, label)) = self.items.iter().find(|(s, _)| *s == message.source) else {
            return false;
        };
        let text = if let Some(TextChanged(t)) = message.downcast_ref() {
            format!("TextChanged({t:?})")
        } else if let Some(TextSubmitted(t)) = message.downcast_ref() {
            format!("TextSubmitted({t:?})")
        } else if let Some(SearchSubmitted(t)) = message.downcast_ref() {
            format!("SearchSubmitted({t:?})")
        } else if let Some(TokensChanged(t)) = message.downcast_ref() {
            format!("TokensChanged({t:?})")
        } else if let Some(SelectionChanged(i)) = message.downcast_ref() {
            format!("SelectionChanged({i})")
        } else {
            return false;
        };
        set_result(cx.tree, label, "Last event", text);
        true
    }
}

fn label(kit: &mut Kit) -> Box<dyn Demo> {
    let body = kit.card("`Label::new(\"The quick brown fox jumps\")`");
    kit.tree
        .insert(Some(body), Label::new("The quick brown fox jumps"));
    let sizes =
        kit.card("`Label::new(\"17 px text\").font_size(17.0)` The sizes are 12, 14, 17 and 24.");
    for px in [12.0, 14.0, 17.0, 24.0] {
        kit.tree.insert(
            Some(sizes),
            Label::new(format!("{px} px text")).font_size(px),
        );
    }
    let weights =
        kit.card("`Label::new(\"Semibold 600\").weight(600)` The weights are 400, 600 and 700.");
    for (weight, name) in [
        (400, "Regular 400"),
        (600, "Semibold 600"),
        (700, "Bold 700"),
    ] {
        kit.tree
            .insert(Some(weights), Label::new(name).weight(weight));
    }
    let colors = kit.card(
        "`Label::new(text).color(Role::Accent)` · `Label::new(text)\n\
         .color(Color::hex(0xd6455d))` The roles are Text, Muted and Accent.",
    );
    for (color, name) in [
        (Paint::from(Role::Text), "Role::Text"),
        (Role::Muted.into(), "Role::Muted"),
        (Role::Accent.into(), "Role::Accent"),
        (Color::hex(0xd6455d).into(), "Color #d6455d"),
    ] {
        kit.tree.insert(Some(colors), Label::new(name).color(color));
    }
    let wrapped = kit.card("`Label::new(text).wrap(true)`");
    kit.tree.insert(
        Some(wrapped),
        Label::new(
            "Wrapped text breaks at the card's width. Long paragraphs reflow when the window \
             is resized, and only the affected labels are measured again.",
        )
        .wrap(true),
    );
    let unicode = kit.card("Unicode");
    // The web build bundles only a Latin font. Native builds fall back to system
    // fonts for CJK.
    #[cfg(not(target_arch = "wasm32"))]
    kit.tree
        .insert(Some(unicode), Label::new("日本語のテキスト"));
    kit.tree
        .insert(Some(unicode), Label::new("Ünïcödé · Ελληνικά · Кириллица"));
    let truncated = kit.card(
        "`Label::new(path)\n\
         .truncation(Truncation::Middle)` The lines are Tail, Middle and Head.",
    );
    for mode in [Truncation::Tail, Truncation::Middle, Truncation::Head] {
        kit.tree.insert(
            Some(truncated),
            Label::new(format!(
                "{mode:?}: /Users/noa/Documents/Projects/noa-gpui/README.md"
            ))
            .truncation(mode),
        );
    }
    let aligned = kit.card(
        "`Label::new(text)\n\
         .align(TextAlign::Center)` The second label is End.",
    );
    for align in [TextAlign::Center, TextAlign::End] {
        kit.tree.insert(
            Some(aligned),
            Label::new(format!(
                "{align:?}-aligned:\nthe lines line up\nwith each other"
            ))
            .align(align),
        );
    }
    let lines = kit.card("`Label::new(text).max_lines(2)`");
    kit.tree.insert(
        Some(lines),
        Label::new(
            "Only two lines are shown. The rest of this long description is cut, and the \
             second line ends with an ellipsis.",
        )
        .max_lines(2),
    );
    let selectable = kit
        .card("`Label::new(text).selectable(true)` Drag or double-click, then press Cmd/Ctrl+C.");
    kit.tree.insert(
        Some(selectable),
        Label::new("Order #2026-1112-0042 · Tracking 1Z999AA10123456784")
            .selectable(true)
            .wrap(true),
    );
    Box::new(())
}

fn text_field(kit: &mut Kit) -> Box<dyn Demo> {
    let mut echo = Echo::default();
    let empty = kit.card(
        "`TextField::new(placeholder, 240.0)` · `message.downcast_ref::<TextSubmitted>()` \
             Return sends the message.",
    );
    let field = kit
        .tree
        .insert(Some(empty), TextField::new("Type here (IME works)", 240.0));
    kit.tree.set_accessible_label(field, "Sample text");
    echo.watch(kit, empty, field);
    let filled = kit.card(
        "`tree.update::<TextField, _>(field, |f, cx| f.set_text(cx, \"Ada Lovelace\"))` A \
         narrow field, 120 px wide, scrolls sideways.",
    );
    let prefilled = kit.tree.insert(Some(filled), TextField::new("Name", 240.0));
    kit.tree.set_accessible_label(prefilled, "Name");
    kit.tree
        .update::<TextField, _>(prefilled, |f, cx| f.set_text(cx, "Ada Lovelace"));
    let narrow = kit.tree.insert(Some(filled), TextField::new("Code", 120.0));
    kit.tree.set_accessible_label(narrow, "Code");
    kit.tree.update::<TextField, _>(narrow, |f, cx| {
        f.set_text(cx, "A value much longer than the field")
    });
    let states = kit
        .card("`TextField::new(\"\", 240.0).read_only(true)` · `tree.set_enabled(field, false)`");
    let read_only = kit
        .tree
        .insert(Some(states), TextField::new("", 240.0).read_only(true));
    kit.tree.set_accessible_label(read_only, "Read-only text");
    kit.tree.update::<TextField, _>(read_only, |f, cx| {
        f.set_text(cx, "Read-only: select and copy")
    });
    let disabled = kit.tree.insert(Some(states), TextField::new("", 240.0));
    kit.tree.set_accessible_label(disabled, "Disabled text");
    kit.tree
        .update::<TextField, _>(disabled, |f, cx| f.set_text(cx, "Disabled"));
    kit.tree.set_enabled(disabled, false);
    Box::new(echo)
}

fn secure(kit: &mut Kit) -> Box<dyn Demo> {
    let mut echo = Echo::default();
    let card = kit.card("`SecureTextField::new(\"Password\", 240.0)`");
    let field = kit
        .tree
        .insert(Some(card), SecureTextField::new("Password", 240.0));
    kit.tree.set_accessible_label(field, "Password");
    echo.watch(kit, card, field);
    Box::new(echo)
}

fn search(kit: &mut Kit) -> Box<dyn Demo> {
    let mut echo = Echo::default();
    let card =
        kit.card("`SearchField::new(\"Search\", 240.0)` Press the magnifier for recent searches.");
    let field = kit
        .tree
        .insert(Some(card), SearchField::new("Search", 240.0));
    kit.tree.set_accessible_label(field, "Search");
    echo.watch(kit, card, field);
    let square = kit.card(
        "`SearchField::new(\"Search\", 240.0)\n\
         .capsule(false)` It has the corners of a text field.",
    );
    let field = kit.tree.insert(
        Some(square),
        SearchField::new("Search", 240.0).capsule(false),
    );
    kit.tree
        .set_accessible_label(field, "Search, square corners");
    echo.watch(kit, square, field);
    Box::new(echo)
}

fn tokens(kit: &mut Kit) -> Box<dyn Demo> {
    let mut echo = Echo::default();
    let card = kit.card(
        "`TokenField::new(\"Add tags\", 264.0)\n\
         .with_tokens([\"rust\", \"gpu\", \"ui\"])`",
    );
    let field = kit.tree.insert(
        Some(card),
        TokenField::new("Add tags", 264.0).with_tokens(["rust", "gpu", "ui"]),
    );
    fluid_width(kit.tree, 264.0, field);
    kit.tree.set_accessible_label(field, "Tags");
    echo.watch(kit, card, field);
    let empty = kit.card("Empty: the placeholder shows until the first token");
    let field = kit
        .tree
        .insert(Some(empty), TokenField::new("Recipients", 264.0));
    fluid_width(kit.tree, 264.0, field);
    kit.tree.set_accessible_label(field, "Recipients");
    echo.watch(kit, empty, field);
    Box::new(echo)
}

fn combo(kit: &mut Kit) -> Box<dyn Demo> {
    let mut echo = Echo::default();
    let card = kit.card("`ComboBox::new(items, 240.0)` Try typing “ap”.");
    let field = kit.tree.insert(
        Some(card),
        ComboBox::new(
            ["Apple", "Apricot", "Banana", "Blueberry", "Cherry", "Grape"],
            240.0,
        )
        .placeholder("Fruit"),
    );
    kit.tree.set_accessible_label(field, "Fruit");
    echo.watch(kit, card, field);
    Box::new(echo)
}

fn text_view(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.wide_card("`TextView::new(160.0).width(380.0)`", 420.0);
    let view = kit
        .tree
        .insert(Some(card), TextView::new(160.0).width(380.0));
    fluid_width(kit.tree, 380.0, view);
    kit.tree.set_accessible_label(view, "Notes");
    kit.tree.update::<TextView, _>(view, |v, cx| {
        v.set_text(
            cx,
            "A text view edits plain text over many lines.\n\nIt wraps at its width and keeps \
             a fixed height, so longer text scrolls: type past the bottom and the view follows \
             the caret, or use the wheel.\n\nSelection, undo, the clipboard and IME composition \
             work as in the text field.\n\nLine 8\nLine 9\nLine 10\nLine 11\nLine 12",
        )
    });
    let read_only = kit.card("`TextView::new(80.0).width(240.0)\n.read_only(true)`");
    let view = kit.tree.insert(
        Some(read_only),
        TextView::new(80.0).width(240.0).read_only(true),
    );
    fluid_width(kit.tree, 240.0, view);
    kit.tree.set_accessible_label(view, "Read-only notes");
    kit.tree.update::<TextView, _>(view, |v, cx| {
        v.set_text(
            cx,
            "Read-only text can be selected and copied but not changed.",
        )
    });
    Box::new(())
}

struct LogDemo {
    bar: WidgetId,
    log: WidgetId,
    add: WidgetId,
    copy: WidgetId,
    status: WidgetId,
    added: usize,
    appearance: Appearance,
}

fn log_line(i: usize, appearance: Appearance) -> LogLine {
    let dark = appearance == Appearance::Dark;
    match i % 7 {
        3 => LogLine::new(format!("{i:05} WARN  slow response from db (812 ms)")).color(if dark {
            Color::hex(0xf2b84b)
        } else {
            Color::hex(0x8a5300)
        }),
        6 => LogLine::new(format!("{i:05} ERROR connection refused: redis:6379"))
            .color(if dark {
                Color::hex(0xff7a80)
            } else {
                Color::hex(0xb80012)
            })
            .background(if dark {
                Color::hex(0xff453a).with_alpha(0.14)
            } else {
                Color::hex(0xd70015).with_alpha(0.08)
            }),
        _ => LogLine::new(format!("{i:05} INFO  GET /api/items 200 4ms")),
    }
}

impl LogDemo {
    fn lines_held(&self, tree: &UiTree) -> usize {
        tree.get::<LogView>(self.log).map_or(0, LogView::line_count)
    }
}

impl Demo for LogDemo {
    fn after_input(&mut self, tree: &mut UiTree) {
        let appearance = tree.theme().appearance;
        if appearance != self.appearance {
            self.appearance = appearance;
            let count = self.added;
            tree.update::<LogView, _>(self.log, |l, cx| {
                l.clear(cx);
                l.extend(cx, (0..count).map(|i| log_line(i, appearance)));
            });
        }
    }

    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if message.downcast_ref::<ButtonClicked>().is_some() {
            if message.source == self.add {
                let from = self.added;
                let appearance = cx.tree.theme().appearance;
                self.added += 100;
                cx.tree.update::<LogView, _>(self.log, |l, cx| {
                    l.extend(cx, (from..from + 100).map(|i| log_line(i, appearance)))
                });
                let lines = format!("{} lines", self.lines_held(cx.tree));
                set_result(cx.tree, self.status, "Status", lines);
                return true;
            }
            if message.source == self.copy {
                let text = cx.tree.get::<LogView>(self.log).map(LogView::all_text);
                if let Some(text) = text {
                    cx.tree.clipboard().write_text(&text);
                    let copied = format!("copied {} lines", self.lines_held(cx.tree));
                    set_result(cx.tree, self.status, "Status", copied);
                }
                return true;
            }
        }
        drive_find(cx.tree, self.bar, self.log, message)
    }
}

fn log_view(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.wide_card(
        "`LogView::new().max_lines(10_000)` · `FindBar::new()` · `drive_find(tree, bar, log, \
         message)` The call connects the bar to the log.",
        560.0,
    );
    let strip = kit.scrolling_box(card);
    let bar = kit.tree.insert(Some(strip), FindBar::new());
    let added = 2_000;
    let appearance = kit.tree.theme().appearance;
    let log = kit.tree.insert(
        Some(strip),
        LogView::new()
            .max_lines(10_000)
            .height(200.0)
            .width(524.0)
            .lines((0..added).map(|i| log_line(i, appearance))),
    );
    kit.tree.set_accessible_label(log, "Server log");
    let actions = kit.tree.insert(Some(card), Container::new(row_style(8.0)));
    let add = kit.tree.insert(Some(actions), Button::new("Add 100 lines"));
    let copy = kit.tree.insert(Some(actions), Button::new("Copy all"));
    let status = result_label(kit.tree, card, "Status", "2000 lines");
    Box::new(LogDemo {
        bar,
        log,
        add,
        copy,
        status,
        added,
        appearance,
    })
}

const PROMPT: &[u8] = b"\x1b[1;32mdemo\x1b[0m:\x1b[1;34m~\x1b[0m$ ";

struct TerminalDemo {
    term: WidgetId,
    line: String,
}

impl TerminalDemo {
    fn reply(&mut self) -> Vec<u8> {
        let line = std::mem::take(&mut self.line);
        let mut out = b"\r\n".to_vec();
        match line.trim() {
            "" => {}
            "colors" => {
                for i in 0..16 {
                    out.extend(format!("\x1b[48;5;{i}m  ").bytes());
                }
                out.extend(b"\x1b[0m\r\n");
            }
            "clear" => out.extend(b"\x1b[H\x1b[2J"),
            text => out.extend(format!("you typed \x1b[1m{text}\x1b[0m\r\n").bytes()),
        }
        out.extend_from_slice(PROMPT);
        out
    }
}

impl Demo for TerminalDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if message.source != self.term {
            return false;
        }
        let Some(TerminalInput(bytes)) = message.downcast_ref() else {
            return true;
        };
        let mut echo = Vec::new();
        for &b in bytes {
            match b {
                b'\r' => echo.extend(self.reply()),
                0x7f if self.line.pop().is_some() => echo.extend(b"\x08 \x08"),
                3 => {
                    self.line.clear();
                    echo.extend(b"^C\r\n");
                    echo.extend_from_slice(PROMPT);
                }
                0x20..=0x7e => {
                    self.line.push(b as char);
                    echo.push(b);
                }
                _ => {}
            }
        }
        cx.tree
            .update::<Terminal, _>(self.term, |t, cx| t.feed(cx, &echo));
        true
    }
}

fn terminal(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.wide_card(
        "`Terminal::new().rows(12)` · `tree.update::<Terminal, _>(terminal, |t, cx| \
         t.feed(cx, bytes))` · `message.downcast_ref::<TerminalInput>()`",
        640.0,
    );
    let term = kit.tree.insert(Some(card), Terminal::new().rows(12));
    kit.tree.set_accessible_label(term, "Shell");
    let banner = "\x1b[1mnoa-gpui terminal\x1b[0m  \x1b[2m(type a line, `colors` or `clear`)\x1b[0m\r\n\
                  \x1b[31mred\x1b[0m \x1b[32mgreen\x1b[0m \x1b[33myellow\x1b[0m \
                  \x1b[34mblue\x1b[0m \x1b[38;2;255;128;0mtrue color\x1b[0m \x1b[7m inverse \x1b[0m \
                  \x1b[4munderline\x1b[0m 日本語\r\n";
    kit.tree.update::<Terminal, _>(term, |t, cx| {
        t.feed(cx, banner.as_bytes());
        t.feed(cx, PROMPT);
    });
    Box::new(TerminalDemo {
        term,
        line: String::new(),
    })
}

/// A line of code highlighted by hand, as a syntax highlighter would.
struct CodeLine {
    /// The layout with the theme colors, appearance and width it was made with.
    shaped: Option<(TextLayoutId, [Color; 2], Appearance, f32)>,
}

impl CodeLine {
    const TEXT: &str = "fn greet(name: &str) -> String { todo!() }";

    fn text_style(text: &mut TextStore) -> TextStyle {
        TextStyle::new(14.0).family(text.font_family("monospace"))
    }
}

impl Widget for CodeLine {
    fn style(&self) -> Style {
        Style::default()
    }

    fn measures(&self) -> bool {
        true
    }

    /// The line at its own width, wrapped when its card is narrower.
    fn measure(&mut self, cx: &mut MeasureCx, input: MeasureInput) -> Size {
        let style = Self::text_style(cx.text);
        let layout = cx
            .text
            .create_rich(Self::TEXT, &[], style, input.wrap_width());
        let size = cx.text.size(layout);
        cx.text.remove(layout);
        size
    }

    fn paint(&mut self, cx: &mut PaintCx) {
        let theme = cx.theme();
        let appearance = theme.appearance;
        let colors = [theme.color(Role::Accent), theme.color(Role::Muted)];
        let [accent, muted] = colors;
        let width = cx.bounds().width;
        if let Some((layout, made_with, made_for, made_at)) = self.shaped
            && (made_with != colors || made_for != appearance || made_at != width)
        {
            cx.text_store().remove(layout);
            self.shaped = None;
        }
        let (layout, ..) = *self.shaped.get_or_insert_with(|| {
            let string = if appearance == Appearance::Dark {
                Color::hex(0x6fd98a)
            } else {
                Color::hex(0x16793b)
            };
            let spans = [
                TextSpan::new(0..2).color(accent).weight(700),
                TextSpan::new(3..8).weight(600),
                TextSpan::new(15..19).color(string).italic(true),
                TextSpan::new(24..30).color(accent).underline(accent),
                TextSpan::new(33..40)
                    .color(muted)
                    .background(muted.with_alpha(0.18)),
            ];
            let style = Self::text_style(cx.text_store());
            let layout = cx
                .text_store()
                .create_rich(Self::TEXT, &spans, style, Some(width));
            (layout, colors, appearance, width)
        });
        let color = cx.theme().color(Role::Text);
        cx.rich_text(cx.bounds(), layout, color);
    }

    fn removed(&mut self, text: &mut TextStore) {
        if let Some((layout, ..)) = self.shaped.take() {
            text.remove(layout);
        }
    }
}

fn rich_text(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.card(
        "`store.create_rich(\n\
         text, &spans, style, Some(width))` The store is the window's TextStore. The text \
         wraps at the width.",
    );
    kit.tree.insert(Some(card), CodeLine { shaped: None });
    Box::new(())
}

const WEB_HOME: &str = "https://example.com";

struct WebViewDemo {
    web: WidgetId,
    back: WidgetId,
    forward: WidgetId,
    reload: WidgetId,
    home: WidgetId,
    status: WidgetId,
}

impl Demo for WebViewDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if message.source == self.web {
            let text = match message.downcast_ref::<WebViewEvent>() {
                Some(WebViewEvent::Navigated(url)) => format!("Navigated({url:?})"),
                Some(WebViewEvent::Loaded(url)) => format!("Loaded({url:?})"),
                Some(WebViewEvent::TitleChanged(title)) => format!("TitleChanged({title:?})"),
                None => return true,
            };
            set_result(cx.tree, self.status, "Last event", text);
            return true;
        }
        let source = message.source;
        let buttons = [self.back, self.forward, self.reload, self.home];
        if message.downcast_ref::<ButtonClicked>().is_none() || !buttons.contains(&source) {
            return false;
        }
        let action = if source == self.back {
            cx.tree
                .update::<WebView, _>(self.web, |w, cx| w.go_back(cx));
            "go_back"
        } else if source == self.forward {
            cx.tree
                .update::<WebView, _>(self.web, |w, cx| w.go_forward(cx));
            "go_forward"
        } else if source == self.reload {
            cx.tree.update::<WebView, _>(self.web, |w, cx| w.reload(cx));
            "reload"
        } else {
            cx.tree
                .update::<WebView, _>(self.web, |w, cx| w.load_url(cx, WEB_HOME));
            "load example.com"
        };
        set_result(cx.tree, self.status, "Last event", action);
        true
    }
}

fn web_view(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.wide_card(
        "`WebView::new(\"https://example.com\").height(320.0)` · `tree.update::<WebView, \
         _>(web, |w, cx| w.go_back(cx))` · `tree.update::<WebView, _>(web, |w, cx| \
         w.load_url(cx, url))` · `message.downcast_ref::<WebViewEvent>()` Call go_forward and \
         reload as go_back.",
        640.0,
    );
    let row = kit.tree.insert(Some(card), Container::new(row_style(8.0)));
    let back = kit.tree.insert(Some(row), Button::new("Back"));
    let forward = kit.tree.insert(Some(row), Button::new("Forward"));
    let reload = kit.tree.insert(Some(row), Button::new("Reload"));
    let home = kit.tree.insert(Some(row), Button::new("example.com"));
    let web = kit
        .tree
        .insert(Some(card), WebView::new(WEB_HOME).height(320.0));
    let status = result_label(kit.tree, card, "Last event", "—");
    Box::new(WebViewDemo {
        web,
        back,
        forward,
        reload,
        home,
        status,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::Assets;
    use crate::catalog::Catalog;
    use noa_gpui_core::widgets::ScrollView;
    use noa_gpui_platform::Screen;
    use noa_gpui_scene::ImageId;
    use noa_gpui_text::FontOptions;

    #[test]
    fn text_cards_fit_at_320px_and_label_their_readouts() {
        let mut next = 0;
        let assets = Assets::generate(|_, _, _| {
            next += 1;
            ImageId(next)
        });
        let mut catalog = Catalog::new(&assets);
        let mut text = TextStore::new(FontOptions {
            locale: "en-US".into(),
            load_system_fonts: false,
        });
        Screen::prepare(&mut catalog, Size::new(320.0, 640.0), &mut text);

        let view = catalog.tree.window_rect(catalog.scroll).unwrap();
        let start = catalog.section_index(SECTIONS[0].title).unwrap();
        let sections =
            catalog.tree.children(catalog.scroll)[start..start + SECTIONS.len()].to_vec();
        for (spec, &section) in SECTIONS.iter().zip(&sections) {
            let grid = *catalog.tree.children(section).last().unwrap();
            for &card in catalog.tree.children(grid) {
                let r = catalog.tree.window_rect(card).unwrap();
                assert!(
                    r.right() <= view.right() + 0.5,
                    "{}: card ends at {:.1}, past viewport {:.1}",
                    spec.title,
                    r.right(),
                    view.right()
                );
                let mut walk = catalog.tree.children(card).to_vec();
                while let Some(id) = walk.pop() {
                    if catalog.tree.is_hidden(id) {
                        continue;
                    }
                    let child = catalog.tree.window_rect(id).unwrap();
                    assert!(
                        child.right() <= r.right() + 0.5,
                        "{}: child {id:?} ends at {:.1}, past card {:.1}",
                        spec.title,
                        child.right(),
                        r.right()
                    );
                    if catalog.tree.get::<ScrollView>(id).is_none() {
                        walk.extend_from_slice(catalog.tree.children(id));
                    }
                }
            }
        }

        let mut labels = Vec::new();
        let mut stack = sections;
        while let Some(id) = stack.pop() {
            if let Some(l) = catalog.tree.get::<Label>(id) {
                labels.push(l.text().to_owned());
            }
            stack.extend_from_slice(catalog.tree.children(id));
        }
        assert!(
            !labels.iter().any(|t| t == "—"),
            "text cards should not show bare unlabelled dashes"
        );
        assert!(
            labels.iter().any(|t| t == "Last event: —"),
            "text cards should label event readouts"
        );
        assert!(
            labels.iter().any(|t| t == "Status: 2000 lines"),
            "log view should report line count"
        );
    }
}
