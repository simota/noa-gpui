use noa_gpui_core::style::{AlignItems, FlexDirection};
use noa_gpui_core::widgets::{
    Button, ButtonClicked, Container, Image, ImageFrame, ImageScaling, Label, LevelIndicator,
    LevelStyle, ProgressBar, Slider, Spinner, ToolbarItemClicked, ValueChanged,
};
use noa_gpui_core::{Message, Role, Style, WidgetId};
use noa_gpui_scene::Size;

use super::kit::{Kit, fluid_width, gap, result_label, row_style, set_result};
use super::{Demo, DemoCx, SectionSpec};

pub const SECTIONS: [SectionSpec; 5] = [
    SectionSpec {
        title: "Progress bar",
        lead: "Determinate (the fraction done) or indeterminate (a sweeping highlight while \
               busy). The busy animation draws frames only while it runs and is on screen: \
               scrolled away or stopped, the app idles at 0 FPS.",
        guide: &[],
        build: progress_bars,
    },
    SectionSpec {
        title: "Spinner",
        lead: "Indeterminate spokes that turn while busy, or a determinate ring. Like the bar, it \
               animates only while running and visible.",
        guide: &[],
        build: spinners,
    },
    SectionSpec {
        title: "Level indicator",
        lead: "Continuous or discrete capacity (green, then yellow and red at the warning and \
               critical levels), a star rating and relevancy.",
        guide: &[
            (
                "Click, drag or [Left] [Right] [Up] [Down] on an editable one",
                "Sets its value.",
            ),
            ("Emits", "ValueChanged, from editable ones."),
        ],
        build: levels,
    },
    SectionSpec {
        title: "Image view",
        lead: "A GPU texture in a fixed box: stretched, fitted, filled (cropped) or at its own \
               size, with an optional photo, bezel or groove frame. These images are generated \
               at startup, so the demo ships no image files.",
        guide: &[],
        build: image,
    },
    SectionSpec {
        title: "Vector icon",
        lead: "Icons from SVG path data or small SVG files, as icon sets ship them: stroked \
               outlines and filled glyphs, drawn sharp at any size in one color from the theme \
               (dimmed when disabled). Each size is rasterized once and cached on the GPU.",
        guide: &[(
            "Taken by",
            "Buttons, toolbar items, sidebar rows and alerts, as well as images.",
        )],
        build: vector_icons,
    },
];

fn column_style() -> Style {
    Style {
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::CENTER,
        gap: gap(0.0, 6.0),
        ..Default::default()
    }
}

struct ProgressDemo {
    toggle: WidgetId,
    busy: Vec<WidgetId>,
    running: bool,
    slider: WidgetId,
    determinate: Vec<WidgetId>,
    status: WidgetId,
    value: f64,
}

impl ProgressDemo {
    fn update_status(&self, cx: &mut DemoCx) {
        let state = if self.running { "running" } else { "stopped" };
        set_result(
            cx.tree,
            self.status,
            "Progress",
            format!("{:.0}% · {state}", self.value),
        );
    }
}

impl Demo for ProgressDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if message.source == self.toggle && message.downcast_ref::<ButtonClicked>().is_some() {
            self.running = !self.running;
            let running = self.running;
            for &id in &self.busy {
                cx.tree.update::<ProgressBar, _>(id, |b, cx| {
                    if running {
                        b.start_animation(cx)
                    } else {
                        b.stop_animation(cx)
                    }
                });
                cx.tree.update::<Spinner, _>(id, |s, cx| {
                    if running {
                        s.start_animation(cx)
                    } else {
                        s.stop_animation(cx)
                    }
                });
            }
            let label = if running { "Stop" } else { "Start" };
            cx.tree
                .update::<Button, _>(self.toggle, |b, cx| b.set_label(cx, label));
            self.update_status(cx);
            return true;
        }
        if message.source == self.slider
            && let Some(&ValueChanged(v)) = message.downcast_ref()
        {
            self.value = v;
            for &id in &self.determinate {
                cx.tree
                    .update::<ProgressBar, _>(id, |b, cx| b.set_value(cx, v, 100.0));
                cx.tree
                    .update::<Spinner, _>(id, |s, cx| s.set_value(cx, v, 100.0));
            }
            self.update_status(cx);
            return true;
        }
        false
    }
}

