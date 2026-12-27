//! Text input on the Web, from the DOM events of the hidden text area that
//! [`crate::web_ime`] keeps focused while a text widget is: keys, typed text and IME
//! composition, translated to the same [`Event`]s the desktop gets from winit.
//!
//! winit's Web backend reports no IME events, so typing goes through a text area
//! instead of the canvas while a text widget has focus. This part holds no DOM types,
//! so it is tested on the desktop.
//!
//! The clipboard shortcuts are left to the browser: a page sees the OS clipboard only
//! in the `copy`, `cut` and `paste` events that follow them. Copy and cut reach the
//! app as keys, and what the app wrote ([`ClipboardText`]) goes into the event; paste
//! reaches it as a key only once the `paste` event brought the clipboard's text.

use noa_gpui_core::{Event, Key, Modifiers};

/// The modifier keys of a DOM keyboard event.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct DomModifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
    /// `getModifierState("AltGraph")`: AltGr, which Windows browsers also report as
    /// Ctrl+Alt. It types characters (`@` on a German keyboard) rather than shortcuts.
    /// Ignored on Apple platforms, where Option may be reported as AltGraph.
    pub alt_graph: bool,
}

/// A DOM `keydown` / `keyup` event.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DomKey<'a> {
    /// `KeyboardEvent.key`.
    pub key: &'a str,
    /// `KeyboardEvent.keyCode`: 229 while an IME handles the key.
    pub key_code: u32,
    /// `KeyboardEvent.isComposing`.
    pub composing: bool,
    pub modifiers: DomModifiers,
}

impl DomKey<'_> {
    /// The IME takes this key. Key code 229 also covers the case reported for WebKit
    /// (not checked in a browser here): the key that commits a composition arriving
    /// after `compositionend`, with `isComposing` false.
    fn for_ime(&self) -> bool {
        self.composing || self.key_code == 229 || matches!(self.key, "Process" | "Dead")
    }
}

/// What a key press produced, and whether the text area must not handle it itself.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct KeyOutcome {
    pub events: Vec<Event>,
    /// Call `preventDefault`: the key is not typed into the text area (named keys and
    /// shortcuts). Text keys are left to the browser, whose `input` and composition
    /// events bring the text.
    pub prevent_default: bool,
}

/// A shortcut the browser follows with a clipboard event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClipboardKey {
    Copy,
    Cut,
    Paste,
}

#[derive(Debug)]
pub(crate) struct WebTextInput {
    command_is_meta: bool,
    modifiers: Modifiers,
    /// The modifiers of a paste key whose `paste` event has not come yet.
    paste_pending: Option<Modifiers>,
}

impl WebTextInput {
    pub fn new(command_is_meta: bool) -> Self {
        Self {
            command_is_meta,
            modifiers: Modifiers::default(),
            paste_pending: None,
        }
    }

    /// The clipboard shortcut `key` is: the command modifier (Cmd on Apple platforms,
    /// Ctrl elsewhere) with C, X or V, with or without Shift. Shift counts because the
    /// terminal takes Ctrl+Shift+C / V for the clipboard where Ctrl+C / V belong to the
    /// program, and text editing pastes on ⇧⌘V too; the key reaches the app with its
    /// modifiers either way.
    pub fn clipboard_key(&self, key: &DomKey<'_>) -> Option<ClipboardKey> {
        let m = key.modifiers;
        let command = if self.command_is_meta {
            m.meta && !m.ctrl
        } else {
            m.ctrl && !m.meta
        };
        if !command || m.alt || key.for_ime() {
            return None;
        }
        match character_key(key.key) {
            Key::Char('c') => Some(ClipboardKey::Copy),
            Key::Char('x') => Some(ClipboardKey::Cut),
            Key::Char('v') => Some(ClipboardKey::Paste),
            _ => None,
        }
    }

    pub fn key_down(&mut self, key: DomKey<'_>) -> KeyOutcome {
        let mut events = self.modifiers_changed(key.modifiers);
        if key.for_ime() {
            return KeyOutcome {
                events,
                prevent_default: false,
            };
        }
        let clipboard = self.clipboard_key(&key);
        if clipboard == Some(ClipboardKey::Paste) {
            // The key goes to the app with the text, from `paste` (or `key_up`).
            self.paste_pending = Some(self.modifiers);
            return KeyOutcome {
                events,
                prevent_default: false,
            };
        }
        let altgr = key.modifiers.alt_graph && !self.command_is_meta;
        let shortcut =
            ((key.modifiers.ctrl && !altgr) || key.modifiers.meta) && clipboard.is_none();
        let (key, named) = match named_key(key.key) {
            Some(named) => (named, true),
            None => (character_key(key.key), false),
        };
        if key != Key::Other {
            events.push(Event::KeyDown {
                key,
                modifiers: self.modifiers,
            });
        }
        KeyOutcome {
            events,
            // Space types a space through `input`, like any other text key.
            prevent_default: (named && key != Key::Space) || shortcut,
        }
    }

