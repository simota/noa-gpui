# Showing and operating an app's window on another machine

Status: in progress. This file fixed the goal and the completion conditions before the work; results are recorded at the end.

## The wall

- **Current limit.** An app runs only where its window is. Noa (the terminal this library was made for) can show the windows of a Noa on another Mac over SSH, and Web Preview too, because its window and its service are two programs. Its other widgets (Repo Browser, Mobile Preview, Tasks, Review, …) read files, run git and drive simulators on the machine where they run. Seen from another Mac they cannot be opened at all.
- **Cause.** `App::run` ties a `Screen` to a winit window. Every Noa widget is one `App::new(options, build)`, so one remote display in `noa-gpui-platform` serves all of them.
- **What is there already.** `Headless::render_screen` draws a `Screen` at any size and scale without a window. `recording::step_line` writes every input event as a line and reads it back. `Screen` already overrides everything a window asks a screen: `dispatch`, `text_input_area`, `ime_context`, `set_system_appearance`, `take_file_transfers`, `take_alerts`.
- **What is missing.** An image cannot be changed once created (`ImageStore` in `crates/ui-render-wgpu/src/images.rs` only adds), and a running screen cannot reach the renderer. Web Preview therefore draws its pictures into a `CALayer` above the window, outside the `DisplayList`; such pictures are not in what `Headless` draws.

## Goal

The app runs on the **host** without a window. A window on the **viewer** shows it at the viewer's own size and scale and hands the input back. Typing Japanese, selecting, scrolling, copying and pasting feel as in a local window, apart from the round trip.

Apps need no change except which function they call last. The library carries no SSH and no authentication: it is given connected unix sockets by its caller.

## Decisions

| Point | Decision | Why |
| --- | --- | --- |
| What is sent | Pixels, lossless, changed areas only | A `DisplayList` would also need shaped text, fonts and images on the other side |
| Where it is drawn | On the host, at the viewer's size and scale factor | Text stays sharp on a Retina viewer |
| Interface | Two explicit functions; no environment variable or flag read by the library | An app must not start serving because of its surroundings |
| Life of the host app | It outlives a connection; a new connection gets the whole picture again | A cut line must not lose a half-written comment |
| Viewers at once | One; a newer one replaces the older, which is told so | One pointer, one focus |
| Dependencies | None added (AGENTS.md). The picture coder is our own, in the manner of QOI | If condition 6 or 7 fails with it, ask for a compressor with the numbers in hand |
| Platforms | macOS and Linux (`native`). Windows and the Web do not get these functions | unix sockets |

### Interface

```rust
impl App {
    /// Run the screen without a window and show it to whoever connects.
    pub fn serve(self, connections: UnixListener, options: ServeOptions) -> Result<(), ServeError>;
}
pub struct ServeOptions {
    /// Ends the app when nobody is connected for this long.
    pub lease: Duration,
}

/// The viewer's side: a `Screen` for an ordinary `App`.
pub struct RemoteScreen { /* … */ }
impl RemoteScreen {
    pub fn new(
        connect: impl FnMut() -> io::Result<UnixStream> + Send + 'static,
        labels: RemoteLabels, // the texts shown while connecting, cut off, replaced, refused
        waker: Waker,
    ) -> Self;
}
```

`serve` also ends when `Screen::wants_close` says so. `App`'s existing builder methods keep their meaning; `record_input`, `inspector` and the window's geometry in `autosave_view_state` have none without a window.

## Steps

One pull request each, in this order. Each leaves `./scripts/verify.sh` green.

### 1. Images that change (`noa-gpui-render-wgpu`, `noa-gpui-platform`)

- `Renderer::replace_image(id, width, height, rgba)` (any size, the ID stays) and `Renderer::update_image(id, rect, rgba)` (a part, by `write_texture`). The same two on `SoftwareRenderer`.
- A hook in the style of the others: `fn update_images(&mut self, images: &mut Images<'_>) {}`, called for every window and by `Headless::render_screen` before the tree is prepared. `Images` offers create, replace and update.
- A changed image makes the next frame present although the `DisplayList` did not change (`needs_present` in `App::redraw`, and the same in `SecondaryWindow`). A frame without a changed image costs what it does today; `FrameStats::buffer_allocations` stays 0.
- Within WebGL2, as `the_renderer_stays_within_webgl2` demands.

