use noa_gpui_core::style::{FlexDirection, Size as LayoutSize, percent};
use noa_gpui_core::text_edit::{TextEditor, TextFinder};
use noa_gpui_core::widgets::{
    Button, CollectionItem, CollectionView, ComboBox, Container, DateElements, DatePicker,
    DatePickerStyle, DateRangeChanged, FindAction, FindBar, FindOptions, FormField,
    InlineEditableLabel, ItemRenamed, LabelEdited, NumberInput, OutlineItem, OutlineView,
    REPEAT_DELAY, RangeChanged, SelectionChanged, ShortcutChanged, ShortcutRecorder, Slider,
    TableColumn, TableView, TextArea, TextChanged, TextField, TextView, TokenField, TokensChanged,
    ValueChanged, drive_find,
};
use noa_gpui_core::{
    DateTime, Event, Key, Message, Modifiers, PointerButton, Shortcut, ShortcutPressed, Style,
    UiTree, WidgetId, access_id, accesskit,
};
use noa_gpui_scene::{Point, Size};
use noa_gpui_text::{FontOptions, TextStore};

const VIEWPORT: Size = Size::new(800.0, 600.0);

struct Harness {
    tree: UiTree,
    text: TextStore,
    root: WidgetId,
    now: f64,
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
        let mut h = Self {
            tree,
            text: TextStore::new(FontOptions {
                locale: "en-US".into(),
                load_system_fonts: false,
            }),
            root,
            now: 10.0,
        };
        h.tree.set_now(h.now);
        h
    }

    fn add(&mut self, widget: impl noa_gpui_core::Widget) -> WidgetId {
        let id = self.tree.insert(Some(self.root), widget);
        self.prepare();
        id
    }

    fn prepare(&mut self) {
        self.tree.prepare(VIEWPORT, &mut self.text);
    }

    /// Let time pass (so presses do not count as double clicks).
    fn wait(&mut self, seconds: f64) {
        self.now += seconds;
        self.tree.set_now(self.now);
    }

    fn at(&self, id: WidgetId, x: f32, y: f32) -> Point {
        let r = self.tree.window_rect(id).unwrap();
        Point::new(r.x + x, r.y + y)
    }

    fn down(&mut self, pos: Point) {
        let button = PointerButton::Primary;
        self.tree
            .dispatch(Event::PointerDown { pos, button }, &mut self.text);
        self.prepare();
    }

    fn up(&mut self, pos: Point) {
        let button = PointerButton::Primary;
        self.tree
            .dispatch(Event::PointerUp { pos, button }, &mut self.text);
        self.prepare();
    }

    fn drag_to(&mut self, pos: Point) {
        self.tree
            .dispatch(Event::PointerMove { pos }, &mut self.text);
        self.prepare();
    }

    fn click(&mut self, pos: Point) {
        self.down(pos);
        self.up(pos);
    }

    fn key(&mut self, key: Key) {
        self.key_with(key, Modifiers::default());
    }

    fn key_with(&mut self, key: Key, modifiers: Modifiers) {
        self.tree
            .dispatch(Event::KeyDown { key, modifiers }, &mut self.text);
        self.prepare();
    }

    fn type_text(&mut self, text: &str) {
        self.tree.dispatch(Event::Text(text.into()), &mut self.text);
        self.prepare();
    }

    fn focus(&mut self, id: Option<WidgetId>) {
        self.tree.set_focus(id);
        self.prepare();
    }

    fn get<W: noa_gpui_core::Widget>(&self, id: WidgetId) -> &W {
        self.tree.get::<W>(id).unwrap()
    }

    fn messages(&mut self) -> Vec<Message> {
        self.tree.take_messages()
    }
}

fn values<T: 'static + Clone>(messages: &[Message]) -> Vec<T> {
    messages
        .iter()
        .filter_map(|m| m.downcast_ref::<T>().cloned())
        .collect()
}

/// Cmd on a Mac.
fn command() -> Modifiers {
    Modifiers {
        command: true,
        meta: true,
        ..Modifiers::on_apple()
    }
}

fn shift() -> Modifiers {
    Modifiers {
        shift: true,
        ..Default::default()
    }
}

#[test]
fn focus_changes_reach_the_widgets_after_the_event_that_moved_the_focus() {
    let mut h = Harness::new();
    let a = h.add(NumberInput::new(0.0, 10.0, 1.0));
    let b = h.add(TextField::new("", 100.0));
    h.focus(Some(a));
    assert!(h.get::<NumberInput>(a).is_editing());
    h.type_text("7");
    h.click(h.at(b, 10.0, 10.0));
    assert_eq!(h.get::<NumberInput>(a).value(), 7.0);
    assert!(!h.get::<NumberInput>(a).is_editing());
    assert_eq!(values::<ValueChanged>(&h.messages()), [ValueChanged(7.0)]);
}

#[test]
fn a_prefix_and_suffix_frame_the_input_without_being_part_of_it() {
    let mut h = Harness::new();
    let field = h.add(TextField::new("", 240.0).prefix("https://").suffix(".com"));
    h.focus(Some(field));
    h.type_text("example");
    let f = h.tree.get::<TextField>(field).unwrap();
    assert_eq!(f.text(), "example");
    assert_eq!((f.prefix_text(), f.suffix_text()), ("https://", ".com"));
    h.wait(1.0);
    h.click(h.at(field, 14.0, 12.0));
    assert_eq!(h.tree.get::<TextField>(field).unwrap().caret(), 0);
    let plain = h.add(TextField::new("", 240.0));
    h.focus(Some(plain));
    h.type_text("example");
    h.wait(1.0);
    h.click(h.at(plain, 14.0, 12.0));
    assert!(h.tree.get::<TextField>(plain).unwrap().caret() > 0);
}

#[test]
fn a_number_is_committed_clamped_on_return_and_bad_text_goes_back() {
    let mut h = Harness::new();
    let id = h.add(NumberInput::new(0.0, 100.0, 50.0).unit("px"));
    h.focus(Some(id));
    h.type_text("250");
    assert_eq!(h.get::<NumberInput>(id).text(), "250");
    h.key(Key::Enter);
    assert_eq!(h.get::<NumberInput>(id).value(), 100.0);
    assert_eq!(h.get::<NumberInput>(id).text(), "100");
    assert_eq!(values::<ValueChanged>(&h.messages()), [ValueChanged(100.0)]);
    h.type_text("12 px");
    h.key(Key::Enter);
    assert_eq!(h.get::<NumberInput>(id).value(), 12.0);
    h.messages();
    h.type_text("abc");
    h.key(Key::Enter);
    assert_eq!(h.get::<NumberInput>(id).value(), 12.0);
    assert_eq!(h.get::<NumberInput>(id).text(), "12");
    assert!(values::<ValueChanged>(&h.messages()).is_empty());
}

#[test]
fn rounding_never_leaves_the_range() {
    let mut h = Harness::new();
    let id = h.add(NumberInput::new(0.0, 0.75, 0.5).decimals(1));
    h.focus(Some(id));
    h.type_text("0.75");
    h.key(Key::Enter);
    let input = h.get::<NumberInput>(id);
    assert_eq!((input.value(), input.text()), (0.7, "0.7"));
}

#[test]
fn arrows_step_shift_steps_ten_and_decimals_round() {
    let mut h = Harness::new();
    let id = h.add(NumberInput::new(-5.0, 5.0, 0.0).step(0.1).decimals(1));
    h.focus(Some(id));
    h.key(Key::ArrowUp);
    h.key(Key::ArrowUp);
    h.key(Key::ArrowUp);
    assert_eq!(h.get::<NumberInput>(id).value(), 0.3);
    assert_eq!(h.get::<NumberInput>(id).text(), "0.3");
    h.key_with(Key::ArrowDown, shift());
    assert_eq!(h.get::<NumberInput>(id).value(), -0.7);
    h.type_text("1.26");
    h.key(Key::Enter);
    assert_eq!(h.get::<NumberInput>(id).text(), "1.3");
}

#[test]
fn dragging_across_an_unedited_field_scrubs_and_a_click_edits() {
    let mut h = Harness::new();
    let id = h.add(NumberInput::new(0.0, 100.0, 10.0));
    let start = h.at(id, 20.0, 12.0);
    h.down(start);
    h.drag_to(Point::new(start.x + 2.0, start.y));
    assert_eq!(h.get::<NumberInput>(id).value(), 10.0);
    h.drag_to(Point::new(start.x + 21.0, start.y));
    assert!(h.get::<NumberInput>(id).is_scrubbing());
    assert_eq!(h.get::<NumberInput>(id).value(), 15.0);
    h.drag_to(Point::new(start.x - 9.0, start.y));
    assert_eq!(h.get::<NumberInput>(id).value(), 8.0);
    h.up(Point::new(start.x - 9.0, start.y));
    assert!(!h.get::<NumberInput>(id).is_editing());
    assert_eq!(
        values::<ValueChanged>(&h.messages()),
        [ValueChanged(15.0), ValueChanged(8.0)]
    );
    h.wait(1.0);
    h.click(start);
    assert!(h.get::<NumberInput>(id).is_editing());
    assert_eq!(h.tree.focused(), Some(id));
}