    pub fn key_up(&mut self, key: DomKey<'_>) -> Vec<Event> {
        let mut events = Vec::new();
        // No `paste` event followed the paste key (a browser that fires none where
        // nothing is editable): the app still pastes, what it copied last.
        if character_key(key.key) == Key::Char('v')
            && let Some(modifiers) = self.paste_pending.take()
        {
            events.push(paste_key(modifiers));
        }
        events.extend(self.modifiers_changed(key.modifiers));
        events
    }

    /// A `paste` event, after its text went to the [`ClipboardText`]: the paste key
    /// for the app. A paste that no key started (the browser's own Paste command)
    /// gets the command modifier, so the app takes it as a paste.
    pub fn paste(&mut self) -> Vec<Event> {
        let modifiers = self.paste_pending.take().unwrap_or(Modifiers {
            command: true,
            meta: self.command_is_meta,
            ctrl: !self.command_is_meta,
            command_is_meta: self.command_is_meta,
            ..Modifiers::default()
        });
        vec![paste_key(modifiers)]
    }

    /// An `input` event. Composed text arrives through the composition events, so the
    /// input types that report it are skipped here.
    pub fn input(&self, input_type: &str, data: Option<&str>, composing: bool) -> Vec<Event> {
        match (input_type, data) {
            ("insertText" | "insertReplacementText", Some(text))
                if !composing && !text.is_empty() =>
            {
                vec![Event::Text(text.to_string())]
            }
            _ => vec![],
        }
    }

    /// `compositionupdate`: the text being composed, with the cursor at its end. The
    /// event carries only the string; the IME's cursor and clauses are not read.
    pub fn composition_update(&self, data: &str) -> Vec<Event> {
        vec![Event::Composition {
            text: data.to_string(),
            cursor: Some((data.len(), data.len())),
        }]
    }

    /// `compositionend`: the composition ends, and its text is committed unless it was
    /// cancelled (empty).
    pub fn composition_end(&self, data: &str) -> Vec<Event> {
        let mut events = vec![Event::Composition {
            text: String::new(),
            cursor: None,
        }];
        if !data.is_empty() {
            events.push(Event::Text(data.to_string()));
        }
        events
    }

    pub fn blur(&mut self) -> Vec<Event> {
        self.paste_pending = None;
        self.modifiers_changed(DomModifiers::default())
    }

    fn modifiers_changed(&mut self, dom: DomModifiers) -> Vec<Event> {
        // AltGr is neither Ctrl nor Alt (the desktop leaves it out too). Not on Apple
        // platforms, where a browser may report Option as AltGraph: Option is Alt there.
        let dom = if dom.alt_graph && !self.command_is_meta {
            DomModifiers {
                ctrl: false,
                alt: false,
                ..dom
            }
        } else {
            dom
        };
        let modifiers = Modifiers {
            shift: dom.shift,
            ctrl: dom.ctrl,
            alt: dom.alt,
            meta: dom.meta,
            command: if self.command_is_meta {
                dom.meta
            } else {
                dom.ctrl
            },
            command_is_meta: self.command_is_meta,
        };
        if modifiers == self.modifiers {
            return vec![];
        }
        self.modifiers = modifiers;
        vec![Event::ModifiersChanged(modifiers)]
    }
}

fn paste_key(modifiers: Modifiers) -> Event {
    Event::KeyDown {
        key: Key::Char('v'),
        modifiers,
    }
}

/// The text the clipboard holds as far as the page knows. Browsers hand a page the OS
/// clipboard only in a `paste` event, and take text for it only in a `copy` or `cut`
/// event (or through `navigator.clipboard`), so the app's clipboard reads and writes
/// this, and the clipboard events carry it in and out.
#[derive(Debug, Default)]
pub(crate) struct ClipboardText {
    /// What the app reads: the text of the last paste, or what it copied since.
    text: Option<String>,
    /// What the app copied since the last clipboard key, for that key's event.
    copied: Option<String>,
}

impl ClipboardText {
    pub fn read(&self) -> Option<String> {
        self.text.clone()
    }

