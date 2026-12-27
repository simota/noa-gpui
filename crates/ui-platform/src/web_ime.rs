//! The hidden text area that takes keyboard and IME input on the Web while a text
//! widget has focus (winit's Web backend reports no IME events). It sits at the caret,
//! so the IME's candidate window opens there; its events become [`Event`]s through
//! [`WebTextInput`] and are queued for the event loop, which a nudge of the
//! [`Waker`] wakes.
//!
//! It also carries the OS clipboard in and out ([`WebClipboard`]). The clipboard
//! shortcuts are left to the browser so that it fires `copy`, `cut` and `paste` on the
//! text area: while a text widget has focus the text area has it too, and when the
//! canvas has focus the shortcut is taken before winit (which prevents every key's
//! default action) and focus moves to the text area for that one clipboard event.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use noa_gpui_core::Event;
use noa_gpui_core::clipboard::Clipboard;
use noa_gpui_scene::Rect;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{
    ClipboardEvent, CompositionEvent, EventTarget, FocusOptions, HtmlCanvasElement,
    HtmlTextAreaElement, InputEvent, KeyboardEvent,
};

use crate::wake::Waker;
use crate::web_text::{ClipboardKey, ClipboardText, DomKey, DomModifiers, WebTextInput};

type Listener = Closure<dyn FnMut(web_sys::Event)>;
/// Turns one DOM event of the text area into input events.
type Handler = Box<dyn Fn(&web_sys::Event, &mut WebTextInput) -> Vec<Event>>;