#[test]
fn the_stepper_inside_the_field_steps_up_and_down() {
    let mut h = Harness::new();
    let id = h.add(NumberInput::new(0.0, 3.0, 2.0));
    let height = h.tree.window_rect(id).unwrap().height;
    h.click(h.at(id, 85.0, 6.0));
    assert_eq!(h.get::<NumberInput>(id).value(), 3.0);
    h.click(h.at(id, 85.0, 6.0));
    assert_eq!(h.get::<NumberInput>(id).value(), 3.0);
    h.click(h.at(id, 85.0, height - 6.0));
    assert_eq!(h.get::<NumberInput>(id).value(), 2.0);
}

#[test]
fn a_number_input_narrowed_by_its_container_keeps_its_stepper_inside_the_field() {
    let mut h = Harness::new();
    let column = h.tree.insert(
        Some(h.root),
        Container::new(Style {
            size: LayoutSize {
                width: noa_gpui_core::style::length(180.0),
                height: noa_gpui_core::style::auto(),
            },
            ..Default::default()
        }),
    );
    let id = h.tree.insert(
        Some(column),
        NumberInput::new(0.0, 1000.0, 500.0).width(240.0),
    );
    h.prepare();
    let field = h.tree.window_rect(id).unwrap();
    assert_eq!(field.width, 180.0);
    // The up arrow sits at the right edge of the field that is drawn.
    h.click(h.at(id, field.width - 10.0, 6.0));
    assert_eq!(h.get::<NumberInput>(id).value(), 501.0);
}

#[test]
fn disabling_a_number_input_parent_cancels_its_held_arrow_and_a_new_press_can_repeat() {
    let mut h = Harness::new();
    let id = h.add(NumberInput::new(0.0, 100.0, 0.0));
    let top = h.at(id, 85.0, 6.0);
    h.down(top);
    assert_eq!(values::<ValueChanged>(&h.messages()), [ValueChanged(1.0)]);

    h.tree.set_enabled(h.root, false);
    h.tree.animate(11.0, &mut h.text);
    assert_eq!(h.get::<NumberInput>(id).value(), 1.0);
    assert!(values::<ValueChanged>(&h.messages()).is_empty());
    assert!(!h.tree.wants_animation_frame());

    h.tree.set_enabled(h.root, true);
    h.tree.animate(12.0, &mut h.text);
    assert_eq!(h.get::<NumberInput>(id).value(), 1.0);
    assert!(values::<ValueChanged>(&h.messages()).is_empty());
    assert!(!h.tree.wants_animation_frame());

    h.down(top);
    assert_eq!(values::<ValueChanged>(&h.messages()), [ValueChanged(2.0)]);
    h.tree.animate(12.0 + REPEAT_DELAY, &mut h.text);
    assert_eq!(h.get::<NumberInput>(id).value(), 3.0);
    assert_eq!(values::<ValueChanged>(&h.messages()), [ValueChanged(3.0)]);
    assert!(h.tree.wants_animation_frame());
    h.up(top);
    h.tree.animate(13.0, &mut h.text);
    assert_eq!(h.get::<NumberInput>(id).value(), 3.0);
    assert!(values::<ValueChanged>(&h.messages()).is_empty());
    assert!(!h.tree.wants_animation_frame());
}

#[test]
fn reenabling_a_number_input_before_the_next_frame_does_not_resume_the_old_press() {
    let mut h = Harness::new();
    let id = h.add(NumberInput::new(0.0, 100.0, 0.0));
    h.down(h.at(id, 85.0, 6.0));
    assert_eq!(values::<ValueChanged>(&h.messages()), [ValueChanged(1.0)]);

    h.tree.set_enabled(id, false);
    h.tree.set_enabled(id, true);
    h.tree.animate(11.0, &mut h.text);
    assert_eq!(h.get::<NumberInput>(id).value(), 1.0);
    assert!(values::<ValueChanged>(&h.messages()).is_empty());
    assert!(!h.tree.wants_animation_frame());
}

#[test]
fn pressing_a_reenabled_number_input_text_does_not_resume_the_old_arrow() {
    let mut h = Harness::new();
    let id = h.add(NumberInput::new(0.0, 100.0, 0.0));
    h.down(h.at(id, 85.0, 6.0));
    assert_eq!(values::<ValueChanged>(&h.messages()), [ValueChanged(1.0)]);

    h.tree.set_enabled(id, false);
    // Draw the disabled field and deliver its pending focus loss without animating.
    h.prepare();
    h.tree.set_enabled(id, true);
    // The text area captures the pointer again before the pending repeat frame runs.
    let text = h.at(id, 20.0, 12.0);
    h.down(text);
    h.tree.animate(11.0, &mut h.text);
    assert_eq!(h.get::<NumberInput>(id).value(), 1.0);
    assert!(values::<ValueChanged>(&h.messages()).is_empty());
    assert!(!h.tree.wants_animation_frame());
    h.up(text);
}

#[test]
fn showing_a_hidden_number_input_does_not_resume_the_old_press() {
    let mut h = Harness::new();
    let id = h.add(NumberInput::new(0.0, 100.0, 0.0));
    h.down(h.at(id, 85.0, 6.0));
    assert_eq!(values::<ValueChanged>(&h.messages()), [ValueChanged(1.0)]);

    h.tree.set_hidden(id, true);
    h.prepare();
    h.tree.animate(11.0, &mut h.text);
    assert!(!h.tree.wants_animation_frame());
    h.tree.set_hidden(id, false);
    h.prepare();
    h.tree.animate(12.0, &mut h.text);
    assert_eq!(h.get::<NumberInput>(id).value(), 1.0);
    assert!(values::<ValueChanged>(&h.messages()).is_empty());
    assert!(!h.tree.wants_animation_frame());
}

#[test]
fn a_recorder_takes_a_modified_key_and_refuses_bare_ones() {
    let mut h = Harness::new();
    let id = h.add(ShortcutRecorder::new(None));
    h.tree.add_shortcut(Shortcut::command('k'), h.root);
    h.click(h.at(id, 40.0, 10.0));
    assert!(h.get::<ShortcutRecorder>(id).is_recording());
    h.key(Key::Char('k'));
    h.type_text("k");
    assert!(h.get::<ShortcutRecorder>(id).is_recording());
    h.key_with(Key::Char('k'), command());
    assert!(!h.get::<ShortcutRecorder>(id).is_recording());
    let shortcut = Shortcut::command('k');
    assert_eq!(h.get::<ShortcutRecorder>(id).shortcut(), Some(shortcut));
    let messages = h.messages();
    assert_eq!(
        values::<ShortcutChanged>(&messages),
        [ShortcutChanged(Some(shortcut))]
    );
    assert!(values::<ShortcutPressed>(&messages).is_empty());
    h.key(Key::Enter);
    let alt_shift = Modifiers {
        alt: true,
        shift: true,
        ..Default::default()
    };
    h.key_with(Key::Char('p'), alt_shift);
    let p = Shortcut {
        key: Key::Char('p'),
        command: false,
        ctrl: false,
        shift: true,
        alt: true,
    };
    assert_eq!(h.get::<ShortcutRecorder>(id).shortcut(), Some(p));
    h.key(Key::Space);
    h.key(Key::Escape);
    assert!(!h.get::<ShortcutRecorder>(id).is_recording());
    assert_eq!(h.get::<ShortcutRecorder>(id).shortcut(), Some(p));
    h.messages();
    h.key(Key::Backspace);
    assert_eq!(h.get::<ShortcutRecorder>(id).shortcut(), None);
    assert_eq!(
        values::<ShortcutChanged>(&h.messages()),
        [ShortcutChanged(None)]
    );
    // A function key needs no modifier.
    h.key(Key::Enter);
    h.key(Key::F2);
    assert_eq!(
        h.get::<ShortcutRecorder>(id).shortcut(),
        Some(Shortcut::key(Key::F2))
    );
    // On a Mac, Ctrl is recorded apart from Cmd.
    h.key(Key::Enter);
    let ctrl_cmd = Modifiers {
        ctrl: true,
        ..command()
    };
    h.key_with(Key::Char('f'), ctrl_cmd);
    assert_eq!(
        h.get::<ShortcutRecorder>(id).shortcut(),
        Some(Shortcut::command('f').with_ctrl())
    );
}

#[test]
fn leaving_a_recorder_stops_recording() {
    let mut h = Harness::new();
    let id = h.add(ShortcutRecorder::new(Some(Shortcut::command('s'))));
    h.focus(Some(id));
    h.key(Key::Enter);
    assert!(h.tree.get::<ShortcutRecorder>(id).unwrap().is_recording());
    h.focus(None);
    let rec = h.tree.get::<ShortcutRecorder>(id).unwrap();
    assert!(!rec.is_recording());
    assert_eq!(rec.shortcut(), Some(Shortcut::command('s')));
}