    pub fn write(&mut self, text: &str) {
        self.text = Some(text.to_owned());
        self.copied = Some(text.to_owned());
    }

    /// A copy or cut key went down: what the app copies from here on is its answer.
    pub fn clipboard_key_down(&mut self) {
        self.copied = None;
    }

    /// A `copy` or `cut` event: the text the app copied for its key, if it did.
    pub fn take_copied(&mut self) -> Option<String> {
        self.copied.take()
    }

    /// A `paste` event brought the OS clipboard's text (empty: it holds none).
    pub fn pasted(&mut self, text: &str) {
        self.text = (!text.is_empty()).then(|| text.to_owned());
    }
}

/// `KeyboardEvent.key` values of the keys [`Key`] names.
fn named_key(key: &str) -> Option<Key> {
    Some(match key {
        "Tab" => Key::Tab,
        "Enter" => Key::Enter,
        " " => Key::Space,
        "Escape" => Key::Escape,
        "Backspace" => Key::Backspace,
        "Delete" => Key::Delete,
        "ArrowLeft" => Key::ArrowLeft,
        "ArrowRight" => Key::ArrowRight,
        "ArrowUp" => Key::ArrowUp,
        "ArrowDown" => Key::ArrowDown,
        "Home" => Key::Home,
        "End" => Key::End,
        "PageUp" => Key::PageUp,
        "PageDown" => Key::PageDown,
        "ContextMenu" => Key::ContextMenu,
        _ => Key::function(key.strip_prefix('F')?.parse().ok()?)?,
    })
}

