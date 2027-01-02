//! Showing and operating an app's window on another machine (macOS and Linux): the app
//! runs on the host without a window, and a window on the viewer shows its pictures and
//! hands the input back (docs/plans/remote-display.md). Built for the
//! tests only until the host and the viewer use it.

mod codec;
mod message;
