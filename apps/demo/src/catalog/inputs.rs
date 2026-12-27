use noa_gpui_core::style::{AlignItems, FlexDirection, Size as LayoutSize, auto, percent};
use noa_gpui_core::widgets::{
    Button, ButtonClicked, CollectionItem, CollectionView, ComboBox, DatePicker, DatePickerStyle,
    DateRangeChanged, FIND_SHORTCUT, FindBar, FormField, InlineEditableLabel, ItemRenamed,
    LabelEdited, LabelPosition, NumberInput, OutlineItem, OutlineView, RangeChanged,
    ReadingChanged, SecureTextField, ShortcutChanged, ShortcutRecorder, Slider, TextChanged,
    TextField, TextView, TokenField, TokensChanged, ValueChanged, drive_find,
};
use noa_gpui_core::{
    DateTime, Event, EventCx, Message, PaintCx, Role, Shortcut, ShortcutPressed, Style, Widget,
    WidgetId, kana,
};
use noa_gpui_scene::Color;

use super::kit::{Kit, fluid_width, gap, result_label, row_style, set_result};
use super::{Demo, DemoCx, SectionSpec};
use noa_gpui_core::widgets::{Container, Label};

pub const SECTIONS: [SectionSpec; 9] = [
    SectionSpec {
        title: "Number input",
        lead: "A number typed into a field and clamped to its range; text that is not a number \
               goes back.",
        guide: &[
            (
                "[Return] / [Tab] or leaving the field",
                "Commits: the number is read and clamped.",
            ),
            ("The stepper inside, or [Up] / [Down]", "Steps the value."),
            ("[Shift] with a step", "Ten steps."),
            (
                "Drag across the field before editing it",
                "Scrubs the value.",
            ),
            ("Emits", "ValueChanged."),
        ],
        build: numbers,
    },
    SectionSpec {
        title: "Shortcut recorder",
        lead: "Records a shortcut typed into it and shows it as keycaps.",
        guide: &[
            (
                "Click or [Space], then a key with [Cmd] or [Option] and optionally [Shift]",
                "Records the shortcut.",
            ),
            ("[Escape]", "Cancels."),
            ("[Backspace] or the clear button", "Removes the shortcut."),
            ("Emits", "ShortcutChanged."),
        ],
        build: shortcuts,
    },
    SectionSpec {
        title: "Form field",
        lead: "A control with its label, a red mark when required, help text and an error message \
               that takes the help's place, spaced alike in every form. Labels go above the \
               control or beside it in an aligned column.",
        guide: &[],
        build: forms,
    },
    SectionSpec {
        title: "Inline editing",
        lead: "InlineEditableLabel renames a label in place. Outline and collection views rename \
               their items the same way with renamable(true).",
        guide: &[
            ("Double-click or [Return]", "Renames in place."),
            ("[Return] or leaving", "Keeps the name."),
            ("[Escape]", "Cancels."),
            ("Emits", "LabelEdited and ItemRenamed."),
        ],
        build: inline,
    },
    SectionSpec {
        title: "Find bar",
        lead: "Find and replace in a text view, like NSTextFinder, with toggles for case, whole \
               words and regular expressions, and a replace row.",
        guide: &[
            ("Type", "Matches are highlighted as you type."),
            (
                "[Return] / [Shift+Return] or [Cmd+G] / [Cmd+Shift+G]",
                "Walk the matches.",
            ),
            ("[Cmd+F]", "Shows the bar while focused here."),
            ("[Escape]", "Hides it."),
        ],
        build: find,
    },
    SectionSpec {
        title: "Ranges",
        lead: "A slider with two knobs picking a range, and a calendar picking a range of days.",
        guide: &[
            ("[Tab]", "Moves to the slider's other knob."),
            ("Drag across days", "Picks a range of days."),
            (
                "[Shift] click, or [Shift] with [Left] [Right] [Up] [Down]",
                "Extends the range.",
            ),
            ("Emits", "RangeChanged and DateRangeChanged."),
        ],
        build: ranges,
    },
    SectionSpec {
        title: "Field affixes",
        lead: "Fixed text before or after a text field's input, such as a scheme or a unit. It is \
               not part of the text.",
        guide: &[("Click an affix", "Puts the caret at that end.")],
        build: affixes,
    },
    SectionSpec {
        title: "Completions",
        lead: "Token fields and combo boxes list completions while typing, best matches first \
               with the matched letters marked. Candidates can come from a fixed list or be \
               fetched for each query.",
        guide: &[(
            "[Cmd+Return] or the check boxes",
            "Pick several, with multiple selection.",
        )],
        build: completions,
    },
    SectionSpec {
        title: "Furigana",
        lead: "A name field captures the reading typed into the IME before each conversion and \
               fills the furigana field in katakana as you type.",
        guide: &[
            (
                "Type a name with a Japanese input method",
                "Fills the furigana field.",
            ),
            (
                "Type in the code field",
                "Normalizes widths: full-width letters and digits become half-width, half-width \
                 katakana become full-width.",
            ),
            ("Emits", "ReadingChanged."),
        ],
        build: furigana,
    },
];

