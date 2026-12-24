use noa_gpui_scene::{Border, Color, DrawCommand, Rect, Shape};

use crate::theme::{AccentWash, Appearance, Grounds, Role, Theme, mix, on_fill, over_linear};
use crate::widget::PaintCx;

/// What a [`super::Badge`], [`super::Tag`] or [`super::NotificationBanner`] says about
/// its subject. The status tones use the theme's [`Theme::success`], [`Theme::warning`]
/// and [`Theme::critical`] colors (the level indicator's green, yellow and red unless
/// changed).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tone {
    /// No particular meaning (gray).
    #[default]
    Neutral,
    /// Information, or the app's own color.
    Accent,
    Success,
    Warning,
    Critical,
}

impl Tone {
    /// The tone's color, dimmed when the widget is disabled.
    pub(crate) fn color(self, cx: &PaintCx) -> Color {
        cx.color(self.base(cx.theme()))
    }

    /// Text and marks drawn on a solid fill of the tone's color: white, or dark ink
    /// on fills too light for white text (yellow, green, red; see [`on_fill`]).
    pub(crate) fn on_solid(self, cx: &PaintCx) -> Color {
        match self {
            Tone::Accent => cx.color(Role::OnAccent),
            _ => cx.color(on_fill(self.base(cx.theme()))),
        }
    }

    /// The tone's color before dimming for a disabled widget.
    fn base(self, theme: &Theme) -> Color {
        match self {
            Tone::Neutral => theme.muted,
            Tone::Accent => theme.accent,
            Tone::Success => theme.success,
            Tone::Warning => theme.warning,
            Tone::Critical => theme.critical,
        }
    }

    /// A light wash of the tone, for backgrounds behind regular text.
    pub(crate) fn wash(self, cx: &PaintCx, strength: f32) -> Color {
        cx.color(self.wash_in(cx.theme(), strength).fill)
    }

    /// Text in the tone's color that stays readable on the window background: the
    /// color pulled toward the text color (yellow and green are too light alone), and
    /// further where needed to reach 4.5:1 on the background and surfaces.
    pub(crate) fn ink(self, cx: &PaintCx) -> Color {
        self.ink_on_wash(cx, 0.0)
    }

    pub(crate) fn ink_on_wash(self, cx: &PaintCx, strength: f32) -> Color {
        cx.color(self.wash_in(cx.theme(), strength).ink)
    }

    pub(crate) fn strong_ink(self, cx: &PaintCx, strength: f32) -> Color {
        cx.color(self.strong_ink_in(cx.theme(), strength))
    }

    pub(crate) fn ink_on(self, cx: &PaintCx, grounds: &Grounds) -> Color {
        self.wash_on(cx, grounds, 0.0).ink
    }

    pub(crate) fn wash_on(self, cx: &PaintCx, grounds: &Grounds, strength: f32) -> AccentWash {
        let theme = cx.theme();
        self.wash_with(theme, Some(grounds), self.tinted(theme), strength)
            .drawn(cx)
    }

    pub(crate) fn chosen_or_strong_wash_on(
        self,
        cx: &PaintCx,
        grounds: &Grounds,
        strength: f32,
    ) -> AccentWash {
        let theme = cx.theme();
        let wash = self.wash_with(theme, Some(grounds), self.strong(theme), strength);
        let ink = self.chosen_status_color(theme).unwrap_or(wash.ink);
        AccentWash { ink, ..wash }.drawn(cx)
    }

    fn chosen_status_color(self, theme: &Theme) -> Option<Color> {
        let [success, warning, critical] = theme.design.status_colors();
        let own = match self {
            Tone::Neutral | Tone::Accent => return None,
            Tone::Success => success,
            Tone::Warning => warning,
            Tone::Critical => critical,
        };
        Some(self.base(theme)).filter(|&color| color != own)
    }

    fn strong_ink_in(self, theme: &Theme, strength: f32) -> Color {
        self.wash_with(theme, None, self.strong(theme), strength)
            .ink
    }

    fn wash_in(self, theme: &Theme, strength: f32) -> AccentWash {
        self.wash_with(theme, None, self.tinted(theme), strength)
    }

    fn wash_with(
        self,
        theme: &Theme,
        grounds: Option<&Grounds>,
        ink: Color,
        strength: f32,
    ) -> AccentWash {
        // Saturated colors stand out more against a dark background.
        let strength = match theme.appearance {
            Appearance::Dark => strength * 0.6,
            Appearance::Light => strength,
        };
        let color = self.base(theme);
        let Some(grounds) = grounds else {
            return theme.wash(color, ink, strength);
        };
        (theme.wash_on(grounds, color, ink, strength)).unwrap_or_else(|| AccentWash {
            ink: theme.text.with_alpha(1.0),
            ..theme.wash(color, ink, strength)
        })
    }

    fn strong(self, theme: &Theme) -> Color {
        match self {
            Tone::Neutral => theme.muted,
            _ => self.tinted(theme),
        }
    }

    fn tinted(self, theme: &Theme) -> Color {
        let text = theme.text;
        match self {
            Tone::Neutral => text,
            Tone::Accent => mix(self.base(theme), text, 0.15),
            Tone::Warning => mix(self.base(theme), text, 0.6),
            Tone::Success | Tone::Critical => mix(self.base(theme), text, 0.3),
        }
    }
}

impl AccentWash {
    pub(crate) fn drawn(self, cx: &PaintCx) -> Self {
        Self {
            fill: cx.color(self.fill),
            ink: cx.color(self.ink),
        }
    }
}

pub(crate) fn hide_surfaces_behind(cx: &mut PaintCx, rect: Rect, radius: f32) {
    if cx.theme().surfaces_add_up() {
        let page = cx.color(Role::Background);
        cx.rounded_rect(rect, radius, page, Border::default());
    }
}

