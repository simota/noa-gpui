use noa_gpui_scene::Color;

use crate::theme::{AccentWash, Appearance, Role, Theme, mix, on_fill};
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

    fn strong_ink_in(self, theme: &Theme, strength: f32) -> Color {
        let color = self.base(theme);
        let [success, warning, critical] = theme.design.status_colors();
        let own = match self {
            Tone::Neutral => return self.wash_with(theme, color, strength).ink,
            Tone::Accent => color,
            Tone::Success => success,
            Tone::Warning => warning,
            Tone::Critical => critical,
        };
        if color == own {
            self.wash_in(theme, strength).ink
        } else {
            color
        }
    }

    fn wash_in(self, theme: &Theme, strength: f32) -> AccentWash {
        self.wash_with(theme, self.tinted(theme), strength)
    }

    fn wash_with(self, theme: &Theme, ink: Color, strength: f32) -> AccentWash {
        // Saturated colors stand out more against a dark background.
        let strength = match theme.appearance {
            Appearance::Dark => strength * 0.6,
            Appearance::Light => strength,
        };
        theme.wash(self.base(theme), ink, strength)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{Design, TEXT_CONTRAST, contrast, over, over_linear};

    type Blend = fn(Color, Color) -> Color;

    const TONES: [Tone; 5] = [
        Tone::Neutral,
        Tone::Accent,
        Tone::Success,
        Tone::Warning,
        Tone::Critical,
    ];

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

    #[test]
    fn the_strong_look_keeps_neutral_gray_and_a_chosen_color_as_it_is() {
        let theme = Theme::light();
        let gray = Tone::Neutral.strong_ink_in(&theme, 0.14);
        assert!(contrast(gray, Color::WHITE) < contrast(theme.text, Color::WHITE) / 2.0);
        let (green, yellow, red) = (
            Color::hex(0x00a000),
            Color::hex(0xc08000),
            Color::hex(0xc00000),
        );
        let chosen = theme.clone().with_status_colors(green, yellow, red);
        for (tone, color) in [
            (Tone::Success, green),
            (Tone::Warning, yellow),
            (Tone::Critical, red),
        ] {
            assert_eq!(tone.strong_ink_in(&chosen, 0.14), color);
            assert_ne!(tone.strong_ink_in(&theme, 0.14), tone.base(&theme));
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
