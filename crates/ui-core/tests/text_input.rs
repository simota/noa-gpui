//! What every widget a person types text into owes the input method and the pointer,
//! whichever widget it is: one list of them ([`HOSTS`]), and each rule checked over all of
//! it. A widget that answers `Widget::text_input_area` is added to the list
//! (`every_text_input_is_held_to_the_shared_rules` in `conventions.rs`).

use noa_gpui_core::accesskit::{Action, ActionRequest, TreeId};
use noa_gpui_core::style::{FlexDirection, Size as LayoutSize, percent};
use noa_gpui_core::widgets::{
    CollectionItem, CollectionView, ColumnSort, ComboBox, CommandPalette, Container, FindBar,
    InlineEditableLabel, Label, NumberInput, OutlineItem, OutlineView, PaletteCommand, Rule,
    RuleEditor, RuleField, RuleOperator, SearchField, SecureTextField, TableColumn, TableData,
    TableView, TextArea, TextField, TextView, TokenField, Toolbar, ToolbarItem,
};
use noa_gpui_core::{
    Event, Key, Modifiers, PointerButton, Shortcut, ShortcutPressed, Style, UiTree, WidgetId,
    access_item_id,
};
use noa_gpui_scene::{DrawCommand, Point, Rect, Size};
use noa_gpui_text::{FontOptions, TextStore};
use std::borrow::Cow;

const VIEWPORT: Size = Size::new(800.0, 600.0);
const TEXT: &str = "1234567890";
const COMPOSED: &str = "にほん";
const PRIMARY: PointerButton = PointerButton::Primary;
const COMMAND: Modifiers = Modifiers {
    shift: false,
    ctrl: false,
    alt: false,
    meta: true,
    command: true,
    command_is_meta: true,
};

struct Harness {
    tree: UiTree,
    text: TextStore,
    root: WidgetId,
}

impl Harness {
    fn new() -> Self {
        let mut tree = UiTree::new();
        let root = tree.insert(
            None,
            Container::new(Style {
                flex_direction: FlexDirection::Column,
                align_items: noa_gpui_core::style::AlignItems::START,
                size: LayoutSize {
                    width: percent(1.0),
                    height: percent(1.0),
                },
                ..Default::default()
            }),
        );
        Self {
            tree,
            text: TextStore::new(FontOptions {
                locale: "en-US".into(),
                load_system_fonts: false,
            }),
            root,
        }
    }

    fn add(&mut self, widget: impl noa_gpui_core::Widget) -> WidgetId {
        let id = self.tree.insert(Some(self.root), widget);
        self.prepare();
        id
    }

    fn prepare(&mut self) {
        self.tree.prepare(VIEWPORT, &mut self.text);
    }

    fn send(&mut self, event: Event) {
        self.tree.dispatch(event, &mut self.text);
        self.prepare();
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        self.send(Event::KeyDown { key, modifiers });
    }

    fn type_text(&mut self, text: &str) {
        self.send(Event::Text(text.into()));
    }

    fn compose(&mut self, text: &str) {
        self.send(Event::Composition {
            text: text.into(),
            cursor: Some((text.len(), text.len())),
        });
    }

    fn down(&mut self, pos: Point, button: PointerButton) {
        self.send(Event::PointerDown { pos, button });
    }

    fn up(&mut self, pos: Point, button: PointerButton) {
        self.send(Event::PointerUp { pos, button });
    }

    fn hover(&mut self, pos: Point) {
        self.send(Event::PointerMove { pos });
    }

    fn composition(&self) -> Option<String> {
        let context = self.tree.ime_context(&self.text)?;
        context
            .composition
            .map(|range| context.text[range].to_owned())
    }

    fn caret(&self) -> Rect {
        self.tree.text_input_area().expect("a caret in the input")
    }