This is useful alone: with it Mobile Preview can draw the device inside the `DisplayList`.

### 2. Coder and messages (`crates/ui-platform/src/remote/`)

Pure code without threads, sockets or GPU.

- **Changed areas.** Compare with the last picture in tiles of 64×64 physical pixels; send the tiles that differ. One estimate to start from, for whole windows of Noa's widgets at scale 2, coded per tile in the manner of QOI: Repo Browser 2880×1800 = 599 KB, Tasks 2560×1720 = 524 KB, Web Preview 2560×1720 = 265 KB; about 4 ms to code. At 20 Mbps that is 240, 210 and 106 ms, so whole repaints must stay rare.
- **Messages.** A kind byte, a length (u32, big endian), a payload. The first one on each side is a version; another version is refused with a reason both sides can show.
  - Viewer → host: size and scale, appearance, double-click interval and distance, input (the lines of `recording::step_line`, with a public reader for one line), "picture N taken", answers about clipboard, files and alerts.
  - Host → viewer: a picture (number, size, tiles), pointer shape, `text_input_area`, `ImeContext`, clipboard requests, file transfers, alerts, title, ended.
- **Limits**, checked before anything is allocated: 64 MiB for a file or a clipboard text, 16,384 pixels per side, 1 MiB for every other message from the viewer. A message that breaks them ends the connection with a reason; nothing panics.

### 3. The host: `App::serve`

- An event loop of its own, **without winit and without a window or `NSApplication`**: it waits for a message, a wake, a due timer, or the next animation frame, and sleeps otherwise. `Waker` needs a second way to wake besides `EventLoopProxy`.
- The same order of calls for each frame as `App::redraw`: `update_images`, `before_frame`, animations, `prepare`, drawing. Share that code with `App` and `Headless` instead of writing it a third time.
- **Flow control.** At most one picture is on its way. The next one is drawn from the newest state after "taken" arrives; what lies between is skipped, input never is. Animations run on time and are drawn as often as pictures are taken.
- **Clock.** Input carries the viewer's time. Two clicks within the viewer's double-click interval are a double click on the host too, whatever the line adds; the tree's clock never runs backwards.
- **Clipboard.** `write_text` goes to the viewer. `read_text` asks the viewer and waits at most 2 s, then counts as empty. The viewer's clipboard is sent only when asked for, and only within 2 s after the viewer's last key or press; the host machine's own clipboard is never touched.
- **Files and alerts.** `FileTransfer` and `AlertRequest` go to the viewer, whose system shows them. `FileDialogRequest` deals in paths of the host, so it is answered `Cancelled` and logged. `WindowRequest`, `WebView`, menus and the status item are logged once and not shown.
- While nobody is connected nothing is drawn. Pressed buttons and a composition are ended when a connection ends.
- `Setup` needs a GPU: without an adapter `serve` fails with the reason.

### 4. The viewer: `RemoteScreen`

- Shows the picture with one image (step 1), updated by tiles, pixel for pixel: no scaling while the sizes agree. While the window is being resized, the last picture stays at its own scale in the top left corner, over the theme's background, until one of the new size arrives.
- Overrides `dispatch` to send the events, `text_input_area` and `ime_context` to answer from what the host sent last, and takes the pointer shape from it. The composition is drawn by the host; the input method's candidate window opens at the caret.
- Only the newest size and only the newest of several pointer moves in a row are sent. Presses, keys and text all are, in order.
- **Cut off**: the picture stays, dimmed, with the label over it. Input is dropped, not kept for later. It connects again at once, then after 1 s, doubling up to 30 s, without an end, until the window closes. Replaced and refused are not tried again.
- Blocking calls stay off the main thread.