pub(crate) struct WebIme {
    textarea: HtmlTextAreaElement,
    canvas: HtmlCanvasElement,
    queue: Rc<RefCell<Vec<Event>>>,
    clipboard: Rc<RefCell<ClipboardText>>,
    /// The text area has focus only for a clipboard shortcut pressed on the canvas,
    /// until its clipboard event (or the key's release) gives focus back.
    borrowed: Rc<Cell<bool>>,
    /// The caret area the text area was last placed at; `None` while no text widget
    /// has focus.
    area: Option<Rect>,
    /// Where the canvas was then.
    placed_at: (f64, f64),
    /// The page moved the canvas since the last [`WebIme::take_canvas_moved`].
    canvas_moved: Rc<Cell<bool>>,
    /// Removed from their targets when this is dropped.
    listeners: Vec<(EventTarget, &'static str, bool, Listener)>,
}

impl WebIme {
    /// `None` when the page has no document to put the text area in.
    pub fn new(canvas: &HtmlCanvasElement, waker: &Waker) -> Option<Self> {
        let document = web_sys::window()?.document()?;
        let textarea: HtmlTextAreaElement =
            document.create_element("textarea").ok()?.dyn_into().ok()?;
        for (name, value) in [
            ("autocomplete", "off"),
            ("autocorrect", "off"),
            ("autocapitalize", "off"),
            ("spellcheck", "false"),
            ("tabindex", "-1"),
        ] {
            let _ = textarea.set_attribute(name, value);
        }
        let style = textarea.style();
        for (name, value) in [
            ("position", "fixed"),
            ("left", "0"),
            ("top", "0"),
            ("width", "1px"),
            ("height", "1px"),
            ("padding", "0"),
            ("border", "0"),
            ("margin", "0"),
            ("outline", "none"),
            ("resize", "none"),
            ("overflow", "hidden"),
            ("opacity", "0"),
            ("pointer-events", "none"),
            ("caret-color", "transparent"),
        ] {
            let _ = style.set_property(name, value);
        }
        document.body()?.append_child(&textarea).ok()?;

        let state = Rc::new(RefCell::new(WebTextInput::new(crate::command_is_meta())));
        let queue = Rc::new(RefCell::new(Vec::new()));
        let clipboard = Rc::new(RefCell::new(ClipboardText::default()));
        let borrowed = Rc::new(Cell::new(false));
        let focus_canvas_after_handler = Rc::new(Cell::new(false));
        let listen = |handle: Handler| {
            let (state, queue, waker) = (state.clone(), queue.clone(), waker.clone());
            let (focus_canvas_after_handler, canvas) =
                (focus_canvas_after_handler.clone(), canvas.clone());
            Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
                let events = handle(&event, &mut state.borrow_mut());
                if !events.is_empty() {
                    queue.borrow_mut().extend(events);
                    waker.nudge();
                }
                if focus_canvas_after_handler.take() {
                    let _ = canvas.focus();
                }
            })
        };
        let field = textarea.clone();
        // The text area only passes text through: it is emptied once the text is taken.
        let clear = move || field.set_value("");
        let clear_after_input = clear.clone();
        let listeners: Vec<(&'static str, Listener)> = vec![
            ("keydown", listen(Box::new(key_down(clipboard.clone())))),
            (
                "keyup",
                listen(Box::new({
                    let (borrowed, focus_canvas_after_handler) =
                        (borrowed.clone(), focus_canvas_after_handler.clone());
                    move |event, input| {
                        let Some(event) = event.dyn_ref::<KeyboardEvent>() else {
                            return vec![];
                        };
                        // No clipboard event came for a borrowed shortcut.
                        focus_canvas_after_handler.set(borrowed.take());
                        input.key_up(dom_key(event, &event.key()))
                    }
                })),
            ),
            (
                "copy",
                listen(Box::new(copied(
                    clipboard.clone(),
                    borrowed.clone(),
                    focus_canvas_after_handler.clone(),
                ))),
            ),
            (
                "cut",
                listen(Box::new(copied(
                    clipboard.clone(),
                    borrowed.clone(),
                    focus_canvas_after_handler.clone(),
                ))),
            ),
            (
                "paste",
                listen(Box::new({
                    let (clipboard, borrowed, focus_canvas_after_handler) = (
                        clipboard.clone(),
                        borrowed.clone(),
                        focus_canvas_after_handler.clone(),
                    );
                    move |event, input| {
                        let Some(event) = event.dyn_ref::<ClipboardEvent>() else {
                            return vec![];
                        };
                        // The text goes to the app, not into the text area.
                        event.prevent_default();
                        let text = event
                            .clipboard_data()
                            .and_then(|data| data.get_data("text/plain").ok())
                            .unwrap_or_default();
                        clipboard.borrow_mut().pasted(&text);
                        focus_canvas_after_handler.set(borrowed.take());
                        input.paste()
                    }
                })),
            ),
            ("blur", listen(Box::new(|_, input| input.blur()))),
            (
                "input",
                listen(Box::new(move |event, input| {
                    let Some(event) = event.dyn_ref::<InputEvent>() else {
                        return vec![];
                    };
                    if !event.is_composing() {
                        clear_after_input();
                    }
                    input.input(
                        &event.input_type(),
                        event.data().as_deref(),
                        event.is_composing(),
                    )
                })),
            ),
            (
                "compositionupdate",
                listen(Box::new(|event, input| {
                    let data = event
                        .dyn_ref::<CompositionEvent>()
                        .and_then(CompositionEvent::data)
                        .unwrap_or_default();
                    input.composition_update(&data)
                })),
            ),
            (
                "compositionend",
                listen(Box::new(move |event, input| {
                    let data = event
                        .dyn_ref::<CompositionEvent>()
                        .and_then(CompositionEvent::data)
                        .unwrap_or_default();
                    clear();
                    input.composition_end(&data)
                })),
            ),
        ];
        let mut listeners: Vec<(EventTarget, &'static str, bool, Listener)> = listeners
            .into_iter()
            .map(|(name, listener)| (textarea.clone().into(), name, false, listener))
            .collect();
        // A clipboard shortcut on the canvas: taken in the capture phase, before
        // winit's listener on the canvas prevents its default action, and handled by
        // the text area, which gets focus for the clipboard event that follows.
        let window = web_sys::window()?;
        listeners.push((
            window.clone().into(),
            "keydown",
            true,
            listen(Box::new({
                let (canvas, field, borrowed) =
                    (canvas.clone(), textarea.clone(), borrowed.clone());
                let key_down = key_down(clipboard.clone());
                move |event, input| {
                    let Some(key) = event.dyn_ref::<KeyboardEvent>() else {
                        return vec![];
                    };
                    let on_canvas = event
                        .target()
                        .and_then(|t| t.dyn_into::<HtmlCanvasElement>().ok())
                        .is_some_and(|target| target == canvas);
                    if !on_canvas || input.clipboard_key(&dom_key(key, &key.key())).is_none() {
                        return vec![];
                    }
                    event.stop_immediate_propagation();
                    field.set_value("");
                    let options = FocusOptions::new();
                    options.set_prevent_scroll(true);
                    let _ = field.focus_with_options(&options);
                    borrowed.set(true);
                    key_down(event, input)
                }
            })),
        ));
        let origin = Rc::new(Cell::new(origin(canvas)));
        let canvas_moved = Rc::new(Cell::new(false));
        // In the capture phase: scrolling an element does not bubble.
        for name in ["scroll", "resize"] {
            let (canvas, waker) = (canvas.clone(), waker.clone());
            let (origin, canvas_moved) = (origin.clone(), canvas_moved.clone());
            let follow = move |_: &web_sys::Event, _: &mut WebTextInput| {
                let now = self::origin(&canvas);
                if origin.replace(now) != now {
                    canvas_moved.set(true);
                    waker.nudge();
                }
                vec![]
            };
            listeners.push((window.clone().into(), name, true, listen(Box::new(follow))));
        }
        for (target, name, capture, listener) in &listeners {
            let _ = target.add_event_listener_with_callback_and_bool(
                name,
                listener.as_ref().unchecked_ref(),
                *capture,
            );
        }
        Some(Self {
            textarea,
            canvas: canvas.clone(),
            queue,
            clipboard,
            borrowed,
            area: None,
            placed_at: origin.get(),
            canvas_moved,
            listeners,
        })
    }