fn progress_controls(
    kit: &mut Kit,
    busy: Vec<WidgetId>,
    determinate: Vec<WidgetId>,
    parent: WidgetId,
) -> Box<dyn Demo> {
    let row = kit.tree.insert(
        Some(parent),
        Container::new(Style {
            align_items: AlignItems::CENTER,
            ..row_style(12.0)
        }),
    );
    let toggle = kit.tree.insert(Some(row), Button::new("Stop"));
    let slider = kit
        .tree
        .insert(Some(row), Slider::new(0.0, 100.0, 40.0).length(140.0));
    kit.tree.set_accessible_label(slider, "Progress");
    let status = result_label(kit.tree, parent, "Progress", "40% · running");
    for &id in &busy {
        kit.tree
            .update::<ProgressBar, _>(id, |b, cx| b.start_animation(cx));
        kit.tree
            .update::<Spinner, _>(id, |s, cx| s.start_animation(cx));
    }
    Box::new(ProgressDemo {
        toggle,
        busy,
        running: true,
        slider,
        determinate,
        status,
        value: 40.0,
    })
}

fn progress_bars(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.card(
        "`ProgressBar::new(240.0)\n\
         .value(40.0, 100.0)` · `ProgressBar::new(240.0).indeterminate()` · \
         `tree.update::<ProgressBar, _>(\n\
         id, |b, cx| b.start_animation(cx))` The third bar is \
         of the Small control size.",
    );
    let determinate = kit
        .tree
        .insert(Some(card), ProgressBar::new(240.0).value(40.0, 100.0));
    let busy = kit
        .tree
        .insert(Some(card), ProgressBar::new(240.0).indeterminate());
    let small = kit.tree.insert(
        Some(card),
        ProgressBar::new(240.0)
            .value(40.0, 100.0)
            .control_size(noa_gpui_core::widgets::ControlSize::Small),
    );
    kit.tree.insert(
        Some(card),
        Label::new("Start / Stop the busy bar; the slider sets the others.")
            .font_size(12.0)
            .color(Role::Muted)
            .wrap(true),
    );
    progress_controls(kit, vec![busy], vec![determinate, small], card)
}

fn spinners(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.card(
        "`Spinner::new()\n\
         .control_size(ControlSize::Small)` · `Spinner::new().determinate(40.0, 100.0)` · \
         `tree.update::<Spinner, _>(\n\
         id, |s, cx| s.start_animation(cx))` The first one is \
         Regular.",
    );
    let row = kit.tree.insert(
        Some(card),
        Container::new(Style {
            align_items: AlignItems::CENTER,
            ..row_style(16.0)
        }),
    );
    let regular = kit.tree.insert(Some(row), Spinner::new());
    let small = kit.tree.insert(
        Some(row),
        Spinner::new().control_size(noa_gpui_core::widgets::ControlSize::Small),
    );
    let ring = kit
        .tree
        .insert(Some(row), Spinner::new().determinate(40.0, 100.0));
    progress_controls(kit, vec![regular, small], vec![ring], card)
}

#[derive(Default)]
struct LevelDemo {
    items: Vec<(WidgetId, WidgetId, &'static str)>,
}

impl Demo for LevelDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        let Some(&(_, label, name)) = self.items.iter().find(|(s, _, _)| *s == message.source)
        else {
            return false;
        };
        let Some(&ValueChanged(v)) = message.downcast_ref() else {
            return false;
        };
        set_result(cx.tree, label, name, format!("{v:.1}"));
        true
    }
}