pub(crate) fn opaque_on_dark(cx: &mut PaintCx, paint: impl FnOnce(&mut PaintCx)) {
    let painted = cx.commands.len();
    paint(cx);
    let theme = cx.theme();
    if !theme.surfaces_add_up() {
        return;
    }
    let page = theme.background;
    for command in &mut cx.commands[painted..] {
        if let DrawCommand::Quad { color, .. } = command {
            *color = over_linear(*color, page);
        }
    }
}

pub(crate) fn grounds_painted_since(cx: &PaintCx, painted: usize, area: Rect) -> Grounds {
    let page_and_surfaces = cx.theme().grounds(&[]);
    (cx.commands[painted..].iter()).fold(page_and_surfaces, |grounds, command| match command {
        DrawCommand::Quad { color, .. } => grounds.under(*color),
        DrawCommand::Backdrop { tint, .. } => grounds.under(*tint),
        DrawCommand::Shape {
            shape:
                Shape::Gradient {
                    rect,
                    end,
                    vertical: true,
                    ..
                },
            color,
        } => {
            let gloss_at = |y: f32| {
                let along = ((y - rect.y) / rect.height).clamp(0.0, 1.0);
                let opacity = color.a + (end.a - color.a) * along;
                grounds.under(mix(*color, *end, along).with_alpha(opacity))
            };
            gloss_at(area.y).and(gloss_at(area.bottom()))
        }
        _ => grounds,
    })
}

pub(crate) fn without_gloss_on_dark(cx: &mut PaintCx, paint: impl FnOnce(&mut PaintCx)) {
    let painted = cx.commands.len();
    paint(cx);
    let gloss = (cx.commands[painted..].iter()).position(|command| {
        matches!(
            command,
            DrawCommand::Shape {
                shape: Shape::Gradient { .. },
                ..
            }
        )
    });
    if let Some(gloss) = gloss.filter(|_| cx.theme().appearance == Appearance::Dark) {
        cx.commands.remove(painted + gloss);
    }
}

#[cfg(test)]
pub(crate) mod drawn {
    use noa_gpui_layout::Style;
    use noa_gpui_layout::style::{FlexDirection, Size as LayoutSize, length};
    use noa_gpui_scene::{Color, DrawCommand, Point, Rect, Shape, Size};
    use noa_gpui_text::{FontOptions, TextStore};

    use super::Tone;
    use crate::event::PointerButton;
    use crate::theme::{
        Appearance, Design, Role, TEXT_CONTRAST, Theme, contrast, mix, over, over_linear,
    };
    use crate::widgets::Container;
    use crate::{Event, UiTree, Widget, WidgetId};

    pub(crate) type Blend = fn(Color, Color) -> Color;

    pub(crate) const BLENDS: [(&str, Blend); 2] = [("linear light", over_linear), ("sRGB", over)];

    pub(crate) const PAGE: &[Role] = &[Role::Background];
    pub(crate) const CARD: &[Role] = &[Role::Background, Role::Surface];

    pub(crate) const TONES: [Tone; 5] = [
        Tone::Neutral,
        Tone::Accent,
        Tone::Success,
        Tone::Warning,
        Tone::Critical,
    ];

    const SIZE: Size = Size::new(600.0, 300.0);

    pub(crate) fn every_theme() -> impl Iterator<Item = Theme> {
        (Design::ALL.into_iter()).flat_map(|design| {
            [Appearance::Light, Appearance::Dark].map(|appearance| Theme::new(design, appearance))
        })
    }

    pub(crate) fn every_theme_in_its_own_and_a_light_accent() -> impl Iterator<Item = Theme> {
        every_theme().flat_map(|theme| [theme.clone(), theme.with_accent(Color::hex(0xffcc00))])
    }

    pub(crate) fn named(theme: &Theme) -> String {
        let accent = theme.accent.to_rgba8();
        format!("{:?} {:?} {accent:x?}", theme.design, theme.appearance)
    }

    pub(crate) struct DrawnText {
        pub text: String,
        pub rect: Rect,
        pub ink: Color,
        pub ground: Color,
    }

    impl DrawnText {
        pub(crate) fn contrast(&self) -> f32 {
            contrast(self.ink, self.ground)
        }

        pub(crate) fn middle(&self) -> Point {
            Point::new(
                self.rect.x + self.rect.width / 2.0,
                self.rect.y + self.rect.height / 2.0,
            )
        }
    }

    pub(crate) struct Stage {
        pub tree: UiTree,
        pub text: TextStore,
        pub widget: WidgetId,
        size: Size,
    }

    impl Stage {
        pub(crate) fn on(grounds: &[Role], widget: impl Widget) -> Self {
            Self::with(SIZE, grounds, |tree, parent| tree.insert(parent, widget))
        }

        pub(crate) fn with(
            size: Size,
            grounds: &[Role],
            insert: impl FnOnce(&mut UiTree, Option<WidgetId>) -> WidgetId,
        ) -> Self {
            let mut tree = UiTree::new();
            let mut parent = None;
            for &ground in grounds {
                let filling = Style {
                    flex_direction: FlexDirection::Column,
                    size: LayoutSize {
                        width: length(size.width),
                        height: length(size.height),
                    },
                    ..Default::default()
                };
                parent = Some(tree.insert(parent, Container::new(filling).background(ground)));
            }
            let widget = insert(&mut tree, parent);
            let text = TextStore::new(FontOptions {
                locale: "en-US".into(),
                load_system_fonts: false,
            });
            let mut stage = Self {
                tree,
                text,
                widget,
                size,
            };
            stage.prepare();
            stage
        }

        pub(crate) fn prepare(&mut self) {
            self.tree.prepare(self.size, &mut self.text);
        }