    /// The app's clipboard: what the clipboard events bring and take.
    pub fn clipboard(&self) -> WebClipboard {
        WebClipboard::new(self.clipboard.clone())
    }

    /// The events the text area produced since the last call.
    pub fn take_events(&self) -> Vec<Event> {
        std::mem::take(&mut self.queue.borrow_mut())
    }

    /// Whether the page moved the canvas since the last call.
    pub fn take_canvas_moved(&self) -> bool {
        self.canvas_moved.take()
    }

    /// Keep the text area focused at the caret while a text widget has focus (`area`,
    /// in logical pixels of the canvas), and give focus back to the canvas when none
    /// has. A click on the canvas focuses the canvas, so this runs after input too.
    /// Name the text area after the text widget it stands in for (`None`: no name), so
    /// assistive technology announces that widget while the text area has focus.
    pub fn set_label(&self, label: Option<&str>) {
        let current = self.textarea.get_attribute("aria-label");
        if current.as_deref() == label {
            return;
        }
        let _ = match label {
            Some(label) => self.textarea.set_attribute("aria-label", label),
            None => self.textarea.remove_attribute("aria-label"),
        };
    }

    pub fn sync(&mut self, area: Option<Rect>) {
        match area {
            Some(rect) => {
                let (left, top) = origin(&self.canvas);
                if self.area != Some(rect) || self.placed_at != (left, top) {
                    self.placed_at = (left, top);
                    let style = self.textarea.style();
                    let px = |v: f64| format!("{v}px");
                    let _ = style.set_property("left", &px(left + f64::from(rect.x)));
                    let _ = style.set_property("top", &px(top + f64::from(rect.y)));
                    let _ = style.set_property("height", &px(f64::from(rect.height)));
                    let _ = style.set_property("font-size", &px(f64::from(rect.height)));
                }
                if !self.focused() {
                    let options = FocusOptions::new();
                    options.set_prevent_scroll(true);
                    let _ = self.textarea.focus_with_options(&options);
                }
            }
            // A clipboard shortcut from the canvas keeps the text area until its event.
            None if self.borrowed.get() => {}
            None if self.area.is_some() => {
                if self.focused() {
                    let _ = self.canvas.focus();
                }
                self.textarea.set_value("");
            }
            None => {}
        }
        self.area = area;
    }

    fn focused(&self) -> bool {
        self.textarea
            .owner_document()
            .and_then(|d| d.active_element())
            .is_some_and(|e| e == **self.textarea)
    }
}

impl Drop for WebIme {
    fn drop(&mut self) {
        for (target, name, capture, listener) in &self.listeners {
            let _ = target.remove_event_listener_with_callback_and_bool(
                name,
                listener.as_ref().unchecked_ref(),
                *capture,
            );
        }
        self.textarea.remove();
    }
}

