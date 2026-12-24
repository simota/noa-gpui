use noa_gpui_core::style::{
    AlignItems, Display, FlexDirection, Rect as LayoutRect, Size as LayoutSize, auto, length,
};
use noa_gpui_core::widgets::{Button, COMMAND_PALETTE_SHORTCUTS, Container, Label, Pressable};
use noa_gpui_core::{Corner, PaintCx, Role, Style, UiTree, Widget, WidgetId};
use noa_gpui_scene::Border;

use super::kit::{CARD_GAP, DIVIDER, LEAD_WIDTH, columns_filling, fluid_width, gap};
use super::{GROUPS, section_count, section_titled, title_case};

const TILE_RADIUS: f32 = 10.0;
const CARD_PAD: f32 = 16.0;
const LINK_PAD: f32 = 12.0;
const CARD_COLUMN: f32 = 220.0;
const LINK_COLUMN: f32 = 150.0;

const MADE_FOR_DENSE_DATA: [(&str, &str); 4] = [
    (
        "Table view",
        "100,000 rows. Sort, filter by value, group and select.",
    ),
    (
        "Data grid",
        "Edit cells, freeze columns, find and replace, export CSV.",
    ),
    (
        "Charts",
        "Lines, bars and stacked series that follow their data.",
    ),
    (
        "Remote rows",
        "A million rows, loaded a page at a time as they scroll in.",
    ),
];

pub struct Overview {
    pub page_part: WidgetId,
    pub search: WidgetId,
    sections: Vec<(WidgetId, usize)>,
    cards: WidgetId,
    links: WidgetId,
}

impl Overview {
    pub fn insert(tree: &mut UiTree, page: WidgetId) -> Self {
        let page_part = tree.insert(Some(page), Container::new(column(32.0)));
        let search = introduction(tree, page_part);
        let mut sections = Vec::new();

        let cards = titled_grid(tree, page_part, "Made for dense data");
        for (title, text) in MADE_FOR_DENSE_DATA {
            let index = section_titled(title).expect("the card of a section");
            let card = tile(tree, cards, format!("Go to {title}"), CARD_PAD, 8.0);
            tree.insert(Some(card), Label::new(title).font_size(15.0).weight(600));
            tree.insert(Some(card), muted(text));
            sections.push((card, index));
        }

        let links = titled_grid(tree, page_part, "All sections");
        let mut first_of_group = 0;
        for (group, specs) in GROUPS {
            let name = title_case(group);
            let count = format!("{} sections", specs.len());
            let link = tile(tree, links, format!("Go to {name}, {count}"), LINK_PAD, 2.0);
            tree.insert(Some(link), Label::new(name).weight(600));
            tree.insert(Some(link), muted(&count));
            sections.push((link, first_of_group));
            first_of_group += specs.len();
        }

        Self {
            page_part,
            search,
            sections,
            cards,
            links,
        }
    }

    pub fn fit(&self, tree: &mut UiTree, page_width: f32) {
        for (grid, least_column) in [(self.cards, CARD_COLUMN), (self.links, LINK_COLUMN)] {
            tree.update::<Container, _>(grid, |c, cx| {
                c.set_style(cx, grid_filling(page_width, least_column));
            });
        }
    }

    pub fn section_behind(&self, pressed: WidgetId) -> Option<usize> {
        let mut links = self.sections.iter();
        links
            .find(|(link, _)| *link == pressed)
            .map(|(_, index)| *index)
    }
}

fn introduction(tree: &mut UiTree, parent: WidgetId) -> WidgetId {
    let introduction = tree.insert(Some(parent), Container::new(column(16.0)));
    let words = tree.insert(Some(introduction), Container::new(column(8.0)));
    tree.insert(
        Some(words),
        Label::new("UI Catalog").font_size(24.0).weight(700),
    );
    let lead = tree.insert(
        Some(words),
        Label::new(format!(
            "{} sections show every widget of noa-gpui, live. Operate a widget in its card, \
             then copy the code under it.",
            section_count()
        ))
        .wrap(true),
    );
    fluid_width(tree, LEAD_WIDTH, lead);
    let as_wide_as_its_label = tree.insert(
        Some(introduction),
        Container::row().align_items(AlignItems::CENTER),
    );
    let shortcut = COMMAND_PALETTE_SHORTCUTS[0];
    let glyphs = tree.shortcut_glyphs();
    tree.insert(
        Some(as_wide_as_its_label),
        Button::new("Search sections")
            .default_button(true)
            .shortcut(shortcut)
            .detail(shortcut.label(glyphs)),
    )
}

fn titled_grid(tree: &mut UiTree, parent: WidgetId, title: &str) -> WidgetId {
    let part = tree.insert(Some(parent), Container::new(column(12.0)));
    tree.insert(Some(part), Label::new(title).font_size(16.0).weight(600));
    tree.insert(Some(part), Container::new(column(CARD_GAP)))
}

fn grid_filling(page_width: f32, least_column: f32) -> Style {
    Style {
        display: Display::Grid,
        grid_template_columns: columns_filling(page_width, least_column),
        gap: gap(CARD_GAP, CARD_GAP),
        ..Default::default()
    }
}

fn tile(
    tree: &mut UiTree,
    grid: WidgetId,
    name: String,
    pad: f32,
    gap_between_lines: f32,
) -> WidgetId {
    let surface = tree.insert(Some(grid), TileSurface);
    let content = Style {
        padding: LayoutRect::length(pad),
        flex_grow: 1.0,
        ..column(gap_between_lines)
    };
    tree.insert(
        Some(surface),
        Pressable::new(content).label(name).radius(TILE_RADIUS),
    )
}

fn muted(text: &str) -> Label {
    Label::new(text)
        .font_size(12.0)
        .color(Role::Muted)
        .wrap(true)
}

fn column(gap_between: f32) -> Style {
    Style {
        flex_direction: FlexDirection::Column,
        gap: gap(0.0, gap_between),
        flex_shrink: 0.0,
        ..Default::default()
    }
}

struct TileSurface;

impl Widget for TileSurface {
    fn style(&self) -> Style {
        Style {
            min_size: LayoutSize {
                width: length(0.0),
                height: auto(),
            },
            ..column(0.0)
        }
    }

    fn paint(&mut self, cx: &mut PaintCx) {
        let bounds = cx.bounds();
        let as_the_pressable_in_it = cx.corner(Corner::Control, TILE_RADIUS, bounds.height);
        let border = Border {
            width: 1.0,
            color: cx.color(DIVIDER),
        };
        let fill = cx.color(Role::Surface);
        cx.rounded_rect(bounds, as_the_pressable_in_it, fill, border);
    }
}