        pub(crate) fn middle_of(&self, label: &str) -> Point {
            let texts = self.texts(over);
            let drawn = texts.iter().find(|t| t.text == label);
            drawn.unwrap_or_else(|| panic!("no {label:?}")).middle()
        }

        pub(crate) fn hover_at(&mut self, pos: Point) {
            (self.tree).dispatch(Event::PointerMove { pos }, &mut self.text);
            self.prepare();
        }

        pub(crate) fn press_at(&mut self, pos: Point) {
            self.hover_at(pos);
            let button = PointerButton::Primary;
            (self.tree).dispatch(Event::PointerDown { pos, button }, &mut self.text);
            self.prepare();
        }

        pub(crate) fn click(&mut self, label: &str) {
            let pos = self.middle_of(label);
            let button = PointerButton::Primary;
            for event in [
                Event::PointerDown { pos, button },
                Event::PointerUp { pos, button },
            ] {
                self.tree.dispatch(event, &mut self.text);
            }
            self.prepare();
        }

        pub(crate) fn hard_to_read(&self) -> Vec<String> {
            self.below_text_contrast(|_| true)
        }

        pub(crate) fn hard_to_read_among(&self, labels: &[&str]) -> Vec<String> {
            let texts = self.texts(over);
            for label in labels {
                assert!(texts.iter().any(|t| t.text == *label), "no {label:?}");
            }
            self.below_text_contrast(|t| labels.contains(&t.text.as_str()))
        }

        fn below_text_contrast(&self, asked: impl Fn(&DrawnText) -> bool) -> Vec<String> {
            let mut failures = Vec::new();
            for (blend, over) in BLENDS {
                for t in self.texts(over).iter().filter(|t| asked(t)) {
                    let ratio = t.contrast();
                    if ratio < TEXT_CONTRAST {
                        let theme = named(self.tree.theme());
                        failures.push(format!("{theme}: {:?} in {blend}: {ratio:.2}", t.text));
                    }
                }
            }
            failures
        }

        pub(crate) fn texts(&self, blend: Blend) -> Vec<DrawnText> {
            let mut fills: Vec<Fill> = Vec::new();
            let mut clips: Vec<Option<Rect>> = Vec::new();
            let mut texts = Vec::new();
            for command in self.tree.display_list().commands() {
                fills.extend(Fill::drawn_by(command).and_then(|fill| {
                    let shown = unclipped(&clips, &fill.shown)?;
                    Some(Fill { shown, ..fill })
                }));
                match command {
                    DrawCommand::PushClip { rect } => clips.push(unclipped(&clips, rect)),
                    DrawCommand::PopClip => {
                        clips.pop();
                    }
                    DrawCommand::Text {
                        rect,
                        color,
                        layout,
                    } => {
                        let Some(shown) = unclipped(&clips, rect) else {
                            continue;
                        };
                        let under: Vec<&Fill> = (fills.iter())
                            .filter(|fill| fill.shown.intersect(&shown).is_some())
                            .collect();
                        let drawn_at = |at: Point| {
                            let ground = (under.iter())
                                .filter(|fill| fill.covers(at))
                                .fold(Color::BLACK, |ground, fill| {
                                    blend(fill.color_at(at), ground)
                                });
                            (blend(*color, ground), ground)
                        };
                        let least_legible = (places_on(shown, &under).into_iter())
                            .map(drawn_at)
                            .min_by(|a, b| contrast(a.0, a.1).total_cmp(&contrast(b.0, b.1)));
                        texts.extend(least_legible.map(|(ink, ground)| {
                            DrawnText {
                                text: (self.text.layouts().buffer(*layout).lines.iter())
                                    .map(|line| line.text())
                                    .collect(),
                                rect: *rect,
                                ink,
                                ground,
                            }
                        }));
                    }
                    _ => {}
                }
            }
            texts
        }
    }

    fn unclipped(clips: &[Option<Rect>], rect: &Rect) -> Option<Rect> {
        match clips.last() {
            Some(clip) => clip.and_then(|clip| clip.intersect(rect)),
            None => Some(*rect),
        }
    }

    struct Fill {
        rect: Rect,
        shown: Rect,
        start: Color,
        end: Color,
        vertical: bool,
    }

    impl Fill {
        fn drawn_by(command: &DrawCommand) -> Option<Self> {
            let (rect, start, end, vertical) = match *command {
                DrawCommand::Quad { rect, color, .. } => (rect, color, color, true),
                DrawCommand::Backdrop { rect, tint, .. } => (rect, tint, tint, true),
                DrawCommand::Shape {
                    shape:
                        Shape::Gradient {
                            rect,
                            end,
                            vertical,
                            ..
                        },
                    color,
                } => (rect, color, end, vertical),
                _ => return None,
            };
            Some(Self {
                rect,
                shown: rect,
                start,
                end,
                vertical,
            })
        }

        fn covers(&self, at: Point) -> bool {
            (self.shown.x..=self.shown.right()).contains(&at.x)
                && (self.shown.y..=self.shown.bottom()).contains(&at.y)
        }

        fn color_at(&self, at: Point) -> Color {
            let along = if self.vertical {
                (at.y - self.rect.y) / self.rect.height
            } else {
                (at.x - self.rect.x) / self.rect.width
            };
            let opacity = self.start.a + (self.end.a - self.start.a) * along;
            mix(self.start, self.end, along).with_alpha(opacity)
        }
    }