#[test]
fn a_form_field_puts_its_label_above_and_the_error_in_place_of_the_help() {
    let mut h = Harness::new();
    let form = h.add(
        FormField::new("Email")
            .required(true)
            .help("We never share it."),
    );
    let field = h.tree.insert(Some(form), TextField::new("", 200.0));
    h.prepare();
    let outer = h.tree.window_rect(form).unwrap();
    let inner = h.tree.window_rect(field).unwrap();
    assert!(inner.y - outer.y >= 14.0);
    assert!(outer.bottom() - inner.bottom() >= 14.0);
    let f = h.tree.get::<FormField>(form).unwrap();
    assert!(f.is_required());
    assert_eq!(f.message(), Some("We never share it."));
    h.tree.update::<FormField, _>(form, |f, cx| {
        f.set_error(cx, Some("Enter an email address.".into()))
    });
    h.prepare();
    let f = h.tree.get::<FormField>(form).unwrap();
    assert_eq!(f.message(), Some("Enter an email address."));
    assert_eq!(h.tree.window_rect(form).unwrap().height, outer.height);
    let bare = h.add(FormField::new("Name"));
    let control = h.tree.insert(Some(bare), TextField::new("", 200.0));
    h.prepare();
    let (outer, inner) = (
        h.tree.window_rect(bare).unwrap(),
        h.tree.window_rect(control).unwrap(),
    );
    assert_eq!(outer.bottom(), inner.bottom());
}

/// The rings in the critical color drawn around something, in window coordinates.
fn critical_rings(tree: &UiTree) -> Vec<noa_gpui_scene::Rect> {
    let critical = tree.theme().critical;
    tree.display_list()
        .commands()
        .iter()
        .filter_map(|c| match c {
            noa_gpui_scene::DrawCommand::Quad {
                rect,
                color,
                border,
                ..
            } if color.a == 0.0 && border.width > 0.0 && border.color == critical => Some(*rect),
            _ => None,
        })
        .collect()
}

#[test]
fn a_form_field_with_an_error_rings_its_control_in_red_until_the_error_clears() {
    let mut h = Harness::new();
    let form = h.add(
        FormField::new("Email")
            .fill_width()
            .help("We never share it."),
    );
    let field = h.tree.insert(Some(form), TextField::new("", 200.0));
    h.prepare();
    assert_eq!(critical_rings(&h.tree), [], "help text alone marks nothing");

    h.tree.update::<FormField, _>(form, |f, cx| {
        f.set_error(cx, Some("Enter an email address.".into()))
    });
    h.prepare();
    let control = h.tree.window_rect(field).unwrap();
    let field_box = h.tree.window_rect(form).unwrap();
    assert!(
        field_box.width > control.width,
        "the field is wider than its control"
    );
    let rings = critical_rings(&h.tree);
    assert_eq!(rings.len(), 1, "{rings:?}");
    let ring = rings[0];
    assert!(
        ring.x < control.x
            && ring.y < control.y
            && ring.right() > control.right()
            && ring.bottom() > control.bottom()
            && ring.width - control.width <= 6.0,
        "the ring hugs the control, not the whole field: {ring:?} around {control:?}"
    );

    h.tree
        .update::<FormField, _>(form, |f, cx| f.set_error(cx, None));
    h.prepare();
    assert_eq!(critical_rings(&h.tree), [], "cleared with the error");
}

#[test]
fn a_form_fields_error_ring_follows_its_control_when_only_the_control_changes() {
    let mut h = Harness::new();
    let form = h.add(FormField::new("Email").fill_width());
    let field = h.tree.insert(Some(form), TextField::new("", 200.0));
    h.tree.update::<FormField, _>(form, |f, cx| {
        f.set_error(cx, Some("Enter an email address.".into()))
    });
    h.prepare();
    let hugs = |h: &Harness| {
        let control = h.tree.window_rect(field).unwrap();
        let rings = critical_rings(&h.tree);
        assert_eq!(rings.len(), 1, "{rings:?}");
        let ring = rings[0];
        ring.x < control.x && ring.right() > control.right() && ring.width - control.width <= 6.0
    };
    assert!(hugs(&h));
    let field_box = h.tree.window_rect(form).unwrap();

    // The control widens; the field's own box does not change.
    h.tree.set_inline_style(
        field,
        noa_gpui_core::StylePatch::parse("width: 300px").unwrap(),
    );
    h.prepare();
    assert_eq!(h.tree.window_rect(form).unwrap(), field_box);
    assert_eq!(h.tree.window_rect(field).unwrap().width, 300.0);
    assert!(hugs(&h), "the ring follows the wider control");

    // A hidden control has no ring around where it was.
    h.tree.set_hidden(field, true);
    h.prepare();
    assert_eq!(critical_rings(&h.tree), []);
}

#[test]
fn a_leading_label_puts_the_control_beside_it() {
    let mut h = Harness::new();
    let form = h.add(
        FormField::new("Name")
            .label_position(noa_gpui_core::widgets::LabelPosition::Leading(100.0)),
    );
    let field = h.tree.insert(Some(form), TextField::new("", 200.0));
    h.prepare();
    let (outer, inner) = (
        h.tree.window_rect(form).unwrap(),
        h.tree.window_rect(field).unwrap(),
    );
    assert_eq!(inner.y, outer.y);
    assert!(inner.x - outer.x >= 100.0);
}

#[test]
fn a_double_click_edits_a_label_and_return_commits_it() {
    let mut h = Harness::new();
    let id = h.add(InlineEditableLabel::new("Untitled"));
    let p = h.at(id, 10.0, 8.0);
    h.click(p);
    assert!(!h.get::<InlineEditableLabel>(id).is_editing());
    h.wait(0.1);
    h.click(p);
    assert!(h.get::<InlineEditableLabel>(id).is_editing());
    h.type_text("Notes");
    assert_eq!(
        h.get::<InlineEditableLabel>(id).edited_text(),
        Some("Notes")
    );
    h.key(Key::Enter);
    assert!(!h.get::<InlineEditableLabel>(id).is_editing());
    assert_eq!(h.get::<InlineEditableLabel>(id).text(), "Notes");
    assert_eq!(
        values::<LabelEdited>(&h.messages()),
        [LabelEdited("Notes".into())]
    );
}

#[test]
fn escape_cancels_leaving_commits_and_empty_names_are_refused() {
    let mut h = Harness::new();
    let id = h.add(InlineEditableLabel::new("Report"));
    h.focus(Some(id));
    h.key(Key::Enter);
    h.type_text("Draft");
    h.key(Key::Escape);
    assert_eq!(h.get::<InlineEditableLabel>(id).text(), "Report");
    h.key(Key::Enter);
    h.type_text("Final");
    h.focus(None);
    assert!(!h.get::<InlineEditableLabel>(id).is_editing());
    assert_eq!(h.get::<InlineEditableLabel>(id).text(), "Final");
    h.focus(Some(id));
    h.key(Key::Enter);
    h.key(Key::Backspace);
    h.key(Key::Enter);
    assert_eq!(h.get::<InlineEditableLabel>(id).text(), "Final");
    assert_eq!(
        values::<LabelEdited>(&h.messages()),
        [LabelEdited("Final".into())]
    );
}

fn outline_items() -> Vec<OutlineItem> {
    vec![
        OutlineItem::new("Documents")
            .expanded(true)
            .children([OutlineItem::new("Notes.txt"), OutlineItem::new("Plan.md")]),
        OutlineItem::new("Pictures"),
    ]
}

#[test]
fn return_renames_an_outline_item_in_place() {
    let mut h = Harness::new();
    let id = h.add(OutlineView::new(outline_items()).renamable(true));
    // The second row: Notes.txt (item 1).
    h.click(h.at(id, 120.0, 1.0 + 22.0 + 11.0));
    assert_eq!(h.get::<OutlineView>(id).selected_items(), [1]);
    h.key(Key::Enter);
    assert_eq!(h.get::<OutlineView>(id).renaming(), Some(1));
    h.type_text("Ideas.txt");
    h.key(Key::ArrowLeft);
    assert_eq!(h.get::<OutlineView>(id).selected_items(), [1]);
    h.key(Key::Enter);
    assert_eq!(h.get::<OutlineView>(id).renaming(), None);
    assert_eq!(h.get::<OutlineView>(id).title(1), "Ideas.txt");
    let renamed = values::<ItemRenamed>(&h.messages());
    assert_eq!(
        renamed,
        [ItemRenamed {
            item: 1,
            name: "Ideas.txt".into()
        }]
    );
    h.key(Key::Enter);
    h.type_text("Scratch");
    h.key(Key::Escape);
    assert_eq!(h.get::<OutlineView>(id).title(1), "Ideas.txt");
    h.key(Key::Enter);
    h.type_text("Scratch.txt");
    h.wait(1.0);
    h.click(h.at(id, 120.0, 1.0 + 3.0 * 22.0 + 11.0));
    assert_eq!(h.get::<OutlineView>(id).title(1), "Scratch.txt");
    assert_eq!(h.get::<OutlineView>(id).selected_items(), [3]);
}

#[test]
fn a_press_where_a_scrolled_away_rename_was_commits_it_and_selects_the_row() {
    let mut h = Harness::new();
    let items = (0..40).map(|i| OutlineItem::new(format!("Item {i}")));
    let id = h.add(
        OutlineView::new(items.collect())
            .renamable(true)
            .height(200.0),
    );
    // The second row, where its title starts.
    let title = h.at(id, 40.0, 1.0 + 22.0 + 11.0);
    h.click(title);
    h.key(Key::Enter);
    h.type_text("Renamed");
    // Ten rows up: row 1 and its editor are out of view, row 11 is in its place.
    let event = Event::Wheel {
        pos: title,
        delta: Point::new(0.0, -220.0),
        glide: false,
    };
    h.tree.dispatch(event, &mut h.text);
    h.prepare();
    assert_eq!(h.get::<OutlineView>(id).visible_rows().start, 10);
    h.wait(1.0);
    h.click(title);
    assert_eq!(h.get::<OutlineView>(id).renaming(), None);
    assert_eq!(h.get::<OutlineView>(id).title(1), "Renamed");
    assert_eq!(h.get::<OutlineView>(id).selected_items(), [11]);
}

