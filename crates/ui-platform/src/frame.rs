//! The order in which a frame asks a screen for what it shows, shared by every place that
//! draws one: the windows and [`crate::Headless`].

use noa_gpui_text::TextStore;

use crate::images::Images;
use crate::screen::Screen;

/// What [`begin`] leaves out.
#[derive(Clone, Copy)]
pub(crate) struct Steps {
    /// The main window's screen, which gets [`Screen::before_frame`].
    pub main: bool,
    /// Run animations and due timers. Not for a picture of the state as it is.
    pub animate: bool,
}

/// Bring `screen` up to date for a frame at the clock's time, before it is laid out.
/// Returns whether an image changed, so that the frame must be presented even if the
/// display list stays the same.
pub(crate) fn begin(
    screen: &mut dyn Screen,
    images: &mut Images<'_>,
    text: &mut TextStore,
    clock: impl Fn() -> f64,
    steps: Steps,
) -> bool {
    screen.update_images(images);
    if steps.main {
        screen.before_frame(text);
    }
    if steps.animate {
        let now = clock();
        if wants_frame(screen.tree(), now) {
            screen.animate(now, text);
        }
    }
    images.changed()
}

/// Whether a frame must deliver animation frames or a due timer to `tree`.
pub(crate) fn wants_frame(tree: &noa_gpui_core::UiTree, now: f64) -> bool {
    tree.wants_animation_frame() || tree.next_timer().is_some_and(|t| t <= now)
}