### 5. Scrolling, only if condition 7 needs it

A scrolled list changes almost every tile. If the measurement says so, find a vertical shift of a rectangle between two pictures, send the move and then the tiles that still differ.

### 6. Demo, measurement, documents

- `apps/desktop`: `--serve=SOCKET` and `--view=SOCKET` for every demo.
- A measurement in `scripts/` that runs both over a stand-in line with a set round trip and rate, and prints the tables for conditions 6–8.
- Rows in `docs/feature-map.md` with every test and script named here, a section in `docs/architecture.md`, a paragraph in `README.md`.

## Completion conditions

Each is checked by a test that runs both sides over a unix socket in one process, unless said otherwise. None waits on a fixed sleep.

1. **Same picture.** For the `ui`, `catalog` and `minios` demos, at scales 1 and 2, what the viewer holds equals `Headless::render_screen` of the same state in every byte: at first, after a recorded session, and after a resize.
2. **Same behaviour.** A recorded session with clicks, double clicks, drags, wheel, keys, Japanese composition and reconversion ends in the same state when it goes through the viewer, also with 300 ms of irregular delay.
3. **Clipboard.** Text copied on the host is on the viewer's clipboard, text from there is pasted, and a host that asks without a fresh key or press gets nothing.
4. **Cut lines.** After a cut at any message, also in the middle of one, the viewer shows the newest picture again and the app's state is the one before the cut. A second viewer replaces the first. The app ends when its lease is over.
5. **Hostile peers.** Truncated, oversized and random messages end the connection without a panic and without allocating more than the limits, on both sides.
6. **Input to picture** at 30 ms round trip and 20 Mbps, 1280×860 at scale 2, release build: a key typed into a text field shows within the round trip + 30 ms (p95), a click that changes up to a quarter of the window within the round trip + 100 ms (p95). Measured with the script, 200 tries each.
7. **Scrolling** a long table under the same conditions shows at least 15 pictures a second, and the picture stands still no later than the round trip + 150 ms after the last wheel event.
8. **Rest.** With nothing changing, both sides together use no more than 10 ms of CPU in 30 s, connected or not, and send nothing.
9. **Breaks are noticed.** For 1–5, one deliberate fault each (a tile left out, an event dropped, the clipboard always answered, the state lost on a cut, a limit removed) makes a test fail.

The limits in 6–8 are proposals; they were not measured beforehand. If one cannot be met, record the numbers and what would be needed instead of changing the limit.

Preserved: every existing test, the pixels and the frame cost of ordinary windows, the WebGL2 floor, the direction of the crates' dependencies.

## Ask a person first

Besides what [AGENTS.md](../../AGENTS.md) lists: a change that breaks the existing interface of `Screen` or `App` (new methods with a default body are fine), and publishing a version.

## Open assumptions (to check before step 3)

- A process without a window server connection, started from an SSH session while a user is logged in on the Mac, gets a Metal device. Check with the `snapshot` example over `ssh localhost`. If it does not, Noa must start the app, not `sshd`; `serve` stays the same.
- Reading a 2560×1720 picture back and comparing it takes a few milliseconds. If not, compare on the GPU side or limit the comparison to the areas the `DisplayList` changed.

## Not part of this

- Assistive technology on the viewer: the tree is on the host, the viewer holds a picture. Say so in the documents.
- Files dropped on the viewer's window: neither Repo Browser nor Mobile Preview takes any.
- Sound, more than one window for one app, printing, `WebView`.
- Everything in Noa. What Noa will do with this, for orientation: start the widget on the host with `App::serve` on a socket in a private directory, carry that socket through its SSH session, open a window with `RemoteScreen` here, and draw Mobile Preview's device through step 1 instead of its own layer.

## Verification

- `./scripts/verify.sh --full` for each pull request.
- The measurement of step 6 on a quiet machine, with its table recorded below.
- By hand, on a screen: typing with a Japanese input method, resizing, a cut line. Automated tests do not show these.

## Results

None yet.