/// The canvas's top-left corner in the browser's viewport.
fn origin(canvas: &HtmlCanvasElement) -> (f64, f64) {
    let rect = canvas.get_bounding_client_rect();
    (rect.left(), rect.top())
}

fn dom_key<'a>(event: &KeyboardEvent, key: &'a str) -> DomKey<'a> {
    DomKey {
        key,
        key_code: event.key_code(),
        composing: event.is_composing(),
        modifiers: DomModifiers {
            shift: event.shift_key(),
            ctrl: event.ctrl_key(),
            alt: event.alt_key(),
            meta: event.meta_key(),
            alt_graph: event.get_modifier_state("AltGraph"),
        },
    }
}

/// A `keydown` on the text area (or a clipboard shortcut taken from the canvas).
fn key_down(
    clipboard: Rc<RefCell<ClipboardText>>,
) -> impl Fn(&web_sys::Event, &mut WebTextInput) -> Vec<Event> {
    move |event, input| {
        let Some(event) = event.dyn_ref::<KeyboardEvent>() else {
            return vec![];
        };
        let name = event.key();
        let key = dom_key(event, &name);
        // The text area holds no selection to copy: its default copy copies nothing
        // where the event does not reach this listener.
        if matches!(
            input.clipboard_key(&key),
            Some(ClipboardKey::Copy | ClipboardKey::Cut)
        ) {
            clipboard.borrow_mut().clipboard_key_down();
        }
        let outcome = input.key_down(key);
        if outcome.prevent_default {
            event.prevent_default();
        }
        outcome.events
    }
}

/// A `copy` or `cut` event: it carries what the app copied for the key (the app
/// handled the key first, in the same task), and never the text area's own text.
fn copied(
    clipboard: Rc<RefCell<ClipboardText>>,
    borrowed: Rc<Cell<bool>>,
    focus_canvas_after_handler: Rc<Cell<bool>>,
) -> impl Fn(&web_sys::Event, &mut WebTextInput) -> Vec<Event> {
    move |event, _| {
        let Some(event) = event.dyn_ref::<ClipboardEvent>() else {
            return vec![];
        };
        event.prevent_default();
        if let Some(text) = clipboard.borrow_mut().take_copied()
            && let Some(data) = event.clipboard_data()
        {
            let _ = data.set_data("text/plain", &text);
        }
        if let Some(field) = event
            .target()
            .and_then(|t| t.dyn_into::<HtmlTextAreaElement>().ok())
        {
            field.set_value("");
        }
        focus_canvas_after_handler.set(borrowed.take());
        vec![]
    }
}

/// The app's clipboard on the Web. Reads give the text of the last paste or what the
/// app copied since; a browser gives a page the OS clipboard only in a `paste` event,
/// so a read outside a paste shortcut (a Paste menu item) sees that text, not the
/// clipboard's. Writes go out in the `copy` or `cut` event of the key being handled,
/// and also through `navigator.clipboard` where the page may use it (a secure
/// context), for copies no key made (a Copy menu item or button).
pub(crate) struct WebClipboard {
    text: Rc<RefCell<ClipboardText>>,
    /// Logs a write `navigator.clipboard` refused; one closure serves every write.
    refused: Closure<dyn FnMut(wasm_bindgen::JsValue)>,
}

impl WebClipboard {
    fn new(text: Rc<RefCell<ClipboardText>>) -> Self {
        Self {
            text,
            refused: Closure::new(|error: wasm_bindgen::JsValue| {
                log::warn!("could not write the clipboard: {error:?}");
            }),
        }
    }
}

impl Clipboard for WebClipboard {
    fn read_text(&mut self) -> Option<String> {
        self.text.borrow().read()
    }

    fn write_text(&mut self, text: &str) {
        self.text.borrow_mut().write(text);
        let Some(window) = web_sys::window() else {
            return;
        };
        let clipboard = window.navigator().clipboard();
        // `navigator.clipboard` is undefined outside a secure context.
        if clipboard.is_undefined() {
            return;
        }
        let _ = clipboard.write_text(text).catch(&self.refused);
    }
}