fn levels(kit: &mut Kit) -> Box<dyn Demo> {
    let mut demo = LevelDemo::default();
    let mut watch = |kit: &mut Kit, parent: WidgetId, level: LevelIndicator, name: &'static str| {
        let initial = format!("{:.1}", level.value());
        let id = kit.tree.insert(Some(parent), level);
        kit.tree.set_accessible_label(id, name);
        let label = result_label(kit.tree, parent, name, &initial);
        demo.items.push((id, label, name));
    };
    let card = kit.card(
        "`LevelIndicator::new(\n\
             LevelStyle::ContinuousCapacity,\n\
             0.0, 100.0, 60.0)\n\
             .warning(70.0).critical(90.0)\n\
             .editable(true)` Drag it to change the level.",
    );
    watch(
        kit,
        card,
        LevelIndicator::new(LevelStyle::ContinuousCapacity, 0.0, 100.0, 60.0)
            .warning(70.0)
            .critical(90.0)
            .width(240.0)
            .editable(true),
        "Disk",
    );
    let card = kit.card(
        "`LevelIndicator::new(\n\
         LevelStyle::DiscreteCapacity,\n\
         0.0, 10.0, 7.0)\n\
         .warning(3.0).critical(1.0)\n\
         .editable(true)` Lower is worse.",
    );
    watch(
        kit,
        card,
        LevelIndicator::new(LevelStyle::DiscreteCapacity, 0.0, 10.0, 7.0)
            .warning(3.0)
            .critical(1.0)
            .width(240.0)
            .editable(true),
        "Battery",
    );
    let card = kit.card(
        "`LevelIndicator::new(\n\
             LevelStyle::Rating, 0.0, 5.0, 3.0)\n\
             .editable(true)` · `LevelIndicator::new(\n\
             LevelStyle::Relevancy, 0.0, 1.0, 0.65)` The rating goes from 0 to 5 stars and \
             can be edited. The relevancy only shows.",
    );
    watch(
        kit,
        card,
        LevelIndicator::new(LevelStyle::Rating, 0.0, 5.0, 3.0).editable(true),
        "Rating",
    );
    kit.tree.insert(
        Some(card),
        LevelIndicator::new(LevelStyle::Relevancy, 0.0, 1.0, 0.65).width(120.0),
    );
    result_label(kit.tree, card, "Relevancy", "0.65");
    Box::new(demo)
}

fn image(kit: &mut Kit) -> Box<dyn Demo> {
    let icons =
        kit.card("`Image::new(icon, Size::new(24.0, 24.0))` The sizes are 16, 24, 32 and 48.");
    let row = kit
        .tree
        .insert(Some(icons), Container::new(row_style(12.0)));
    for (i, px) in [16.0, 24.0, 32.0, 48.0].into_iter().enumerate() {
        kit.tree.insert(
            Some(row),
            Image::new(kit.assets.icons[i], Size::new(px, px)),
        );
    }
    let set = kit.card("Alpha-blended icons");
    let row = kit.tree.insert(Some(set), Container::new(row_style(12.0)));
    for icon in kit.assets.icons {
        kit.tree
            .insert(Some(row), Image::new(icon, Size::new(32.0, 32.0)));
    }
    let banner = kit.card("256 × 64 texture");
    let img = kit.tree.insert(
        Some(banner),
        Image::new(kit.assets.banner, Size::new(256.0, 64.0)),
    );
    fluid_width(kit.tree, 256.0, img);
    let down = kit.card(
        "`Image::new(icon, Size::new(96.0, 96.0))\n\
             .natural_size(Size::new(32.0, 32.0))\n\
             .scaling(ImageScaling::FitDown)\n\
             .frame(ImageFrame::Bezel)` The first, Fit, enlarges a 32 × 32 icon, the \
             second does not.",
    );
    let row = kit.tree.insert(Some(down), Container::new(row_style(12.0)));
    for scaling in [ImageScaling::Fit, ImageScaling::FitDown] {
        let column = kit.tree.insert(Some(row), Container::new(column_style()));
        kit.tree.insert(
            Some(column),
            Image::new(kit.assets.icons[2], Size::new(96.0, 96.0))
                .natural_size(Size::new(32.0, 32.0))
                .scaling(scaling)
                .frame(ImageFrame::Bezel),
        );
        kit.tree.insert(
            Some(column),
            Label::new(format!("{scaling:?}"))
                .font_size(12.0)
                .color(Role::Muted),
        );
    }
    let modes = kit.wide_card(
        "`Image::new(banner, Size::new(96.0, 72.0)).natural_size(Size::new(256.0, 64.0))\n\
         .scaling(ImageScaling::Fit).frame(ImageFrame::Bezel)` Also Stretch, Fill and None. A \
         256 × 64 picture stands in 96 × 72 boxes.",
        460.0,
    );
    let row = kit
        .tree
        .insert(Some(modes), Container::new(row_style(12.0)));
    for scaling in [
        ImageScaling::Stretch,
        ImageScaling::Fit,
        ImageScaling::Fill,
        ImageScaling::None,
    ] {
        let column = kit.tree.insert(Some(row), Container::new(column_style()));
        kit.tree.insert(
            Some(column),
            Image::new(kit.assets.banner, Size::new(96.0, 72.0))
                .natural_size(Size::new(256.0, 64.0))
                .scaling(scaling)
                .frame(ImageFrame::Bezel),
        );
        kit.tree.insert(
            Some(column),
            Label::new(format!("{scaling:?}"))
                .font_size(12.0)
                .color(Role::Muted),
        );
    }
    let frames = kit.wide_card(
        "`Image::new(icon, Size::new(96.0, 96.0)).natural_size(Size::new(32.0, 32.0))\n\
         .scaling(ImageScaling::Fill).frame(ImageFrame::Photo)` Also Bezel and Groove.",
        460.0,
    );
    let row = kit
        .tree
        .insert(Some(frames), Container::new(row_style(16.0)));
    for frame in [ImageFrame::Photo, ImageFrame::Bezel, ImageFrame::Groove] {
        let column = kit.tree.insert(Some(row), Container::new(column_style()));
        kit.tree.insert(
            Some(column),
            Image::new(kit.assets.icons[3], Size::new(96.0, 96.0))
                .natural_size(Size::new(32.0, 32.0))
                .scaling(ImageScaling::Fill)
                .frame(frame),
        );
        kit.tree.insert(
            Some(column),
            Label::new(format!("{frame:?}"))
                .font_size(12.0)
                .color(Role::Muted),
        );
    }
    Box::new(())
}