    /// The text selected, as copying it gives it ("" with none).
    fn selected(&mut self) -> String {
        self.tree.clipboard().write_text("");
        self.key(Key::Char('c'), COMMAND);
        self.tree.clipboard().read_text().unwrap_or_default()
    }

    fn all(&mut self) -> String {
        self.key(Key::Char('a'), COMMAND);
        self.selected()
    }

    fn draws(&self, text: &str) -> bool {
        self.tree.display_list().commands().iter().any(|c| {
            matches!(c, DrawCommand::Text { layout, .. }
                if self.text.layouts().buffer(*layout).lines.iter().any(|l| l.text().contains(text)))
        })
    }

    /// Points in the text: just before its first character, and well into it.
    fn points(&mut self) -> (Point, Point, Point) {
        self.key(Key::Home, Modifiers::default());
        let start = self.caret();
        self.key(Key::End, Modifiers::default());
        let end = self.caret();
        let y = start.y + start.height / 2.0;
        let x = |part: f32| start.x + (end.x - start.x) * part;
        (
            Point::new(x(0.02), y),
            Point::new(x(0.35), y),
            Point::new(x(0.85), y),
        )
    }
}

struct Cells(String);

impl TableData for Cells {
    fn row_count(&self) -> usize {
        3
    }

    fn cell(&self, row: usize, _column: usize) -> Cow<'_, str> {
        match row {
            0 => Cow::Borrowed(&self.0),
            1 => "other".into(),
            _ => "third".into(),
        }
    }

    fn set_cell(&mut self, _row: usize, _column: usize, text: &str) -> bool {
        self.0 = text.to_owned();
        true
    }
}

fn table() -> TableView {
    TableView::new(
        vec![
            TableColumn::new("Name", 300.0)
                .sort(ColumnSort::Text)
                .editable(true),
        ],
        Cells(TEXT.into()),
    )
    .value_filters(true)
    .width(400.0)
    .height(300.0)
}

type Start = fn(&mut Harness) -> WidgetId;