#[derive(Default)]
struct Echo {
    items: Vec<(WidgetId, WidgetId)>,
}

impl Echo {
    fn watch(&mut self, kit: &mut Kit, parent: WidgetId, source: WidgetId) {
        let label = result_label(kit.tree, parent, "Last event", "—");
        self.items.push((source, label));
    }

    fn describe(message: &Message, glyphs: bool) -> Option<String> {
        if let Some(ValueChanged(v)) = message.downcast_ref() {
            Some(format!("ValueChanged({v})"))
        } else if let Some(ShortcutChanged(s)) = message.downcast_ref() {
            Some(match s {
                Some(s) => format!("ShortcutChanged({})", s.label(glyphs)),
                None => "ShortcutChanged(None)".into(),
            })
        } else if let Some(LabelEdited(t)) = message.downcast_ref() {
            Some(format!("LabelEdited({t:?})"))
        } else if let Some(ItemRenamed { item, name }) = message.downcast_ref() {
            Some(format!("ItemRenamed {{ item: {item}, name: {name:?} }}"))
        } else if let Some(RangeChanged { low, high }) = message.downcast_ref() {
            Some(format!("RangeChanged({low:.0} – {high:.0})"))
        } else if let Some(DateRangeChanged { start, end }) = message.downcast_ref() {
            Some(format!(
                "DateRangeChanged({}-{:02}-{:02} – {}-{:02}-{:02})",
                start.year, start.month, start.day, end.year, end.month, end.day
            ))
        } else if let Some(TokensChanged(t)) = message.downcast_ref() {
            Some(format!("TokensChanged({t:?})"))
        } else if let Some(TextChanged(t)) = message.downcast_ref() {
            Some(format!("TextChanged({t:?})"))
        } else {
            None
        }
    }
}

impl Demo for Echo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        let Some(&(_, label)) = self.items.iter().find(|(s, _)| *s == message.source) else {
            return false;
        };
        let Some(text) = Self::describe(message, cx.tree.shortcut_glyphs()) else {
            return false;
        };
        set_result(cx.tree, label, "Last event", text);
        true
    }
}

fn row(kit: &mut Kit, parent: WidgetId) -> WidgetId {
    kit.tree
        .insert(Some(parent), Container::new(row_style(8.0)))
}

fn numbers(kit: &mut Kit) -> Box<dyn Demo> {
    let mut echo = Echo::default();
    let card = kit.card("`NumberInput::new(0.0, 100.0, 42.0)`");
    let input = kit
        .tree
        .insert(Some(card), NumberInput::new(0.0, 100.0, 42.0));
    kit.tree.set_accessible_label(input, "Quantity");
    echo.watch(kit, card, input);

    let card = kit.card(
        "`NumberInput::new(0.0, 64.0, 12.0)\n\
         .step(0.5).decimals(1).unit(\"px\")`",
    );
    let input = kit.tree.insert(
        Some(card),
        NumberInput::new(0.0, 64.0, 12.0)
            .step(0.5)
            .decimals(1)
            .unit("px")
            .width(120.0),
    );
    kit.tree.set_accessible_label(input, "Font size");
    echo.watch(kit, card, input);

    let card = kit.card("Scrubbing: drag left or right. This field has no stepper.");
    let line = row(kit, card);
    kit.tree
        .insert(Some(line), Label::new("Opacity").color(Role::Muted));
    let input = kit.tree.insert(
        Some(line),
        NumberInput::new(0.0, 100.0, 80.0)
            .unit("%")
            .stepper(false)
            .width(80.0),
    );
    kit.tree.set_accessible_label(input, "Opacity");
    echo.watch(kit, card, input);
    Box::new(echo)
}

