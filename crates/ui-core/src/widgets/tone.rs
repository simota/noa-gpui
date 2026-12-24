use noa_gpui_scene::{Border, Color, DrawCommand, Rect, Shape};

use crate::theme::{AccentWash, Appearance, Grounds, Role, Theme, mix, on_fill};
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
    fn drawn(self, cx: &PaintCx) -> Self {
        Self {
            fill: cx.color(self.fill),
            ink: cx.color(self.ink),
        }
    }
}

pub(crate) fn hide_surfaces_behind(cx: &mut PaintCx, rect: Rect, radius: f32) {
    let theme = cx.theme();
    if theme.appearance == Appearance::Dark && theme.surface.a < 1.0 {
        let page = cx.color(Role::Background);
        cx.rounded_rect(rect, radius, page, Border::default());
    }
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
    }

    impl Stage {
        pub(crate) fn on(grounds: &[Role], widget: impl Widget) -> Self {
            let mut tree = UiTree::new();
            let mut parent = None;
            for &ground in grounds {
                let filling = Style {
                    flex_direction: FlexDirection::Column,
                    size: LayoutSize {
                        width: length(SIZE.width),
                        height: length(SIZE.height),
                    },
                    ..Default::default()
                };
                parent = Some(tree.insert(parent, Container::new(filling).background(ground)));
            }
            let widget = tree.insert(parent, widget);
            let text = TextStore::new(FontOptions {
                locale: "en-US".into(),
                load_system_fonts: false,
            });
            let mut stage = Self { tree, text, widget };
            stage.prepare();
            stage
        }

        pub(crate) fn prepare(&mut self) {
            self.tree.prepare(SIZE, &mut self.text);
        }

        pub(crate) fn click(&mut self, label: &str) {
            let texts = self.texts(over);
            let pos = (texts.iter().find(|t| t.text == label)).unwrap().middle();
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
            let mut fills: Vec<(Rect, Color, Color)> = Vec::new();
            let mut texts = Vec::new();
            for command in self.tree.display_list().commands() {
                match command {
                    DrawCommand::Quad { rect, color, .. } => fills.push((*rect, *color, *color)),
                    DrawCommand::Shape {
                        shape:
                            Shape::Gradient {
                                rect,
                                end,
                                vertical: true,
                                ..
                            },
                        color,
                    } => fills.push((*rect, *color, *end)),
                    DrawCommand::Text {
                        rect,
                        color,
                        layout,
                    } => {
                        let x = rect.x + rect.width / 2.0;
                        let drawn_at = |y: f32| {
                            let ground = (fills.iter())
                                .filter(|(fill, ..)| {
                                    (fill.x..=fill.right()).contains(&x)
                                        && (fill.y..=fill.bottom()).contains(&y)
                                })
                                .fold(Color::BLACK, |ground, &(fill, top, bottom)| {
                                    let along = (y - fill.y) / fill.height;
                                    blend(mix(top, bottom, along), ground)
                                });
                            DrawnText {
                                text: self.text.layouts().buffer(*layout).lines[0]
                                    .text()
                                    .to_owned(),
                                rect: *rect,
                                ink: blend(*color, ground),
                                ground,
                            }
                        };
                        let least_legible = [rect.y, rect.y + rect.height / 2.0, rect.bottom()]
                            .map(drawn_at)
                            .into_iter()
                            .min_by(|a, b| a.contrast().total_cmp(&b.contrast()));
                        texts.extend(least_legible);
                    }
                    _ => {}
                }
            }
            texts
        }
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
