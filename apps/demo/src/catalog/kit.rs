use noa_gpui_core::style::{
    AlignItems, Display, FlexDirection, FlexWrap, LengthPercentage, Rect as LayoutRect,
    RepetitionCount, Size as LayoutSize, auto, fr, length, minmax, percent, repeat,
};
use noa_gpui_core::widgets::{
    Container, DisclosureGroup, GroupBox, Kbd, Label, ScrollView, ScrollerStyle, Separator,
};
use noa_gpui_core::{
    Event, EventCx, Key, Length, MeasureCx, MeasureInput, PaintCx, PointerButton, Role, Shortcut,
    Style, StylePatch, UiTree, Widget, WidgetId,
};
use noa_gpui_scene::{Border, Rect, Size, TextLayoutId};
use noa_gpui_text::{TextStore, TextStyle};

use crate::assets::Assets;
use crate::header::{HEADER_BUTTON, HEADER_FOCUS, HEADER_PAD, ON_HEADER, ON_HEADER_MUTED};

pub const DIVIDER: Role = Role::Separator;

pub struct Kit<'a> {
    pub tree: &'a mut UiTree,
    pub assets: &'a Assets,
    pub grid: WidgetId,
    /// Wakes the event loop, for sections that load in the background (`None` when
    /// drawing without a window).
    pub waker: Option<noa_gpui_platform::Waker>,
    /// The cards' captions, which name the API they show: the command palette finds
    /// the section by them.
    pub captions: Vec<String>,
    /// The cards made, each with the widest it grows to (see [`fit_card`]).
    pub cards: Vec<(WidgetId, f32)>,
}

impl Kit<'_> {
    /// Returns the content box.
    pub fn card(&mut self, caption: &str) -> WidgetId {
        self.wide_card(caption, CARD_WIDTH)
    }

    /// A card as wide as the row up to `width`, and never narrower than what it holds:
    /// what is wider than the window scrolls sideways with the page.
    pub fn wide_card(&mut self, caption: &str, width: f32) -> WidgetId {
        self.captions.push(caption.to_owned());
        let content = card_sized(self.tree, self.grid, caption, width);
        let card = self.tree.parent(content).expect("a card holds its content");
        self.cards.push((card, width));
        content
    }
}

impl Kit<'_> {
    /// A [`wide_card`](Self::wide_card) whose content is as wide as it is made and no
    /// less: in a window narrower than that, the content scrolls sideways inside the
    /// card instead of pushing the card (and the page) wider than the window.
    pub fn scrolling_card(&mut self, caption: &str, width: f32) -> WidgetId {
        let card = self.wide_card(caption, width);
        self.scrolling_box(card)
    }

    /// A horizontal scroll strip inside an existing card: wide content scrolls sideways
    /// with a visible bar when the card narrows, while siblings (such as a result line)
    /// stay pinned to the card's width below it.
    pub fn scrolling_box(&mut self, card: WidgetId) -> WidgetId {
        // A flex basis of nothing, grown to the row, keeps the scrolling content from
        // setting the card's least width.
        let row = self.tree.insert(
            Some(card),
            Container::new(Style {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::STRETCH,
                size: LayoutSize {
                    width: percent(1.0),
                    height: auto(),
                },
                ..Default::default()
            }),
        );
        let scroll = self.tree.insert(
            Some(row),
            ScrollView::new(Style {
                flex_direction: FlexDirection::Column,
                flex_basis: length(0.0),
                flex_grow: 1.0,
                min_size: LayoutSize {
                    width: length(0.0),
                    height: auto(),
                },
                ..Default::default()
            })
            .horizontal(true)
            .vertical(false)
            .scroller_style(ScrollerStyle::Legacy),
        );
        self.tree.insert(
            Some(scroll),
            Container::new(Style {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::START,
                gap: gap(0.0, 8.0),
                ..Default::default()
            }),
        )
    }
}

