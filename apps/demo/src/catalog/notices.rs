use noa_gpui_core::style::{
    AlignItems, FlexDirection, Position, Size as LayoutSize, auto, length, percent,
};
use noa_gpui_core::widgets::{
    Badge, BannerAction, BannerClosed, Button, ButtonClicked, Container, EmptyState, HoverCard,
    Image, Kbd, Label, NotificationBanner, Skeleton, StatusBar, Switch, Tag, TagRemoved, TagStyle,
    Toast, ToastAction, Toggled, Tone,
};
use noa_gpui_core::{Key, Message, Role, Shortcut, Style, WidgetId, WindowCorner};
use noa_gpui_scene::Size;

use super::kit::{DIVIDER, Kit, gap, result_label, row_style, set_result};
use super::{Demo, DemoCx, SectionSpec};

pub const SECTIONS: [SectionSpec; 7] = [
    SectionSpec {
        title: "Toast",
        lead: "Short notices stacked in a corner of the window that hide themselves after a few \
               seconds, or stay until closed. One can carry an action such as Undo.",
        guide: &[
            ("Rest the pointer on a toast", "It stays."),
            ("Waiting", "Draws no frames, so the app idles at 0 FPS."),
        ],
        build: toasts,
    },
    SectionSpec {
        title: "Notification banner",
        lead: "A notice set into the layout, as wide as its container: information, success, a \
               warning or an error, with an optional action and an × that removes it.",
        guide: &[
            ("Focused: [Return]", "Runs the action."),
            ("Focused: [Escape]", "Closes it."),
        ],
        build: banners,
    },
    SectionSpec {
        title: "Badge and tag",
        lead: "Badges put a count, short text or a dot on the corner of an icon; counts above 99 \
               show as 99+, and zero hides the badge. Tags name a status or category in the \
               color of its tone.",
        guide: &[(
            "× or [Backspace] on a removable tag",
            "Removes it; removable tags take focus.",
        )],
        build: badges,
    },
    SectionSpec {
        title: "Keycaps",
        lead: "Keys drawn as keycaps, one per key, for shortcuts in help text and command \
               palettes. A shortcut is written as in the platform's menus: glyphs on a Mac, \
               names elsewhere.",
        guide: &[],
        build: keycaps,
    },
    SectionSpec {
        title: "Skeleton",
        lead: "Gray placeholders in the shape of content that is still loading, with a shimmer \
               passing over them (circles pulse). Like the progress indicators they draw frames \
               only while animating and on screen.",
        guide: &[],
        build: skeletons,
    },
    SectionSpec {
        title: "Hover card",
        lead: "A card that shows below what the pointer rests on.",
        guide: &[
            (
                "Rest the pointer on the name",
                "After half a second a card shows below it.",
            ),
            (
                "Keep the pointer on the name or the card",
                "The card stays, so its button can be clicked.",
            ),
            (
                "Leave both, click elsewhere, scroll or [Escape]",
                "The card hides (shortly after the pointer leaves both).",
            ),
        ],
        build: hover_card,
    },
    SectionSpec {
        title: "Empty state and status bar",
        lead: "What a view shows when it has nothing to show — a title, an explanation and the \
               action that fills it — and a strip along the bottom of a window with items at \
               both ends. Both are arrangements of labels, buttons and containers.",
        guide: &[],
        build: empty_and_status,
    },
];

struct ToastDemo {
    plain: WidgetId,
    undo: WidgetId,
    persistent: WidgetId,
    top: WidgetId,
    status: WidgetId,
    count: u32,
}

