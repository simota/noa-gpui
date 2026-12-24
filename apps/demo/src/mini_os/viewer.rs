use noa_gpui_core::style::{
    AlignItems, FlexDirection, JustifyContent, Rect as LayoutRect, Size as LayoutSize, auto,
    length, percent,
};
use noa_gpui_core::widgets::{Container, Label, Truncation};
use noa_gpui_core::{PaintCx, Role, Style, UiTree, Widget, WidgetId, accesskit};
use noa_gpui_scene::{Border, Color, Direction, Point, Rect, Size};

pub const VIEWER_SIZE: Size = Size::new(420.0, 340.0);
const MARGIN: f32 = 12.0;
const WIDTH_TO_HEIGHT: f32 = 16.0 / 10.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picture {
    OverlappingWindows,
    WindowsSideBySide,
    SunOverHills,
}

impl Picture {
    pub fn in_file(name: &str) -> Option<Self> {
        Some(match name {
            "Screenshot 1.png" => Self::OverlappingWindows,
            "Screenshot 2.png" => Self::WindowsSideBySide,
            "photo.jpg" => Self::SunOverHills,
            _ => return None,
        })
    }

    fn shows(self) -> &'static str {
        match self {
            Self::OverlappingWindows => "a desktop with two overlapping windows",
            Self::WindowsSideBySide => "a desktop with two windows side by side",
            Self::SunOverHills => "green hills under a low sun",
        }
    }
}

pub struct PictureView {
    picture: Picture,
    label: String,
}

impl PictureView {
    fn new(picture: Picture, file_name: &str) -> Self {
        Self {
            picture,
            label: format!("{file_name}: {}", picture.shows()),
        }
    }
}

pub fn insert_viewer(
    tree: &mut UiTree,
    window: WidgetId,
    picture: Picture,
    file_name: &str,
    kind_and_size: String,
) {
    let body = tree.insert(
        Some(window),
        Container::new(Style {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::CENTER,
            justify_content: JustifyContent::CENTER,
            gap: LayoutSize {
                width: length(0.0),
                height: length(8.0),
            },
            padding: LayoutRect::length(MARGIN),
            flex_grow: 1.0,
            min_size: LayoutSize {
                width: length(0.0),
                height: length(0.0),
            },
            ..Default::default()
        }),
    );
    tree.insert(Some(body), PictureView::new(picture, file_name));
    tree.insert(
        Some(body),
        Label::new(kind_and_size)
            .font_size(12.0)
            .color(Role::Muted)
            .truncation(Truncation::Tail),
    );
}

fn largest_picture_in(room: Rect) -> Rect {
    let width = room.width.min(room.height * WIDTH_TO_HEIGHT);
    let height = width / WIDTH_TO_HEIGHT;
    Rect::new(
        room.x + (room.width - width) / 2.0,
        room.y + (room.height - height) / 2.0,
        width,
        height,
    )
}

fn percent_of(of: Rect, x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect::new(
        of.x + of.width * x / 100.0,
        of.y + of.height * y / 100.0,
        of.width * width / 100.0,
        of.height * height / 100.0,
    )
}

fn fill(cx: &mut PaintCx, rect: Rect, radius: f32, color: Color) {
    cx.rounded_rect(rect, radius, color, Border::default());
}

fn disc(cx: &mut PaintCx, center: Point, radius: f32, color: Color) {
    cx.arc(center, radius / 2.0, radius, 1.0, color);
}

fn paint_window(cx: &mut PaintCx, window: Rect, screen: Rect, side: Color) {
    let unit = screen.width / 100.0;
    let shade = Rect::new(
        window.x - 0.3 * unit,
        window.y + 0.4 * unit,
        window.width + 0.6 * unit,
        window.height + 0.6 * unit,
    );
    fill(cx, shade, 1.6 * unit, Color::BLACK.with_alpha(0.22));
    fill(cx, window, 1.4 * unit, Color::hex(0xfafbfd));
    let bar = 4.0 * unit;
    for (i, light) in [0xff5f57, 0xfebc2e, 0x28c840].into_iter().enumerate() {
        let center = Point::new(
            window.x + (2.2 + 2.0 * i as f32) * unit,
            window.y + bar / 2.0,
        );
        disc(cx, center, 0.7 * unit, Color::hex(light));
    }
    let line = Rect::new(window.x, window.y + bar, window.width, 0.25 * unit);
    fill(cx, line, 0.0, Color::hex(0xd9dde6));
    let content = Rect::new(
        window.x + 1.6 * unit,
        window.y + bar + 1.8 * unit,
        window.width - 3.2 * unit,
        window.height - bar - 3.4 * unit,
    );
    fill(
        cx,
        percent_of(content, 0.0, 0.0, 26.0, 100.0),
        0.8 * unit,
        side,
    );
    for (i, width) in [58.0, 66.0, 44.0, 62.0, 50.0].into_iter().enumerate() {
        let row = percent_of(content, 32.0, 3.0 + 20.0 * i as f32, width, 9.0);
        let ink = Color::hex(if i == 0 { 0x8e97aa } else { 0xcfd5e0 });
        fill(cx, row, row.height / 2.0, ink);
    }
}