/// A muted, wrapping line reporting an example's latest event or state (`label: value`).
pub fn result_label(tree: &mut UiTree, parent: WidgetId, label: &str, value: &str) -> WidgetId {
    tree.insert(
        Some(parent),
        Label::new(format!("{label}: {value}"))
            .font_size(12.0)
            .color(Role::Muted)
            .wrap(true),
    )
}

/// Updates a [`result_label`] keeping its `label:` prefix.
pub fn set_result(tree: &mut UiTree, id: WidgetId, label: &str, value: impl std::fmt::Display) {
    let text = format!("{label}: {value}");
    tree.update::<Label, _>(id, |l, cx| l.set_text(cx, text));
}

/// Makes `widget`'s width a maximum of `max` points: it is as wide as its row, up to
/// that, so a field sized for a wide window shrinks with a narrow card.
pub fn fluid_width(tree: &mut UiTree, max: f32, widget: WidgetId) {
    let mut style = StylePatch::EMPTY;
    style.width = Some(Length::Percent(1.0));
    style.max_width = Some(Length::Px(max));
    tree.set_inline_style(widget, style);
}

/// The width of a card, which a row of cards wraps by.
pub const CARD_WIDTH: f32 = 300.0;
/// The space between cards, across and down.
pub const CARD_GAP: f32 = 16.0;

/// Sizes `card` as wide as its row, up to `max` (`None`: the whole row, as in a window
/// with room for one column only), and no narrower than what it holds needs: a flex
/// basis rather than a width, which would let the card shrink past its content.
pub fn fit_card(tree: &mut UiTree, card: WidgetId, max: Option<f32>) {
    let mut style = StylePatch::EMPTY;
    style.width = Some(Length::Auto);
    style.flex_basis = Some(Length::Percent(1.0));
    style.max_width = max.map(Length::Px);
    tree.set_inline_style(card, style);
}

pub type GuideEntry = (&'static str, &'static str);

const LEAD_WIDTH: f32 = 720.0;
const GUIDE_COLUMN: f32 = 260.0;
const GUIDE_COLUMN_GAP: f32 = 24.0;
const GUIDE_ROWS_SHOWN_UNFOLDED: usize = 3;
pub const FIRST_CARD_STARTS_WITHIN_THIS_SHARE_OF_THE_WINDOW: f32 = 0.6;

pub struct Section {
    pub section: WidgetId,
    pub grid: WidgetId,
    pub guide: Option<FoldingGuide>,
}

pub struct FoldingGuide {
    section: WidgetId,
    unfolded_in: WidgetId,
    pub fold: WidgetId,
    pub entries: WidgetId,
    entry_count: usize,
    folded: bool,
    pushed_the_first_card_too_low_in: Option<Size>,
    left_the_first_card_in_place_in: Option<Size>,
}

impl FoldingGuide {
    pub fn folds_in(&self, room: Size) -> bool {
        let columns = (room.width + GUIDE_COLUMN_GAP) / (GUIDE_COLUMN + GUIDE_COLUMN_GAP);
        let rows_shown = (columns as usize).max(1) * GUIDE_ROWS_SHOWN_UNFOLDED;
        let too_tall = self
            .pushed_the_first_card_too_low_in
            .is_some_and(|known| room.width <= known.width && room.height <= known.height);
        self.entry_count > rows_shown || too_tall
    }

    pub fn pushes_the_first_card_too_low(
        &mut self,
        tree: &UiTree,
        section_top: f32,
        room: Size,
    ) -> bool {
        let fits = self
            .left_the_first_card_in_place_in
            .is_some_and(|known| room.width >= known.width && room.height >= known.height);
        if self.folded || fits {
            return false;
        }
        let cards = *tree
            .children(self.section)
            .last()
            .expect("a section ends with its cards");
        let (Some(section), Some(card)) = (
            tree.window_rect(self.section),
            tree.children(cards)
                .first()
                .and_then(|&c| tree.window_rect(c)),
        ) else {
            return false;
        };
        let lowest = FIRST_CARD_STARTS_WITHIN_THIS_SHARE_OF_THE_WINDOW * room.height;
        let too_low = section_top + card.y - section.y > lowest;
        if too_low {
            self.pushed_the_first_card_too_low_in = Some(room);
        } else {
            self.left_the_first_card_in_place_in = Some(room);
        }
        too_low
    }
}