/// Insert each widget and start typing into it, holding [`TEXT`] with the caret at its
/// end.
const HOSTS: &[(&str, Start)] = &[
    ("TextField", |h| {
        let id = h.add(TextField::new("", 300.0));
        typed(h, id)
    }),
    ("SearchField", |h| {
        let id = h.add(SearchField::new("", 300.0));
        typed(h, id)
    }),
    ("ComboBox", |h| {
        let id = h.add(ComboBox::new([TEXT, "other"], 300.0));
        typed(h, id)
    }),
    ("ComboBox with a completion list", |h| {
        let id = h.add(ComboBox::new(["12345678901", "other"], 300.0).completion_list(true));
        typed(h, id)
    }),
    ("TokenField", |h| {
        let id = h.add(TokenField::new("", 400.0).with_tokens(["one", "two"]));
        typed(h, id)
    }),
    ("TokenField with completions", |h| {
        let id = h.add(TokenField::new("", 400.0).completions(["12345678901", "other"]));
        typed(h, id)
    }),
    ("NumberInput", |h| {
        let id = h.add(NumberInput::new(0.0, 1e12, 0.0).width(300.0));
        h.tree.set_focus(Some(id));
        h.prepare();
        typed(h, id)
    }),
    ("TextArea", |h| {
        let id = h.add(TextArea::new("").width(300.0));
        typed(h, id)
    }),
    ("TextView", |h| {
        let id = h.add(TextView::new(80.0).width(300.0));
        typed(h, id)
    }),
    ("FindBar", |h| {
        let id = h.add(FindBar::new());
        typed(h, id)
    }),
    ("FindBar's replacement", |h| {
        let id = h.add(FindBar::new().replacing(true));
        h.tree.set_focus(Some(id));
        h.key(Key::Tab, Modifiers::default());
        h.type_text(TEXT);
        id
    }),
    ("Toolbar", |h| {
        let id = h.add(Toolbar::new(vec![ToolbarItem::search(
            "Search", 300.0, 200.0,
        )]));
        typed(h, id)
    }),
    ("CommandPalette", |h| {
        let id = h.add(CommandPalette::new(vec![
            PaletteCommand::new("Open"),
            PaletteCommand::new("Close"),
        ]));
        typed(h, id)
    }),
    ("RuleEditor", |h| {
        let fields = vec![RuleField::text("Name")];
        let rule = |value: &str| Rule {
            field: 0,
            operator: RuleOperator::Contains,
            value: value.into(),
        };
        let id = h.add(RuleEditor::new(fields, 700.0).rules_from([rule(""), rule("x")]));
        typed(h, id)
    }),
    ("InlineEditableLabel", |h| {
        let id = h.add(InlineEditableLabel::new(TEXT));
        h.tree
            .update::<InlineEditableLabel, _>(id, |l, cx| l.begin_editing(cx));
        started(h, id)
    }),
    ("OutlineView", |h| {
        let items = vec![OutlineItem::new(TEXT), OutlineItem::new("other")];
        let id = h.add(OutlineView::new(items).width(400.0).height(200.0));
        h.tree
            .update::<OutlineView, _>(id, |v, cx| v.rename_item(cx, 0));
        started(h, id)
    }),
    ("CollectionView", |h| {
        let items = vec![CollectionItem::new(TEXT), CollectionItem::new("other")];
        let id = h.add(CollectionView::new(items).width(400.0).height(200.0));
        h.tree
            .update::<CollectionView, _>(id, |v, cx| v.rename_item(cx, 0));
        started(h, id)
    }),
    ("TableView", |h| {
        let id = h.add(table());
        h.tree
            .update::<TableView, _>(id, |t, cx| t.edit_cell(cx, 0, 0));
        started(h, id)
    }),
    ("ValueFilterPanel", |h| {
        let id = h.add(table());
        let table = h.tree.window_rect(id).unwrap();
        // The header's filter button.
        let at = Point::new(table.x + 1.0 + 300.0 - 14.0, table.y + 12.0);
        h.down(at, PRIMARY);
        h.up(at, PRIMARY);
        let panel = h.tree.overlays().next().expect("the filter panel opened");
        h.type_text(TEXT);
        panel
    }),
];

fn typed(h: &mut Harness, id: WidgetId) -> WidgetId {
    h.tree.set_focus(Some(id));
    h.prepare();
    h.type_text(TEXT);
    started(h, id)
}

fn started(h: &mut Harness, id: WidgetId) -> WidgetId {
    h.tree.set_focus(Some(id));
    h.prepare();
    h.key(Key::End, Modifiers::default());
    id
}

/// Run `rule` on every host and report all that break it.
fn each_host(rule: impl Fn(&mut Harness, WidgetId) -> Result<(), String>) {
    let broken: Vec<String> = HOSTS
        .iter()
        .filter_map(|(name, start)| {
            let mut h = Harness::new();
            let id = start(&mut h);
            assert_eq!(h.tree.focused(), Some(id), "{name} has the keyboard");
            assert!(h.draws(TEXT), "{name} shows its text");
            h.tree.take_messages();
            rule(&mut h, id)
                .err()
                .map(|problem| format!("{name}: {problem}"))
        })
        .collect();
    assert!(broken.is_empty(), "\n{}", broken.join("\n"));
}

fn same<T: PartialEq + std::fmt::Debug>(what: &str, got: T, wanted: T) -> Result<(), String> {
    if got == wanted {
        Ok(())
    } else {
        Err(format!("{what}: {got:?}, not {wanted:?}"))
    }
}

/// The keys an input method uses while it composes: to move between its clauses and
/// candidates, to take one, and to give up.
const IME_KEYS: [Key; 13] = [
    Key::ArrowDown,
    Key::ArrowUp,
    Key::ArrowLeft,
    Key::ArrowRight,
    Key::Home,
    Key::End,
    Key::PageUp,
    Key::PageDown,
    Key::Space,
    Key::Backspace,
    Key::Tab,
    Key::Enter,
    Key::Escape,
];