#[test]
fn replacing_the_items_cancels_a_rename() {
    let mut h = Harness::new();
    let items = ["One", "Two", "Three"].map(CollectionItem::new).to_vec();
    let id = h.add(CollectionView::new(items).renamable(true));
    h.tree
        .update::<CollectionView, _>(id, |v, cx| v.select_items(cx, [2]));
    h.focus(Some(id));
    h.key(Key::Enter);
    h.type_text("Third");
    h.tree.update::<CollectionView, _>(id, |v, cx| {
        v.set_items(cx, vec![CollectionItem::new("Only")])
    });
    h.prepare();
    assert_eq!(h.get::<CollectionView>(id).renaming(), None);
    h.key(Key::Enter);
    h.focus(None);
    assert_eq!(h.get::<CollectionView>(id).items()[0].title(), "Only");
    assert!(values::<ItemRenamed>(&h.messages()).is_empty());
}

#[test]
fn return_renames_a_collection_item_and_activates_without_renaming() {
    let mut h = Harness::new();
    let items = ["One", "Two", "Three"].map(CollectionItem::new).to_vec();
    let id = h.add(CollectionView::new(items).renamable(true));
    h.tree
        .update::<CollectionView, _>(id, |v, cx| v.select_items(cx, [2]));
    h.focus(Some(id));
    h.key(Key::Enter);
    assert_eq!(h.get::<CollectionView>(id).renaming(), Some(2));
    h.type_text("Third");
    h.key(Key::Enter);
    assert_eq!(h.get::<CollectionView>(id).items()[2].title(), "Third");
    assert_eq!(
        values::<ItemRenamed>(&h.messages()),
        [ItemRenamed {
            item: 2,
            name: "Third".into()
        }]
    );
    let plain = h.add(CollectionView::new(vec![CollectionItem::new("A")]));
    h.tree
        .update::<CollectionView, _>(plain, |v, cx| v.select_items(cx, [0]));
    h.focus(Some(plain));
    h.key(Key::Enter);
    assert_eq!(
        h.tree.get::<CollectionView>(plain).unwrap().renaming(),
        None
    );
}

fn find_setup(text: &str) -> (Harness, WidgetId, WidgetId) {
    let mut h = Harness::new();
    let bar = h.add(FindBar::new().replacing(true));
    let view = h.add(TextView::new(200.0).width(400.0));
    h.tree
        .update::<TextView, _>(view, |v, cx| v.set_text(cx, text));
    h.prepare();
    h.focus(Some(bar));
    (h, bar, view)
}

fn pump(h: &mut Harness, bar: WidgetId, view: WidgetId) -> Vec<FindAction> {
    let messages = h.messages();
    for m in &messages {
        drive_find(&mut h.tree, bar, view, m);
    }
    h.prepare();
    values::<FindAction>(&messages)
}

#[test]
fn a_find_bar_driven_into_a_table_searches_its_cells() {
    let mut h = Harness::new();
    let bar = h.add(FindBar::new().replacing(true));
    let rows: Vec<Vec<String>> = ["red apple", "green pear", "red cherry"]
        .iter()
        .map(|s| vec![(*s).to_owned()])
        .collect();
    let table = h.add(
        TableView::new(vec![TableColumn::new("Fruit", 200.0).editable(true)], rows)
            .cell_selection(true)
            .height(120.0),
    );
    h.prepare();
    h.focus(Some(bar));
    h.type_text("red");
    pump(&mut h, bar, table);
    let status = h.tree.get::<FindBar>(bar).unwrap().status().clone();
    assert_eq!((status.total, status.current), (2, Some(0)));
    h.key(Key::Enter);
    pump(&mut h, bar, table);
    let t = h.tree.get::<TableView>(table).unwrap();
    assert_eq!(t.focused_cell(), Some((2, 0)));
    h.key(Key::Escape);
    pump(&mut h, bar, table);
    assert_eq!(h.tree.get::<TableView>(table).unwrap().found_cell(), None);
}

#[test]
fn typing_in_the_find_bar_highlights_matches_and_return_walks_them() {
    let (mut h, bar, view) = find_setup("cat dog cat bird cat");
    h.type_text("cat");
    let actions = pump(&mut h, bar, view);
    assert_eq!(
        actions.last(),
        Some(&FindAction::Search {
            query: "cat".into(),
            options: FindOptions::default()
        })
    );
    let v = h.tree.get::<TextView>(view).unwrap();
    assert_eq!(v.found_ranges(), [0..3, 8..11, 17..20]);
    let status = h.tree.get::<FindBar>(bar).unwrap().status().clone();
    assert_eq!((status.total, status.current), (3, Some(0)));
    h.key(Key::Enter);
    pump(&mut h, bar, view);
    assert_eq!(h.tree.get::<TextView>(view).unwrap().selection(), 8..11);
    h.key_with(Key::Char('g'), command());
    pump(&mut h, bar, view);
    assert_eq!(h.tree.get::<TextView>(view).unwrap().selection(), 17..20);
    h.key(Key::Enter);
    pump(&mut h, bar, view);
    assert_eq!(h.tree.get::<TextView>(view).unwrap().selection(), 0..3);
    h.key_with(Key::Enter, shift());
    pump(&mut h, bar, view);
    assert_eq!(h.tree.get::<TextView>(view).unwrap().selection(), 17..20);
    assert_eq!(
        h.tree.get::<FindBar>(bar).unwrap().status().current,
        Some(2)
    );
}

#[test]
fn the_toggles_change_how_the_bar_matches() {
    let (mut h, bar, view) = find_setup("Cat cat concat");
    h.type_text("cat");
    pump(&mut h, bar, view);
    assert_eq!(
        h.tree.get::<TextView>(view).unwrap().found_ranges().len(),
        3
    );
    // "Aa", 26 wide, left of the regex and word toggles, chevrons and Done.
    let width = h.tree.window_rect(bar).unwrap().width;
    let case_x = width - 6.0 - 52.0 - 4.0 - 5.0 * 30.0 - 4.0 + 13.0;
    h.click(h.at(bar, case_x, 19.0));
    pump(&mut h, bar, view);
    assert!(
        h.tree
            .get::<FindBar>(bar)
            .unwrap()
            .find_options()
            .case_sensitive
    );
    assert_eq!(
        h.tree.get::<TextView>(view).unwrap().found_ranges(),
        [4..7, 11..14]
    );
    // "W": whole words only.
    h.click(h.at(bar, case_x + 30.0, 19.0));
    pump(&mut h, bar, view);
    let found = h.tree.get::<TextView>(view).unwrap().found_ranges();
    assert_eq!((found.len(), found[0].clone()), (1, 4..7));
}

#[test]
fn replace_takes_the_current_match_and_all_takes_every_one_in_one_undo() {
    let (mut h, bar, view) = find_setup("a1 b22 c333");
    h.type_text(r"\d+");
    pump(&mut h, bar, view);
    assert_eq!(h.tree.get::<FindBar>(bar).unwrap().status().total, 0);
    let width = h.tree.window_rect(bar).unwrap().width;
    let regex_x = width - 6.0 - 52.0 - 4.0 - 3.0 * 30.0 - 4.0 + 13.0;
    h.click(h.at(bar, regex_x, 19.0));
    pump(&mut h, bar, view);
    assert_eq!(h.tree.get::<FindBar>(bar).unwrap().status().total, 3);
    h.key(Key::Tab);
    h.type_text("#");
    for _ in 0..3 {
        h.key(Key::Enter);
        pump(&mut h, bar, view);
    }
    assert_eq!(h.tree.get::<TextView>(view).unwrap().text(), "a# b# c333");
    h.key_with(Key::Char('a'), command());
    h.type_text("<$0>");
    // "All", on the replace row.
    h.click(h.at(bar, width - 6.0 - 32.0, 6.0 + 26.0 + 4.0 + 13.0));
    let actions = pump(&mut h, bar, view);
    assert_eq!(actions, [FindAction::ReplaceAll("<$0>".into())]);
    assert_eq!(h.tree.get::<TextView>(view).unwrap().text(), "a# b# c<333>");
    assert_eq!(
        h.tree.get::<FindBar>(bar).unwrap().status().replaced,
        Some(1)
    );
    h.focus(Some(view));
    h.key_with(Key::Char('z'), command());
    assert_eq!(h.tree.get::<TextView>(view).unwrap().text(), "a# b# c333");
}

#[test]
fn escape_closes_the_bar_clears_the_highlights_and_refocuses_the_text() {
    let (mut h, bar, view) = find_setup("one two one");
    h.type_text("one");
    pump(&mut h, bar, view);
    assert_eq!(
        h.tree.get::<TextView>(view).unwrap().found_ranges().len(),
        2
    );
    h.key(Key::Escape);
    let actions = pump(&mut h, bar, view);
    assert_eq!(actions, [FindAction::Close]);
    assert!(h.tree.is_hidden(bar));
    assert_eq!(h.tree.focused(), Some(view));
    assert!(
        h.tree
            .get::<TextView>(view)
            .unwrap()
            .found_ranges()
            .is_empty()
    );
}