fn shortcuts(kit: &mut Kit) -> Box<dyn Demo> {
    let mut echo = Echo::default();
    let card = kit.card("`ShortcutRecorder::new(Some(\nShortcut::command('k').with_shift()))`");
    let recorder = kit.tree.insert(
        Some(card),
        ShortcutRecorder::new(Some(Shortcut::command('k').with_shift())),
    );
    echo.watch(kit, card, recorder);
    let card = kit.card("`ShortcutRecorder::new(None)`");
    let recorder = kit.tree.insert(Some(card), ShortcutRecorder::new(None));
    echo.watch(kit, card, recorder);
    Box::new(echo)
}

struct FormDemo {
    submit: WidgetId,
    email_form: WidgetId,
    email: WidgetId,
    password_form: WidgetId,
    password: WidgetId,
    result: WidgetId,
}

impl Demo for FormDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if message.downcast_ref::<TextChanged>().is_some() {
            let form = if message.source == self.email {
                self.email_form
            } else if message.source == self.password {
                self.password_form
            } else {
                return false;
            };
            cx.tree
                .update::<FormField, _>(form, |f, cx| f.set_error(cx, None));
            let any_error = [self.email_form, self.password_form].into_iter().any(|id| {
                cx.tree
                    .get::<FormField>(id)
                    .is_some_and(|f| f.error().is_some())
            });
            if !any_error {
                set_result(cx.tree, self.result, "Result", "—");
            }
            return true;
        }
        if message.source != self.submit || message.downcast_ref::<ButtonClicked>().is_none() {
            return false;
        }
        let email = cx
            .tree
            .get::<TextField>(self.email)
            .map(|f| f.text().to_owned())
            .unwrap_or_default();
        let password = cx
            .tree
            .get::<SecureTextField>(self.password)
            .map(|f| f.text().chars().count())
            .unwrap_or_default();
        let email_error = if email.is_empty() {
            Some("Enter an email address.".to_owned())
        } else if !email.contains('@') {
            Some("An email address has an @.".to_owned())
        } else {
            None
        };
        let password_error = (password < 8).then(|| "Use at least 8 characters.".to_owned());
        let first_invalid = if email_error.is_some() {
            Some(self.email)
        } else if password_error.is_some() {
            Some(self.password)
        } else {
            None
        };
        let errors = usize::from(email_error.is_some()) + usize::from(password_error.is_some());
        cx.tree
            .update::<FormField, _>(self.email_form, |f, cx| f.set_error(cx, email_error));
        cx.tree
            .update::<FormField, _>(self.password_form, |f, cx| f.set_error(cx, password_error));
        if let Some(field) = first_invalid {
            cx.tree.set_focus(Some(field));
        }
        let text = match errors {
            0 => "Signed up.",
            1 => "Check the field marked in red.",
            _ => "Check the fields marked in red.",
        };
        set_result(cx.tree, self.result, "Result", text);
        true
    }
}

fn forms(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.card(
        "`FormField::new(\"Email\").required(true)\n\
         .help(\"We never share it.\")`",
    );
    let email_form = kit.tree.insert(
        Some(card),
        FormField::new("Email")
            .required(true)
            .help("We never share it."),
    );
    let email = kit
        .tree
        .insert(Some(email_form), TextField::new("name@example.com", 240.0));
    let password_form = kit.tree.insert(
        Some(card),
        FormField::new("Password")
            .required(true)
            .help("At least 8 characters."),
    );
    let password = kit
        .tree
        .insert(Some(password_form), SecureTextField::new("", 240.0));
    let submit = kit.tree.insert(Some(card), Button::new("Sign Up"));
    let result = result_label(kit.tree, card, "Result", "—");

    let card = kit.card(
        "`FormField::new(\"Name\").label_position(\n\
         LabelPosition::Leading(80.0))`",
    );
    for (label, control) in [("Name", "Ada Lovelace"), ("Company", "")] {
        let form = kit.tree.insert(
            Some(card),
            FormField::new(label).label_position(LabelPosition::Leading(80.0)),
        );
        let field = TextField::new(control, 150.0);
        kit.tree.insert(Some(form), field);
    }
    let form = kit.tree.insert(
        Some(card),
        FormField::new("Port")
            .label_position(LabelPosition::Leading(80.0))
            .help("1024 to 65535"),
    );
    kit.tree.insert(
        Some(form),
        NumberInput::new(1024.0, 65535.0, 8080.0).width(110.0),
    );
    Box::new(FormDemo {
        submit,
        email_form,
        email,
        password_form,
        password,
        result,
    })
}