pub fn section(
    tree: &mut UiTree,
    parent: WidgetId,
    title: &str,
    lead: &str,
    guide: &[GuideEntry],
) -> Section {
    let section = tree.insert(
        Some(parent),
        Container::new(Style {
            flex_direction: FlexDirection::Column,
            gap: gap(0.0, 8.0),
            flex_shrink: 0.0,
            ..Default::default()
        }),
    );
    tree.insert(
        Some(section),
        Label::new(title).font_size(24.0).weight(700).wrap(true),
    );
    let text_box = tree.insert(
        Some(section),
        Container::new(Style {
            flex_direction: FlexDirection::Column,
            gap: gap(0.0, 12.0),
            padding: LayoutRect {
                left: zero(),
                right: zero(),
                top: zero(),
                bottom: length(8.0),
            },
            ..Default::default()
        }),
    );
    let lead = tree.insert(Some(text_box), Label::new(lead).wrap(true));
    fluid_width(tree, LEAD_WIDTH, lead);
    let guide = (!guide.is_empty()).then(|| guide_in(tree, section, text_box, guide));
    // Each card is as tall as what it holds, its caption right under its example:
    // stretching the cards of a line to the tallest left short examples in large
    // empty boxes.
    let grid = tree.insert(
        Some(section),
        Container::new(Style {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::START,
            gap: gap(CARD_GAP, CARD_GAP),
            ..Default::default()
        }),
    );
    Section {
        section,
        grid,
        guide,
    }
}

fn guide_in(
    tree: &mut UiTree,
    section: WidgetId,
    parent: WidgetId,
    guide: &[GuideEntry],
) -> FoldingGuide {
    let glyphs = tree.shortcut_glyphs();
    let unfolded_in = tree.insert(
        Some(parent),
        Container::new(Style {
            flex_direction: FlexDirection::Column,
            ..Default::default()
        }),
    );
    let title = match guide.len() {
        1 => "Guide · 1 entry".to_owned(),
        entries => format!("Guide · {entries} entries"),
    };
    let fold = tree.insert(Some(unfolded_in), DisclosureGroup::new(title));
    tree.set_hidden(fold, true);
    let entries = tree.insert(
        Some(unfolded_in),
        Container::new(Style {
            display: Display::Grid,
            grid_template_columns: vec![repeat(
                RepetitionCount::AutoFill,
                vec![minmax(length(GUIDE_COLUMN), fr(1.0))],
            )],
            align_items: AlignItems::START,
            gap: gap(GUIDE_COLUMN_GAP, 12.0),
            ..Default::default()
        }),
    );
    for &(action, effect) in guide {
        let entry = tree.insert(
            Some(entries),
            Container::new(Style {
                flex_direction: FlexDirection::Column,
                gap: gap(0.0, 2.0),
                min_size: LayoutSize {
                    width: length(0.0),
                    height: auto(),
                },
                ..Default::default()
            }),
        );
        let keys_and_words = tree.insert(Some(entry), Container::new(row_style(4.0)));
        for (index, piece) in action.split(['[', ']']).enumerate() {
            if index % 2 == 1 {
                let shortcut = shortcut_written(piece, glyphs)
                    .expect("a guide writes keys as `shortcut_written` reads them");
                let keys = guide_keycaps(shortcut, glyphs);
                let names: Vec<&str> = keys.iter().map(|key| key.name.as_str()).collect();
                let keycaps = Kbd::new(keys.iter().map(|key| key.keycap.as_str()));
                let keycaps = tree.insert(Some(keys_and_words), keycaps);
                tree.set_accessible_label(keycaps, names.join("+"));
            } else if !piece.trim().is_empty() {
                tree.insert(
                    Some(keys_and_words),
                    Label::new(piece.trim())
                        .font_size(13.0)
                        .weight(600)
                        .wrap(true),
                );
            }
        }
        tree.insert(
            Some(entry),
            Label::new(effect)
                .font_size(13.0)
                .color(Role::Muted)
                .wrap(true),
        );
    }
    FoldingGuide {
        section,
        unfolded_in,
        fold,
        entries,
        entry_count: guide.len(),
        folded: false,
        pushed_the_first_card_too_low_in: None,
        left_the_first_card_in_place_in: None,
    }
}