#[test]
fn keys_are_the_input_methods_while_it_composes() {
    each_host(|h, id| {
        h.compose(COMPOSED);
        h.tree.take_messages();
        let overlays = h.tree.overlays().count();
        for key in IME_KEYS {
            h.key(key, Modifiers::default());
            same(
                &format!("composition after {key:?}"),
                h.composition().as_deref(),
                Some(COMPOSED),
            )?;
            same(&format!("focus after {key:?}"), h.tree.focused(), Some(id))?;
            same(
                &format!("overlays after {key:?}"),
                h.tree.overlays().count(),
                overlays,
            )?;
            same(
                &format!("messages after {key:?}"),
                h.tree.take_messages().len(),
                0,
            )?;
        }
        h.type_text("日本");
        same("text", h.all(), format!("{TEXT}日本"))
    });
}

#[test]
fn a_composition_cancelled_gives_the_keys_back() {
    each_host(|h, _| {
        h.compose(COMPOSED);
        h.compose("");
        h.key(Key::Backspace, Modifiers::default());
        h.key(Key::Home, Modifiers::default());
        h.type_text("5");
        same("text", h.all(), format!("5{}", &TEXT[..TEXT.len() - 1]))
    });
}

/// Composed text on screen that the widget no longer reports would leave the input
/// method's keys to the widget. So wherever a press or assistive technology leads, the
/// composition goes on or is dropped.
#[test]
fn turning_to_another_part_keeps_or_drops_what_is_composed() {
    let mut broken = Vec::new();
    for (name, start) in HOSTS {
        // Each from the start: a press may end the typing, or close the widget.
        let mut check = |what: String, turn: &dyn Fn(&mut Harness, WidgetId)| {
            let mut h = Harness::new();
            let id = start(&mut h);
            h.compose(COMPOSED);
            assert!(h.draws(COMPOSED), "{name} shows what is composed");
            turn(&mut h, id);
            if h.draws(COMPOSED) && h.composition().is_none() {
                broken.push(format!("{name}: {what}"));
            }
        };
        let mut h = Harness::new();
        let id = start(&mut h);
        let bounds = h.tree.window_rect(id).unwrap();
        let (columns, rows) = (12, (bounds.height / 14.0).ceil() as usize);
        for i in 0..columns * rows {
            let at = Point::new(
                bounds.x + bounds.width * ((i % columns) as f32 + 0.5) / columns as f32,
                bounds.y + bounds.height * ((i / columns) as f32 + 0.5) / rows as f32,
            );
            check(format!("a press at {at:?}"), &|h, _| {
                h.down(at, PRIMARY);
                h.up(at, PRIMARY);
            });
        }
        let nodes = h.tree.accessibility_update(1.0).nodes;
        let items = (0..64).filter(|&item| {
            let item = access_item_id(id, item);
            nodes.iter().any(|(node, _)| *node == item)
        });
        for item in items {
            check(format!("item {item} activated"), &|h, id| {
                h.tree.accessibility_action(
                    &ActionRequest {
                        action: Action::Click,
                        target_tree: TreeId::ROOT,
                        target_node: access_item_id(id, item),
                        data: None,
                    },
                    &mut h.text,
                );
                h.prepare();
            });
        }
    }
    assert!(broken.is_empty(), "\n{}", broken.join("\n"));
}

#[test]
fn the_input_method_can_convert_a_word_again() {
    each_host(|h, _| {
        let context = h.tree.ime_context(&h.text).ok_or("no context")?;
        same("context", context.text.as_str(), TEXT)?;
        let word = context.base..context.base + 4;
        h.send(Event::ImeSelect(word));
        h.compose(COMPOSED);
        same(
            "context composing",
            h.tree.ime_context(&h.text).unwrap().text,
            format!("{COMPOSED}{}", &TEXT[4..]),
        )?;
        h.type_text("日本");
        same("text", h.all(), format!("日本{}", &TEXT[4..]))
    });
}