/// A single character, lowercase as on the desktop, so Cmd+Shift+Z reports 'z'. Other
/// key names (Shift, Meta, ...) are [`Key::Other`].
fn character_key(key: &str) -> Key {
    let mut chars = key.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => Key::Char(c.to_ascii_lowercase()),
        _ => Key::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: &str) -> DomKey<'_> {
        DomKey {
            key,
            key_code: 0,
            composing: false,
            modifiers: DomModifiers::default(),
        }
    }

    fn key_downs(events: &[Event]) -> Vec<Key> {
        events
            .iter()
            .filter_map(|e| match e {
                Event::KeyDown { key, .. } => Some(*key),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn text_keys_report_the_key_and_leave_the_text_to_input_events() {
        let mut input = WebTextInput::new(false);
        let outcome = input.key_down(key("A"));
        assert_eq!(key_downs(&outcome.events), [Key::Char('a')]);
        assert!(!outcome.prevent_default);
        assert!(matches!(
            &input.input("insertText", Some("A"), false)[..],
            [Event::Text(t)] if t == "A"
        ));
    }

    #[test]
    fn named_keys_and_shortcuts_are_not_typed_into_the_text_area() {
        let mut input = WebTextInput::new(true);
        for name in ["Enter", "Tab", "Backspace", "ArrowLeft"] {
            let outcome = input.key_down(key(name));
            assert_eq!(key_downs(&outcome.events).len(), 1, "{name}");
            assert!(outcome.prevent_default, "{name}");
        }
        let space = input.key_down(key(" "));
        assert_eq!(key_downs(&space.events), [Key::Space]);
        assert!(!space.prevent_default);

        let undo = input.key_down(DomKey {
            modifiers: DomModifiers {
                meta: true,
                ..Default::default()
            },
            ..key("z")
        });
        assert!(undo.prevent_default);
        let Some(Event::KeyDown { key, modifiers }) = undo.events.last() else {
            panic!("expected a key, got {:?}", undo.events);
        };
        assert_eq!(*key, Key::Char('z'));
        assert!(modifiers.command && modifiers.meta);
    }

    #[test]
    fn altgr_characters_are_typed_not_taken_as_shortcuts() {
        // Windows browsers report AltGr as Ctrl+Alt, with the AltGraph state.
        let mut input = WebTextInput::new(false);
        let altgr = DomModifiers {
            ctrl: true,
            alt: true,
            alt_graph: true,
            ..Default::default()
        };
        for name in ["@", "€", "{"] {
            let outcome = input.key_down(DomKey {
                modifiers: altgr,
                ..key(name)
            });
            assert!(!outcome.prevent_default, "{name} is typed through `input`");
            for event in &outcome.events {
                if let Event::KeyDown { modifiers, .. } | Event::ModifiersChanged(modifiers) = event
                {
                    assert!(!modifiers.command && !modifiers.ctrl && !modifiers.alt);
                }
            }
        }
        // On a Mac, where browsers may report Option as AltGraph, Option stays Alt
        // (Option+Arrow moves by words).
        let mut mac = WebTextInput::new(true);
        let option = DomModifiers {
            alt: true,
            alt_graph: true,
            ..Default::default()
        };
        let outcome = mac.key_down(DomKey {
            modifiers: option,
            ..key("ArrowLeft")
        });
        let Some(Event::KeyDown { modifiers, .. }) = outcome.events.last() else {
            panic!("expected a key, got {:?}", outcome.events);
        };
        assert!(modifiers.alt);
        // Ctrl+Alt without AltGr is still a shortcut.
        let outcome = input.key_down(DomKey {
            modifiers: DomModifiers {
                ctrl: true,
                alt: true,
                ..Default::default()
            },
            ..key("s")
        });
        assert!(outcome.prevent_default);
    }

    fn command(input: &WebTextInput, name: &str) -> DomKey<'static> {
        let name: &'static str = Box::leak(name.to_owned().into_boxed_str());
        DomKey {
            modifiers: DomModifiers {
                meta: input.command_is_meta,
                ctrl: !input.command_is_meta,
                ..Default::default()
            },
            ..key(name)
        }
    }

    #[test]
    fn copy_and_cut_reach_the_app_and_are_left_to_the_browser() {
        for command_is_meta in [true, false] {
            let mut input = WebTextInput::new(command_is_meta);
            for (name, clipboard) in [("c", ClipboardKey::Copy), ("x", ClipboardKey::Cut)] {
                assert_eq!(input.clipboard_key(&command(&input, name)), Some(clipboard));
                let outcome = input.key_down(command(&input, name));
                // Not prevented, so the browser fires `copy` / `cut`.
                assert!(!outcome.prevent_default, "{name}");
                let Some(Event::KeyDown { key, modifiers }) = outcome.events.last() else {
                    panic!("expected a key, got {:?}", outcome.events);
                };
                assert_eq!(*key, Key::Char(name.chars().next().unwrap()));
                assert!(modifiers.command);
            }
        }
    }

    #[test]
    fn only_the_command_modifier_with_or_without_shift_makes_a_clipboard_key() {
        let input = WebTextInput::new(false);
        let with = |modifiers: DomModifiers| DomKey {
            modifiers,
            ..key("v")
        };
        assert_eq!(input.clipboard_key(&key("v")), None);
        // The terminal's Ctrl+Shift+V.
        assert_eq!(
            input.clipboard_key(&with(DomModifiers {
                ctrl: true,
                shift: true,
                ..Default::default()
            })),
            Some(ClipboardKey::Paste)
        );
        for modifiers in [
            DomModifiers {
                ctrl: true,
                alt: true,
                ..Default::default()
            },
            // Cmd is not the command modifier off Apple platforms.
            DomModifiers {
                meta: true,
                ..Default::default()
            },
        ] {
            assert_eq!(input.clipboard_key(&with(modifiers)), None, "{modifiers:?}");
        }
        // Uppercase with Caps Lock.
        assert_eq!(
            input.clipboard_key(&command(&input, "V")),
            Some(ClipboardKey::Paste)
        );
        assert_eq!(input.clipboard_key(&command(&input, "a")), None);
    }

    #[test]
    fn paste_waits_for_the_paste_event() {
        let mut input = WebTextInput::new(true);
        let outcome = input.key_down(command(&input, "v"));
        assert!(!outcome.prevent_default, "the browser must fire `paste`");
        assert!(
            key_downs(&outcome.events).is_empty(),
            "{:?}",
            outcome.events
        );

        let pasted = input.paste();
        assert!(matches!(
            pasted[..],
            [Event::KeyDown { key: Key::Char('v'), modifiers }] if modifiers.command && modifiers.meta
        ));
        // The key's release adds nothing more.
        assert!(key_downs(&input.key_up(command(&input, "v"))).is_empty());
    }

    #[test]
    fn a_paste_key_without_a_paste_event_still_pastes_on_release() {
        let mut input = WebTextInput::new(false);
        input.key_down(command(&input, "v"));
        // Control is released first: the paste keeps the modifiers it was pressed with.
        input.key_up(key("Control"));
        let released = input.key_up(key("v"));
        assert!(matches!(
            released[..],
            [Event::KeyDown { key: Key::Char('v'), modifiers }] if modifiers.command && modifiers.ctrl
        ));
        assert!(input.key_up(key("v")).is_empty());
    }

    #[test]
    fn a_paste_no_key_started_is_a_command_paste() {
        let mut input = WebTextInput::new(false);
        assert!(matches!(
            input.paste()[..],
            [Event::KeyDown { key: Key::Char('v'), modifiers }]
                if modifiers.command && modifiers.ctrl && !modifiers.meta
        ));
    }

    #[test]
    fn the_clipboard_text_follows_pastes_and_copies() {
        let mut clipboard = ClipboardText::default();
        assert_eq!(clipboard.read(), None);
        clipboard.pasted("a\tb\nc\td");
        assert_eq!(clipboard.read().as_deref(), Some("a\tb\nc\td"));
        // A copy the app makes is what it pastes next, and what the copy event carries.
        clipboard.clipboard_key_down();
        clipboard.write("cell");
        assert_eq!(clipboard.read().as_deref(), Some("cell"));
        assert_eq!(clipboard.take_copied().as_deref(), Some("cell"));
        assert_eq!(clipboard.take_copied(), None);
        // A copy key with nothing to copy hands the event nothing older.
        clipboard.write("menu copy");
        clipboard.clipboard_key_down();
        assert_eq!(clipboard.take_copied(), None);
        // A clipboard without text pastes nothing.
        clipboard.pasted("");
        assert_eq!(clipboard.read(), None);
    }

    #[test]
    fn the_command_modifier_is_ctrl_off_apple_platforms() {
        let mut input = WebTextInput::new(false);
        let events = input
            .key_down(DomKey {
                modifiers: DomModifiers {
                    ctrl: true,
                    ..Default::default()
                },
                ..key("Control")
            })
            .events;
        assert!(matches!(
            events[..],
            [Event::ModifiersChanged(m)] if m.command && m.ctrl
        ));
        let released = input.key_up(key("Control"));
        assert!(matches!(
            released[..],
            [Event::ModifiersChanged(m)] if m == Modifiers::default()
        ));
        assert!(input.key_up(key("Control")).is_empty());
    }

    #[test]
    fn modifiers_held_as_the_text_area_loses_focus_are_let_go() {
        let mut input = WebTextInput::new(false);
        let shift = DomModifiers {
            shift: true,
            ..Default::default()
        };
        let tab = DomKey {
            modifiers: shift,
            ..key("Tab")
        };
        input.key_down(tab);
        assert_eq!(
            input.blur(),
            [Event::ModifiersChanged(Modifiers::default())]
        );
        assert_eq!(input.blur(), []);
        assert!(matches!(
            input.key_down(tab).events[..],
            [Event::ModifiersChanged(m), Event::KeyDown { .. }] if m.shift
        ));
    }

    #[test]
    fn a_paste_key_whose_focus_went_elsewhere_pastes_nothing_later() {
        let mut input = WebTextInput::new(true);
        input.key_down(command(&input, "v"));
        input.blur();
        assert_eq!(key_downs(&input.key_up(key("v"))), []);
    }

    #[test]
    fn keys_the_ime_takes_produce_nothing() {
        let mut input = WebTextInput::new(false);
        for ime_key in [
            DomKey {
                composing: true,
                ..key("Enter")
            },
            // The committing Enter after compositionend, as reported for WebKit.
            DomKey {
                key_code: 229,
                ..key("Enter")
            },
            key("Process"),
        ] {
            let outcome = input.key_down(ime_key);
            assert_eq!(outcome, KeyOutcome::default(), "{ime_key:?}");
        }
    }

    #[test]
    fn a_composition_is_shown_then_committed_once() {
        let input = WebTextInput::new(false);
        assert!(matches!(
            &input.composition_update("にほん")[..],
            [Event::Composition { text, cursor: Some((9, 9)) }] if text == "にほん"
        ));
        // The input events around a composition do not commit the text again
        // (insertCompositionText, and insertFromComposition from Input Events Level 2).
        assert!(
            input
                .input("insertCompositionText", Some("日本"), true)
                .is_empty()
        );
        assert!(
            input
                .input("insertFromComposition", Some("日本"), false)
                .is_empty()
        );
        assert!(input.input("insertText", Some("日本"), true).is_empty());
        assert!(matches!(
            &input.composition_end("日本")[..],
            [Event::Composition { text, cursor: None }, Event::Text(t)]
                if text.is_empty() && t == "日本"
        ));
    }

    #[test]
    fn a_cancelled_composition_commits_nothing() {
        let input = WebTextInput::new(false);
        assert!(matches!(
            &input.composition_end("")[..],
            [Event::Composition { text, cursor: None }] if text.is_empty()
        ));
    }
}