#[test]
fn a_find_bar_also_drives_a_text_area() {
    let mut h = Harness::new();
    let bar = h.add(FindBar::new());
    let area = h.add(TextArea::new("").width(300.0));
    h.tree
        .update::<TextArea, _>(area, |a, cx| a.set_text(cx, "ab ab ab"));
    h.focus(Some(bar));
    h.type_text("ab");
    pump(&mut h, bar, area);
    assert_eq!(h.get::<TextArea>(area).found_ranges().len(), 3);
    h.key(Key::Enter);
    pump(&mut h, bar, area);
    assert_eq!(h.get::<TextArea>(area).selection(), 3..5);
}

#[test]
fn reopening_the_bar_searches_again() {
    let (mut h, bar, view) = find_setup("one two one");
    h.type_text("one");
    pump(&mut h, bar, view);
    h.key(Key::Escape);
    pump(&mut h, bar, view);
    assert!(h.get::<TextView>(view).found_ranges().is_empty());
    h.tree.set_hidden(bar, false);
    h.focus(Some(bar));
    pump(&mut h, bar, view);
    assert_eq!(h.get::<TextView>(view).found_ranges().len(), 2);
    h.key(Key::Enter);
    pump(&mut h, bar, view);
    assert_eq!(h.get::<FindBar>(bar).status().current, Some(1));
}

#[test]
fn replacing_leaves_a_read_only_text_alone() {
    let mut h = Harness::new();
    let bar = h.add(FindBar::new().replacing(true));
    let view = h.add(TextView::new(100.0).width(300.0).read_only(true));
    h.tree
        .update::<TextView, _>(view, |v, cx| v.set_text(cx, "aa aa"));
    h.focus(Some(bar));
    h.type_text("aa");
    pump(&mut h, bar, view);
    let messages = [
        FindAction::Replace("b".into()),
        FindAction::ReplaceAll("b".into()),
    ];
    for action in &messages {
        h.tree
            .update::<TextView, _>(view, |v, cx| v.find(cx, action));
    }
    h.prepare();
    assert_eq!(h.get::<TextView>(view).text(), "aa aa");
    assert_eq!(h.get::<TextView>(view).found_ranges().len(), 2);
}

#[test]
fn replacing_with_text_that_matches_moves_on_to_the_next_match() {
    let mut h = Harness::new();
    let view = h.add(TextView::new(100.0).width(300.0));
    h.tree
        .update::<TextView, _>(view, |v, cx| v.set_text(cx, "a b a"));
    let find = |h: &mut Harness, action: FindAction| {
        h.tree
            .update::<TextView, _>(view, |v, cx| v.find(cx, &action));
        h.prepare();
    };
    let query = FindAction::Search {
        query: "a".into(),
        options: Default::default(),
    };
    find(&mut h, query);
    find(&mut h, FindAction::Replace("aa".into()));
    find(&mut h, FindAction::Replace("aa".into()));
    assert_eq!(h.get::<TextView>(view).text(), "aa b a");
    let view_ = h.get::<TextView>(view);
    let current = view_.found_ranges()[view_.current_found().unwrap()].clone();
    assert_eq!(current, 5..6);
    find(&mut h, FindAction::Replace("aa".into()));
    assert_eq!(h.get::<TextView>(view).text(), "aa b aa");
}

#[test]
fn matches_follow_edits_to_the_text() {
    let (mut h, bar, view) = find_setup("x y x");
    h.type_text("x");
    pump(&mut h, bar, view);
    h.focus(Some(view));
    h.type_text(" x");
    assert_eq!(
        h.tree.get::<TextView>(view).unwrap().found_ranges().len(),
        3
    );
}

/// An editor an app builds on `TextEditor`, searched with a `TextFinder`.
struct AppEditor {
    editor: TextEditor,
    finder: TextFinder,
}

impl noa_gpui_core::Widget for AppEditor {
    fn style(&self) -> Style {
        Style {
            size: LayoutSize {
                width: noa_gpui_core::style::length(300.0),
                height: noa_gpui_core::style::length(100.0),
            },
            ..Default::default()
        }
    }

    fn paint(&mut self, _cx: &mut noa_gpui_core::PaintCx) {}

    fn focusable(&self) -> bool {
        true
    }
}

/// The handler `TextFinder`'s docs give an app for its own editor.
fn pump_app_editor(h: &mut Harness, bar: WidgetId, editor: WidgetId) -> Vec<FindAction> {
    let messages = h.messages();
    for message in &messages {
        if message.source == bar
            && let Some(action) = message.downcast_ref::<FindAction>()
        {
            let status = h
                .tree
                .update::<AppEditor, _>(editor, |e, cx| {
                    cx.request_paint();
                    e.finder.apply(&mut e.editor, false, action)
                })
                .unwrap_or_default();
            if *action == FindAction::Close {
                h.tree.set_hidden(bar, true);
                h.tree.set_focus(Some(editor));
            } else {
                h.tree
                    .update::<FindBar, _>(bar, |b, cx| b.set_status(cx, status));
            }
        }
    }
    h.prepare();
    values::<FindAction>(&messages)
}

#[test]
fn a_find_bar_drives_an_editor_an_app_builds_on_text_editor() {
    let mut h = Harness::new();
    let bar = h.add(FindBar::new().replacing(true));
    let mut editor = TextEditor::multi_line();
    editor.set_text("cat dog cat bird cat");
    editor.move_to(0, false);
    let app = h.add(AppEditor {
        editor,
        finder: TextFinder::new(),
    });
    h.focus(Some(bar));
    h.type_text("cat");
    pump_app_editor(&mut h, bar, app);
    let e = h.get::<AppEditor>(app);
    assert_eq!(e.finder.matches(), [0..3, 8..11, 17..20]);
    let status = h.get::<FindBar>(bar).status().clone();
    assert_eq!((status.total, status.current), (3, Some(0)));
    h.key(Key::Enter);
    pump_app_editor(&mut h, bar, app);
    assert_eq!(h.get::<AppEditor>(app).editor.selection(), 8..11);
    assert_eq!(h.get::<FindBar>(bar).status().current, Some(1));
    h.key(Key::Tab);
    h.type_text("cow");
    h.key(Key::Enter);
    pump_app_editor(&mut h, bar, app);
    let e = h.get::<AppEditor>(app);
    assert_eq!(e.editor.text(), "cat dog cow bird cat");
    assert_eq!(e.editor.selection(), 17..20, "on to the next match");
    assert_eq!(h.get::<FindBar>(bar).status().total, 2);
    h.key(Key::Escape);
    assert_eq!(pump_app_editor(&mut h, bar, app), [FindAction::Close]);
    assert!(h.tree.is_hidden(bar));
    assert_eq!(h.tree.focused(), Some(app));
    assert!(h.get::<AppEditor>(app).finder.matches().is_empty());
}

fn access_node(h: &Harness, id: WidgetId) -> accesskit::Node {
    let update = h.tree.accessibility_update(1.0);
    let (_, node) = update
        .nodes
        .into_iter()
        .find(|(n, _)| *n == access_id(id))
        .expect("an accessibility node");
    node
}

#[test]
fn a_find_bars_accessible_name_and_count_follow_its_strings() {
    let mut h = Harness::new();
    let bar = h.add(
        FindBar::new()
            .find_placeholder("検索")
            .replace_placeholder("置換")
            .status_text(|status| format!("{}件", status.total)),
    );
    let view = h.add(TextView::new(100.0).width(300.0));
    h.tree
        .update::<TextView, _>(view, |v, cx| v.set_text(cx, "ab ab"));
    h.focus(Some(bar));
    let node = access_node(&h, bar);
    assert_eq!(node.label(), Some("検索"));
    assert_eq!(node.placeholder(), Some("検索"));
    assert_eq!(
        node.description(),
        None,
        "not asked while the query is empty"
    );
    h.type_text("ab");
    pump(&mut h, bar, view);
    assert_eq!(access_node(&h, bar).description(), Some("2件"));

    let english = h.add(FindBar::new());
    h.focus(Some(english));
    h.type_text("ab");
    pump(&mut h, english, view);
    let node = access_node(&h, english);
    assert_eq!(node.label(), Some("Find"));
    assert_eq!(node.description(), Some("1 of 2"));
}

#[test]
fn a_long_done_label_widens_the_done_button() {
    // Left of where the 52-wide Done button starts: the Next button's place.
    let press_left = |bar: FindBar| {
        let mut h = Harness::new();
        let bar = h.add(bar);
        h.focus(Some(bar));
        let width = h.tree.window_rect(bar).unwrap().width;
        h.click(h.at(bar, width - 6.0 - 52.0 - 20.0, 19.0));
        values::<FindAction>(&h.messages())
    };
    assert_eq!(press_left(FindBar::new()), [FindAction::Next]);
    assert_eq!(
        press_left(FindBar::new().done_label("Fertig und schließen")),
        [FindAction::Close]
    );
}

const KNOB: f32 = 18.0;
const LENGTH: f32 = 160.0;

fn slider_x(t: f32) -> f32 {
    KNOB / 2.0 + t * (LENGTH - KNOB)
}