#[test]
fn a_composition_ends_uncommitted_when_the_focus_leaves() {
    each_host(|h, id| {
        h.compose(COMPOSED);
        same("drawn while composing", h.draws(COMPOSED), true)?;
        h.tree.set_focus(None);
        h.prepare();
        same("drawn after", h.draws(COMPOSED), false)?;
        h.tree.set_focus(Some(id));
        h.prepare();
        same("composition", h.composition(), None)
    });
}

#[test]
fn a_drag_over_the_text_ends_with_the_capture() {
    each_host(|h, _| {
        let (start, middle, far) = h.points();
        h.down(start, PRIMARY);
        h.hover(middle);
        let selected = h.selected();
        same("something selected", selected.is_empty(), false)?;
        // The release of another button ends the capture as well.
        h.up(middle, PointerButton::Middle);
        h.hover(far);
        same("selected by a later hover", h.selected(), selected)
    });
}

#[test]
fn a_drag_over_the_text_ends_when_the_input_is_disabled_or_hidden() {
    for hide in [false, true] {
        each_host(|h, id| {
            let (start, middle, far) = h.points();
            h.down(start, PRIMARY);
            h.hover(middle);
            for off in [true, false] {
                if hide {
                    h.tree.set_hidden(id, off);
                } else {
                    h.tree.set_enabled(id, !off);
                }
                h.prepare();
            }
            h.tree.set_focus(Some(id));
            h.prepare();
            if h.tree.text_input_area().is_none() {
                // Losing the focus ended the editing (a rename is committed).
                return Ok(());
            }
            h.key(Key::Home, Modifiers::default());
            h.hover(far);
            same("selected by a later hover", h.selected(), String::new())
        });
    }
}

#[test]
fn an_input_that_is_removed_leaves_no_text_behind() {
    for (name, start) in HOSTS {
        let mut h = Harness::new();
        let before = h.text.layouts().len();
        let id = start(&mut h);
        h.compose(COMPOSED);
        for overlay in h.tree.overlays().collect::<Vec<_>>() {
            h.tree.close_overlay(overlay, &mut h.text);
        }
        let children: Vec<WidgetId> = h.tree.children(h.root).to_vec();
        for child in children {
            h.tree.remove(child, &mut h.text);
        }
        h.prepare();
        assert!(!h.tree.contains(id), "{name}");
        assert_eq!(h.text.layouts().len(), before, "{name}");
    }
}

#[test]
fn the_caret_of_a_text_wider_than_the_input_stays_in_it() {
    each_host(|h, id| {
        h.type_text(&"1234567890".repeat(12));
        let frame = h.tree.window_rect(id).unwrap();
        let inside = |caret: Rect| caret.x >= frame.x && caret.right() <= frame.right();
        for key in [Key::End, Key::Home, Key::End] {
            h.key(key, Modifiers::default());
            let caret = h.caret();
            if !inside(caret) {
                return Err(format!(
                    "after {key:?} the caret {caret:?} is outside {frame:?}"
                ));
            }
        }
        Ok(())
    });
}

#[test]
fn an_edit_is_pasted_cut_and_undone() {
    each_host(|h, _| {
        h.tree.clipboard().write_text("42");
        h.key(Key::Char('v'), COMMAND);
        same("pasted", h.all(), format!("{TEXT}42"))?;
        h.key(Key::Char('z'), COMMAND);
        same("undone", h.all(), TEXT.to_owned())?;
        h.key(Key::Char('x'), COMMAND);
        same("cut", h.all(), String::new())?;
        h.key(Key::Char('z'), COMMAND);
        same("put back", h.all(), TEXT.to_owned())
    });
}