fn inline(kit: &mut Kit) -> Box<dyn Demo> {
    let mut echo = Echo::default();
    let card = kit
        .card("`InlineEditableLabel::new(\n\"Quarterly Report\")\n.font_size(17.0).weight(600)`");
    let title = kit.tree.insert(
        Some(card),
        InlineEditableLabel::new("Quarterly Report")
            .font_size(17.0)
            .weight(600)
            .max_width(260.0),
    );
    echo.watch(kit, card, title);

    let card = kit.card("`OutlineView::new(items).renamable(true)`");
    let outline = kit.tree.insert(
        Some(card),
        OutlineView::new(vec![
            OutlineItem::new("Projects")
                .expanded(true)
                .children([OutlineItem::new("Website"), OutlineItem::new("Mobile App")]),
            OutlineItem::new("Archive"),
        ])
        .renamable(true)
        .width(260.0)
        .height(110.0),
    );
    fluid_width(kit.tree, 260.0, outline);
    kit.tree.set_accessible_label(outline, "Projects");
    echo.watch(kit, card, outline);

    let card = kit.card("`CollectionView::new(items)\n.renamable(true)`");
    let colors = [0x4f8ef7, 0xf7b84f, 0x5cc98a];
    let items = ["Ocean", "Sunset", "Forest"]
        .into_iter()
        .zip(colors)
        .map(|(title, color)| CollectionItem::new(title).color(Color::hex(color)))
        .collect();
    let collection = kit.tree.insert(
        Some(card),
        CollectionView::new(items)
            .renamable(true)
            .item_size(70.0, 70.0)
            .width(260.0)
            .height(120.0),
    );
    fluid_width(kit.tree, 260.0, collection);
    kit.tree.set_accessible_label(collection, "Themes");
    echo.watch(kit, card, collection);
    Box::new(echo)
}

const FIND_TEXT: &str = "The find bar searches this text view. Type in its field to \
                         highlight every match: find, Find, FIND and finder all match \
                         \"find\" until you turn on case or whole words. With .* on, \
                         try \\bf\\w+ or (\\w+)ing and replace with $1.";

/// Says when ⌘F (Ctrl+F) is pressed inside it, with [`ShortcutPressed`].
pub(super) struct FindScope;

impl Widget for FindScope {
    fn style(&self) -> Style {
        Style {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::START,
            gap: gap(0.0, 8.0),
            size: LayoutSize {
                width: percent(1.0),
                height: auto(),
            },
            ..Default::default()
        }
    }

    fn paint(&mut self, _cx: &mut PaintCx) {}

    fn event(&mut self, cx: &mut EventCx, event: &Event) {
        if let Event::KeyDown { key, modifiers } = event
            && FIND_SHORTCUT.matches(*key, *modifiers)
        {
            cx.emit(ShortcutPressed(FIND_SHORTCUT));
            cx.set_handled();
        }
    }
}

struct FindDemo {
    scope: WidgetId,
    bar: WidgetId,
    view: WidgetId,
    show: WidgetId,
}

impl Demo for FindDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        let shortcut =
            message.source == self.scope && message.downcast_ref::<ShortcutPressed>().is_some();
        let button =
            message.source == self.show && message.downcast_ref::<ButtonClicked>().is_some();
        if shortcut || button {
            cx.tree.set_hidden(self.bar, false);
            cx.tree.set_focus(Some(self.bar));
            return true;
        }
        drive_find(cx.tree, self.bar, self.view, message)
    }
}