const EMBLEM: &str = r##"<svg viewBox="0 0 24 24">
  <circle cx="12" cy="12" r="9" fill="#30b050"/>
  <path d="M7.5 12.5l3 3 6-6.5" fill="none" stroke="#ffffff" stroke-width="2.2" stroke-linecap="round"/>
  <circle cx="12" cy="12" r="11" fill="none" stroke="currentColor" stroke-width="1.5"/>
</svg>"##;

struct VectorIconDemo {
    buttons: [(WidgetId, &'static str); 2],
    buttons_status: WidgetId,
    toolbar: WidgetId,
    toolbar_status: WidgetId,
}

impl Demo for VectorIconDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if message.downcast_ref::<ButtonClicked>().is_some()
            && let Some(&(_, name)) = self.buttons.iter().find(|(id, _)| *id == message.source)
        {
            set_result(
                cx.tree,
                self.buttons_status,
                "Last event",
                format!("{name} → ButtonClicked"),
            );
            return true;
        }
        if message.source == self.toolbar
            && let Some(&ToolbarItemClicked(i)) = message.downcast_ref()
        {
            const LABELS: [&str; 5] = ["Home", "Search", "", "Alerts", "Settings"];
            let name = LABELS.get(i).copied().unwrap_or("");
            set_result(
                cx.tree,
                self.toolbar_status,
                "Last event",
                format!("{name} → ToolbarItemClicked({i})"),
            );
            return true;
        }
        false
    }
}

