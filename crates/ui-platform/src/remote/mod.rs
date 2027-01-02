//! Showing and operating an app's window on another machine (macOS and Linux): the app
//! runs on the host without a window ([`crate::App::serve`]), and a window on the viewer
//! shows its pictures and hands the input back ([`RemoteScreen`]).
//! docs/plans/remote-display.md has the decisions behind it.

mod codec;
mod host;
mod mailbox;
mod message;
mod moves;
mod squeeze;
#[cfg(test)]
mod tests;
mod viewer;

use std::fmt;
use std::io;
use std::time::Duration;

use noa_gpui_render_wgpu::InitError;

pub(crate) use host::{Host, Settings};
pub use viewer::{RemoteLabels, RemoteScreen};

/// How [`crate::App::serve`] runs an app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServeOptions {
    /// Ends the app when nobody is connected for this long, also before the first
    /// connection. [`Duration::MAX`] never does.
    pub lease: Duration,
}

/// Why [`crate::App::serve`] could not go on.
#[derive(Debug)]
pub enum ServeError {
    /// There is no GPU to draw with.
    Gpu(InitError),
    /// The socket takes no connections.
    Socket(io::Error),
}

impl fmt::Display for ServeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Gpu(e) => write!(f, "no GPU to draw with: {e}"),
            Self::Socket(e) => write!(f, "no connections can be taken: {e}"),
        }
    }
}

impl std::error::Error for ServeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Gpu(e) => Some(e),
            Self::Socket(e) => Some(e),
        }
    }
}