impl Demo for ToastDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if message.downcast_ref::<ToastAction>().is_some() {
            Toast::new("Moved back").show(cx.tree);
            set_result(cx.tree, self.status, "Last event", "Undo -> Moved back");
            return true;
        }
        if message.downcast_ref::<ButtonClicked>().is_none() {
            return false;
        }
        let (toast, note) = if message.source == self.plain {
            self.count += 1;
            let msg = format!("Message {} sent", self.count);
            (Toast::new(&msg), msg)
        } else if message.source == self.undo {
            (
                Toast::new("3 files moved to the Trash").action("Undo"),
                "With Undo".to_owned(),
            )
        } else if message.source == self.persistent {
            (
                Toast::new("Export finished. This one stays until you close it.").persistent(),
                "Persistent toast".to_owned(),
            )
        } else if message.source == self.top {
            (
                Toast::new("Up here instead").duration(2.5),
                "Top right toast".to_owned(),
            )
        } else {
            return false;
        };
        set_result(cx.tree, self.status, "Last event", &note);
        if message.source == self.top {
            toast.show_below(cx.tree, WindowCorner::TopRight, cx.content_top);
        } else {
            toast.show(cx.tree);
        }
        true
    }
}

fn toasts(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.card(
        "`Toast::new(message).action(\"Undo\")\n\
         .show(tree)` · `Toast::new(message).persistent()\n\
         .show(tree)` · `Toast::new(message).duration(2.5)\n\
         .show_below(\n\
         tree, WindowCorner::TopRight, top)`",
    );
    let row = kit.tree.insert(Some(card), Container::new(row_style(8.0)));
    let plain = kit.tree.insert(Some(row), Button::new("Show"));
    let undo = kit.tree.insert(Some(row), Button::new("With Undo"));
    let row = kit.tree.insert(Some(card), Container::new(row_style(8.0)));
    let persistent = kit.tree.insert(Some(row), Button::new("Persistent"));
    let top = kit.tree.insert(Some(row), Button::new("Top right"));
    let status = result_label(kit.tree, card, "Last event", "—");
    Box::new(ToastDemo {
        plain,
        undo,
        persistent,
        top,
        status,
        count: 0,
    })
}

struct BannerDemo {
    column: WidgetId,
    reset: WidgetId,
    status: WidgetId,
    banners: [WidgetId; 4],
}

fn add_banners(tree: &mut noa_gpui_core::UiTree, column: WidgetId) -> [WidgetId; 4] {
    [
        NotificationBanner::new("A new version is ready to install.").action("Restart"),
        NotificationBanner::new("Your changes were saved.").tone(Tone::Success),
        NotificationBanner::new("Your trial ends in 3 days. Upgrade to keep your projects.")
            .title("Trial ending")
            .tone(Tone::Warning)
            .action("Upgrade"),
        NotificationBanner::new("The connection to the server was lost.")
            .title("Offline")
            .tone(Tone::Critical),
    ]
    .map(|banner| tree.insert(Some(column), banner))
}

impl Demo for BannerDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if message.downcast_ref::<BannerAction>().is_some() {
            let (status, toast) = if message.source == self.banners[0] {
                ("Restart", "Restarting to install update…")
            } else if message.source == self.banners[2] {
                ("Upgrade", "Upgrade options would open here")
            } else {
                return false;
            };
            set_result(cx.tree, self.status, "Last event", status);
            Toast::new(toast).show(cx.tree);
            return true;
        }
        if message.downcast_ref::<BannerClosed>().is_some()
            && self.banners.contains(&message.source)
        {
            cx.tree.set_enabled(self.reset, true);
            set_result(cx.tree, self.status, "Last event", "dismissed");
            return true;
        }
        if message.source != self.reset || message.downcast_ref::<ButtonClicked>().is_none() {
            return false;
        }
        for child in cx.tree.children(self.column).to_vec() {
            cx.tree.remove(child, cx.text);
        }
        self.banners = add_banners(cx.tree, self.column);
        if cx.tree.focused() == Some(self.reset) {
            cx.tree.set_focus(Some(self.banners[0]));
        }
        cx.tree.set_enabled(self.reset, false);
        set_result(cx.tree, self.status, "Last event", "—");
        true
    }
}