#[test]
fn a_range_slider_moves_the_nearer_knob_and_knobs_do_not_cross() {
    let mut h = Harness::new();
    let id = h.add(Slider::range(0.0, 100.0, 20.0, 80.0));
    let range = |h: &Harness| h.tree.get::<Slider>(id).unwrap().range_values().unwrap();
    h.click(h.at(id, slider_x(0.9), 9.0));
    assert_eq!(range(&h).1.round(), 90.0);
    h.click(h.at(id, slider_x(0.1), 9.0));
    assert_eq!(range(&h).0.round(), 10.0);
    h.down(h.at(id, slider_x(0.1), 9.0));
    h.drag_to(h.at(id, slider_x(1.0), 9.0));
    h.up(h.at(id, slider_x(1.0), 9.0));
    let (low, high) = range(&h);
    assert_eq!(low, high);
    let changes = values::<RangeChanged>(&h.messages());
    assert!(changes.iter().all(|c| c.low <= c.high));
    assert!(values::<ValueChanged>(&h.messages()).is_empty());
}

#[test]
fn tab_moves_between_the_knobs_before_leaving_the_slider() {
    let mut h = Harness::new();
    let id = h.add(Slider::range(0.0, 10.0, 2.0, 8.0).step(1.0));
    let after = h.add(TextField::new("", 100.0));
    h.focus(Some(id));
    assert!(!h.get::<Slider>(id).upper_knob_active());
    h.key(Key::ArrowRight);
    assert_eq!(h.get::<Slider>(id).range_values(), Some((3.0, 8.0)));
    h.key(Key::Tab);
    assert_eq!(h.tree.focused(), Some(id));
    assert!(h.get::<Slider>(id).upper_knob_active());
    h.key(Key::ArrowLeft);
    assert_eq!(h.get::<Slider>(id).range_values(), Some((3.0, 7.0)));
    h.key(Key::Tab);
    assert_eq!(h.tree.focused(), Some(after));
    assert_eq!(
        values::<RangeChanged>(&h.messages()),
        [
            RangeChanged {
                low: 3.0,
                high: 8.0
            },
            RangeChanged {
                low: 3.0,
                high: 7.0
            }
        ]
    );
}

fn date(year: i32, month: u32, day: u32) -> DateTime {
    DateTime::date(year, month, day).unwrap()
}

/// The center of `day` in November 2026 (which starts on a Sunday).
fn november(day: u32) -> (f32, f32) {
    let i = day - 1;
    (
        8.0 + (i % 7) as f32 * 28.0 + 14.0,
        8.0 + 28.0 + 20.0 + (i / 7) as f32 * 24.0 + 12.0,
    )
}

#[test]
fn dragging_across_days_selects_a_range_and_shift_extends_it() {
    let mut h = Harness::new();
    let id = h.add(
        DatePicker::new(date(2026, 11, 12))
            .style(DatePickerStyle::Graphical)
            .range_selection(true),
    );
    assert_eq!(
        h.get::<DatePicker>(id).date_range(),
        Some((date(2026, 11, 12), date(2026, 11, 12)))
    );
    let (x, y) = november(10);
    h.down(h.at(id, x, y));
    let (x2, y2) = november(17);
    h.drag_to(h.at(id, x2, y2));
    h.up(h.at(id, x2, y2));
    assert_eq!(
        h.get::<DatePicker>(id).date_range(),
        Some((date(2026, 11, 10), date(2026, 11, 17)))
    );
    let (x3, y3) = november(5);
    h.wait(1.0);
    h.down(h.at(id, x, y));
    h.drag_to(h.at(id, x3, y3));
    h.up(h.at(id, x3, y3));
    assert_eq!(
        h.get::<DatePicker>(id).date_range(),
        Some((date(2026, 11, 5), date(2026, 11, 10)))
    );
    h.messages();
    let (x4, y4) = november(20);
    h.wait(1.0);
    h.down(h.at(id, x4, y4));
    h.up(h.at(id, x4, y4));
    let shift_click = |h: &mut Harness, p: Point| {
        h.tree
            .dispatch(Event::ModifiersChanged(shift()), &mut h.text);
        h.click(p);
        h.tree
            .dispatch(Event::ModifiersChanged(Modifiers::default()), &mut h.text);
    };
    let (x5, y5) = november(24);
    h.wait(1.0);
    let p = h.at(id, x5, y5);
    shift_click(&mut h, p);
    assert_eq!(
        h.get::<DatePicker>(id).date_range(),
        Some((date(2026, 11, 20), date(2026, 11, 24)))
    );
    let last = values::<DateRangeChanged>(&h.messages()).pop();
    assert_eq!(
        last,
        Some(DateRangeChanged {
            start: date(2026, 11, 20),
            end: date(2026, 11, 24)
        })
    );
}

#[test]
fn shift_arrows_extend_a_date_range_and_plain_arrows_move_one_day() {
    let mut h = Harness::new();
    let id = h.add(
        DatePicker::new(date(2026, 11, 12))
            .style(DatePickerStyle::Graphical)
            .range_selection(true),
    );
    h.focus(Some(id));
    h.key_with(Key::ArrowRight, shift());
    h.key_with(Key::ArrowDown, shift());
    assert_eq!(
        h.get::<DatePicker>(id).date_range(),
        Some((date(2026, 11, 12), date(2026, 11, 20)))
    );
    h.key(Key::ArrowLeft);
    assert_eq!(
        h.get::<DatePicker>(id).date_range(),
        Some((date(2026, 11, 19), date(2026, 11, 19)))
    );
}

const FRUITS: [&str; 5] = ["Apple", "Apricot", "Banana", "Grape", "Pineapple"];

fn completion_row(h: &Harness, i: usize) -> Point {
    let list = h.tree.overlays().last().expect("a list is open");
    h.at(list, 40.0, 4.0 + i as f32 * 24.0 + 12.0)
}

#[test]
fn typing_in_a_token_field_lists_matching_completions_best_first() {
    let mut h = Harness::new();
    let id = h.add(TokenField::new("Fruit", 300.0).completions(FRUITS));
    h.focus(Some(id));
    h.type_text("ap");
    assert!(h.get::<TokenField>(id).completions_open());
    assert_eq!(h.tree.overlays().count(), 1);
    // Word starts first; "Grape" matches inside a word.
    let shown = h.get::<TokenField>(id).completions_shown();
    assert_eq!(&shown[..2], ["Apple", "Apricot"]);
    assert!(shown.contains(&"Grape".to_owned()));
    assert_eq!(h.tree.focused(), Some(id));
    h.key(Key::ArrowDown);
    assert_eq!(h.get::<TokenField>(id).highlighted_completion(), Some(1));
    h.key(Key::Enter);
    assert_eq!(h.get::<TokenField>(id).tokens(), ["Apricot"]);
    assert_eq!(h.get::<TokenField>(id).input(), "");
    assert!(!h.get::<TokenField>(id).completions_open());
    assert_eq!(h.tree.overlays().count(), 0);
    assert_eq!(
        values::<TokensChanged>(&h.messages()),
        [TokensChanged(vec!["Apricot".into()])]
    );
    h.type_text("apr");
    assert!(!h.get::<TokenField>(id).completions_open());
    h.key(Key::Backspace);
    h.key(Key::Backspace);
    assert!(h.get::<TokenField>(id).completions_open());
    h.key(Key::Escape);
    assert!(!h.get::<TokenField>(id).completions_open());
    assert_eq!(h.get::<TokenField>(id).input(), "a");
}

#[test]
fn tokens_in_any_letter_case_are_not_offered_again() {
    let mut h = Harness::new();
    let id = h.add(
        TokenField::new("Fruit", 300.0)
            .completions(FRUITS)
            .with_tokens(["APPLE", "grape"]),
    );
    h.focus(Some(id));
    h.type_text("ap");
    let shown = h.get::<TokenField>(id).completions_shown();
    assert_eq!(shown, ["Apricot", "Pineapple"]);
}

#[test]
fn leaving_the_field_closes_its_completions_and_the_focus_moves_on() {
    let mut h = Harness::new();
    // Above the field, so the list (which opens below it) does not cover it.
    let next = h.add(TextField::new("", 100.0));
    let id = h.add(TokenField::new("", 300.0).completions(FRUITS));
    h.focus(Some(id));
    h.type_text("ap");
    assert!(h.get::<TokenField>(id).completions_open());
    h.focus(Some(next));
    assert!(!h.get::<TokenField>(id).completions_open());
    assert_eq!(h.tree.overlays().count(), 0);
    assert_eq!(h.tree.focused(), Some(next));
    h.focus(Some(id));
    h.key(Key::Backspace);
    assert!(h.get::<TokenField>(id).completions_open());
    h.click(h.at(next, 10.0, 10.0));
    assert!(!h.get::<TokenField>(id).completions_open());
    assert_eq!(h.tree.focused(), Some(next));
}

#[test]
fn a_click_in_the_list_takes_a_completion_without_moving_the_focus() {
    let mut h = Harness::new();
    let id = h.add(TokenField::new("", 300.0).completions(FRUITS));
    h.focus(Some(id));
    h.type_text("an");
    let shown = h.tree.get::<TokenField>(id).unwrap().completions_shown();
    assert_eq!(shown[0], "Banana");
    let row = completion_row(&h, 0);
    h.drag_to(row);
    h.click(row);
    assert_eq!(h.tree.get::<TokenField>(id).unwrap().tokens(), ["Banana"]);
    assert_eq!(h.tree.focused(), Some(id));
}