fn find(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.scrolling_card(
        "`FindBar::new()` · `TextView::new(120.0)` · `drive_find(tree, bar, view, message)` \
         The call connects the bar to the text.",
        560.0,
    );
    let scope = kit.tree.insert(Some(card), FindScope);
    let bar = kit.tree.insert(Some(scope), FindBar::new());
    let view = kit.tree.insert(Some(scope), TextView::new(120.0));
    kit.tree.set_accessible_label(view, "Document");
    kit.tree
        .update::<TextView, _>(view, |v, cx| v.set_text(cx, FIND_TEXT));
    let show = format!("Show Find Bar ({})", kit.written(Shortcut::command('f')));
    let show = kit.tree.insert(Some(scope), Button::new(show));
    Box::new(FindDemo {
        scope,
        bar,
        view,
        show,
    })
}

const TODAY: DateTime = DateTime {
    year: 2026,
    month: 11,
    day: 12,
    hour: 9,
    minute: 0,
};

fn ranges(kit: &mut Kit) -> Box<dyn Demo> {
    let mut echo = Echo::default();
    let card = kit.card("`Slider::range(0.0, 100.0, 20.0, 70.0)`");
    let slider = kit.tree.insert(
        Some(card),
        Slider::range(0.0, 100.0, 20.0, 70.0).length(240.0),
    );
    kit.tree.set_accessible_label(slider, "Price range");
    echo.watch(kit, card, slider);
    let card = kit.card(
        "`Slider::range(0.0, 10.0, 3.0, 6.0)\n\
         .tick_marks(11).snap_to_ticks(true)`",
    );
    let slider = kit.tree.insert(
        Some(card),
        Slider::range(0.0, 10.0, 3.0, 6.0)
            .tick_marks(11)
            .snap_to_ticks(true)
            .length(240.0),
    );
    kit.tree.set_accessible_label(slider, "Size range");
    echo.watch(kit, card, slider);

    let card = kit.card(
        "`DatePicker::new(date)\n\
         .style(DatePickerStyle::Graphical)\n\
         .range_selection(true)`",
    );
    let picker = kit.tree.insert(
        Some(card),
        DatePicker::new(TODAY)
            .style(DatePickerStyle::Graphical)
            .range_selection(true),
    );
    kit.tree.set_accessible_label(picker, "Date range");
    echo.watch(kit, card, picker);
    Box::new(echo)
}

fn affixes(kit: &mut Kit) -> Box<dyn Demo> {
    let mut echo = Echo::default();
    let card = kit.card("`TextField::new(\"example.com\", 240.0)\n.prefix(\"https://\")`");
    let website = kit.tree.insert(
        Some(card),
        TextField::new("example.com", 240.0).prefix("https://"),
    );
    kit.tree.set_accessible_label(website, "Website");
    echo.watch(kit, card, website);
    let card = kit.card(
        "`TextField::new(\"0\", 120.0).suffix(\"kg\")` · `TextField::new(\"0.00\", 160.0)\n\
         .prefix(\"$\").suffix(\"USD\")`",
    );
    let weight = kit
        .tree
        .insert(Some(card), TextField::new("0", 120.0).suffix("kg"));
    kit.tree.set_accessible_label(weight, "Weight");
    let price = kit.tree.insert(
        Some(card),
        TextField::new("0.00", 160.0).prefix("$").suffix("USD"),
    );
    kit.tree.set_accessible_label(price, "Price");
    let units_readout = result_label(kit.tree, card, "Last event", "—");
    echo.items.push((weight, units_readout));
    echo.items.push((price, units_readout));
    let card = kit.card("`TextField::new(\"username\", 240.0)\n.suffix(\"@example.com\")`");
    let email = kit.tree.insert(
        Some(card),
        TextField::new("username", 240.0).suffix("@example.com"),
    );
    kit.tree.set_accessible_label(email, "Email");
    echo.watch(kit, card, email);
    Box::new(echo)
}

const FRUITS: [&str; 12] = [
    "Apple",
    "Apricot",
    "Avocado",
    "Banana",
    "Blackberry",
    "Blueberry",
    "Cherry",
    "Grape",
    "Grapefruit",
    "Lemon",
    "Mango",
    "Pineapple",
];