#[test]
fn assistive_technology_reads_the_text_typed() {
    each_host(|h, _| {
        let update = h.tree.accessibility_update(1.0);
        let read = update
            .nodes
            .iter()
            .any(|(_, node)| node.value().is_some_and(|v| v.contains(TEXT)));
        same("read out", read, true)
    });
}

#[test]
fn the_pointer_over_the_text_is_an_i_beam() {
    each_host(|h, _| {
        let (_, middle, _) = h.points();
        h.hover(middle);
        same("cursor", h.tree.cursor(), noa_gpui_core::Cursor::Text)
    });
}

#[test]
fn a_double_click_selects_the_word_and_typing_replaces_it() {
    each_host(|h, _| {
        let (_, middle, _) = h.points();
        for _ in 0..2 {
            h.down(middle, PRIMARY);
            h.up(middle, PRIMARY);
        }
        same("selected", h.selected(), TEXT.to_owned())?;
        h.type_text("7");
        same("replaced", h.all(), "7".to_owned())
    });
}

#[test]
fn the_input_method_sees_what_was_typed_since_the_last_layout() {
    each_host(|h, _| {
        h.tree.dispatch(Event::Text("55".into()), &mut h.text);
        let context = h.tree.ime_context(&h.text).ok_or("no context")?;
        same("context", context.text, format!("{TEXT}55"))?;
        same("caret", context.selection.end, TEXT.len() + 2)
    });
}

/// Labels and password fields take no input method, so they are not in [`HOSTS`]; text is
/// selected in them all the same.
#[test]
fn a_drag_over_text_without_an_input_method_ends_with_the_capture() {
    let mut h = Harness::new();
    let label = h.add(Label::new(TEXT).selectable(true));
    let password = h.add(SecureTextField::new("", 300.0));
    h.tree.set_focus(Some(password));
    h.type_text(TEXT);
    for id in [label, password] {
        let frame = h.tree.window_rect(id).unwrap();
        let at = |x: f32| Point::new(frame.x + x, frame.y + frame.height / 2.0);
        h.down(at(1.0), PRIMARY);
        h.hover(at(30.0));
        let drawn = h.tree.display_list().commands().to_vec();
        h.up(at(30.0), PointerButton::Middle);
        h.hover(at(70.0));
        assert_eq!(h.tree.display_list().commands(), drawn, "{id:?}");
    }
}

#[test]
fn keys_are_the_input_methods_before_the_first_layout_too() {
    let mut h = Harness::new();
    let label = h.add(InlineEditableLabel::new(TEXT));
    h.tree
        .update::<InlineEditableLabel, _>(label, |l, cx| l.begin_editing(cx));
    h.tree.set_focus(Some(label));
    for event in [
        Event::Composition {
            text: COMPOSED.into(),
            cursor: None,
        },
        Event::KeyDown {
            key: Key::Enter,
            modifiers: Modifiers::default(),
        },
    ] {
        h.tree.dispatch(event, &mut h.text);
    }
    let editing = h.tree.get::<InlineEditableLabel>(label).unwrap();
    assert!(editing.is_editing(), "Return took the word, not the name");
}

#[test]
fn shortcuts_wait_until_the_composition_ends() {
    let mut h = Harness::new();
    let field = h.add(TextField::new("", 300.0));
    let save = Shortcut::command('s');
    h.tree.add_shortcut(save, field);
    h.tree.set_focus(Some(field));
    let saves = |h: &mut Harness| {
        h.key(Key::Char('s'), COMMAND);
        let messages = h.tree.take_messages();
        let pressed = messages
            .iter()
            .filter(|m| m.downcast_ref::<ShortcutPressed>().is_some());
        pressed.count()
    };
    h.compose(COMPOSED);
    assert_eq!(saves(&mut h), 0);
    h.type_text("日本");
    assert_eq!(saves(&mut h), 1);
}