fn banners(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.wide_card(
        "`NotificationBanner::new(message).title(\"Trial ending\")\n\
         .tone(Tone::Warning).action(\"Upgrade\")` The others are Accent, the default, Success \
         and Critical.",
        560.0,
    );
    let column = kit.tree.insert(
        Some(card),
        Container::new(Style {
            flex_direction: FlexDirection::Column,
            gap: gap(0.0, 8.0),
            size: LayoutSize {
                width: percent(1.0),
                height: auto(),
            },
            ..Default::default()
        }),
    );
    let banners = add_banners(kit.tree, column);
    let controls = kit.tree.insert(
        Some(card),
        Container::new(Style {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::START,
            gap: gap(0.0, 8.0),
            size: LayoutSize {
                width: percent(1.0),
                height: auto(),
            },
            ..Default::default()
        }),
    );
    let reset = kit
        .tree
        .insert(Some(controls), Button::new("Show all again"));
    kit.tree.set_enabled(reset, false);
    let status = result_label(kit.tree, controls, "Last event", "—");
    Box::new(BannerDemo {
        column,
        reset,
        status,
        banners,
    })
}

struct BadgeDemo {
    mail: WidgetId,
    more: WidgetId,
    clear: WidgetId,
    count: u32,
    badge_status: WidgetId,
    tags: WidgetId,
    tag_names: Vec<(WidgetId, &'static str)>,
    tags_status: WidgetId,
}

impl Demo for BadgeDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if message.downcast_ref::<TagRemoved>().is_some()
            && cx.tree.parent(message.source) == Some(self.tags)
        {
            if let Some(pos) = self
                .tag_names
                .iter()
                .position(|&(id, _)| id == message.source)
            {
                let (_, name) = self.tag_names.remove(pos);
                set_result(
                    cx.tree,
                    self.tags_status,
                    "Last event",
                    format!("removed {name}"),
                );
            }
            cx.tree.remove(message.source, cx.text);
            return true;
        }
        if message.downcast_ref::<ButtonClicked>().is_none() {
            return false;
        }
        if message.source == self.more {
            self.count = if self.count == 0 {
                1
            } else {
                self.count.saturating_mul(4)
            };
        } else if message.source == self.clear {
            self.count = 0;
        } else {
            return false;
        }
        let count = self.count;
        cx.tree
            .update::<Badge, _>(self.mail, |b, cx| b.set_count(cx, count));
        let text = if count == 0 {
            "0 (hidden)".to_owned()
        } else if count > 99 {
            format!("{count} (shown as 99+)")
        } else {
            count.to_string()
        };
        set_result(cx.tree, self.badge_status, "Count", &text);
        true
    }
}

/// A square standing for an icon, positioned so that badges attach to it.
fn icon(kit: &mut Kit, parent: WidgetId, index: usize) -> WidgetId {
    let frame = kit.tree.insert(
        Some(parent),
        Container::new(Style {
            position: Position::Relative,
            flex_shrink: 0.0,
            ..Default::default()
        }),
    );
    kit.tree.insert(
        Some(frame),
        Image::new(kit.assets.icons[index], Size::new(32.0, 32.0)),
    );
    frame
}