const PEOPLE: [&str; 8] = [
    "Ada Lovelace",
    "Alan Turing",
    "Barbara Liskov",
    "Donald Knuth",
    "Edsger Dijkstra",
    "Grace Hopper",
    "Katherine Johnson",
    "Margaret Hamilton",
];

fn completions(kit: &mut Kit) -> Box<dyn Demo> {
    let mut echo = Echo::default();
    let card = kit.card("`TokenField::new(\"Fruit\", 260.0)\n.completions(FRUITS)`");
    let tokens = kit.tree.insert(
        Some(card),
        TokenField::new("Fruit", 260.0).completions(FRUITS),
    );
    fluid_width(kit.tree, 260.0, tokens);
    kit.tree.set_accessible_label(tokens, "Fruits");
    echo.watch(kit, card, tokens);

    let card = kit.card(
        "`TokenField::new(\"To:\", 260.0)\n\
         .completion_source(|q| search(q))\n\
         .multiple_completions(true)`",
    );
    let tokens = kit.tree.insert(
        Some(card),
        TokenField::new("To:", 260.0)
            .completion_source(|query| {
                let query = query.to_lowercase();
                PEOPLE
                    .iter()
                    .filter(|name| {
                        name.to_lowercase()
                            .split(' ')
                            .any(|word| word.starts_with(&query))
                    })
                    .map(|name| {
                        let first = name.split(' ').next().unwrap_or(name).to_lowercase();
                        format!("{name} <{first}@example.com>")
                    })
                    .collect()
            })
            .multiple_completions(true),
    );
    fluid_width(kit.tree, 260.0, tokens);
    kit.tree.set_accessible_label(tokens, "To");
    echo.watch(kit, card, tokens);

    let card = kit.card(
        "`ComboBox::new(FRUITS, 260.0)\n\
         .completion_list(true).multiple(true)`",
    );
    let combo = kit.tree.insert(
        Some(card),
        ComboBox::new(FRUITS, 260.0)
            .completion_list(true)
            .multiple(true)
            .placeholder("Favorite fruits"),
    );
    fluid_width(kit.tree, 260.0, combo);
    kit.tree.set_accessible_label(combo, "Favorite fruits");
    echo.watch(kit, card, combo);
    Box::new(echo)
}

struct FuriganaDemo {
    name: WidgetId,
    furigana: WidgetId,
    code: WidgetId,
}

impl Demo for FuriganaDemo {
    fn handle(&mut self, cx: &mut DemoCx, message: &Message) -> bool {
        if message.source == self.name
            && let Some(ReadingChanged(reading)) = message.downcast_ref()
        {
            let furigana = kana::to_katakana(reading);
            cx.tree
                .update::<TextField, _>(self.furigana, |f, cx| f.set_text(cx, furigana));
            return true;
        }
        if message.source == self.code
            && let Some(TextChanged(text)) = message.downcast_ref()
        {
            let normalized = kana::normalize_width(text);
            if &normalized != text {
                cx.tree.update::<TextField, _>(self.code, |f, cx| {
                    let before_the_caret = &f.text()[..f.caret()];
                    let caret = kana::normalize_width(before_the_caret).len();
                    f.set_text(cx, normalized);
                    f.select(cx, caret..caret);
                });
            }
            return true;
        }
        false
    }
}