#[test]
fn completions_can_come_from_a_source_called_for_each_query() {
    let mut h = Harness::new();
    let calls = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let seen = calls.clone();
    let id = h.add(TokenField::new("", 300.0).completion_source(move |query| {
        seen.borrow_mut().push(query.to_owned());
        (1..=3).map(|i| format!("{query}{i}@example.com")).collect()
    }));
    h.focus(Some(id));
    h.type_text("bo");
    let shown = h.tree.get::<TokenField>(id).unwrap().completions_shown();
    assert_eq!(
        shown,
        ["bo1@example.com", "bo2@example.com", "bo3@example.com"]
    );
    h.type_text("b");
    assert_eq!(*calls.borrow(), ["bo", "bob"]);
    let shown = h.tree.get::<TokenField>(id).unwrap().completions_shown();
    assert_eq!(shown[0], "bob1@example.com");
}

#[test]
fn several_completions_can_be_checked_and_added_together() {
    let mut h = Harness::new();
    let id = h.add(
        TokenField::new("", 300.0)
            .completions(FRUITS)
            .multiple_completions(true),
    );
    h.focus(Some(id));
    h.type_text("ap");
    h.key_with(Key::Enter, command());
    h.click(Point::new(
        completion_row(&h, 1).x - 30.0,
        completion_row(&h, 1).y,
    ));
    assert_eq!(h.tree.get::<TokenField>(id).unwrap().tokens().len(), 0);
    h.key(Key::Enter);
    assert_eq!(
        h.tree.get::<TokenField>(id).unwrap().tokens(),
        ["Apple", "Apricot"]
    );
}

#[test]
fn a_combo_box_lists_completions_and_can_hold_several_values() {
    let mut h = Harness::new();
    let single = h.add(ComboBox::new(FRUITS, 220.0).completion_list(true));
    h.focus(Some(single));
    h.type_text("gr");
    assert_eq!(h.get::<ComboBox>(single).completions_shown(), ["Grape"]);
    assert_eq!(h.get::<ComboBox>(single).text(), "gr");
    h.key(Key::Enter);
    assert_eq!(h.get::<ComboBox>(single).text(), "Grape");
    let messages = h.messages();
    assert_eq!(values::<SelectionChanged>(&messages), [SelectionChanged(3)]);
    assert_eq!(
        values::<TextChanged>(&messages).last(),
        Some(&TextChanged("Grape".into()))
    );

    let many = h.add(
        ComboBox::new(FRUITS, 220.0)
            .completion_list(true)
            .multiple(true),
    );
    h.focus(Some(many));
    h.type_text("ban");
    h.key(Key::Enter);
    assert_eq!(h.get::<ComboBox>(many).text(), "Banana, ");
    h.type_text("ap");
    h.key(Key::Enter);
    assert_eq!(h.get::<ComboBox>(many).values(), ["Banana", "Apple"]);
    h.type_text("ban");
    assert!(!h.get::<ComboBox>(many).completions_open());
}

#[test]
fn the_last_allowed_day_can_be_clicked_whatever_the_time_of_day() {
    let mut h = Harness::new();
    let id = h.add(
        DatePicker::new(DateTime::new(2026, 11, 12, 14, 5).unwrap())
            .style(DatePickerStyle::Graphical)
            .range(Some(date(2026, 11, 1)), Some(date(2026, 11, 30))),
    );
    let (x, y) = november(30);
    h.click(h.at(id, x, y));
    assert_eq!(h.get::<DatePicker>(id).value(), date(2026, 11, 30));
    let (x, y) = november(1);
    h.click(h.at(id, x, y));
    assert_eq!(
        h.get::<DatePicker>(id).value(),
        DateTime::new(2026, 11, 1, 0, 0).unwrap()
    );
}

#[test]
fn a_range_of_days_starts_inside_the_allowed_range() {
    let picker = DatePicker::new(date(2026, 11, 12))
        .style(DatePickerStyle::Graphical)
        .range_selection(true)
        .range(Some(date(2026, 11, 20)), None);
    assert_eq!(picker.value(), date(2026, 11, 20));
    assert_eq!(
        picker.date_range(),
        Some((date(2026, 11, 20), date(2026, 11, 20)))
    );
}

#[test]
fn a_number_input_survives_bounds_and_values_that_are_not_numbers() {
    let input = NumberInput::new(10.0, 0.0, 5.0);
    assert_eq!(input.value(), 5.0);
    assert_eq!(NumberInput::new(10.0, 0.0, 50.0).value(), 10.0);
    assert_eq!(NumberInput::new(f64::NAN, 10.0, 50.0).value(), 10.0);
    assert_eq!(NumberInput::new(0.0, 10.0, f64::NAN).value(), 0.0);

    let mut h = Harness::new();
    let id = h.add(NumberInput::new(0.0, 10.0, 3.0).step(f64::NAN));
    h.tree
        .update::<NumberInput, _>(id, |n, cx| n.set_value(cx, f64::NAN));
    assert_eq!(h.get::<NumberInput>(id).value(), 3.0);
    h.focus(Some(id));
    h.messages();
    h.key(Key::ArrowUp);
    assert_eq!(h.get::<NumberInput>(id).value(), 4.0);
    assert_eq!(values::<ValueChanged>(&h.messages()), [ValueChanged(4.0)]);
}

#[test]
fn a_number_input_disabled_mid_scrub_does_not_follow_a_later_hover() {
    let mut h = Harness::new();
    let id = h.add(NumberInput::new(0.0, 100.0, 0.0));
    // Not editing: a press on the text starts a scrub.
    h.down(h.at(id, 20.0, 12.0));
    h.tree.set_enabled(id, false);
    h.prepare();
    h.up(h.at(id, 20.0, 12.0));
    h.tree.set_enabled(id, true);
    h.prepare();
    h.messages();
    h.drag_to(h.at(id, 60.0, 12.0));
    assert_eq!(h.get::<NumberInput>(id).value(), 0.0);
    assert!(values::<ValueChanged>(&h.messages()).is_empty());
}

#[test]
fn stepping_a_huge_number_keeps_it_finite() {
    let mut h = Harness::new();
    // No bounds: the arrow keys step 1e300 by one, which leaves it as it is.
    let id = h.add(NumberInput::new(f64::NAN, f64::NAN, 1e300));
    h.focus(Some(id));
    h.key(Key::ArrowUp);
    assert_eq!(h.get::<NumberInput>(id).value(), 1e300);
    // A bound past it is not where a step lands.
    let bounded = h.add(NumberInput::new(0.0, f64::MAX, 1e300));
    h.focus(Some(bounded));
    h.key(Key::ArrowDown);
    assert_eq!(h.get::<NumberInput>(bounded).value(), 1e300);
}

#[test]
fn replace_moves_on_past_text_that_only_matches_part_of_a_character() {
    let mut h = Harness::new();
    let view = h.add(TextView::new(100.0).width(300.0));
    h.tree
        .update::<TextView, _>(view, |v, cx| v.set_text(cx, "cafe\u{301} cafe"));
    let find = |h: &mut Harness, action: FindAction| {
        h.tree
            .update::<TextView, _>(view, |v, cx| v.find(cx, &action));
        h.prepare();
    };
    find(
        &mut h,
        FindAction::Search {
            query: "cafe".into(),
            options: Default::default(),
        },
    );
    for _ in 0..3 {
        find(&mut h, FindAction::Replace("tea".into()));
    }
    assert_eq!(h.get::<TextView>(view).text(), "cafe\u{301} tea");
}

#[test]
fn an_accepted_completion_stays_closed_while_the_field_is_submitted_or_the_caret_moves() {
    for key in [Key::Enter, Key::ArrowLeft, Key::End] {
        let mut h = Harness::new();
        let combo = h.add(ComboBox::new(FRUITS, 220.0).completion_list(true));
        h.focus(Some(combo));
        h.type_text("gr");
        assert!(h.get::<ComboBox>(combo).completions_open());
        h.key(Key::Enter);
        assert_eq!(h.get::<ComboBox>(combo).text(), "Grape");
        assert!(!h.get::<ComboBox>(combo).completions_open());
        h.key(key);
        assert!(!h.get::<ComboBox>(combo).completions_open(), "{key:?}");
        // Typing opens it again.
        h.type_text("s");
        h.key(Key::Backspace);
        assert!(h.get::<ComboBox>(combo).completions_open(), "{key:?}");
    }
}

#[test]
fn typing_after_a_replace_or_a_taken_completion_is_its_own_undo_step() {
    let mut h = Harness::new();
    let view = h.add(TextView::new(100.0).width(300.0));
    h.tree
        .update::<TextView, _>(view, |v, cx| v.set_text(cx, "foo"));
    let find = |h: &mut Harness, action: FindAction| {
        h.tree
            .update::<TextView, _>(view, |v, cx| v.find(cx, &action));
        h.prepare();
    };
    find(
        &mut h,
        FindAction::Search {
            query: "foo".into(),
            options: Default::default(),
        },
    );
    find(&mut h, FindAction::Replace("bar".into()));
    find(&mut h, FindAction::Replace("bar".into()));
    assert_eq!(h.get::<TextView>(view).text(), "bar");
    h.focus(Some(view));
    h.type_text("x");
    h.key_with(Key::Char('z'), command());
    assert_eq!(h.get::<TextView>(view).text(), "bar");
    h.key_with(Key::Char('z'), command());
    assert_eq!(h.get::<TextView>(view).text(), "foo");

    let combo = h.add(ComboBox::new(FRUITS, 220.0).completion_list(true));
    h.focus(Some(combo));
    h.type_text("gr");
    h.key(Key::Enter);
    assert_eq!(h.get::<ComboBox>(combo).text(), "Grape");
    h.type_text("s");
    h.key_with(Key::Char('z'), command());
    assert_eq!(h.get::<ComboBox>(combo).text(), "Grape");
}