pub fn fold_guide(tree: &mut UiTree, guide: &mut FoldingGuide, folded: bool) {
    if folded == guide.folded {
        return;
    }
    let entries = tree
        .take_subtree(guide.entries)
        .expect("a guide keeps its entries");
    let home = if folded {
        guide.fold
    } else {
        guide.unfolded_in
    };
    guide.entries = tree.insert_subtree(Some(home), entries);
    tree.set_hidden(guide.fold, !folded);
    guide.folded = folded;
}

pub fn words_of_action(action: &str) -> String {
    let words: Vec<&str> = action.split(['[', ']']).step_by(2).collect();
    words.join(" ")
}

pub fn shortcut_written(keys: &str, glyphs: bool) -> Option<Shortcut> {
    let keys = match keys.split_once('|') {
        Some((on_apple, _)) if glyphs => on_apple,
        Some((_, elsewhere)) => elsewhere,
        None => keys,
    };
    let mut shortcut = Shortcut::key(Key::Other);
    for name in keys.split('+') {
        match name {
            "Cmd" => shortcut.command = true,
            "Ctrl" => shortcut.ctrl = true,
            "Shift" => shortcut.shift = true,
            "Option" => shortcut.alt = true,
            key => shortcut.key = key_named(key)?,
        }
    }
    Some(shortcut)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideKeycap {
    pub keycap: String,
    pub name: String,
}

pub fn guide_keycaps(shortcut: Shortcut, apple: bool) -> Vec<GuideKeycap> {
    let keycap = |keycap: &str, name: &str| GuideKeycap {
        keycap: keycap.to_owned(),
        name: name.to_owned(),
    };
    let named = |name: &str| keycap(name, name);
    let modifiers = Shortcut {
        key: Key::Other,
        ..shortcut
    };
    let mut keys: Vec<GuideKeycap> = modifiers
        .keys(apple)
        .iter()
        .map(|modifier| match modifier.as_str() {
            "⌃" => keycap("⌃", "Control"),
            "⌥" => keycap("⌥", "Option"),
            "⇧" => keycap("⇧", "Shift"),
            "⌘" => keycap("⌘", "Command"),
            name => named(name),
        })
        .collect();
    keys.extend(match shortcut.key {
        Key::ArrowLeft => Some(keycap("←", "Left Arrow")),
        Key::ArrowRight => Some(keycap("→", "Right Arrow")),
        Key::ArrowUp => Some(keycap("↑", "Up Arrow")),
        Key::ArrowDown => Some(keycap("↓", "Down Arrow")),
        Key::Enter if apple => Some(named("Return")),
        Key::Enter => Some(named("Enter")),
        Key::Backspace if apple => Some(named("Delete")),
        Key::Backspace => Some(named("Backspace")),
        Key::Delete if apple => Some(named("Forward Delete")),
        Key::Delete => Some(named("Delete")),
        Key::Escape => Some(keycap("Esc", "Escape")),
        Key::Tab => Some(named("Tab")),
        Key::Space => Some(named("Space")),
        Key::Home => Some(named("Home")),
        Key::End => Some(named("End")),
        Key::PageUp => Some(named("Page Up")),
        Key::PageDown => Some(named("Page Down")),
        Key::Char(character) => Some(named(&character.to_uppercase().to_string())),
        Key::ContextMenu | Key::Other => None,
        function => function
            .function_number()
            .map(|number| named(&format!("F{number}"))),
    });
    keys
}

fn key_named(name: &str) -> Option<Key> {
    let named = match name {
        "Return" => Key::Enter,
        "Escape" => Key::Escape,
        "Space" => Key::Space,
        "Tab" => Key::Tab,
        "Backspace" => Key::Backspace,
        "Delete" => Key::Delete,
        "Up" => Key::ArrowUp,
        "Down" => Key::ArrowDown,
        "Left" => Key::ArrowLeft,
        "Right" => Key::ArrowRight,
        "Home" => Key::Home,
        "End" => Key::End,
        "PageUp" => Key::PageUp,
        "PageDown" => Key::PageDown,
        _ => {
            let function = name.strip_prefix('F').and_then(|n| n.parse().ok());
            if let Some(key) = function.and_then(Key::function) {
                return Some(key);
            }
            let mut characters = name.chars();
            return match (characters.next(), characters.next()) {
                (Some(character), None) => Some(Key::Char(character.to_ascii_lowercase())),
                _ => None,
            };
        }
    };
    Some(named)
}

fn card_sized(tree: &mut UiTree, grid: WidgetId, caption: &str, width: f32) -> WidgetId {
    let card = tree.insert(Some(grid), GroupBox::card("").width(width));
    fit_card(tree, card, Some(width));
    let content = tree.insert(
        Some(card),
        Container::new(Style {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::START,
            gap: gap(0.0, 8.0),
            ..Default::default()
        }),
    );
    tree.insert(Some(card), Separator::horizontal());
    tree.insert(
        Some(card),
        Label::new(caption)
            .font_size(12.0)
            .color(Role::Muted)
            .wrap(true),
    );
    content
}

/// `id`'s rectangle in window coordinates, for anchoring overlays.
pub fn window_rect(tree: &UiTree, id: WidgetId) -> Rect {
    let origin = tree.window_origin(id).unwrap_or_default();
    let size = tree.layout(id).map(|l| l.rect).unwrap_or_default();
    Rect::new(origin.x, origin.y, size.width, size.height)
}

pub fn overlay_panel(padding: f32) -> Container {
    Container::new(Style {
        flex_direction: FlexDirection::Column,
        gap: gap(0.0, 6.0),
        padding: LayoutRect::length(padding),
        ..Default::default()
    })
    .background(Role::Surface)
    .border(1.0, Role::Outline)
    .radius(8.0)
}

pub fn swatch(width: f32, height: f32) -> Container {
    Container::new(Style {
        size: LayoutSize {
            width: length(width),
            height: length(height),
        },
        flex_shrink: 0.0,
        ..Default::default()
    })
}

pub fn row_style(gap_x: f32) -> Style {
    Style {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::CENTER,
        flex_wrap: FlexWrap::Wrap,
        gap: gap(gap_x, gap_x),
        ..Default::default()
    }
}

pub fn gap(x: f32, y: f32) -> LayoutSize<LengthPercentage> {
    LayoutSize {
        width: length(x),
        height: length(y),
    }
}

pub fn zero() -> LengthPercentage {
    length(0.0)
}

/// Emitted by a [`NavItem`] when it is clicked.
pub struct NavSelected;

/// Defined here rather than in `noa-gpui-core` to show that apps can implement [`Widget`].
pub struct NavItem {
    label: String,
    pressed: bool,
    layout: Option<TextLayoutId>,
    text_size: Size,
}

impl NavItem {
    pub fn new(label: &str) -> Self {
        Self {
            label: label.to_owned(),
            pressed: false,
            layout: None,
            text_size: Size::default(),
        }
    }
}

impl Widget for NavItem {
    fn style(&self) -> Style {
        Style {
            padding: LayoutRect {
                left: length(12.0),
                right: length(12.0),
                top: length(6.0),
                bottom: length(6.0),
            },
            size: LayoutSize {
                width: percent(1.0),
                height: auto(),
            },
            flex_shrink: 0.0,
            ..Default::default()
        }
    }

    fn measures(&self) -> bool {
        true
    }

    fn measure(&mut self, cx: &mut MeasureCx, _input: MeasureInput) -> Size {
        if let Some(old) = self.layout.take() {
            cx.text.remove(old);
        }
        let id = cx
            .text
            .create(&self.label, TextStyle::new(14.0).weight(500), None);
        self.text_size = cx.text.size(id);
        self.layout = Some(id);
        self.text_size
    }

    fn paint(&mut self, cx: &mut PaintCx) {
        let bounds = cx.bounds();
        if cx.is_hovered() {
            let fill = cx.color(Role::SurfaceAlt);
            cx.rounded_rect(bounds, 6.0, fill, Border::default());
        }
        if let Some(layout) = self.layout {
            let y = (bounds.height - self.text_size.height) / 2.0;
            let color = cx.color(Role::Text);
            cx.text(
                Rect::new(12.0, y, self.text_size.width, self.text_size.height),
                layout,
                color,
            );
        }
    }

    fn event(&mut self, cx: &mut EventCx, event: &Event) {
        match event {
            // Hidden or disabled mid-press: its release is no click.
            Event::CaptureLost => self.pressed = false,
            Event::PointerDown {
                button: PointerButton::Primary,
                ..
            } => {
                self.pressed = true;
                cx.capture_pointer();
                cx.set_handled();
            }
            Event::PointerUp {
                pos,
                button: PointerButton::Primary,
            } if self.pressed => {
                self.pressed = false;
                cx.release_pointer();
                if cx.contains(*pos) {
                    cx.emit(NavSelected);
                }
                cx.set_handled();
            }
            _ => {}
        }
    }

    fn accessibility_role(&self) -> Option<noa_gpui_core::accesskit::Role> {
        Some(noa_gpui_core::accesskit::Role::Link)
    }

    fn accessibility(&self, node: &mut noa_gpui_core::accesskit::Node) {
        node.set_label(self.label.clone());
        node.add_action(noa_gpui_core::accesskit::Action::Click);
    }

    fn removed(&mut self, text: &mut TextStore) {
        if let Some(id) = self.layout.take() {
            text.remove(id);
        }
    }
}

/// Emitted by a [`HeaderButton`] when it is clicked or activated from the keyboard.
pub struct HeaderButtonClicked;

/// What a [`HeaderButton`] looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderButtonKind {
    /// A square button with only its icon.
    Icon,
    /// A search box that opens a search when clicked: icon, placeholder and the
    /// shortcut as a keycap. It narrows with the window, down to its icon.
    Search,
}