fn vector_icons(kit: &mut Kit) -> Box<dyn Demo> {
    use super::icons::Icons;
    use noa_gpui_core::widgets::{SvgIcon, Toolbar, ToolbarDisplay, ToolbarItem};

    let icons = Icons::load();
    let card = kit.card(
        "`SvgIcon::new(\n\
         VectorIcon::from_svg(svg)?, 24.0)` The stars are 12, 16, 24, 32 and 48.",
    );
    let row = kit.tree.insert(Some(card), Container::new(row_style(14.0)));
    for icon in [
        &icons.house,
        &icons.bell,
        &icons.search,
        &icons.gear,
        &icons.heart,
        &icons.star,
        &icons.folder,
        &icons.ring,
    ] {
        kit.tree.insert(Some(row), SvgIcon::new(icon.clone(), 24.0));
    }
    let row = kit.tree.insert(
        Some(card),
        Container::new(Style {
            align_items: AlignItems::END,
            ..row_style(14.0)
        }),
    );
    for size in [12.0, 16.0, 24.0, 32.0, 48.0] {
        kit.tree
            .insert(Some(row), SvgIcon::new(icons.star.clone(), size));
    }

    let card = kit.card(
        "`SvgIcon::new(icon, 24.0)\n\
         .multicolor(true).color(Role::Muted)` The SVG keeps its own colors. The second call \
         sets its currentColor. The last one makes neither call.",
    );
    let row = kit.tree.insert(Some(card), Container::new(row_style(14.0)));
    let emblem = noa_gpui_scene::VectorIcon::from_svg(EMBLEM).expect("the emblem is valid SVG");
    for size in [24.0, 32.0, 48.0] {
        kit.tree.insert(
            Some(row),
            SvgIcon::new(emblem.clone(), size)
                .multicolor(true)
                .color(Role::Muted),
        );
    }
    kit.tree.insert(Some(row), SvgIcon::new(emblem, 48.0));

    let card = kit.card(
        "`SvgIcon::new(icon, 28.0)\n\
         .color(Role::Accent)` · `Button::new(\"Favorite\").icon(icon)` That is the \
         star. The heart is #FF3B30, the bell Muted. The gear is disabled.",
    );
    let row = kit.tree.insert(Some(card), Container::new(row_style(14.0)));
    kit.tree.insert(
        Some(row),
        SvgIcon::new(icons.heart.clone(), 28.0).color(noa_gpui_scene::Color::hex(0xff3b30)),
    );
    kit.tree.insert(
        Some(row),
        SvgIcon::new(icons.star.clone(), 28.0).color(Role::Accent),
    );
    kit.tree.insert(
        Some(row),
        SvgIcon::new(icons.bell.clone(), 28.0).color(Role::Muted),
    );
    let off = kit
        .tree
        .insert(Some(row), SvgIcon::new(icons.gear.clone(), 28.0));
    kit.tree.set_enabled(off, false);
    let row = kit.tree.insert(Some(card), Container::new(row_style(8.0)));
    let favorite = kit
        .tree
        .insert(Some(row), Button::new("Favorite").icon(icons.star.clone()));
    let search = kit
        .tree
        .insert(Some(row), Button::icon_only(icons.search.clone()));
    kit.tree.set_accessible_label(search, "Search");
    let buttons_status = result_label(kit.tree, card, "Last event", "—");

    let card = kit.card("`ToolbarItem::button(\"Home\").image(icon)`");
    let toolbar = kit.tree.insert(
        Some(card),
        Toolbar::new(vec![
            ToolbarItem::button("Home").image(icons.house.clone()),
            ToolbarItem::button("Search").image(icons.search.clone()),
            ToolbarItem::flexible_space(),
            ToolbarItem::button("Alerts").image(icons.bell.clone()),
            ToolbarItem::button("Settings").image(icons.gear.clone()),
        ])
        .display(ToolbarDisplay::IconAndLabel),
    );
    let toolbar_status = result_label(kit.tree, card, "Last event", "—");
    Box::new(VectorIconDemo {
        buttons: [(favorite, "Favorite"), (search, "Search")],
        buttons_status,
        toolbar,
        toolbar_status,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::Assets;
    use crate::catalog::Catalog;
    use noa_gpui_platform::Screen;
    use noa_gpui_scene::ImageId;
    use noa_gpui_text::{FontOptions, TextStore};

    #[test]
    fn status_cards_fit_at_320px_and_report_interactive_events() {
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
                        child.right() <= r.right() - 16.0 + 0.5 || id == card,
                        "{}: child {id:?} ends at {:.1}, past card inner {:.1}",
                        spec.title,
                        child.right(),
                        r.right() - 18.0
                    );
                    walk.extend_from_slice(catalog.tree.children(id));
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
        assert_eq!(
            labels
                .iter()
                .filter(|t| t.as_str() == "Last event: —")
                .count(),
            2,
            "vector icon button and toolbar cards should report clicks"
        );
        assert!(
            labels.iter().any(|t| t == "Progress: 40% · running"),
            "progress indicators should show their live status"
        );
    }
}