fn badges(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.card(
        "`Badge::count(3).attached()` · `Badge::dot()\n\
         .tone(Tone::Success).attached()` · `Badge::text(\"New\")\n\
         .tone(Tone::Accent).attached()`",
    );
    let row = kit.tree.insert(Some(card), Container::new(row_style(22.0)));
    let first = icon(kit, row, 0);
    let mail = kit.tree.insert(Some(first), Badge::count(3).attached());
    let second = icon(kit, row, 1);
    kit.tree
        .insert(Some(second), Badge::dot().tone(Tone::Success).attached());
    let third = icon(kit, row, 2);
    kit.tree.insert(
        Some(third),
        Badge::text("New").tone(Tone::Accent).attached(),
    );
    let row = kit.tree.insert(Some(card), Container::new(row_style(8.0)));
    let more = kit.tree.insert(Some(row), Button::new("More"));
    let clear = kit.tree.insert(Some(row), Button::new("Clear"));
    let badge_status = result_label(kit.tree, card, "Count", "3");

    let card = kit.card(
        "`Tag::new(\"rust\").tone(Tone::Accent)\n\
         .removable(true)` · `Tag::new(\"running\").tone(Tone::Success)\n\
         .style(TagStyle::Outlined)\n\
         .font_family(\"monospace\")` Also Neutral, Warning and Critical. The tag beside it is \
         StrongOutlined.",
    );
    let tones = kit.tree.insert(Some(card), Container::new(row_style(6.0)));
    for (text, tone) in [
        ("Draft", Tone::Neutral),
        ("In review", Tone::Accent),
        ("Shipped", Tone::Success),
    ] {
        kit.tree.insert(Some(tones), Tag::new(text).tone(tone));
    }
    let more_tones = kit.tree.insert(Some(card), Container::new(row_style(6.0)));
    kit.tree
        .insert(Some(more_tones), Tag::new("Blocked").tone(Tone::Warning));
    kit.tree
        .insert(Some(more_tones), Tag::new("Failed").tone(Tone::Critical));
    let outlined = kit.tree.insert(Some(card), Container::new(row_style(6.0)));
    kit.tree.insert(
        Some(outlined),
        Tag::new("running")
            .tone(Tone::Success)
            .style(TagStyle::Outlined)
            .font_family("monospace"),
    );
    kit.tree.insert(
        Some(outlined),
        Tag::new("exited (1)")
            .tone(Tone::Critical)
            .style(TagStyle::StrongOutlined)
            .font_family("monospace"),
    );
    let tags = kit.tree.insert(Some(card), Container::new(row_style(6.0)));
    let mut tag_names = Vec::new();
    for text in ["rust", "gpu", "ui"] {
        let id = kit.tree.insert(
            Some(tags),
            Tag::new(text).tone(Tone::Accent).removable(true),
        );
        tag_names.push((id, text));
    }
    let tags_status = result_label(kit.tree, card, "Last event", "—");
    Box::new(BadgeDemo {
        mail,
        more,
        clear,
        count: 3,
        badge_status,
        tags,
        tag_names,
        tags_status,
    })
}

fn keycaps(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.card("`Kbd::shortcut(\nShortcut::command('p').with_shift())`");
    for (label, shortcut) in [
        ("Command palette", Shortcut::command('p').with_shift()),
        ("Save", Shortcut::command('s')),
        ("Close", Shortcut::key(Key::Escape)),
    ] {
        let row = kit.tree.insert(Some(card), Container::new(row_style(10.0)));
        kit.tree.insert(
            Some(row),
            Label::new(label).color(Role::Muted).font_size(13.0),
        );
        kit.tree.insert(Some(row), Kbd::shortcut(shortcut));
    }
    let card = kit.card(
        "`Kbd::shortcut_with(\n\
         Shortcut::command('k').with_alt(), false)` · `Kbd::new([\"Fn\", \"F12\"])`",
    );
    let row = kit.tree.insert(Some(card), Container::new(row_style(10.0)));
    kit.tree.insert(
        Some(row),
        Kbd::shortcut_with(Shortcut::command('k').with_alt(), false),
    );
    kit.tree.insert(Some(card), Kbd::new(["Fn", "F12"]));
    Box::new(())
}

struct SkeletonDemo {
    switch: WidgetId,
    skeletons: Vec<WidgetId>,
}

impl Demo for SkeletonDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if message.source != self.switch {
            return false;
        }
        let Some(&Toggled(on)) = message.downcast_ref() else {
            return false;
        };
        for &id in &self.skeletons {
            cx.tree.update::<Skeleton, _>(id, |s, cx| {
                if on {
                    s.start_animation(cx)
                } else {
                    s.stop_animation(cx)
                }
            });
        }
        true
    }
}