const HEADER_ICON: f32 = 16.0;

/// A button for the catalog's dark header: an icon button or a search box that opens
/// the command palette. Defined here, as [`NavItem`] is, because the standard controls
/// are drawn for the theme's surfaces, not for a fixed dark bar.
pub struct HeaderButton {
    kind: HeaderButtonKind,
    icon: noa_gpui_scene::VectorIcon,
    label: String,
    /// Shown instead of `label` when that does not fit.
    short_label: String,
    hint: String,
    name: String,
    tooltip: String,
    /// For a toggle, whether it is on.
    toggled: Option<bool>,
    pressed: bool,
    label_layout: Option<(TextLayoutId, Size)>,
    short_layout: Option<(TextLayoutId, Size)>,
    hint_layout: Option<(TextLayoutId, Size)>,
}

impl HeaderButton {
    /// `name` is what assistive technology reads.
    pub fn new(kind: HeaderButtonKind, icon: noa_gpui_scene::VectorIcon, name: &str) -> Self {
        Self {
            kind,
            icon,
            label: String::new(),
            short_label: String::new(),
            hint: String::new(),
            name: name.to_owned(),
            tooltip: name.to_owned(),
            toggled: None,
            pressed: false,
            label_layout: None,
            short_layout: None,
            hint_layout: None,
        }
    }