#[test]
fn shift_tab_leaves_a_recording_shortcut_recorder() {
    let mut h = Harness::new();
    let before = h.add(Button::new("Before"));
    let id = h.add(ShortcutRecorder::new(None));
    h.focus(Some(id));
    h.key(Key::Enter);
    assert!(h.get::<ShortcutRecorder>(id).is_recording());
    h.key_with(
        Key::Tab,
        Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    assert!(!h.get::<ShortcutRecorder>(id).is_recording());
    assert_eq!(h.tree.focused(), Some(before));
    assert_eq!(h.get::<ShortcutRecorder>(id).shortcut(), None);
}

#[test]
fn recording_shortcuts_releases_the_keycaps_no_longer_shown() {
    let mut h = Harness::new();
    let shortcut = Shortcut::command('s');
    let id = h.add(ShortcutRecorder::new(None));
    let set = |h: &mut Harness, shortcut| {
        h.tree
            .update::<ShortcutRecorder, _>(id, |r, cx| r.set_shortcut(cx, shortcut));
        h.prepare();
        h.text.layouts().len()
    };
    set(&mut h, Some(shortcut));
    let without = set(&mut h, None);
    for _ in 0..3 {
        set(&mut h, Some(shortcut));
        assert_eq!(set(&mut h, None), without);
    }
}

#[test]
fn leaving_an_unedited_number_input_keeps_its_value() {
    let mut h = Harness::new();
    let id = h.add(NumberInput::new(0.0, 10.0, 2.6));
    h.focus(Some(id));
    h.focus(None);
    assert_eq!(h.get::<NumberInput>(id).value(), 2.6);
    assert!(values::<ValueChanged>(&h.messages()).is_empty());
    // Nothing to put back: Escape is left to what is around the field.
    h.tree.add_shortcut(Shortcut::key(Key::Escape), h.root);
    h.focus(Some(id));
    h.key(Key::Escape);
    assert_eq!(values::<ShortcutPressed>(&h.messages()).len(), 1);
    h.type_text("4");
    h.focus(None);
    assert_eq!(h.get::<NumberInput>(id).value(), 4.0);
}

#[test]
fn a_huge_number_with_decimals_stays_finite() {
    let input = NumberInput::new(f64::NAN, f64::NAN, 1e307).decimals(2);
    assert_eq!(input.value(), 1e307);
}

#[test]
fn a_query_set_while_the_bar_is_open_is_searched_when_it_gets_the_focus() {
    let (mut h, bar, view) = find_setup("cat dog cat");
    h.type_text("cat");
    pump(&mut h, bar, view);
    h.focus(Some(view));
    h.tree
        .update::<FindBar, _>(bar, |b, cx| b.set_query(cx, "dog"));
    h.focus(Some(bar));
    pump(&mut h, bar, view);
    assert_eq!(
        h.get::<TextView>(view).found_ranges().first(),
        Some(&(4..7))
    );
    assert_eq!(h.get::<FindBar>(bar).status().total, 1);
}

#[test]
fn completions_open_for_the_text_accepted_before_the_field_was_emptied() {
    let mut h = Harness::new();
    let combo = h.add(ComboBox::new(["猫", "犬"], 220.0).completion_list(true));
    h.focus(Some(combo));
    for _ in 0..2 {
        h.type_text("猫");
        assert!(h.get::<ComboBox>(combo).completions_open());
        h.key(Key::Enter);
        assert_eq!(h.get::<ComboBox>(combo).text(), "猫");
        h.tree
            .update::<ComboBox, _>(combo, |c, cx| c.set_text(cx, ""));
        h.prepare();
    }
    h.key(Key::ArrowLeft);
    assert!(!h.get::<ComboBox>(combo).completions_open());
}

#[test]
fn keys_leave_the_list_closed_after_a_combo_boxs_text_was_set_or_chosen() {
    let mut h = Harness::new();
    let combo = h.add(ComboBox::new(["Apple", "Banana"], 220.0).completion_list(true));
    h.focus(Some(combo));
    h.tree
        .update::<ComboBox, _>(combo, |c, cx| c.set_text(cx, "Apple"));
    h.prepare();
    h.key(Key::ArrowLeft);
    assert!(!h.get::<ComboBox>(combo).completions_open());
    h.click(h.at(combo, 205.0, 14.0));
    h.key(Key::ArrowDown);
    h.key(Key::Enter);
    assert_eq!(h.get::<ComboBox>(combo).text(), "Banana");
    h.key(Key::ArrowLeft);
    assert!(!h.get::<ComboBox>(combo).completions_open());
}

#[test]
fn a_range_of_days_takes_the_time_set_on_the_clock() {
    let mut h = Harness::new();
    let at = |day, hour| DateTime::new(2026, 11, day, hour, 30).unwrap();
    let id = h.add(
        DatePicker::new(at(12, 12))
            .style(DatePickerStyle::Graphical)
            .elements(DateElements::DateAndTime)
            .range_selection(true),
    );
    h.focus(Some(id));
    h.key_with(Key::ArrowRight, shift());
    h.key(Key::Tab);
    h.messages();
    h.key(Key::PageDown);
    assert_eq!(
        h.get::<DatePicker>(id).date_range(),
        Some((at(12, 11), at(13, 11)))
    );
    assert_eq!(
        values::<DateRangeChanged>(&h.messages()),
        [DateRangeChanged {
            start: at(12, 11),
            end: at(13, 11)
        }]
    );
    // Back to one day, with the time set after the range was started.
    h.key_with(Key::Tab, shift());
    h.key_with(Key::ArrowLeft, shift());
    let (start, end) = h.get::<DatePicker>(id).date_range().unwrap();
    assert!(start <= end, "{start:?} {end:?}");
}

#[test]
fn assistive_technology_moves_a_range_of_days_as_the_arrows_do() {
    let mut h = Harness::new();
    let id = h.add(
        DatePicker::new(date(2026, 11, 12))
            .style(DatePickerStyle::Graphical)
            .range_selection(true),
    );
    for (action, day) in [
        (accesskit::Action::Increment, 13),
        (accesskit::Action::Decrement, 12),
    ] {
        let request = accesskit::ActionRequest {
            action,
            target_tree: accesskit::TreeId::ROOT,
            target_node: access_id(id),
            data: None,
        };
        h.tree.accessibility_action(&request, &mut h.text);
        h.prepare();
        let picker = h.get::<DatePicker>(id);
        let day = date(2026, 11, day);
        assert_eq!(picker.value(), day);
        assert_eq!(picker.date_range(), Some((day, day)));
    }
}

#[test]
fn setting_the_value_of_a_range_selection_selects_that_day() {
    let mut h = Harness::new();
    let id = h.add(
        DatePicker::new(date(2026, 11, 12))
            .style(DatePickerStyle::Graphical)
            .range_selection(true),
    );
    let set = |h: &mut Harness, value| {
        (h.tree).update::<DatePicker, _>(id, |p, cx| p.set_value(cx, value));
        h.prepare();
    };
    let range = |h: &Harness| h.get::<DatePicker>(id).date_range();
    h.tree.update::<DatePicker, _>(id, |p, cx| {
        p.set_date_range(cx, date(2026, 11, 10), date(2026, 11, 17));
    });
    let nine = |day| DateTime {
        hour: 9,
        ..date(2026, 11, day)
    };
    set(&mut h, nine(17));
    assert_eq!(range(&h), Some((nine(10), nine(17))), "only the time");
    set(&mut h, nine(20));
    assert_eq!(range(&h), Some((nine(20), nine(20))));
    let shift = Modifiers {
        shift: true,
        ..Default::default()
    };
    h.tree.set_focus(Some(id));
    h.key_with(Key::ArrowRight, shift);
    assert_eq!(range(&h), Some((nine(20), nine(21))), "extended from it");
}

#[test]
fn the_number_already_shown_is_taken_when_it_is_typed() {
    let mut h = Harness::new();
    let id = h.add(NumberInput::new(0.0, 10.0, 2.6));
    let value = |h: &Harness| h.get::<NumberInput>(id).value();
    assert_eq!(h.get::<NumberInput>(id).text(), "3");
    h.focus(Some(id));
    h.type_text("3");
    h.key(Key::Enter);
    assert_eq!(value(&h), 3.0);
    assert_eq!(values::<ValueChanged>(&h.messages()), [ValueChanged(3.0)]);
    h.focus(None);
    assert!(values::<ValueChanged>(&h.messages()).is_empty());

    // Typing taken back is no edit.
    let id = h.add(NumberInput::new(0.0, 10.0, 2.6));
    h.focus(Some(id));
    h.type_text("4");
    h.key_with(
        Key::Char('z'),
        Modifiers {
            command: true,
            ..Default::default()
        },
    );
    assert_eq!(h.get::<NumberInput>(id).text(), "3");
    h.focus(None);
    assert_eq!(h.get::<NumberInput>(id).value(), 2.6);
}