fn paint_desktop(cx: &mut PaintCx, screen: Rect, sky: [Color; 2], windows: [(Rect, Color); 2]) {
    let unit = screen.width / 100.0;
    cx.gradient(screen, 0.0, sky[0], sky[1], true);
    let glass = Color::WHITE.with_alpha(0.72);
    fill(cx, percent_of(screen, 0.0, 0.0, 100.0, 4.5), 0.0, glass);
    for (window, side) in windows {
        paint_window(cx, window, screen, side);
    }
    fill(
        cx,
        percent_of(screen, 37.0, 88.0, 26.0, 9.0),
        1.6 * unit,
        glass,
    );
    for (i, app) in [0x2f7de1, 0xe0a526, 0xe8762d, 0x7a7f8c]
        .into_iter()
        .enumerate()
    {
        let tile = percent_of(screen, 39.0 + 6.0 * i as f32, 89.6, 3.9, 6.24);
        fill(cx, tile, 0.9 * unit, Color::hex(app));
    }
}

fn paint_hills(cx: &mut PaintCx, scene: Rect) {
    let at = |x: f32, y: f32| {
        Point::new(
            scene.x + scene.width * x / 100.0,
            scene.y + scene.height * y / 100.0,
        )
    };
    let unit = scene.width / 100.0;
    cx.gradient(scene, 0.0, Color::hex(0x5fa8e8), Color::hex(0xfde3b8), true);
    let sun = at(68.0, 34.0);
    disc(cx, sun, 11.0 * unit, Color::hex(0xfff3cf).with_alpha(0.45));
    disc(cx, sun, 7.0 * unit, Color::hex(0xffd766));
    disc(cx, at(24.0, 150.0), 62.0 * unit, Color::hex(0x8fbf9a));
    disc(cx, at(84.0, 172.0), 72.0 * unit, Color::hex(0x6faa7c));
    disc(cx, at(46.0, 206.0), 84.0 * unit, Color::hex(0x4c8c5f));
    for (x, foot, height) in [(12.0, 86.0, 17.0), (19.0, 83.5, 22.0), (27.0, 81.0, 15.0)] {
        let tree = percent_of(
            scene,
            x - height * 0.17,
            foot - height,
            height * 0.34,
            height,
        );
        cx.triangle(tree, Direction::Up, Color::hex(0x2f6646));
    }
}

impl Widget for PictureView {
    fn style(&self) -> Style {
        Style {
            size: LayoutSize {
                width: percent(1.0),
                height: auto(),
            },
            aspect_ratio: Some(WIDTH_TO_HEIGHT),
            flex_shrink: 1.0,
            min_size: LayoutSize {
                width: length(0.0),
                height: length(0.0),
            },
            ..Default::default()
        }
    }

    fn paint(&mut self, cx: &mut PaintCx) {
        let picture = largest_picture_in(cx.bounds());
        cx.push_clip(picture);
        match self.picture {
            Picture::OverlappingWindows => paint_desktop(
                cx,
                picture,
                [Color::hex(0x3f7fd9), Color::hex(0xa9d3f5)],
                [
                    (
                        percent_of(picture, 12.0, 14.0, 46.0, 50.0),
                        Color::hex(0xdbe8fa),
                    ),
                    (
                        percent_of(picture, 40.0, 30.0, 48.0, 50.0),
                        Color::hex(0xfbecc8),
                    ),
                ],
            ),
            Picture::WindowsSideBySide => paint_desktop(
                cx,
                picture,
                [Color::hex(0x4b3f8f), Color::hex(0xe59aa8)],
                [
                    (
                        percent_of(picture, 6.0, 18.0, 43.0, 58.0),
                        Color::hex(0xe6e0f8),
                    ),
                    (
                        percent_of(picture, 51.0, 18.0, 43.0, 58.0),
                        Color::hex(0xfbdde2),
                    ),
                ],
            ),
            Picture::SunOverHills => paint_hills(cx, picture),
        }
        cx.pop_clip();
        let frame = Border {
            width: 1.0,
            color: cx.color(Role::Outline),
        };
        cx.rounded_rect(picture, 0.0, Color::TRANSPARENT, frame);
    }

    fn accessibility_role(&self) -> Option<accesskit::Role> {
        Some(accesskit::Role::Image)
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_label(self.label.clone());
    }
}