fn skeletons(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.card(
        "`Skeleton::circle(40.0)` · `Skeleton::line(180.0)` · `Skeleton::new(244.0, 72.0)` · \
         `tree.update::<Skeleton, _>(\n\
         id, |s, cx| s.start_animation(cx))` The other lines are \
         140 and 160 wide.",
    );
    let mut skeletons = Vec::new();
    let row = kit.tree.insert(
        Some(card),
        Container::new(Style {
            align_items: AlignItems::START,
            ..row_style(12.0)
        }),
    );
    skeletons.push(kit.tree.insert(Some(row), Skeleton::circle(40.0)));
    let lines = kit.tree.insert(
        Some(row),
        Container::new(Style {
            flex_direction: FlexDirection::Column,
            gap: gap(0.0, 8.0),
            ..Default::default()
        }),
    );
    for width in [180.0, 140.0, 160.0] {
        skeletons.push(kit.tree.insert(Some(lines), Skeleton::line(width)));
    }
    skeletons.push(kit.tree.insert(Some(card), Skeleton::new(244.0, 72.0)));
    for &id in &skeletons {
        kit.tree
            .update::<Skeleton, _>(id, |s, cx| s.start_animation(cx));
    }
    let row = kit.tree.insert(Some(card), Container::new(row_style(8.0)));
    kit.tree.insert(
        Some(row),
        Label::new("Shimmer").color(Role::Muted).font_size(13.0),
    );
    let switch = kit.tree.insert(Some(row), Switch::new(true));
    kit.tree.set_accessible_label(switch, "Shimmer");
    Box::new(SkeletonDemo { switch, skeletons })
}

struct HoverCardDemo {
    follow: WidgetId,
    following: bool,
}

impl Demo for HoverCardDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if message.source != self.follow || message.downcast_ref::<ButtonClicked>().is_none() {
            return false;
        }
        self.following = !self.following;
        let title = if self.following {
            "Following"
        } else {
            "Follow"
        };
        cx.tree
            .update::<Button, _>(self.follow, |b, cx| b.set_label(cx, title));
        true
    }
}

fn hover_card(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.card("`HoverCard::new()` Its children are the name, then the card.");
    let row = kit.tree.insert(Some(card), Container::new(row_style(4.0)));
    kit.tree
        .insert(Some(row), Label::new("Written by").color(Role::Muted));
    let hover = kit.tree.insert(Some(row), HoverCard::new());
    kit.tree.insert(
        Some(hover),
        Label::new("@ada").color(Role::Text).weight(600),
    );
    let content = kit.tree.insert(
        Some(hover),
        Container::new(Style {
            flex_direction: FlexDirection::Column,
            gap: gap(0.0, 6.0),
            size: LayoutSize {
                width: length(220.0),
                height: auto(),
            },
            ..Default::default()
        }),
    );
    let head = kit
        .tree
        .insert(Some(content), Container::new(row_style(10.0)));
    kit.tree.insert(
        Some(head),
        Image::new(kit.assets.icons[3], Size::new(36.0, 36.0)),
    );
    let names = kit.tree.insert(
        Some(head),
        Container::new(Style {
            flex_direction: FlexDirection::Column,
            ..Default::default()
        }),
    );
    kit.tree
        .insert(Some(names), Label::new("Ada Lovelace").weight(600));
    kit.tree.insert(
        Some(names),
        Label::new("@ada").color(Role::Muted).font_size(12.0),
    );
    kit.tree.insert(
        Some(content),
        Label::new("Writes about analytical engines and the programs they run.")
            .wrap(true)
            .font_size(13.0),
    );
    let follow = kit.tree.insert(Some(content), Button::new("Follow"));
    Box::new(HoverCardDemo {
        follow,
        following: false,
    })
}

struct EmptyDemo {
    action: Option<WidgetId>,
    status: WidgetId,
}

impl Demo for EmptyDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if Some(message.source) != self.action || message.downcast_ref::<ButtonClicked>().is_none()
        {
            return false;
        }
        set_result(cx.tree, self.status, "Last event", "New Document");
        Toast::new("A new document would open here").show(cx.tree);
        true
    }
}

fn frame(kit: &mut Kit, parent: WidgetId, height: f32) -> WidgetId {
    kit.tree.insert(
        Some(parent),
        Container::new(Style {
            flex_direction: FlexDirection::Column,
            size: LayoutSize {
                width: percent(1.0),
                height: length(height),
            },
            ..Default::default()
        })
        .background(Role::Background)
        .border(1.0, DIVIDER)
        .radius(6.0),
    )
}