    /// The placeholder of a search box.
    pub fn label(mut self, label: &str) -> Self {
        self.label = label.to_owned();
        self
    }

    /// A shorter placeholder for when the window leaves no room for the full one.
    pub fn short_label(mut self, label: &str) -> Self {
        self.short_label = label.to_owned();
        self
    }

    /// The shortcut shown as a keycap in a search box, and named in the tooltip.
    pub fn hint(mut self, hint: &str) -> Self {
        self.hint = hint.to_owned();
        if !hint.is_empty() {
            self.tooltip = format!("{} ({hint})", self.name);
        }
        self
    }

    pub fn set_toggled(&mut self, cx: &mut noa_gpui_core::UpdateCx, toggled: Option<bool>) {
        if self.toggled != toggled {
            self.toggled = toggled;
            cx.request_paint();
        }
    }

    /// Change the name, and the tooltip, which says what a click will do (assistive
    /// technology reads it as the description). A toggle keeps one name and tells its
    /// state with [`HeaderButton::set_toggled`].
    pub fn set_name(&mut self, cx: &mut noa_gpui_core::UpdateCx, name: &str, tooltip: &str) {
        self.name = name.to_owned();
        self.tooltip = tooltip.to_owned();
        cx.request_paint();
    }

    fn release(&mut self, text: &mut TextStore) {
        for (id, _) in [
            self.label_layout.take(),
            self.short_layout.take(),
            self.hint_layout.take(),
        ]
        .into_iter()
        .flatten()
        {
            text.remove(id);
        }
    }
}