fn furigana(kit: &mut Kit) -> Box<dyn Demo> {
    let card = kit.card("`TextField::new(placeholder, 200.0)\n.capture_reading(true)`");
    let form = kit.tree.insert(
        Some(card),
        FormField::new("氏名")
            .fill_width()
            .label_position(LabelPosition::Leading(80.0)),
    );
    let name = kit.tree.insert(
        Some(form),
        TextField::new("山田 太郎", 200.0).capture_reading(true),
    );
    fluid_width(kit.tree, 200.0, name);
    let form = kit.tree.insert(
        Some(card),
        FormField::new("フリガナ")
            .fill_width()
            .label_position(LabelPosition::Leading(80.0)),
    );
    let furigana = kit
        .tree
        .insert(Some(form), TextField::new("ヤマダ タロウ", 200.0));
    fluid_width(kit.tree, 200.0, furigana);

    let card = kit.card("`kana::normalize_width(text)`");
    let form = kit.tree.insert(
        Some(card),
        FormField::new("Code")
            .fill_width()
            .label_position(LabelPosition::Leading(80.0))
            .help("Try ＡＢＣ１２３ or ｶﾞｯｺｳ"),
    );
    let code = kit.tree.insert(Some(form), TextField::new("", 200.0));
    fluid_width(kit.tree, 200.0, code);
    Box::new(FuriganaDemo {
        name,
        furigana,
        code,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::Assets;
    use crate::catalog::Catalog;
    use noa_gpui_core::widgets::ScrollView;
    use noa_gpui_core::{Key, Modifiers, PointerButton, UiTree};
    use noa_gpui_platform::Screen;
    use noa_gpui_scene::{ImageId, Point, Size};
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

    fn click(catalog: &mut Catalog, text: &mut TextStore, id: WidgetId, viewport: Size) {
        let r = catalog.tree.window_rect(id).unwrap();
        let pos = Point::new(r.x + r.width / 2.0, r.y + r.height / 2.0);
        let button = PointerButton::Primary;
        catalog.dispatch(Event::PointerDown { pos, button }, text);
        catalog.dispatch(Event::PointerUp { pos, button }, text);
        catalog.tree.prepare(viewport, text);
    }

    #[test]
    fn find_shortcut_only_fires_when_focus_is_inside_the_find_demo() {
        let (mut catalog, mut text, viewport) = make_catalog();
        let cmd_f = Event::KeyDown {
            key: Key::Char('f'),
            modifiers: Modifiers {
                command: true,
                ..Default::default()
            },
        };
        let ids = all_ids(&catalog.tree);
        let doc = ids
            .iter()
            .copied()
            .find(|&id| catalog.tree.accessible_label(id) == Some("Document"))
            .expect("find document");
        // The Find bar demo's own bar, beside its document (the data grid has one too).
        let bar = ids
            .iter()
            .copied()
            .find(|&id| {
                catalog.tree.get::<FindBar>(id).is_some()
                    && catalog.tree.parent(id) == catalog.tree.parent(doc)
            })
            .expect("find bar");
        let show = ids
            .iter()
            .copied()
            .find(|&id| {
                catalog
                    .tree
                    .get::<Button>(id)
                    .is_some_and(|b| b.label().starts_with("Show Find Bar ("))
            })
            .expect("show find bar button");

        catalog.dispatch(cmd_f.clone(), &mut text);
        catalog.tree.prepare(viewport, &mut text);
        assert_eq!(
            catalog
                .tree
                .get::<ScrollView>(catalog.scroll)
                .unwrap()
                .offset(),
            0.0
        );
        assert_ne!(catalog.tree.focused(), Some(bar));

        let index = catalog.section_index("Find bar").unwrap();
        catalog.scroll_to(index);
        catalog.tree.prepare(viewport, &mut text);
        catalog.tree.set_focus(Some(bar));
        catalog.dispatch(
            Event::KeyDown {
                key: Key::Escape,
                modifiers: Modifiers::default(),
            },
            &mut text,
        );
        assert!(catalog.tree.is_hidden(bar));
        assert_eq!(catalog.tree.focused(), Some(doc));

        catalog.dispatch(cmd_f, &mut text);
        assert!(!catalog.tree.is_hidden(bar));
        assert_eq!(catalog.tree.focused(), Some(bar));

        catalog.dispatch(
            Event::KeyDown {
                key: Key::Escape,
                modifiers: Modifiers::default(),
            },
            &mut text,
        );
        assert!(catalog.tree.is_hidden(bar));
        catalog.tree.prepare(viewport, &mut text);
        click(&mut catalog, &mut text, show, viewport);
        assert!(!catalog.tree.is_hidden(bar));
        assert_eq!(catalog.tree.focused(), Some(bar));
    }

    #[test]
    fn form_focuses_first_invalid_field_and_clears_error_on_edit() {
        let (mut catalog, mut text, viewport) = make_catalog();
        let index = catalog.section_index("Form field").unwrap();
        catalog.scroll_to(index);
        catalog.tree.prepare(viewport, &mut text);

        let ids = all_ids(&catalog.tree);
        let submit = ids
            .iter()
            .copied()
            .find(|&id| {
                catalog
                    .tree
                    .get::<Button>(id)
                    .is_some_and(|b| b.label() == "Sign Up")
            })
            .expect("sign up button");
        let email_form = ids
            .iter()
            .copied()
            .find(|&id| {
                catalog
                    .tree
                    .get::<FormField>(id)
                    .is_some_and(|f| f.label() == "Email")
            })
            .expect("email form field");
        let password_form = ids
            .iter()
            .copied()
            .find(|&id| {
                catalog
                    .tree
                    .get::<FormField>(id)
                    .is_some_and(|f| f.label() == "Password")
            })
            .expect("password form field");
        let email = catalog.tree.children(email_form)[0];
        let password = catalog.tree.children(password_form)[0];
        let card = catalog.tree.parent(submit).unwrap();
        let result = *catalog.tree.children(card).last().unwrap();

        click(&mut catalog, &mut text, submit, viewport);
        assert!(
            catalog
                .tree
                .get::<FormField>(email_form)
                .unwrap()
                .error()
                .is_some()
        );
        assert!(
            catalog
                .tree
                .get::<FormField>(password_form)
                .unwrap()
                .error()
                .is_some()
        );
        assert_eq!(catalog.tree.focused(), Some(email));
        assert_eq!(
            catalog.tree.get::<Label>(result).unwrap().text(),
            "Result: Check the fields marked in red."
        );

        catalog.dispatch(Event::Text("ada@example.com".into()), &mut text);
        assert!(
            catalog
                .tree
                .get::<FormField>(email_form)
                .unwrap()
                .error()
                .is_none()
        );
        assert!(
            catalog
                .tree
                .get::<FormField>(password_form)
                .unwrap()
                .error()
                .is_some()
        );

        click(&mut catalog, &mut text, submit, viewport);
        assert_eq!(catalog.tree.focused(), Some(password));
        assert_eq!(
            catalog.tree.get::<Label>(result).unwrap().text(),
            "Result: Check the field marked in red."
        );

        catalog.dispatch(Event::Text("secret123".into()), &mut text);
        assert!(
            catalog
                .tree
                .get::<FormField>(password_form)
                .unwrap()
                .error()
                .is_none()
        );
        assert_eq!(
            catalog.tree.get::<Label>(result).unwrap().text(),
            "Result: —"
        );

        click(&mut catalog, &mut text, submit, viewport);
        assert_eq!(
            catalog.tree.get::<Label>(result).unwrap().text(),
            "Result: Signed up."
        );
    }

    #[test]
    fn inline_collection_fits_its_items_without_clipping_labels() {
        let (mut catalog, mut text, viewport) = make_catalog();
        let index = catalog.section_index("Inline editing").unwrap();
        catalog.scroll_to(index);
        catalog.tree.prepare(viewport, &mut text);

        let collection = all_ids(&catalog.tree)
            .into_iter()
            .find(|&id| catalog.tree.accessible_label(id) == Some("Themes"))
            .expect("inline editing collection");
        let rect = catalog.tree.window_rect(collection).unwrap();
        let view = catalog.tree.get::<CollectionView>(collection).unwrap();
        assert_eq!(view.visible_items(), 0..3);
        assert_eq!(view.columns(), 3);
        assert!(
            rect.height >= 118.0,
            "collection height {} too short",
            rect.height
        );
    }

    #[test]
    fn inputs_cards_fit_at_320px_and_label_every_readout() {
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
                        child.right() <= r.right() + 0.5,
                        "{}: child {id:?} ends at {:.1}, past card {:.1}",
                        spec.title,
                        child.right(),
                        r.right()
                    );
                    if catalog.tree.get::<ScrollView>(id).is_none() {
                        walk.extend_from_slice(catalog.tree.children(id));
                    }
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
        assert!(
            !labels.iter().any(|t| t == "—"),
            "input cards should not show bare unlabelled dashes"
        );
        assert!(
            labels.iter().any(|t| t == "Result: —"),
            "form field should label its result line"
        );
    }
}