fn empty_and_status(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.wide_card(
        "`EmptyState::new(\"No documents\").message(message)\n\
         .action(\"New Document\").insert(tree, view)`",
        420.0,
    );
    let view = frame(kit, card, 200.0);
    let parts = EmptyState::new("No documents")
        .message("Documents you create or open appear here.")
        .action("New Document")
        .insert(kit.tree, view);
    let empty_status = result_label(kit.tree, card, "Last event", "—");

    let card = kit.wide_card("`StatusBar::insert(tree, window)`", 420.0);
    let window = frame(kit, card, 120.0);
    kit.tree.insert(
        Some(window),
        Container::new(Style {
            flex_grow: 1.0,
            ..Default::default()
        }),
    );
    let bar = StatusBar::insert(kit.tree, window);
    kit.tree.insert(
        Some(bar.leading),
        Label::new("INSERT").font_size(11.0).weight(600),
    );
    kit.tree.insert(
        Some(bar.leading),
        Label::new("main.rs").font_size(11.0).color(Role::Muted),
    );
    kit.tree.insert(
        Some(bar.trailing),
        Label::new("Ln 12, Col 8")
            .font_size(11.0)
            .color(Role::Muted),
    );
    kit.tree
        .insert(Some(bar.trailing), Badge::count(2).tone(Tone::Warning));
    Box::new(EmptyDemo {
        action: parts.action,
        status: empty_status,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::Assets;
    use crate::catalog::Catalog;
    use noa_gpui_core::{Event, Modifiers, PointerButton, UiTree};
    use noa_gpui_platform::Screen;
    use noa_gpui_scene::{ImageId, Point};
    use noa_gpui_text::{FontOptions, TextStore};

    fn make_catalog() -> (Catalog, TextStore, Size) {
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
        let viewport = Size::new(1280.0, 800.0);
        catalog.tree.prepare(viewport, &mut text);
        (catalog, text, viewport)
    }

    fn all_ids(tree: &UiTree) -> Vec<WidgetId> {
        let mut out = Vec::new();
        let mut stack = vec![tree.root().unwrap()];
        while let Some(id) = stack.pop() {
            out.push(id);
            stack.extend_from_slice(tree.children(id));
        }
        out
    }

    #[test]
    fn banner_actions_give_visible_feedback_and_reset_enables_on_dismiss() {
        let (mut catalog, mut text, viewport) = make_catalog();
        let index = catalog.section_index("Notification banner").unwrap();
        catalog.scroll_to(index);
        catalog.tree.prepare(viewport, &mut text);

        let ids = all_ids(&catalog.tree);
        let reset = ids
            .iter()
            .copied()
            .find(|&id| {
                catalog
                    .tree
                    .get::<Button>(id)
                    .is_some_and(|b| b.label() == "Show all again")
            })
            .expect("show all again button");
        let restart_banner = ids
            .iter()
            .copied()
            .find(|&id| {
                catalog
                    .tree
                    .get::<NotificationBanner>(id)
                    .is_some_and(|b| b.message().contains("ready to install"))
            })
            .expect("restart banner");
        let controls = catalog.tree.parent(reset).unwrap();
        let status = catalog.tree.children(controls)[1];

        assert!(!catalog.tree.is_enabled(reset));

        catalog.tree.set_focus(Some(restart_banner));
        catalog.dispatch(
            Event::KeyDown {
                key: Key::Enter,
                modifiers: Modifiers::default(),
            },
            &mut text,
        );
        assert_eq!(
            catalog.tree.get::<Label>(status).unwrap().text(),
            "Last event: Restart"
        );

        catalog.tree.set_focus(Some(restart_banner));
        catalog.dispatch(
            Event::KeyDown {
                key: Key::Escape,
                modifiers: Modifiers::default(),
            },
            &mut text,
        );
        assert!(catalog.tree.is_enabled(reset));

        catalog.tree.prepare(viewport, &mut text);
        let r = catalog.tree.window_rect(reset).unwrap();
        let pos = Point::new(r.x + r.width / 2.0, r.y + r.height / 2.0);
        let button = PointerButton::Primary;
        catalog.dispatch(Event::PointerDown { pos, button }, &mut text);
        catalog.dispatch(Event::PointerUp { pos, button }, &mut text);
        assert!(!catalog.tree.is_enabled(reset));
        assert_eq!(
            catalog.tree.get::<Label>(status).unwrap().text(),
            "Last event: —"
        );

        // From the keyboard, the focus goes on to the first banner shown again rather
        // than out of the page with the button that disables itself.
        let first = all_ids(&catalog.tree)
            .into_iter()
            .find(|&id| {
                catalog
                    .tree
                    .get::<NotificationBanner>(id)
                    .is_some_and(|b| b.message().contains("ready to install"))
            })
            .expect("shown again");
        catalog.tree.set_focus(Some(first));
        catalog.dispatch(
            Event::KeyDown {
                key: Key::Escape,
                modifiers: Modifiers::default(),
            },
            &mut text,
        );
        catalog.tree.prepare(viewport, &mut text);
        catalog.tree.set_focus(Some(reset));
        catalog.dispatch(
            Event::KeyDown {
                key: Key::Space,
                modifiers: Modifiers::default(),
            },
            &mut text,
        );
        assert!(!catalog.tree.is_enabled(reset));
        let focused = catalog.tree.focused().expect("the focus stays on the page");
        assert!(
            catalog
                .tree
                .get::<NotificationBanner>(focused)
                .is_some_and(|b| b.message().contains("ready to install")),
            "on the first banner"
        );
    }

    #[test]
    fn notices_cards_fit_at_320px_and_label_their_readouts() {
        let (mut catalog, mut text, _) = make_catalog();
        let narrow = Size::new(320.0, 640.0);
        Screen::prepare(&mut catalog, narrow, &mut text);

        let view = catalog.tree.window_rect(catalog.scroll).unwrap();
        let start = catalog.section_index(SECTIONS[0].title).unwrap();
        let sections =
            catalog.tree.children(catalog.scroll)[start..start + SECTIONS.len()].to_vec();

        for (spec, &section) in SECTIONS.iter().zip(&sections) {
            let mut stack = vec![section];
            while let Some(id) = stack.pop() {
                if let Some(l) = catalog.tree.get::<Label>(id) {
                    assert_ne!(
                        l.text(),
                        "—",
                        "section {} still has an unlabelled bare dash",
                        spec.title
                    );
                }
                stack.extend_from_slice(catalog.tree.children(id));
            }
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
                        child.right() <= r.right() - 16.0 + 0.5,
                        "{}: child {id:?} ends at {:.1}, past card inner {:.1}",
                        spec.title,
                        child.right(),
                        r.right() - 16.0
                    );
                    walk.extend_from_slice(catalog.tree.children(id));
                }
            }
        }

        let toast_section = sections[0];
        let show_btn = {
            let mut stack = vec![toast_section];
            let mut found = None;
            while let Some(id) = stack.pop() {
                if catalog
                    .tree
                    .get::<Button>(id)
                    .is_some_and(|b| b.label() == "Show")
                {
                    found = Some(id);
                    break;
                }
                stack.extend_from_slice(catalog.tree.children(id));
            }
            found.unwrap()
        };
        catalog.tree.set_focus(Some(show_btn));
        catalog.dispatch(
            Event::KeyDown {
                key: Key::Space,
                modifiers: Modifiers::default(),
            },
            &mut text,
        );
        let mut toast_labels = Vec::new();
        let mut stack = vec![toast_section];
        while let Some(id) = stack.pop() {
            if let Some(l) = catalog.tree.get::<Label>(id) {
                toast_labels.push(l.text().to_string());
            }
            stack.extend_from_slice(catalog.tree.children(id));
        }
        assert!(
            toast_labels
                .iter()
                .any(|t| t.starts_with("Last event:") && t.contains("Message 1 sent")),
            "expected Toast card readout to report shown toast, got {toast_labels:?}"
        );
    }
}