impl Widget for HeaderButton {
    fn style(&self) -> Style {
        match self.kind {
            HeaderButtonKind::Icon => Style {
                size: LayoutSize {
                    width: length(HEADER_BUTTON),
                    height: length(HEADER_BUTTON),
                },
                flex_shrink: 0.0,
                ..Default::default()
            },
            HeaderButtonKind::Search => Style {
                size: LayoutSize {
                    width: length(320.0),
                    height: length(HEADER_BUTTON),
                },
                min_size: LayoutSize {
                    width: length(HEADER_BUTTON + 4.0),
                    height: auto(),
                },
                flex_shrink: 1.0,
                ..Default::default()
            },
        }
    }

    fn measures(&self) -> bool {
        self.kind == HeaderButtonKind::Search
    }

    fn measure(&mut self, cx: &mut MeasureCx, _input: MeasureInput) -> Size {
        self.release(cx.text);
        let mut shape = |text: &str, size: f32| {
            (!text.is_empty()).then(|| {
                let id = cx.text.create(text, TextStyle::new(size), None);
                (id, cx.text.size(id))
            })
        };
        self.label_layout = shape(&self.label, 14.0);
        self.short_layout = shape(&self.short_label, 14.0);
        self.hint_layout = shape(&self.hint, 12.0);
        Size::new(320.0, HEADER_BUTTON)
    }

