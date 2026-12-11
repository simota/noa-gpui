# Spec: a scriptable, agent-operable WebView

This is the contract and the split of the work for extending the `WebView` widget so that an app can script the page it shows and an agent can operate it. It is written against commit `c631c72ebbb23bc605476a634527f121113a5097`. Nothing in it is implemented yet; the source is written in the three units of section 4, where tests check it. The limits D1 to D12 are decisions of the requester.

## 1. Scope and limits

- **In scope:** script evaluation whose result is tied to its request by an id; messages from the page and to the page; initialization scripts; the wry backend and the `<iframe>` backend; typed page actions for an agent (snapshot, click, fill, read text, scroll, wait, navigate); a line encoding of those actions with a stdin driver example; the catalog's `Web view` section and `docs/feature-map.md`.
- **Out of scope:** an MCP server, a socket, a command that evaluates script from stdin, a navigation inside one document (D7), scripting a frame that shows a URL on the Web, a `Navigate` on the Web (D2), a service worker, any file under `apps/web/`, a change to wry, a new dependency, a newly enabled feature of a dependency, frames inside the page and shadow roots, screenshots, cookies, network interception.

| # | Limit | What an app sees |
|---|---|---|
| D1 | Scripting is opt-in per view, through the builder method `WebView::scriptable()`. A view that is not scriptable is built exactly as today: no IPC handler, no bootstrap, no initialization script. | Every `evaluate` and `post_message` is answered `Evaluated { result: Err(WebViewError::NotScriptable) }` and every `act` `Acted { result: Err(PageError::NotScriptable) }`, a `Navigate` with a text that is no accepted URL (D6) included, on the frame after the call. A `Navigate` loads nothing. A script given to `init_script` is kept and runs in no page. |
| D2 | On the Web only HTML content (`WebView::html`, a `srcdoc` frame) is scriptable, and a view counts as showing a URL or HTML by `content()`, what the app last asked it to show. No service worker, no file under `apps/web/`. Precondition: the host page's Content-Security-Policy allows inline scripts. | A frame whose widget's `content()` is a URL answers with `NotScriptable` every evaluation, message to the page and page action that waits when the platform tells the widget (`script_only_html`, section 2) or is asked of it after that, without waiting for its page to load. On the Web no `Navigate` is carried out: the widget refuses each with `NotScriptable` (D11), on HTML content too and whatever its text is, and `content()`, the frame and the waiting requests stay as they were; an app changes the page with `load_url`. One asked before the platform met the widget is held until it does (section 2) and, when nothing ended it before, refused then. A frame that left its HTML content on its own (the user followed a link) has no bootstrap: requests to it other than a `Navigate` end in `Timeout`. The catalog's page is a URL, so on the Web both of its readouts show that error. Where the precondition does not hold, nothing of this spec runs in the frame and no evaluation is answered `Ok`. |
| D3 | A page message carries the URL the backend reports for it. | On wry `Message { url, .. }` holds the URL wry made an `http::Request` of, which has no fragment (a page at `…/page#section` posts with `…/page`): on macOS the URL of the frame that posted (`about:blank` for HTML content); on Linux the top page's URL, also for a message a subframe posted; on Windows the `Source` of WebView2's message event. On the Web it holds the frame's `location.href` (`about:srcdoc`). The URL does not narrow down which frame posted. wry drops a message whose URL makes no `http::Request`; evaluations in such a page end in `Timeout`. |
| D4 | wry 0.57.3 on macOS ends the process when a page hands its raw IPC handler (`window.ipc.postMessage`) a string that has no UTF-8 form, such as a lone surrogate. wry is not changed. The handler exists only in scriptable views, and what `window.noa.postMessage` and the page script post is the output of `JSON.stringify`, which never holds such a string. | The app's process ends when a page in a scriptable view does that. The doc comment of `WebView::scriptable` says: make scriptable only views that show pages the app trusts. |
| D5 | Initialization scripts run before the page's own scripts on wry and in HTML content on the Web. | On every page load of a scriptable wry view and of scriptable HTML content on the Web the scripts have run, in the order of the `init_script` calls, when the page's first script runs. In every other view none runs. |
| D6 | `WebView::new` and `WebView::load_url` keep today's signatures and, on the Web, today's behaviour: the text becomes the frame's `src` unchanged, so `/help` stays valid. The pure function `loadable_url` decides whether a text can be handed to wry without a panic; the wry backend calls it before `with_url` and before `load_url`, on every OS. `Navigate` and `navigate` take only an *accepted URL*: a text that starts with `http://` or `https://` (ASCII letters in any case) and that `loadable_url` accepts. | A text the wry backend refuses loads nothing, and the app receives `WebViewEvent::LoadRefused(text)`; `/help` is such a text. A `Navigate` with a text that is no accepted URL is `Err(PageError::InvalidUrl)`, or `NotScriptable` where D11 puts that first, and a `navigate` line with one is `CommandError::InvalidArgument`, all before any native call. An accepted URL the web view then fails to load (`https://`, `https://example.test:65536/`) ends the action in `PageError::Timeout`; it is no command error. |
| D7 | No navigation inside one document. A `Navigate` to a URL that equals the reported URL (section 2) up to the fragment, a fragment added, changed, emptied or removed, is refused at once (a held one, section 2, when the platform meets the widget), with `PageError::SameDocument` or with the refusal D11 puts before it, and nothing reaches the backend. There is no `hashchange` listener and no message of the page about a change of fragment. `WebView::load_url` with such a URL is handed to the backend as today, starts no wait for a loaded page and ends none. | Asked for `…/page#x`, `…/page#` or `…/page` while the reported URL is `…/page` or `…/page#old`, the agent gets `Err(PageError::SameDocument)`, or `NotScriptable` where D11 puts that first, on the frame D11 names, and the page, `content()` and the waiting requests stay as they were; an agent changes a fragment with `Click` on a link. After such a `load_url`, with no load waited for, scripts keep going to the document that is showing. The two texts are compared as they are, and the reported URL can be stale (the page changed its own URL, or the text names the page in another spelling): when a load then brings no new document, the requests waiting for it end in `Timeout`. On macOS a page in HTML content (`about:blank` base) that changes its own fragment has its later messages refused by wry's IPC: every later request to that view ends in `Timeout`. |
| D8 | An element that is disabled in effect (what `:disabled` matches: its own attribute or a disabled `fieldset` ancestor) is not operable. `Fill` refuses a value the element cannot hold before it assigns anything to the element. | Such an element is in no snapshot and answers `Fill` and `Click` with `PageError::Disabled`. A refused value (`abc` for a number `input`, an option a `select` does not have) is answered `PageError::NotFillable`, and the element keeps its value, its selection and its state. |
| D9 | In HTML content on the Web the document's doctype and the attributes of its `html` and `head` elements stay as the app wrote them when the HTML has a plain start (section 2: after optional white space `<!doctype html>`, an `<html` start tag and a `<head` start tag, with nothing but white space between them) or holds none of the three. | For such HTML the `srcdoc` is the app's HTML with the start stub (a `script` element) right behind the `<head …>` tag of its plain start, or at its very start when it holds none of the three, and the initialization scripts run when the stub runs, before the page's first script. For any other HTML (character references, comments or stray tags before `<head`) the stub stands at the very start: the initialization scripts still run before the page's first script, and the doctype and those attributes can be lost. |
| D10 | The stdin driver gives a line that is empty or holds only white space no result line and counts it as no failure. | Every other line gets exactly one result line, also when it does not parse, and the lines after it are still carried out. |
| D11 | One request gets one refusal, tried in this order: `NotScriptable` (D1, D2), then `InvalidUrl` (D6), then `SameDocument` (D7). A request refused this way changes nothing else: it sets no `content()`, queues no request for the backend, interrupts no waiting request, hands no script to the backend and starts no wait. A scriptable widget cannot tell which refusal comes first before the platform met it, so a `Navigate` asked before that is held (section 2) and refused or started when the platform meets the widget. | A `Navigate` with `http://[` is `NotScriptable` in a view that is not scriptable and in a widget told `script_only_html`, and `InvalidUrl` in any other; one with `about:blank#y` on a page reported as `about:blank` is `InvalidUrl`, not `SameDocument`. A refusal comes out on the frame after the call, and that of a held `Navigate` on the frame after the platform met the widget: on the Web a `Navigate` asked of a new `WebView::new("https://example.com/a").scriptable()` before its first `sync`, with `http://[` or with `https://example.com/b`, is `NotScriptable` once and never `InvalidUrl`. After an `InvalidUrl` or a `SameDocument`, an earlier `Navigate` that still waits goes on waiting for its page. |
| D12 | One answer per id, by kind: an id from `evaluate` or `post_message` is answered only by `Evaluated`, an id from `act` only by `Acted`. | Whatever ends a request (the page's reply, a reported error, `Interrupted`, `Timeout`, a refusal of D11), the app receives one event for its id, of that one type, and never a second: a page action never comes out as `Evaluated`. |

Facts about this checkout and about wry 0.57.3 (`Cargo.lock:5348-5349`; the `src/…` paths are inside `wry-0.57.3/`):

| Fact | Where |
|---|---|
| `WebViewContent`; `WebViewRequest` (`LoadUrl`, `LoadHtml`, `Reload`, `Back`, `Forward`); `WebViewEvent` (`Navigated`, `Loaded`, `TitleChanged`) | `crates/ui-core/src/widgets/webview.rs:18`, `:27-33`, `:38-44` |
| `WebView::new` and `load_url` keep the text; `take_requests`; `report` queues the event and asks for a timer due now; `Event::Timer` emits the queue; `url()` gives the URL of the last `Navigated` or `Loaded` handed to `report`, and `load_url` and `load_html` make it forget that URL | same file `:72-74`, `:105-113`, `:125-130`, `:132-137`, `:167-169`, `:174-189`, `:239-245` |
| The module and its re-exports | `crates/ui-core/src/widgets/mod.rs:72`, `:181` |
| 6 tests; one drives `report`, `UiTree::set_now`, `animate` and `take_messages` | `crates/ui-core/tests/webview.rs:224-271` |
| The `Web view` section and its three guide entries, `WebViewEvent` in the third; `WEB_HOME`; the match on the event, without a wildcard; the card's `WebView::new(WEB_HOME)`; the test module | `apps/demo/src/catalog/text.rs:132-152`, `:684`, `:698-703`, `:745`, `:757` |
| `result_label`, `set_result`; assertions on the word `WebViewEvent` and on three guide entries | `apps/demo/src/catalog/kit.rs:107`, `:118`, `apps/demo/src/catalog/mod.rs:3231`, `:3458`, `:3463` |
| `Reports` (an `Rc`, not `Send`); `Backend` (`create`, `place`, `request`, `poll`); `deliver_reports`; `sync`, which takes every widget's requests and carries them out only where a view exists; `to_pixels` and its `cfg`; the fake backend's `Call`; 8 tests | `crates/ui-platform/src/webview.rs:87-105`, `:108-138`, `:176-181`, `:187-230`, `:248-253`, `:278-285` |
| The wry backend, the only Rust file that uses the `wry` crate and one without a test today, reports `Started` as `Navigated` and `Finished` as `Loaded`, calls `with_url` and `load_url`, and matches `WebViewRequest` without a wildcard | `crates/ui-platform/src/webview_native.rs:66-74`, `:79`, `:107-113` |
| The `<iframe>` backend: `SRCDOC_URL`, its `load` listener, `set_src(url)`, `set_srcdoc(html)`, its match on `WebViewRequest` | `crates/ui-platform/src/webview_web.rs:23`, `:101-119`, `:147`, `:151`, `:217-246` |
| `webview_native` is compiled with `native` on macOS and Windows and with `webview-linux` on Linux, `webview_web` on wasm | `crates/ui-platform/src/lib.rs:46-53` |
| `native` turns on `objc2`, used with `msg_send!`; the `web-sys` features; the examples `hello` and `snapshot` with `required-features = ["native"]` | `crates/ui-platform/Cargo.toml:11-20`, `:92-126`, `:128-134`, `crates/ui-platform/src/ime_macos.rs:21`, `:318` |
| `Screen::handle`, `woken`, `wants_close`; `Setup::waker`; `App::run`; `Waker::wake` | `crates/ui-platform/src/screen.rs:104`, `:196`, `:218`, `crates/ui-platform/src/app.rs:120`, `:505`, `crates/ui-platform/src/wake.rs:33` |
| No `#[allow(`, `#[expect(` or `#[ignore`; the feature map names existing paths and every file under `tests/`; relative links in `docs/**/*.md` resolve | `crates/ui-core/tests/conventions.rs:80`, `:91`, `:311`, `:358`, `:488` |
| The `Web view` row of the feature map | `docs/feature-map.md:41` |
| `verify.sh` runs fmt, then clippy and the tests with `demo/native`, which turns on `noa-gpui-platform/native`, and no step runs the `main` of an example; `--full` adds two wasm clippy runs, three benches and the commit check; commit subjects | `scripts/verify.sh:29-31`, `:46-54`, `apps/demo/Cargo.toml:11`, `scripts/check-commits.sh:15` |
| `with_initialization_script` (documented to run before `window.onload`; Windows adds subframes); `with_ipc_handler<F: Fn(Request<String>) + 'static>`; `with_url`; `evaluate_script(&self, &str) -> Result<()>`; `load_url(&self, &str) -> Result<()>` | `src/lib.rs:989-1011`, `:1177-1183`, `:1238`, `:2103`, `:2216` |
| macOS and Linux keep a script evaluated before the view's first commit and run it in the first document that commits | `src/wkwebview/mod.rs:782-785`, `src/wkwebview/navigation.rs:28-49`, `src/webkitgtk/mod.rs:361-367`, `:796-797` |
| macOS: `window.ipc` is defined only when a handler was given, the initialization scripts follow it, each is a user script at document start | `src/wkwebview/mod.rs:692-703`, `:849-861` |
| macOS unwraps `NSURL::URLWithString`, reached from `load_url` and from the build of a view given a URL; a view built with neither URL nor HTML navigates nowhere (macOS, Linux, Windows) | `src/wkwebview/mod.rs:711-715`, `:864-866`, `:917`, `src/webkitgtk/mod.rs:385-387`, `src/webview2/mod.rs:619-634` |
| The URL of an IPC request: macOS the posting frame's, Linux the view's, Windows the event's `Source`; the handler is called only when `Request::builder().uri(..)` takes that URL, and `http::Uri` cuts a fragment off; macOS hands `UTF8String` to `CStr::from_ptr` unchecked | `src/wkwebview/class/wry_web_view_delegate.rs:47-60`, `src/webkitgtk/mod.rs:745-747`, `src/webview2/mod.rs:1003-1019`, `http-1.5.0/src/uri/path.rs:21-30` (`Cargo.lock:1887-1888`) |
| macOS sends `Started` when a navigation commits and `Finished` when it finishes | `src/wkwebview/navigation.rs:17-25`, `:53-59` |

## 2. Public API

All of it is added by unit 1 and re-exported from `noa_gpui_core::widgets`. `WebView::new`, `load_url` and every other item of today keep their signatures.

```rust
// crates/ui-core/src/widgets/webview.rs
pub struct ScriptId(pub u64); // Debug, Clone, Copy, PartialEq, Eq, Hash
pub enum WebViewError { Script(String), NotScriptable, Interrupted, Timeout } // Debug, Clone, PartialEq, Eq
pub struct WebViewScript { pub id: ScriptId, pub script: String } // Debug, Clone, PartialEq, Eq
impl WebViewScript { pub fn page_script(&self) -> String; }
pub enum WebViewEvent { // these four are added to Navigated(String), Loaded(String), TitleChanged(String)
    Evaluated { id: ScriptId, result: Result<String, WebViewError> }, Message { url: String, text: String },
    Acted { id: ScriptId, result: Result<PageOutcome, PageError> }, LoadRefused(String),
}
pub fn loadable_url(text: &str) -> bool;
impl WebView {
    /// The doc comment holds: make scriptable only views that show pages the app trusts.
    pub fn scriptable(self) -> Self;
    pub fn is_scriptable(&self) -> bool;
    pub fn init_script(self, script: impl Into<String>) -> Self;
    pub fn init_scripts(&self) -> &[String];
    pub fn script_timeout(self, seconds: f64) -> Self;
    pub fn evaluate(&mut self, cx: &mut UpdateCx, script: impl Into<String>) -> ScriptId;
    pub fn post_message(&mut self, cx: &mut UpdateCx, text: impl Into<String>) -> ScriptId;
    pub fn act(&mut self, cx: &mut UpdateCx, action: PageAction) -> ScriptId;
    pub fn scripts(&self) -> &[WebViewScript];
    pub fn take_scripts(&mut self) -> Vec<WebViewScript>;
    pub fn leaving_script(&self, request: &WebViewRequest) -> Option<String>;
    pub fn posted(&mut self, cx: &mut UpdateCx, url: &str, text: &str);
    pub fn script_only_html(&mut self, cx: &mut UpdateCx);
}
// crates/ui-core/src/widgets/webview_agent.rs; every type: Debug, Clone, PartialEq, Eq
pub enum PageTarget { Ref(u32), Css(String) }
pub enum PageAction { Snapshot, Click(PageTarget), Fill { target: PageTarget, text: String }, ReadText(PageTarget), ScrollIntoView(PageTarget), ScrollBy { dx: i32, dy: i32 }, WaitFor { selector: String, timeout_ms: u32 }, Navigate(String) }
pub struct PageElement { pub reference: u32, pub tag: String, pub role: String, pub name: String, pub value: String }
pub enum PageOutcome { Snapshot(Vec<PageElement>), Clicked, Filled, Text(String), Scrolled { x: i32, y: i32 }, Found, Navigated(String) }
pub enum PageError { ElementNotFound, Disabled, NotFillable, InvalidUrl, SameDocument, Timeout, NotScriptable, Interrupted, Script(String) }
pub enum CommandError { Empty, UnknownCommand(String), MissingArgument(&'static str), InvalidArgument(String), TooManyArguments, UnclosedString }
impl std::fmt::Display for CommandError;
pub fn parse_command(line: &str) -> Result<PageAction, CommandError>;
pub fn format_result(result: &Result<PageOutcome, PageError>) -> String;
pub fn format_command_error(error: &CommandError) -> String;
```

- **A script** is the body of an async function: `return` gives the result and a promise is awaited. `Ok` holds the result as `JSON.stringify` writes it, and `null` when it writes nothing. `page_script()` is the text a backend evaluates, unchanged, in the page's main document. `scripts()` gives every script not yet taken. The platform hands a view's reports to `report` and what its page posts to `posted`. It calls `script_only_html` on a widget whose backend scripts only HTML content (D2): at that call and from then on the widget refuses every `Navigate` with `NotScriptable`, the held ones included, and changes nothing for it (D11), and while `content()` is a URL it answers every evaluation, message and action that waits or is asked of it so, hands no script over and has no leaving script.
- **Loads.** *The reported URL* is the text of the last `Navigated` or `Loaded` handed to `report`; unlike `url()` it is kept across `load_url` and `load_html`, and a widget handed neither has none. Two texts are *equal up to the fragment* when they are the same after each is cut at its first `#`. `load_html`, `reload`, a `load_url` whose text is not equal to the reported URL up to the fragment and an `act` of `Navigate` that is not refused (D11) each start a load: the widget waits for its page (B5) and interrupts what was asked before (B6). Such a `Navigate` sets `content()` and queues `LoadUrl` as `load_url` does, the text unchanged, and queues one script that reports the page's URL. The platform *meets* a widget in the first `sync` that sees it: there it calls `script_only_html` where B53 says so and then `take_requests`. A `Navigate` asked of a scriptable widget before its first `take_requests` is *held*: it waits undecided and changes nothing, and a load asked after it or its deadline ends it as any waiting request (B6, B12); `script_only_html` refuses it, and otherwise the widget, at the start of that first `take_requests`, refuses it or starts its load, the held ones in id order, so that call returns the `LoadUrl` of one that starts, and its load interrupts what was asked before that `Navigate` and nothing asked after it. `leaving_script(request)` is the text a backend evaluates in the page its view shows right before it carries `request` out.
- **`loadable_url(text)`** is true when all of these hold: (a) every character is an ASCII letter, an ASCII digit or one of ``-._~!$&'()*+,;=:@/?#[]%``; (b) the text starts with a scheme: a letter, then letters, digits, `+`, `-` or `.`, then `:`; (c) two hexadecimal digits follow every `%`; (d) it holds at most one `#`; (e) when `//` follows the scheme's `:`, the authority is the text from there to the next `/`, `?`, `#` or the end, and its part behind the last `@` is either `[`, a text `std::net::Ipv6Addr` parses and `]`, or a text without `[`, `]` and `:`, with nothing behind either or `:` and then digits only (none included); (f) `[` and `]` stand nowhere else.

Text a page posts, one string per message, which `posted` reads (`<id>` is a decimal `u64`; `<json>` is the rest of the text behind one space, taken as it is; `<string>` is the rest and has to be one JSON string, read with a lone surrogate as U+FFFD):

| Posted text | What the widget does |
|---|---|
| `r <id> ok <json>` | answers the request `ScriptId(<id>)`: an evaluation with `Ok(<json>)` (B9, B16), a page action as B35 and B36 say |
| `r <id> err <string>` | answers it with the `Script` error of its kind, `WebViewError::Script` or `PageError::Script`, holding the string's text (B10) |
| `r <id> gone` | keeps the script for the next page (B11) |
| `m <string>` | emits `Message { url, text }` with the URL handed to `posted` |
| anything else | nothing |

Names a page of a scriptable view sees. Unit 1 writes the scripts that use them; unit 2 writes the two bootstraps that define them.

| Name | Contract |
|---|---|
| `window.__noaPost(text)` | Defined by each bootstrap. The text reaches `WebView::posted` with the URL the backend reports (D3). |
| `window.noa.postMessage(text)` | Defined by each bootstrap, before any initialization script. Posts `m`, a space and the text as `JSON.stringify` writes it. |
| `noa-message` event on `window` | Dispatched by the script of `post_message`, the app's text in `detail`. |
| `window.__noaGone` | Set by every leaving script. A page script that finds it set posts `r <id> gone` and runs nothing of its body. The wry bootstrap clears it when the page comes back from the page cache. |

The script of a page action replies `r <id> ok` with a JSON array of strings: `ok` and then the fields of its row, or one of `missing`, `disabled`, `unfillable`, `timeout` alone. A target is `@<n>`, a reference of the last snapshot (`PageTarget::Ref`, counted from 1, valid until the next snapshot or the next document), or a CSS selector (`PageTarget::Css`).

| Command line | `PageAction` | In the page | `PageOutcome` | Result line |
|---|---|---|---|---|
| `snapshot` | `Snapshot` | lists the operable elements in document order | `Snapshot(Vec<PageElement>)`, five fields per element | `ok snapshot`, then ` @<reference> "<tag>" "<role>" "<name>" "<value>"` per element |
| `click <target>` | `Click(target)` | clicks the element | `Clicked` | `ok` |
| `fill <target> <text>` | `Fill { target, text }` | gives the element the text | `Filled` | `ok` |
| `read <target>` | `ReadText(target)` | reads the value of an `input`, `textarea` or `select` and the text content of any other element | `Text(String)` | `ok text "<text>"` |
| `scroll <target>` | `ScrollIntoView(target)` | scrolls the element into view | `Scrolled { x, y }`, the window's scroll offsets, rounded | `ok scroll <x> <y>` |
| `scroll-by <dx> <dy>` | `ScrollBy { dx, dy }` | scrolls the window by that | `Scrolled { x, y }` | `ok scroll <x> <y>` |
| `wait <selector>`, `wait <selector> <ms>` | `WaitFor { selector, timeout_ms }`, 5000 when left out | waits until an element matches or `timeout_ms` have passed | `Found` | `ok` |
| `navigate <url>` | `Navigate(url)`, the word as it is | the page the load ends in reports its URL | `Navigated(String)` | `ok url "<url>"` |

- **Fill** fills a `textarea`; an `input` whose type is none of `checkbox`, `radio`, `file`, `button`, `submit`, `reset`, `image`, `hidden`; a `select`, with the value of one of its options; and any other content-editable element. It answers, in this order, `ElementNotFound` without the element, `Disabled` for one that `:disabled` matches, `NotFillable` for a read-only one, for an element of no kind above and for a value the element cannot hold. Only then it assigns the value, focuses the element and dispatches bubbling `input` and `change` events.
- **Snapshot** lists the elements matching `a[href]`, `button`, `input`, `select`, `textarea`, `summary`, a `role` of `button`, `link`, `checkbox`, `radio`, `tab` or `menuitem`, or a `contenteditable` that is empty or `true`, without those that `:disabled` matches, an `input` of type `hidden` and elements without a box. `tag` is the tag name in lower case; `role` the `role` attribute, or the `type` of an `input` without one; `name` the first that is not empty of `aria-label`, the text of the element's first label, its own text (not for `input`, `select`, `textarea`), `placeholder`, `title`; `value` the value of an `input` (not of type `password`), `textarea` or `select`. In `name` and `value` runs of white space become one space, the ends are trimmed and at most 80 characters are kept.
- **Lines.** A line ends at U+000A, and a U+000D right before it is no part of the line. Words are parted by runs of white space (`char::is_whitespace`), so a line of white space alone holds no word. A word that starts with `"` runs to the next `"` that is not escaped and reads the escapes `\\`, `\"`, `\'`, `\n`, `\r`, `\t`, `\0` and `\u{…}`; any other word is taken as it is. Numbers are `i32` (`dx`, `dy`) and `u32` (`ms`).
- **`CommandError`** and its `Display` text: `Empty`, a line without a word, `empty line`; `UnknownCommand(word)`, `unknown command: <word>`; `MissingArgument(name)`, the name being `target`, `text`, `dx`, `dy`, `selector` or `url`, `missing argument: <name>`; `InvalidArgument(word)`, a number that does not parse, `@0` or a `navigate` word that is no accepted URL, `invalid argument: <word>`; `TooManyArguments`, `too many arguments`; `UnclosedString`, a quoted word without an end, an unknown escape or text right behind the closing quote, `unclosed string`.
- **Error lines:** `error not-found`, `error disabled`, `error not-fillable`, `error invalid-url`, `error same-document`, `error timeout`, `error not-scriptable`, `error interrupted`, `error script "<message>"` for the `PageError` variants in the order of the signature, and `error command "<Display text>"` from `format_command_error`. Every string in a result line is written as Rust's `Debug` for `str` writes it.
- **The plain start** of an HTML text is, with letters in any case: optional white space (U+0009, U+000A, U+000C, U+000D, U+0020), `<!doctype html>`, optional white space, an `<html` start tag, optional white space and a `<head` start tag. Such a tag is `<` and its name, with white space, `/` or `>` right behind the name, up to the first `>` outside a quoted attribute value, so `<html/>` is one; a value is quoted when `"` or `'` is the first character that is not white space behind the `=` that follows an attribute's name. A text *holds none of the three* when nowhere in it, with letters in any case, stands `<!doctype`, or `<html` or `<head` with white space, `/` or `>` right behind it. Unit 2 puts the start stub right behind the plain start of a text that has one and at the very start of every other text.

## 3. Behaviour rules

Test files: **C** `crates/ui-core/tests/webview.rs`; **G** `#[cfg(test)]` in `apps/demo/src/catalog/text.rs`; **P** `#[cfg(test)]` in `crates/ui-platform/src/webview.rs`, on the fake `Backend`; **N** `#[cfg(test)]` in `crates/ui-platform/src/webview_native.rs`, on macOS; **X** `#[cfg(test)]` in `crates/ui-platform/examples/webview_agent.rs`; **W** `crates/ui-platform/tests/webview_page.rs`, which drives a WKWebView on macOS. Views are scriptable, their widgets were not told `script_only_html`, and `take_requests` was called on them once before the first call a rule names, unless a rule says otherwise.

| # | Rule | Unit | Test |
|---|---|---|---|
| B1 | `evaluate`, `post_message` and `act` of one widget return ids that count up from `ScriptId(1)`. | 1 | C |
| B2 | A view that is not scriptable answers each of the three with `NotScriptable` on the next frame, an `act` of `Navigate` with `http://[` included, keeps `scripts()` and `take_scripts()` empty, gives `None` from `leaving_script` and queues no request for a `Navigate`. | 1 | C |
| B3 | `init_script` keeps its scripts in call order and does not make `is_scriptable()` true. | 1 | C |
| B4 | `take_scripts` gives nothing before a `Navigated` and then a `Loaded` were reported, and after them the waiting scripts, oldest first. | 1 | C |
| B5 | After a load started (section 2), `take_scripts` gives nothing until that load's request was taken and after that a `Navigated` and then a `Loaded` were reported. | 1 | C |
| B6 | Such a load answers every evaluation and page action asked before the call that asked for it (for a held `Navigate` its `act`) and not yet answered with `Interrupted` on the frame after it starts, and a later reply under one of those ids is dropped. | 1 | C |
| B7 | `Navigate(a)` and, while it is not yet answered, `Navigate(b)`, neither refused (D11), give `Err(PageError::Interrupted)` under the first id and, under the second id only, what ends that request: the reply of its page (B34) or, without a reply, `Timeout` (B12). | 1 | C |
| B8 | `page_script()` holds the script's id in decimal and its body unchanged with a line break behind it. | 1 | C |
| B9 | A posted `r <id> ok <json>` under an id from `evaluate` comes out once as `Evaluated` with that id and the JSON text unchanged, and a reply for an unknown or answered id is dropped. | 1 | C |
| B10 | A posted `r <id> err <string>` comes out as `Err(WebViewError::Script(text))` in `Evaluated` under an id from `evaluate` or `post_message` and as `Err(PageError::Script(text))` in `Acted` under an id from `act`. | 1 | C |
| B11 | A posted `r <id> gone` emits nothing, and that script is handed over again, in id order, after the next `Loaded`, its deadline unchanged. | 1 | C |
| B12 | An evaluation or a page action other than `WaitFor` that got no reply comes out as `Timeout` when the tree's clock passes the call time plus `script_timeout` (10 seconds unless set), whether or not its script was taken, a `Navigate` that is still held then included. | 1 | C |
| B13 | Posted text that matches no row of the posted-text table emits nothing. | 1 | C |
| B14 | A posted `m <string>` comes out as `Message` with the URL handed to `posted`. | 1 | C |
| B15 | A posted `m "a\u0000b\ud800c"` comes out with U+0000 between `a` and `b` and U+FFFD before `c`. | 1 | C |
| B16 | `post_message` is an evaluation whose script dispatches `noa-message` and which is answered `Ok("null")`. | 1 | C |
| B17 | A text core writes into a script (a message, a selector, a fill text, a URL) that holds `"`, `\`, a line break or U+2028 stays inside its JavaScript string. | 1 | C |
| B18 | `leaving_script` is `Some` for `LoadHtml`, for `Reload` and for a `LoadUrl` whose text is not equal to the reported URL up to the fragment, and `None` for every other `LoadUrl`, for `Back` and for `Forward`. | 1 | C |
| B19 | `report` of `Evaluated` with an `Err` answers that pending id (as `Acted` with the matching `PageError` for a page action), and `Evaluated` with an `Ok`, `Message` and `Acted` handed to `report` are dropped. | 1 | C |
| B20 | `report` of `LoadRefused(text)` emits that event on the next frame and ends no wait for a load. | 1 | C |
| B21 | `WebView::new` and `load_url` keep `/help`, `http://[` and `https://日本語.jp/a b` unchanged in `content()` and in the `LoadUrl` request. | 1 | C |
| B22 | `loadable_url` is true for `https://example.com/a?b=c#d`, `HTTP://EXAMPLE.COM`, `https://`, `https://example.test:65536/`, `http://[::1]:8080/`, `http://127.0.0.1:8731/#Top`, `https://user:pw@example.com/`, `https://example.com/a#`, `about:blank`, `about:blank#y`, `file:///Users/a/page.html` and `data:text/html,%3Cp%3Ex`. | 1 | C |
| B23 | `loadable_url` is false for the empty text, `/help`, `1http://x`, `http://[`, `http://[::1`, `http://[::1]x/`, `http://[]/`, `http://a:b:c/`, `http://h:8a/`, `http://exa mple.com/`, `http://h\x/`, `http://a%4/`, `https://example.com/a b`, `https://example.com/日本`, `https://example.com/#a#b`, `http://h/[x]` and a text holding U+0000. | 1 | C |
| B24 | `act` of `Navigate` with `/help`, `about:blank#y`, `ftp://h/`, `http://[` or `https://example.com/a b` comes out as `InvalidUrl` on the next frame, queues no request, adds nothing to `scripts()` and interrupts nothing that is pending. | 1 | C |
| B25 | A `Navigate` with `https://example.com/a` and, before its reply, one with `http://[` give `InvalidUrl` under the second id and, when the page of the first replies, `Navigated` under the first id. | 1 | C |
| B26 | After `script_only_html`, a widget whose `content()` is a URL answers `evaluate`, `post_message` and every `act` with `NotScriptable` on the next frame, the requests waiting at that call included, gives nothing from `take_scripts` and `None` from `leaving_script`, and after `load_html` hands scripts over as B5 says. | 1 | C |
| B27 | After `script_only_html` every `Navigate` comes out as `NotScriptable` on the next frame, whatever `content()` and its text are (`https://example.com/b`, `http://[`, `…/a#x` after `Loaded("…/a")`) and also when it was held at that call, and none of them sets `content()`, queues a request, starts a load, adds to `scripts()` or answers a request that waits. | 1 | C |
| B28 | `act` of `Navigate` with `https://example.test:65536/` queues `LoadUrl` with that text and, with no page reported, ends in `PageError::Timeout`. | 1 | C |
| B29 | `act` of `Navigate` with an accepted URL equal to the reported URL up to the fragment (`…/a#x`, `…/a#` and `…/a` after `Loaded("…/a")`; `…/a` and `…/a#x` after `Loaded("…/a#old")`) comes out as `SameDocument` on the next frame, queues no request, adds nothing to `scripts()`, leaves `content()` as it was and interrupts nothing that is pending, an earlier `Navigate` that still waits included. | 1 | C |
| B30 | After a `Navigated` and then a `Loaded` of `…/a` were reported and with no load waited for, `load_url` of `…/a#x`, of `…/a#` or of `…/a` sets `content()`, queues its `LoadUrl`, interrupts nothing that is pending, and `take_scripts` gives a script asked after it without a further report. | 1 | C |
| B31 | A `Navigate` is refused by the first of `NotScriptable` (B2, B26, B27), `InvalidUrl` (B24) and `SameDocument` (B29) that applies: `http://[` is `NotScriptable` in a view that is not scriptable, and `about:blank#y` after `Loaded("about:blank")` is `InvalidUrl`. | 1 | C |
| B32 | An `act` of `Navigate` asked before the widget's first `take_requests` is held: until that call it emits nothing, queues no request, adds nothing to `scripts()`, leaves `content()` as it was and interrupts nothing, a `load_html` asked after it answers it `Interrupted`, and that call returns the `LoadUrl` of a held `https://example.com/a`, whose load interrupts an evaluation asked before that `Navigate` and none asked after it, while a held `http://[` comes out as `InvalidUrl` on the frame after that call. | 1 | C |
| B33 | An id is answered at most once and only by the event of its kind, `Evaluated` for an id from `evaluate` or `post_message` and `Acted` for an id from `act`, whether a reply, a reported error, `Interrupted`, `Timeout` or a refusal of B31 ends it. | 1 | C |
| B34 | The result of a `Navigate` is `Navigated(url)` with the URL of the page's reply, also when it differs from the text asked for (`…/a` asked, `…/b` replied). | 1 | C |
| B35 | The page's `ok` reply to each action comes out as the `PageOutcome` of its row. | 1 | C |
| B36 | The replies `missing`, `disabled`, `unfillable` and `timeout` come out as `ElementNotFound`, `Disabled`, `NotFillable` and `Timeout`, and a reply of another shape as `Script` with a text that starts `unexpected reply`. | 1 | C |
| B37 | The deadline of a `WaitFor` is the call time plus `timeout_ms` plus `script_timeout`. | 1 | C |
| B38 | Each row of the command table parses to its `PageAction`, with words parted by spaces and tabs, quoted words and `@n`. | 1 | C |
| B39 | Each `CommandError` comes from the lines its entry names and has its `Display` text, and a line that is empty or holds only white space is `Empty`. | 1 | C |
| B40 | `navigate http://[` and `navigate /help` are `InvalidArgument` holding the word, and `navigate https://example.test:65536/` parses. | 1 | C |
| B41 | No line evaluates script: `eval 1` and `evaluate 1` are `UnknownCommand`. | 1 | C |
| B42 | `format_result` and `format_command_error` give the line of each row of the command table and each entry of the error lines. | 1 | C |
| B43 | A text, a script error and a snapshot element whose `tag`, `role`, `name` and `value` each hold a line break and a `"` format to one line. | 1 | C |
| B44 | After `Navigated` and `Loaded` were reported to the catalog card's `WebView`, `Read title` and `Snapshot` were pressed and `r 1 ok "Example Domain"` and `r 2 ok ["ok","1","a","","Learn more",""]` were posted, the card shows `Script result: "Example Domain"` and `Agent result: ok snapshot @1 "a" "" "Learn more" ""`. | 1 | G |
| B45 | For a widget that is not scriptable the backend is asked for a view as today and is handed no initialization script, no leaving script and no script, and an evaluation comes out as `NotScriptable`. | 2 | P |
| B46 | For a scriptable widget the backend is handed `init_scripts()`, in order, when the view is made. | 2 | P |
| B47 | Scripts reach the backend only when the widget hands them over (B4, B5, B11), one call per script each time, in id order, after the requests of the same frame. | 2 | P |
| B48 | A view that has sent a `Navigated` report is handed, right before a `LoadHtml`, a `Reload` or a `LoadUrl` that reaches its backend (B57), the `leaving_script` of that request when it is `Some`, and nothing before a `Back` or `Forward`. | 2 | P |
| B49 | A view that has sent no `Navigated` report yet is handed a `LoadHtml` without a leaving script, and a script asked after that request reaches the backend once, after the `Navigated` and the `Loaded` that follow it. | 2 | P |
| B50 | A script whose page posted `r <id> gone` reaches the backend a second time, under the same id, after the view's next `Loaded`. | 2 | P |
| B51 | In a view whose last reports were a `Navigated` and a `Loaded` of `…/a` and whose widget waits for no load, a `load_url` of `…/a#x` reaches the backend as `LoadUrl` without a leaving script, and a script asked after it reaches the backend without a further report. | 2 | P |
| B52 | Text a view posts with a URL reaches `WebView::posted` with that URL, in the order of the view's other reports. | 2 | P |
| B53 | The layer of a backend that scripts only HTML content calls `script_only_html` on a widget in the first `sync` that meets it, before it takes a request or a script of it or makes its view, so a script that waited in a widget whose content is a URL comes out as `NotScriptable` on the next frame, before any `Loaded` and without reaching the backend. | 2 | P |
| B54 | On such a backend a `Navigate` comes out as `NotScriptable` once, no request and no script reaches the backend for it and `content()` stays as it was, whether the widget's content is a URL or HTML, whether it was asked before the first `sync` that meets the widget or after it, and whether its text is `http://[`, `https://example.com/b` or, after the view reported `Loaded("…/a")`, `…/a#x`. | 2 | P |
| B55 | A backend whose evaluate call fails makes the evaluation come out with that typed error. | 2 | P |
| B56 | The scripts of a widget without a native view are not taken. | 2 | P |
| B57 | A backend that checks URLs gets no leaving script and no request for a `LoadUrl` whose text `loadable_url` refuses, also in a view that has sent a `Navigated` report, and the app receives `LoadRefused(text)`. | 2 | P |
| B58 | Asked for a view whose URL content `loadable_url` refuses, a backend that checks URLs makes the view with nothing to load, and the app receives `LoadRefused(text)` once. | 2 | P |
| B59 | A backend that does not check URLs, as the `<iframe>` backend is, is handed `/help` unchanged, as the content of a view that is not scriptable and as a `LoadUrl` request. | 2 | P |
| B60 | The `srcdoc` of scriptable HTML content is the app's HTML with one fixed start stub put in once and nothing else changed, the same text whatever the initialization scripts hold, a `<` and the text `</script>` included. | 2 | P |
| B61 | The list of script texts that `crates/ui-platform/src/webview.rs` gives the `<iframe>` backend for the stub of scriptable HTML content is the bootstrap and then every entry of `init_scripts()`, in order and each unchanged, an entry that holds a `<` and one that holds `</script>` among them. | 2 | P |
| B62 | In an HTML text with a plain start the stub stands right behind that start: behind `<head data-theme="dark">` in `<!doctype html><html><head data-theme="dark"><script src="app.js"></script>` and in `<!doctype html><html/><head data-theme="dark">`, and behind the whole `<head class="a>b">` in a text made of a line break, `<!DOCTYPE html>`, a line break, `<html lang="ja">`, a line break and that tag. | 2 | P |
| B63 | In an HTML text that holds none of the three (section 2) the stub stands at the very start: of `<p>x`, of `<header>x</header>` and of the empty text. | 2 | P |
| B64 | In any other HTML text the stub stands at the very start too: of `<!-- c --><!doctype html><html><head>`, `<!doctype html><html>&#9;<head>`, `<!doctype html></div><html><head>`, `<!doctype html><title>T</title>`, `<html><head>` and `<!doctype html><html><head`. | 2 | P |
| B65 | On macOS `+[NSURL URLWithString:]` returns a URL for every text B22 lists. | 2 | N |
| B66 | The input `read #out`, a line of three spaces, `click #greet` prints two result lines, and neither that line nor an empty one counts as failed. | 3 | X |
| B67 | `navigate http://[` prints `error command "invalid argument: http://["`, counts as failed, and the line after it is carried out. | 3 | X |
| B68 | Every line that holds a word prints exactly one result line, in input order, also when it does not parse, and one command is in flight at a time. | 3 | X |
| B69 | The driver is done when the input has ended, no line waits and no command is in flight, and the exit status is 0 when no line failed and 1 otherwise. | 3 | X |
| B70 | With two initialization scripts, the first script of the first page and the first script of the page a `Navigate` to another path brings each find what both had set, the second after the first. | 3 | W |
| B71 | `window.noa.postMessage` of `a`, U+0000 and `b`, called on the page at a URL with a fragment, comes out as `Message` with those three characters as its text and the page's URL without the fragment as its `url`. | 3 | W |
| B72 | `Fill` of `Ada` into `#name`, `Click` on `#greet` and `ReadText` of `#out` come out as `Filled`, `Clicked` and `Text("Hello, Ada")`. | 3 | W |
| B73 | A `Navigate` to the page's URL with `#Top` behind it comes out as `SameDocument`, and an evaluation asked after it reads the fragment the page had before and a value that an evaluation before it stored in `window`. | 3 | W |
| B74 | `Click` on `#jump` comes out as `Clicked`, and an evaluation asked after it reads `#top` as the page's fragment and still reads the stored value. | 3 | W |
| B75 | A `Navigate` to the page's URL, asked while the page's fragment is `#top`, comes out as `SameDocument`, and an evaluation asked after it still reads `#top` and the stored value. | 3 | W |
| B76 | A `Navigate` to another path comes out as `Navigated` with that path's URL, and an evaluation asked after it no longer finds the stored value. | 3 | W |
| B77 | `Fill` and `Click` on `#locked`, the `input` inside `<fieldset disabled>`, each come out as `Disabled`, and `Snapshot` lists `#name`, `#greet`, `#age`, `#color` and `#jump` and no other element. | 3 | W |
| B78 | `Fill` of `abc` into `#age` comes out as `NotFillable`, the page has counted no assignment to the `value` of `#age` and no `input`, `change` or `focus` event on it, and `ReadText` gives `7`. | 3 | W |
| B79 | `Fill` of `green` into `#color` comes out as `NotFillable`, the page has counted no assignment to its `value`, to its `selectedIndex` or to the `selected` of one of its options and no such event on it, and `ReadText` gives `red`. | 3 | W |

Where the decisions land: D1 B2, B45; D2 B12, B26, B27, B53, B54; D3 B14, B52, B71; D4 B15, the `grep` of unit 1; D5 B46, B60 to B62, B70; D6 B20 to B25, B28, B40, B57 to B59, B65, B67; D7 B18, B27, B29, B30, B51, B54, B73 to B75; D8 B36, B77 to B79; D9 B60, B62 to B64; D10 B39, B66 to B69; D11 B24, B25, B27, B29, B31, B32, B54; D12 B9, B10, B33. Navigations answered each on its own: B6, B7, B25, B29. Scripts asked for while a page loads: B4, B5, B47, B49, B50. U+0000: B15, B71. `<` and `</script>` in an initialization script: B60, B61. Snapshot fields on one line: B43.

## 4. Units of work

The units run one after another in this order, each from a branch that holds the earlier ones. No path is in two units. No unit enables a feature of a dependency. In the commands, `<base>` is the commit a unit started from and `<first base>` the one unit 1 started from.

- **Unit 1: scripting, page actions and the line encoding in core; the catalog.** Goal: the widget queues scripts, writes the page script and the leaving scripts, reads posted text, answers every evaluation and page action, checks URLs and speaks the line encoding; the catalog shows a script result and an agent result. After this unit alone no backend carries a script out, so an evaluation in a running app ends in `Timeout`.
- Files: `crates/ui-core/src/widgets/webview.rs` (changed), `crates/ui-core/src/widgets/webview_agent.rs` (created), `crates/ui-core/src/widgets/mod.rs` (changed), `crates/ui-core/tests/webview.rs` (changed), `apps/demo/src/catalog/text.rs` (changed). Signatures: all of section 2. Rules: B1 to B44.
- Catalog: the guide keeps three entries and the word `WebViewEvent`; the card's `WebView` is built with `.scriptable()`; a button `Read title` evaluates a script that returns the document's title and a button `Snapshot` calls `act` with `PageAction::Snapshot`; two readouts made with `result_label`, `Script result` (the JSON text of an `Ok`, the `Debug` text of an error) and `Agent result` (`format_result`); the `Last event` readout gets an arm for each new variant.
- **Unit 2: the shared platform layer, the wry backend, the `<iframe>` backend.** Goal: initialization scripts, leaving scripts and scripts reach the views of scriptable widgets and what a page posts reaches `WebView::posted`, on wry and in an `<iframe>` showing HTML content; a view that is not scriptable is made as before; a frame last told to load a URL answers `NotScriptable`; wry is handed no text `loadable_url` refuses.
- Files: `crates/ui-platform/src/webview.rs`, `crates/ui-platform/src/webview_native.rs`, `crates/ui-platform/src/webview_web.rs` (all changed). Signatures: none public. `Backend`, `Reports`, the two bootstraps and the start stub are `pub(crate)` and this unit shapes them. Rules: B45 to B65.
- wry: a scriptable view is built with `with_ipc_handler`, then `with_initialization_script` for the bootstrap, then one per `init_scripts()` entry; the handler hands the request's body and URL on; leaving scripts and `page_script()` go to `evaluate_script`, whose error comes out as `WebViewError::Script`; a leaving script goes there only in a view that has sent `Navigated` (B48, B49), because wry on macOS and Linux keeps a script evaluated earlier for the first document that commits.
- `<iframe>`: the start stub asks the backend for the bootstrap and the initialization scripts, which the backend sets as the text of `script` elements through the DOM; it uses only `web-sys` features the manifest enables today. The functions that make the `srcdoc` text and that list the script texts for the stub (B61) are in `crates/ui-platform/src/webview.rs`, so that P runs on every host; the backend sets each text of that list, and no other, as the text of a `script` element; an item one backend uses is gated as `to_pixels` is. This backend scripts only HTML content (B53) and checks no URL.
- **Unit 3: the stdin driver example, the page test and the feature map.** Goal: a program outside the process drives a real web view through the line encoding, a test drives a real WKWebView through the widget, and the feature map names what units 1 to 3 added.
- Files: `crates/ui-platform/examples/webview_agent.rs` (created), `crates/ui-platform/tests/webview_page.rs` (created), `crates/ui-platform/Cargo.toml` (changed: one `[[example]]` entry with `name = "webview_agent"`, `required-features = ["native"]` and `test = true`, and one `[[test]]` entry with `name = "webview_page"`, `required-features = ["native"]` and `harness = false`), `docs/feature-map.md` (changed: the `Web view` row names the new types and functions, `widgets/webview_agent.rs`, the example, `crates/ui-platform/tests/webview_page.rs` and the tests G and X). Signatures: none. Rules: B66 to B79.
- The example uses public API only. Its window shows one `WebView::html(..).scriptable()` with the page of the next point. It reads stdin line by line on a thread, hands each line that holds a word to `parse_command` and `WebView::act`, prints `format_result` of the `Acted` event or `format_command_error`, one line each on stdout and nothing else there, and closes its window when it is done. The driver is a type without a window, which X tests.
- The page starts with a doctype and a title and holds, in this order: `#name`, an `input` with the placeholder `Your name`; `#greet`, a `button` with the text `Greet`, whose click sets the text of `#out` to `Hello, ` and the value of `#name`; `#out`, an empty `p`; `#age`, an `input` of type `number` with the value `7`; `#color`, a `select` with the options `red`, selected, and `blue`; `#locked`, an `input` with the value `x` inside a `fieldset` with `disabled`.
- W uses public API only and has its own `main`, which does nothing on an OS other than macOS and exits with a status other than 0 when a check fails. Its window shows one `WebView::new(..).scriptable()` with two initialization scripts, on pages W serves from `127.0.0.1` with `std::net::TcpListener`. Its page holds the elements of the example's page and behind them `#jump`, a link to `#top`; a first script that keeps what the initialization scripts had set by then; setters put in place of the DOM's that count the assignments B78 and B79 name; and listeners that count those events. W's rules call the text of the last `Loaded` event up to its first `#` the page's URL.

| Unit | Command | Expected |
|---|---|---|
| each | `./scripts/verify.sh` | last line `verify: ok` |
| each | `cargo test -p noa-gpui-core --test conventions --test architecture` | exit 0 |
| each | `git diff --name-only <base> HEAD` | exactly the unit's files |
| each | `d=$(git diff <first base> HEAD -- crates apps) && ! printf '%s\n' "$d" \| grep -q '^-.*#\[test\]'` | exit 0 (1 when a `#[test]` line was deleted, the status of `git diff` when that fails) |
| each | `git diff --stat <first base> HEAD -- Cargo.toml Cargo.lock scripts .github apps/web` | empty |
| 1 | `cargo test -p noa-gpui-core --test webview` | exit 0; the 6 tests of today and a test for each of B1 to B43 pass |
| 1 | `cargo test -p demo --features demo/native the_web_view_card_shows_a_script_result_and_a_page_action_result` | exit 0; that test, which checks B44, passes |
| 1 | `grep -c 'make scriptable only views that show pages the app trusts' crates/ui-core/src/widgets/webview.rs` | `1` |
| 2 | `cargo test -p noa-gpui-platform --features native --lib webview` | exit 0; the 8 tests of today and a test for each of B45 to B64 pass, on macOS also the one for B65 |
| 2 | `RUSTFLAGS="-D warnings" cargo clippy -p web -p demo --target wasm32-unknown-unknown --features web/webgpu`, and the same command with `web/webgl2` in place of `web/webgpu` | exit 0, each |
| 3 | `cargo test -p noa-gpui-platform --features native --example webview_agent` | exit 0; a test for each of B66 to B69 passes |
| 3 | `cargo test -p noa-gpui-platform --features native --test webview_page` | exit 0; on macOS, in a session that shows windows, W has checked B70 to B79 (the `test` step of `./scripts/verify.sh` runs W too); on another OS its `main` does nothing |
| 3 | `./scripts/verify.sh --full` | last line `verify: ok` |
| 3 | the `$` line below, on macOS (WKWebView) in a session that shows windows; the example does not exist yet, so the command was not run | the lines under it |

```text
$ printf 'fill #name Ada\nclick #greet\nread #out\n' | cargo run -q -p noa-gpui-platform --example webview_agent --features native; echo "exit $?"
ok
ok
ok text "Hello, Ada"
exit 0
```

## 5. Criteria and the units that satisfy them

| # | Criterion | Units | Rules and checks |
|---|---|---|---|
| 1 | Script evaluation in a scriptable `WebView`, the result as a `WebViewEvent` tied to the request by an id | 1, 2, 3 | B1 to B13, B17 to B19, B33; B45 to B56; B70 and B73 on a real page; `cargo test -p noa-gpui-core --test webview` |
| 2 | A page message with the URL the backend reports (D3), a message to the page, an initialization script before the page's own scripts (D5) | 1, 2, 3 | B3, B14 to B16; B46, B52, B60 to B64; B70, B71; the core test and `cargo test -p noa-gpui-platform --features native --lib webview` |
| 3 | The wry backend and the `<iframe>` backend carry out 1 and 2 within D1 and D2 | 1, 2 | B2, B20 to B23, B26, B27; B45 to B65 on the fake `Backend` and on macOS; both wasm clippy runs |
| 4 | Agent operation: snapshot with references, click, fill, read text, scroll, wait, navigate, each with a typed result or a typed error (`PageError`: element not found, disabled, not fillable, invalid URL, same document, timeout, not scriptable, interrupted, script error) | 1, 3 | B7, B24 to B37 in `crates/ui-core/tests/webview.rs`; B72 to B79 in W |
| 5 | The line encoding and the stdin example, with the round trip on macOS | 1, 3 | B38 to B43; B66 to B69; B72; the transcript |
| 6 | The catalog shows script evaluation and an agent action; the feature map lists the new code and tests; `conventions` passes | 1, 3 | B44; the feature-map row of unit 3; `conventions` in every unit |
| 7 | `./scripts/verify.sh --full` passes; no forbidden file changes; no test deleted | 1, 2, 3 | the rows marked `each` in the table of section 4; `--full` in unit 3 |

## 6. Open questions

1. **What is an app told when the wry backend refuses a text?** `LoadRefused(text)`, and where the refused request had started a load, scripts asked afterwards end in `Timeout` until a later load brings a page: the widget waits for that load and has no report that names the page the view still shows.
2. **Why does `loadable_url` refuse texts wry takes, such as `/help`?** wry's panic depends on the system's URL parser, which differs between macOS versions, and one pure rule in core has to hold on all of them.
3. **How do scripts reach the platform?** Through a second queue, `take_scripts`, and not as `WebViewRequest` variants: both backends match that enum without a wildcard, so a new variant puts core and both backends into one unit, and `sync` drops the requests of a widget without a view.
4. **How do results come back?** Through the page's post channel: the callback of wry's `evaluate_script_with_callback` has to be `Send`, `Reports` is not, and an `<iframe>` has no such callback.
5. **Which error wins when more than one applies to one `Navigate`?** `NotScriptable`, then `InvalidUrl`, then `SameDocument` (D11): core answers all three before any native call. The widget learns that its backend scripts only HTML content through `script_only_html`, in the first `sync` that meets it and before its frame is made (B53), and cannot know it earlier: a `Navigate` asked before that `sync` is held until it (section 2, B32, B54), so no widget that is then told `script_only_html` has answered one with `InvalidUrl` or `SameDocument`.
6. **How do initialization scripts get into HTML content on the Web?** Through the DOM when the start stub runs, and not as text of the `srcdoc`: no script meets the HTML parser, so nothing has to be escaped.
7. **Which error does a disabled element give?** Its own, `Disabled`, for `Fill` and `Click` alike: an agent tells an element to wait for from a wrong element or value.
8. **Does `ReadText` return the value of a password field?** Yes, and a snapshot does not: `ReadText` reads the one element its caller names, a snapshot lists the whole page unasked.
9. **Where is the page-side behaviour checked?** In W, a test target without the harness, because a WKWebView and its event loop have to be on the process's main thread and the `main` of such a target is; W is in unit 3 because the manifest and the feature map are that unit's files and `conventions` wants every file under `tests/` in the map; the `<iframe>` side has no such test because the browser tests live under `apps/web/tests/`, where D2 allows no file.

## 7. What no automated check covers

- A real page outside W: W checks B70 to B79 in a WKWebView on macOS and nothing else there, so a subframe's message, a page that comes back from the page cache and `reload` run in no test; W needs a session that shows windows, also when the `test` step of `./scripts/verify.sh` runs it.
- WebView2 and WebKitGTK: no test builds a wry view there, and nothing in `scripts/` or `.github/` names `webview-linux`.
- The `<iframe>` backend in a browser: its DOM calls, the one that sets each text of B61 on a `script` element among them, the initialization scripts running before the page's first script in a real frame (D5, D9) and the precondition of D2; wasm clippy and the tests of B60 to B64 cover the Rust, and no unit adds a browser test (D2).
- `loadable_url` against the URL parser of a macOS version other than the one that runs B65.
- The limits of D7 (a stale reported URL; HTML content on macOS that changes its own fragment), of D2 (a frame that left its HTML content on its own) and of D9 (HTML without a plain start), what a real web view does with a `load_url` equal to the reported URL up to the fragment, and the hazard of D4.
- Loads that end in no page that answers (an accepted URL that fails to load, a download): every script waits for the next load that brings a document and ends in `Timeout` without one.