    fn places_on(text: Rect, fills: &[&Fill]) -> Vec<Point> {
        let mut edges: Vec<f32> = (fills.iter())
            .flat_map(|fill| [fill.shown.x, fill.shown.right()])
            .filter(|&x| x > text.x && x < text.right())
            .chain([text.x, text.right()])
            .collect();
        edges.sort_by(f32::total_cmp);
        (edges.windows(2))
            .map(|pair| (pair[0] + pair[1]) / 2.0)
            .flat_map(|x| {
                [text.y, text.y + text.height / 2.0, text.bottom()].map(|y| Point::new(x, y))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::drawn::TONES;
    use super::*;
    use crate::theme::{Design, TEXT_CONTRAST, contrast, over, over_linear};

    type Blend = fn(Color, Color) -> Color;

    /// Tinted text (tags, banners, error messages) reads at 4.5:1 on the window
    /// background and surfaces in every design and appearance.
    #[test]
    fn ink_is_readable_in_every_theme() {
        for design in Design::ALL {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let theme = Theme::new(design, appearance);
                for ground in [theme.background, over(theme.surface, theme.background)] {
                    for tone in TONES {
                        let ratio = contrast(tone.wash_in(&theme, 0.0).ink, ground);
                        assert!(
                            ratio >= TEXT_CONTRAST,
                            "{design:?} {appearance:?} {tone:?}: {ratio:.2}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn ink_on_a_wash_is_readable_in_every_theme() {
        let blends: [(&str, Blend); 2] = [("linear light", over_linear), ("sRGB", over)];
        let mut failures = Vec::new();
        for design in Design::ALL {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let theme = Theme::new(design, appearance);
                for (tone, strength) in
                    (TONES.iter()).flat_map(|t| [0.12, 0.14, 0.16].map(|strength| (t, strength)))
                {
                    let AccentWash { fill, ink } = tone.wash_in(&theme, strength);
                    let strong = tone.strong_ink_in(&theme, strength);
                    assert!(fill.a > 0.0, "{design:?} {appearance:?} {tone:?}: no wash");
                    for (blend, over) in blends {
                        for surface in [Color::TRANSPARENT, theme.surface, theme.surface_alt] {
                            let ground = over(fill, over(surface, theme.background));
                            let ratio = contrast(ink, ground).min(contrast(strong, ground));
                            if ratio < TEXT_CONTRAST {
                                failures.push(format!(
                                    "{design:?} {appearance:?} {tone:?} at {strength} in \
                                     {blend}: {ratio:.2}"
                                ));
                            }
                        }
                    }
                }
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    const STATUS: [Tone; 3] = [Tone::Success, Tone::Warning, Tone::Critical];

    #[test]
    fn status_colors_the_application_chose_read_as_they_are_drawn() {
        let blends: [(&str, Blend); 2] = [("linear light", over_linear), ("sRGB", over)];
        let mut failures = Vec::new();
        for design in Design::ALL {
            for appearance in [Appearance::Light, Appearance::Dark] {
                for color in [Color::BLACK, Color::WHITE, Color::hex(0xffcc00)] {
                    for alpha in [0.1, 0.5, 1.0] {
                        let color = color.with_alpha(alpha);
                        let theme =
                            Theme::new(design, appearance).with_status_colors(color, color, color);
                        for (tone, strength) in
                            (STATUS.iter()).flat_map(|tone| [0.0, 0.14, 0.16].map(|s| (tone, s)))
                        {
                            let AccentWash { fill, ink } = tone.wash_in(&theme, strength);
                            let strong = tone.strong_ink_in(&theme, strength);
                            for (blend, over) in blends {
                                for surface in
                                    [Color::TRANSPARENT, theme.surface, theme.surface_alt]
                                {
                                    let ground = over(fill, over(surface, theme.background));
                                    let ratio = contrast(over(ink, ground), ground)
                                        .min(contrast(over(strong, ground), ground));
                                    if ratio < TEXT_CONTRAST {
                                        failures.push(format!(
                                            "{design:?} {appearance:?} {tone:?} {color:?} at \
                                             {strength} in {blend}: {ratio:.2}"
                                        ));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    #[test]
    fn neutral_text_reads_where_the_theme_s_text_is_translucent() {
        let theme = Theme {
            text: Color::BLACK.with_alpha(0.3),
            ..Theme::light()
        };
        let AccentWash { fill, ink } = Tone::Neutral.wash_in(&theme, 0.16);
        let ground = over(fill, theme.background);
        let ratio = contrast(over(ink, ground), ground);
        assert!(ratio >= TEXT_CONTRAST, "{ratio:.2}");
    }

    #[test]
    fn ink_is_the_text_color_on_a_ground_no_ink_reads_on() {
        let theme = Theme::light();
        let gray = theme.grounds(&[Color::hex(0x707070)]);
        for tone in TONES {
            let ink = tone.tinted(&theme);
            let wash = tone.wash_with(&theme, Some(&gray), ink, 0.14);
            assert_eq!(wash.ink, theme.text, "{tone:?}");
            assert!(wash.fill.a > 0.0, "{tone:?}");
        }
    }

    #[test]
    fn the_strong_look_keeps_neutral_gray() {
        let theme = Theme::light();
        let gray = Tone::Neutral.strong_ink_in(&theme, 0.14);
        assert!(contrast(gray, Color::WHITE) < contrast(theme.text, Color::WHITE) / 2.0);
    }

    #[test]
    fn only_a_status_color_the_application_chose_counts_as_chosen() {
        let color = Color::hex(0x00a000);
        for design in Design::ALL {
            let theme = Theme::new(design, Appearance::Light);
            for tone in TONES {
                assert_eq!(
                    tone.chosen_status_color(&theme),
                    None,
                    "{design:?} {tone:?}"
                );
            }
            let theme = theme
                .with_accent(color)
                .with_status_colors(color, color, color);
            for tone in TONES {
                let chosen = STATUS.contains(&tone).then_some(color);
                assert_eq!(
                    tone.chosen_status_color(&theme),
                    chosen,
                    "{design:?} {tone:?}"
                );
            }
        }
    }

    /// Text on a solid tone fill (badges) is the more legible of white and dark ink.
    #[test]
    fn text_on_solid_fills_is_legible() {
        for appearance in [Appearance::Light, Appearance::Dark] {
            let theme = Theme::new(Design::BigSur, appearance);
            for tone in [Tone::Neutral, Tone::Success, Tone::Warning, Tone::Critical] {
                let fill = tone.base(&theme);
                let ratio = contrast(on_fill(fill), fill);
                assert!(
                    ratio >= TEXT_CONTRAST,
                    "{appearance:?} {tone:?}: {ratio:.2}"
                );
            }
        }
    }
}

#[cfg(test)]
mod audit {
    use std::borrow::Cow;
    use std::collections::BTreeMap;

    use noa_gpui_scene::{Color, Point, Size};

    use super::Tone;
    use super::drawn::{BLENDS, CARD, PAGE, Stage, TONES, every_theme, named};
    use crate::theme::{Role, TEXT_CONTRAST, Theme};
    use crate::widgets::{
        AnchorNav, Badge, CellButton, CellLook, ColumnSort, CommandPalette, FindBar, FindOptions,
        FindStatus, NotificationBanner, OutlineItem, OutlineView, PaletteCommand, SelectionMode,
        ShortcutRecorder, TABLE_HEADER, TableColumn, TableData, TableView, Tag, TagStyle, Toast,
    };
    use crate::{Event, Key, Modifiers, Shortcut, Widget};

    type Enter = Box<dyn Fn(&mut Stage) + Send + Sync>;
    type Build = Box<dyn Fn(&[Role]) -> Stage + Send + Sync>;

    struct Subject {
        name: String,
        build: Build,
        texts: Vec<String>,
        states: Vec<(String, Enter)>,
    }

    impl Subject {
        fn new(
            name: impl Into<String>,
            texts: &[&str],
            build: impl Fn(&[Role]) -> Stage + Send + Sync + 'static,
        ) -> Self {
            Self {
                name: name.into(),
                build: Box::new(build),
                texts: texts.iter().map(|&t| t.to_owned()).collect(),
                states: Vec::new(),
            }
        }

        fn of<W: Widget>(
            name: impl Into<String>,
            texts: &[&str],
            widget: impl Fn() -> W + Send + Sync + 'static,
        ) -> Self {
            Self::new(name, texts, move |grounds| {
                Stage::with(ROOM, grounds, |tree, parent| tree.insert(parent, widget()))
            })
        }

        fn state(
            mut self,
            name: impl Into<String>,
            enter: impl Fn(&mut Stage) + Send + Sync + 'static,
        ) -> Self {
            self.states.push((name.into(), Box::new(enter)));
            self
        }

        fn each_state_then(mut self, last: fn(&mut Stage)) -> Self {
            let states = self.states.into_iter().map(|(name, enter)| {
                let enter: Enter = Box::new(move |stage| {
                    enter(stage);
                    last(stage);
                });
                (name, enter)
            });
            self.states = states.collect();
            self
        }

        fn pressed(self, label: &str) -> Self {
            let (state, label) = (format!("{label} pressed"), label.to_owned());
            self.state(state, move |stage| stage.press_at(stage.middle_of(&label)))
        }

        fn hovered(self, label: &str) -> Self {
            let (state, label) = (format!("{label} hovered"), label.to_owned());
            self.state(state, move |stage| stage.hover_at(stage.middle_of(&label)))
        }
    }

    const ROOM: Size = Size::new(3000.0, 460.0);
    const ACCENTS: [u32; 3] = [0xffcc00, 0x111111, 0xf0f0f0];
    const HEADING: usize = 0;
    const ROWS: usize = 4;
    const ROW_HEIGHT: f32 = 36.0;
    const OUTLINE_ROW: f32 = 24.0;
    const FILTER: &str = "name";

    fn themes() -> Vec<Theme> {
        every_theme()
            .flat_map(|own| {
                let chosen = ACCENTS.map(|accent| own.clone().with_accent(Color::hex(accent)));
                [own].into_iter().chain(chosen)
            })
            .collect()
    }

    fn focus(stage: &mut Stage) {
        stage.tree.set_focus(Some(stage.widget));
        stage.prepare();
    }

    fn select_all_and_focus(stage: &mut Stage) {
        focus(stage);
        let modifiers = Modifiers {
            command: true,
            ..Default::default()
        };
        let key = Key::Char('a');
        (stage.tree).dispatch(Event::KeyDown { key, modifiers }, &mut stage.text);
        stage.prepare();
    }

    fn select_all(stage: &mut Stage) {
        select_all_and_focus(stage);
        stage.tree.set_focus(None);
        stage.prepare();
    }

    fn update<W: Widget>(stage: &mut Stage, change: impl FnOnce(&mut W, &mut crate::UpdateCx)) {
        stage.tree.update::<W, _>(stage.widget, change).unwrap();
        stage.prepare();
    }

    struct Looks(Vec<CellLook>);

    impl Looks {
        fn every() -> Self {
            let toned = |tone| {
                [
                    CellLook::Colored(tone),
                    CellLook::Badge(tone),
                    CellLook::OutlinedBadge(tone),
                    CellLook::StrongOutlinedBadge(tone),
                ]
            };
            let plain = [CellLook::Text, CellLook::Button, CellLook::Buttons];
            Self(
                plain
                    .into_iter()
                    .chain(TONES.into_iter().flat_map(toned))
                    .collect(),
            )
        }

        fn columns(&self) -> Vec<TableColumn> {
            let titles = self.0.iter().enumerate();
            titles
                .map(|(c, look)| {
                    let width = if *look == CellLook::Buttons {
                        420.0
                    } else {
                        110.0
                    };
                    TableColumn::new(format!("Title {c}"), width).sort(ColumnSort::Text)
                })
                .collect()
        }

        fn buttons(row: usize) -> Vec<CellButton> {
            let button = |tone| {
                let label = format!("{tone:?} {row}");
                CellButton::new("act").label(label).tone(tone)
            };
            TONES.map(button).to_vec()
        }
    }

    impl TableData for Looks {
        fn row_count(&self) -> usize {
            ROWS
        }

        fn is_group_row(&self, row: usize) -> bool {
            row == HEADING
        }

        fn cell(&self, row: usize, _column: usize) -> Cow<'_, str> {
            let kind = if row == HEADING { "Group" } else { "Name" };
            Cow::Owned(format!("{kind} {row}"))
        }

        fn cell_look(&self, _row: usize, column: usize) -> CellLook {
            self.0[column]
        }

        fn cell_note(&self, _row: usize, _column: usize) -> Option<Cow<'_, str>> {
            Some("note".into())
        }

        fn cell_detail(&self, row: usize, _column: usize) -> Option<Cow<'_, str>> {
            (row != HEADING).then(|| "detail".into())
        }

        fn cell_buttons(&self, row: usize, _column: usize) -> Vec<CellButton> {
            Self::buttons(row)
        }

        fn group_row_buttons(&self, row: usize) -> Vec<CellButton> {
            Self::buttons(row)
        }
    }

    fn table() -> TableView {
        table_of(Looks::every())
    }

    fn table_of(looks: Looks) -> TableView {
        TableView::new(looks.columns(), looks)
            .row_height(ROW_HEIGHT)
            .row_numbers(true)
            .reorderable_columns(true)
            .highlights_hovered_row(true)
    }

    fn filter_table(stage: &mut Stage) {
        update::<TableView>(stage, |table, cx| table.set_filter_text(cx, FILTER));
    }

    fn hover_a_row(stage: &mut Stage) {
        stage.hover_at(stage.middle_of("Name 2"));
    }

    fn with_selections(subject: Subject, filter: fn(&mut Stage)) -> Subject {
        subject
            .state("filtered", filter)
            .state("selected", select_all)
            .state("selected with focus", select_all_and_focus)
            .state("filtered and selected", move |stage| {
                filter(stage);
                select_all(stage);
            })
            .state("filtered and selected with focus", move |stage| {
                filter(stage);
                select_all_and_focus(stage);
            })
    }

    fn table_rows(name: &str, texts: &[&str], table: fn() -> TableView) -> Subject {
        let subject = Subject::of(name, texts, table)
            .state("hovered", hover_a_row)
            .state("filtered and hovered", |stage| {
                filter_table(stage);
                hover_a_row(stage);
            });
        with_selections(subject, filter_table)
    }

    fn scroll_rows_under_the_heading(stage: &mut Stage) {
        update::<TableView>(stage, |table, cx| table.scroll_to_row(cx, ROWS - 1));
        let table = stage.tree.get::<TableView>(stage.widget).unwrap();
        assert_eq!(table.floating_group_row(), Some(HEADING));
    }

    fn pinned_headings() -> impl Iterator<Item = Subject> {
        type Table = fn() -> TableView;
        let tables: [(&str, Table); 3] = [
            ("table", table),
            ("table with cells in its headings", || {
                table().group_row_cells(true)
            }),
            ("table of cells", || table().cell_selection(true)),
        ];
        tables.into_iter().map(|(name, table)| {
            let name = format!("{name}, scrolled under its heading");
            let subject = Subject::of(name, &["Group 0", "note"], move || {
                table().height(TABLE_HEADER + 2.0 * ROW_HEIGHT)
            })
            .state("nothing selected", |_| {});
            with_selections(subject, filter_table).each_state_then(scroll_rows_under_the_heading)
        })
    }

    fn tables() -> Vec<Subject> {
        let in_a_row = [
            "Name 1",
            "Name 2",
            "note",
            "detail",
            "Critical 1",
            "Title 0",
        ];
        let rows = table_rows("table", &in_a_row, table)
            .state("sorted by two columns", |stage| {
                update::<TableView>(stage, |table, cx| {
                    table.sort_by_keys(cx, [(0, true), (1, true)]);
                });
            })
            .state("a column dragged", |stage| {
                let title = stage.middle_of("Title 0");
                stage.press_at(title);
                stage.hover_at(Point::new(title.x + 60.0, title.y));
            })
            .pressed("Title 0")
            .pressed("#");
        let labels = [HEADING, 1, 2].map(|row| TONES.map(|tone| format!("{tone:?} {row}")));
        let buttons = Subject::of("table of buttons", &["Name 1", "Critical 0"], || {
            table_of(Looks(vec![CellLook::Button, CellLook::Buttons]))
        })
        .pressed("Name 1")
        .pressed("Name 2");
        let buttons = (labels.as_flattened().iter()).fold(buttons, |b, label| b.pressed(label));
        let cells = table_rows("table of cells", &in_a_row, || table().cell_selection(true));
        let headed = Subject::of("table with a filled header", &["Title 0", "#"], || {
            table().header_background(Role::SurfaceAlt)
        })
        .pressed("Title 0")
        .pressed("#");
        let headings = Subject::of(
            "table with cells in its headings",
            &["Group 0", "Name 1"],
            || table().group_row_cells(true),
        )
        .state("filtered", filter_table);
        ([rows, buttons, cells, headed, headings].into_iter())
            .chain(pinned_headings())
            .collect()
    }

    fn outlines() -> Vec<Subject> {
        fn items() -> Vec<OutlineItem> {
            let badged = |(i, tone): (usize, Option<Tone>)| {
                let item = OutlineItem::new(format!("Name {i}")).badge(format!("{i}"));
                tone.map_or(item.clone(), |tone| item.badge_tone(tone))
            };
            let tones: Vec<Option<Tone>> = [None, None, None]
                .into_iter()
                .chain(TONES.into_iter().flat_map(|tone| [Some(tone); 2]))
                .collect();
            let children = tones.into_iter().enumerate().map(badged);
            vec![
                OutlineItem::new("Heading")
                    .expanded(true)
                    .children(children),
            ]
        }
        fn filter(stage: &mut Stage) {
            update::<OutlineView>(stage, |outline, cx| outline.set_filter_text(cx, FILTER));
        }
        fn scrolled_sidebars(filter: fn(&mut Stage)) -> [Subject; 2] {
            let sidebar = |name| {
                Subject::of(name, &["Heading", "Name 1"], || {
                    (OutlineView::new(items()).sidebar())
                        .row_height(OUTLINE_ROW)
                        .selection_mode(SelectionMode::Multiple)
                        .width(260.0)
                        .height(120.0)
                })
            };
            let to_the_end = sidebar("sidebar scrolled to its end").state("scrolled", |stage| {
                update::<OutlineView>(stage, |outline, cx| outline.select_item(cx, Some(12)));
                let outline = stage.tree.get::<OutlineView>(stage.widget).unwrap();
                assert!(outline.floating_heading_item().is_some());
            });
            let by_a_row = sidebar("sidebar scrolled under its heading");
            let by_a_row = with_selections(by_a_row.state("nothing selected", |_| {}), filter);
            [
                to_the_end,
                by_a_row.each_state_then(scroll_rows_under_the_heading),
            ]
        }
        fn scroll_rows_under_the_heading(stage: &mut Stage) {
            let pos = stage.middle_of("Name 1");
            let delta = Point::new(0.0, -OUTLINE_ROW);
            let glide = false;
            (stage.tree).dispatch(Event::Wheel { pos, delta, glide }, &mut stage.text);
            stage.prepare();
            let outline = stage.tree.get::<OutlineView>(stage.widget).unwrap();
            assert_eq!(outline.scroll_offset(), OUTLINE_ROW);
            assert_eq!(outline.floating_heading_item(), Some(HEADING));
        }
        type Styled = fn(OutlineView) -> OutlineView;
        let styles: [(&str, Styled); 3] = [
            ("outline", |outline| outline),
            ("borderless outline", OutlineView::borderless),
            ("sidebar outline", OutlineView::sidebar),
        ];
        let striped = styles.into_iter().flat_map(|s| [(s, false), (s, true)]);
        striped
            .map(|((name, styled), striped)| {
                let name = format!("{name}{}", if striped { ", striped" } else { "" });
                let subject = Subject::of(name, &["Heading", "Name 1", "1", "12"], move || {
                    let outline = OutlineView::new(items()).width(260.0).height(400.0);
                    styled(outline.alternating(striped)).selection_mode(SelectionMode::Multiple)
                });
                with_selections(subject, filter)
            })
            .chain(scrolled_sidebars(filter))
            .collect()
    }

    fn notices() -> Vec<Subject> {
        let banner = |tone: Tone| {
            let texts = ["Title", "Message", "Act"];
            Subject::of(format!("{tone:?} banner"), &texts, move || {
                (NotificationBanner::new("Message").title("Title"))
                    .tone(tone)
                    .action("Act")
            })
            .hovered("Act")
            .pressed("Act")
        };
        let toast = Subject::new("toast", &["Message", "Act"], |grounds| {
            Stage::with(ROOM, grounds, |tree, _| {
                Toast::new("Message").action("Act").show(tree)
            })
        });
        (TONES.map(banner).into_iter())
            .chain([toast.hovered("Act").pressed("Act")])
            .collect()
    }

    fn fields() -> Vec<Subject> {
        fn bar(on: bool) -> FindBar {
            let options = FindOptions {
                case_sensitive: on,
                whole_word: on,
                regex: on,
            };
            let bar = FindBar::new().options(options).replacing(true);
            bar.replace_label("Swap")
        }
        let status = |total: usize| {
            move |stage: &mut Stage| {
                update::<FindBar>(stage, |bar, cx| {
                    bar.set_query(cx, "query");
                    let status = FindStatus {
                        total,
                        current: (total > 0).then_some(0),
                        ..Default::default()
                    };
                    bar.set_status(cx, status);
                });
            }
        };
        let labels = ["Aa", "W", ".*", "Done", "Swap", "All"];
        let bars = [false, true].map(|on| {
            let name = if on {
                "find bar, toggled on"
            } else {
                "find bar"
            };
            let texts = [labels.as_slice(), &["Find", "Replace"]].concat();
            let bar = Subject::of(name, &texts, move || bar(on))
                .state("focused", focus)
                .state("no results", status(0))
                .state("results", status(3));
            labels.iter().fold(bar, |bar, label| bar.pressed(label))
        });
        let recorder = |shortcut: Option<Shortcut>, text: &str| {
            let name = format!("shortcut recorder showing {text:?}");
            Subject::of(name, &[text], move || {
                ShortcutRecorder::new(shortcut).glyphs(false)
            })
            .state("focused", focus)
            .state("recording", |stage| {
                let recorder = stage.tree.window_rect(stage.widget).unwrap();
                let pos = Point::new(recorder.x + 10.0, recorder.y + 10.0);
                stage.press_at(pos);
                assert!(
                    stage
                        .texts(BLENDS[0].1)
                        .iter()
                        .any(|t| t.text == "Type shortcut…")
                );
            })
        };
        let shortcut = Shortcut::command('s');
        bars.into_iter()
            .chain([
                recorder(None, "Record Shortcut"),
                recorder(Some(shortcut), "S"),
            ])
            .collect()
    }

    fn labels() -> Vec<Subject> {
        let badge = |tone: Tone| {
            Subject::of(format!("{tone:?} badge"), &["New"], move || {
                Badge::text("New").tone(tone)
            })
        };
        let looks = [TagStyle::Pill, TagStyle::Outlined, TagStyle::StrongOutlined];
        let tags = looks.into_iter().flat_map(|look| {
            TONES.map(|tone| {
                let over_the_cross = |stage: &Stage| {
                    let tag = stage.tree.window_rect(stage.widget).unwrap();
                    Point::new(tag.right() - 11.0, tag.y + tag.height / 2.0)
                };
                Subject::of(format!("{tone:?} {look:?} tag"), &["Tag"], move || {
                    Tag::new("Tag").tone(tone).style(look).removable(true)
                })
                .state("focused", focus)
                .state("cross hovered", move |stage| {
                    stage.hover_at(over_the_cross(stage));
                })
                .state("cross pressed", move |stage| {
                    stage.press_at(over_the_cross(stage));
                })
            })
        });
        TONES.map(badge).into_iter().chain(tags).collect()
    }

    fn lists() -> Vec<Subject> {
        let anchors = [false, true].map(|wraps| {
            let name = if wraps {
                "wrapped anchor list"
            } else {
                "anchor list"
            };
            Subject::new(name, &["Heading", "First", "Second"], move |grounds| {
                Stage::with(ROOM, grounds, |tree, parent| {
                    let page = parent.unwrap();
                    let nav = (AnchorNav::new(page).wrap_titles(wraps))
                        .idle_above_first(true)
                        .heading("Heading")
                        .anchor("First", page)
                        .anchor("Second", page);
                    tree.insert(parent, nav)
                })
            })
            .state("selected", |stage| {
                update::<AnchorNav>(stage, |nav, cx| nav.set_active(cx, Some(0)));
            })
            .state("selected with focus", |stage| {
                update::<AnchorNav>(stage, |nav, cx| nav.set_active(cx, Some(0)));
                focus(stage);
            })
            .hovered("First")
            .pressed("First")
        });
        let palette = |query: &'static str, texts: &[&str]| {
            Subject::new(
                format!("palette asked for {query:?}"),
                texts,
                move |grounds| {
                    Stage::with(ROOM, grounds, |tree, _| {
                        let command = |title: &str| {
                            PaletteCommand::new(title)
                                .detail("Detail")
                                .keywords("zebra")
                                .shortcut(Shortcut::command('s'))
                        };
                        CommandPalette::new(vec![command("Name one"), command("Name two")])
                            .query(query)
                            .open(tree)
                    })
                },
            )
        };
        let hover_the_second = |stage: &mut Stage| stage.hover_at(stage.middle_of("Name two"));
        let found = ["Name one", "Name two", "Detail"];
        (anchors.into_iter())
            .chain([
                palette("", &found).state("hovered", hover_the_second),
                palette(FILTER, &found).state("hovered", hover_the_second),
                palette("name na", &found).state("hovered", hover_the_second),
                palette("name name", &found).state("hovered", hover_the_second),
                palette("zebra", &["Name one", "Name two", "zebra"])
                    .state("hovered", hover_the_second),
                palette("nothing", &["No matching commands"]),
            ])
            .collect()
    }

    fn worst_texts_below_the_minimum(subject: &Subject) -> Vec<String> {
        let mut worst: BTreeMap<(String, String), (f32, String)> = BTreeMap::new();
        for (on, grounds) in [("page", PAGE), ("card", CARD)] {
            let idle: (String, Enter) = ("idle".into(), Box::new(|_| {}));
            for (state, enter) in [&idle].into_iter().chain(&subject.states) {
                let mut stage = (subject.build)(grounds);
                let at_rest = stage.tree.display_list().commands().to_vec();
                if *state == "idle" {
                    let drawn = stage.texts(BLENDS[0].1);
                    for text in &subject.texts {
                        let shown = drawn.iter().any(|t| t.text == *text);
                        assert!(shown, "{}: no {text:?}", subject.name);
                    }
                } else {
                    enter(&mut stage);
                    let entered = stage.tree.display_list().commands();
                    assert!(entered != at_rest, "{} {state} looks idle", subject.name);
                }
                for theme in themes() {
                    let theme_name = named(&theme);
                    stage.tree.set_theme(theme);
                    stage.prepare();
                    for (blend, over) in BLENDS {
                        for text in stage.texts(over) {
                            let ratio = text.contrast();
                            if ratio < TEXT_CONTRAST {
                                let place = format!("{} {state} on the {on}", subject.name);
                                let found = (ratio, format!("{theme_name} in {blend}"));
                                (worst.entry((place, text.text)))
                                    .and_modify(|w| {
                                        *w = if ratio < w.0 {
                                            found.clone()
                                        } else {
                                            w.clone()
                                        }
                                    })
                                    .or_insert(found);
                            }
                        }
                    }
                }
            }
        }
        (worst.into_iter())
            .map(|((place, text), (ratio, theme))| {
                format!("{place}: {text:?} {ratio:.2} in {theme}")
            })
            .collect()
    }

    #[test]
    fn every_text_of_every_widget_reads_in_every_state() {
        let subjects: Vec<Subject> = [tables(), outlines(), notices(), fields(), labels(), lists()]
            .into_iter()
            .flatten()
            .collect();
        let workers = std::thread::available_parallelism().map_or(1, |n| n.get().min(6));
        let next = std::sync::atomic::AtomicUsize::new(0);
        let failures: Vec<String> = std::thread::scope(|scope| {
            let audit = || {
                let mut failures = Vec::new();
                while let Some(subject) =
                    subjects.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                {
                    failures.extend(worst_texts_below_the_minimum(subject));
                }
                failures
            };
            let running: Vec<_> = (0..workers).map(|_| scope.spawn(audit)).collect();
            (running.into_iter())
                .flat_map(|worker| worker.join().unwrap())
                .collect()
        });
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}