    fn paint(&mut self, cx: &mut PaintCx) {
        let bounds = cx.bounds();
        let white = noa_gpui_scene::Color::WHITE;
        let on = self.toggled == Some(true);
        let fill = if self.pressed {
            0.22
        } else if cx.is_hovered() {
            0.15
        } else if on || self.kind == HeaderButtonKind::Search {
            0.09
        } else {
            0.0
        };
        let radius = 8.0;
        cx.rounded_rect(
            bounds,
            radius,
            white.with_alpha(fill),
            Border {
                width: if self.kind == HeaderButtonKind::Search {
                    1.0
                } else {
                    0.0
                },
                color: white.with_alpha(0.18),
            },
        );
        let icon_x = match self.kind {
            HeaderButtonKind::Icon => (bounds.width - HEADER_ICON) / 2.0,
            HeaderButtonKind::Search => {
                if bounds.width < HEADER_BUTTON + 24.0 {
                    (bounds.width - HEADER_ICON) / 2.0
                } else {
                    HEADER_PAD
                }
            }
        };
        let icon_y = (bounds.height - HEADER_ICON) / 2.0;
        cx.icon(
            Rect::new(icon_x, icon_y, HEADER_ICON, HEADER_ICON),
            &self.icon,
            ON_HEADER,
        );
        if self.kind == HeaderButtonKind::Search {
            let x = icon_x + HEADER_ICON + 8.0;
            let end = bounds.width - HEADER_PAD;
            let hint_width = self.hint_layout.map_or(0.0, |(_, s)| s.width + 12.0);
            // The full placeholder with its keycap, the full one alone, or the short
            // one alone.
            let fits = |layout: Option<(TextLayoutId, Size)>, extra: f32| {
                layout.filter(|(_, size)| x + size.width + extra <= end)
            };
            let full = fits(self.label_layout, 8.0 + hint_width);
            let label = full
                .or_else(|| fits(self.label_layout, 0.0))
                .or_else(|| fits(self.short_layout, 0.0));
            if let Some((id, size)) = label {
                cx.text(
                    Rect::new(
                        x,
                        (bounds.height - size.height) / 2.0,
                        size.width,
                        size.height,
                    ),
                    id,
                    ON_HEADER_MUTED,
                );
                if let Some((id, size)) = self.hint_layout
                    && full.is_some()
                {
                    let cap = Rect::new(end - hint_width, 6.0, hint_width, bounds.height - 12.0);
                    cx.rounded_rect(
                        cap,
                        4.0,
                        noa_gpui_scene::Color::TRANSPARENT,
                        Border {
                            width: 1.0,
                            color: white.with_alpha(0.3),
                        },
                    );
                    cx.text(
                        Rect::new(
                            cap.x + 6.0,
                            cap.y + (cap.height - size.height) / 2.0,
                            size.width,
                            size.height,
                        ),
                        id,
                        ON_HEADER_MUTED,
                    );
                }
            }
        }
        if cx.is_focused() {
            cx.rounded_rect(
                Rect::new(-3.0, -3.0, bounds.width + 6.0, bounds.height + 6.0),
                radius + 3.0,
                noa_gpui_scene::Color::TRANSPARENT,
                Border {
                    width: 2.0,
                    color: HEADER_FOCUS,
                },
            );
        }
    }

    fn event(&mut self, cx: &mut EventCx, event: &Event) {
        match event {
            Event::CaptureLost => {
                if std::mem::take(&mut self.pressed) {
                    cx.request_paint();
                }
            }
            Event::HoverChanged(_) => cx.request_paint(),
            Event::PointerDown {
                button: PointerButton::Primary,
                ..
            } => {
                self.pressed = true;
                cx.capture_pointer();
                cx.request_paint();
                cx.set_handled();
            }
            Event::PointerUp {
                pos,
                button: PointerButton::Primary,
            } if self.pressed => {
                self.pressed = false;
                cx.release_pointer();
                cx.request_paint();
                if cx.contains(*pos) {
                    cx.emit(HeaderButtonClicked);
                }
                cx.set_handled();
            }
            Event::KeyDown {
                key: noa_gpui_core::Key::Space | noa_gpui_core::Key::Enter,
                ..
            }
            | Event::Activate => {
                cx.emit(HeaderButtonClicked);
                cx.set_handled();
            }
            _ => {}
        }
    }

    fn cursor(&self, _local: noa_gpui_scene::Point, _size: Size) -> Option<noa_gpui_core::Cursor> {
        Some(noa_gpui_core::Cursor::Pointer)
    }

    fn tooltip(&self, _local: noa_gpui_scene::Point) -> Option<String> {
        Some(self.tooltip.clone())
    }

    fn focusable(&self) -> bool {
        true
    }

    fn accessibility_role(&self) -> Option<noa_gpui_core::accesskit::Role> {
        Some(noa_gpui_core::accesskit::Role::Button)
    }

    fn accessibility(&self, node: &mut noa_gpui_core::accesskit::Node) {
        node.set_label(self.name.clone());
        if !self.hint.is_empty() {
            node.set_keyboard_shortcut(self.hint.clone());
        }
        if let Some(on) = self.toggled {
            node.set_toggled(if on {
                noa_gpui_core::accesskit::Toggled::True
            } else {
                noa_gpui_core::accesskit::Toggled::False
            });
        }
        node.add_action(noa_gpui_core::accesskit::Action::Click);
    }

    fn removed(&mut self, text: &mut TextStore) {
        self.release(text);
    }
}
