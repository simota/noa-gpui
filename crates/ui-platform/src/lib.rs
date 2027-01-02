//! Implement [`Screen`] and hand it to [`App`]. Build with exactly one of the `native`,
//! `webgpu` or `webgl2` features. The crates an application builds its screens from are
//! re-exported, so depending on this one is enough.

#[cfg(feature = "native")]
mod accessibility;
mod app;
#[cfg(feature = "native")]
mod clipboard;
mod files;
mod frame;
#[cfg(feature = "native")]
mod headless;
mod images;
#[cfg(all(feature = "native", target_os = "macos"))]
mod ime_macos;
mod input;
mod inspector;
#[cfg(all(feature = "native", any(target_os = "macos", target_os = "linux")))]
mod pty;
#[cfg(all(feature = "native", any(target_os = "macos", target_os = "linux")))]
mod remote;
#[cfg(all(feature = "native", target_os = "macos"))]
mod reopen;
mod screen;
#[cfg(feature = "native")]
mod stylesheet;
#[cfg(all(feature = "native", any(target_os = "macos", target_os = "windows")))]
mod system_menu;
#[cfg(all(feature = "native", target_os = "linux"))]
#[path = "linux_tray.rs"]
mod system_menu;
#[cfg(not(target_arch = "wasm32"))]
mod titlebar;
#[cfg(feature = "native")]
mod view_state;
mod wake;
#[cfg(target_arch = "wasm32")]
mod web_a11y;
#[cfg(any(target_arch = "wasm32", test))]
mod web_aria;
#[cfg(target_arch = "wasm32")]
mod web_files;
#[cfg(target_arch = "wasm32")]
mod web_ime;
#[cfg(any(target_arch = "wasm32", test))]
mod web_text;
#[cfg(target_arch = "wasm32")]
mod web_view_state;
mod webview;
#[cfg(any(
    all(feature = "native", any(target_os = "macos", target_os = "windows")),
    all(feature = "webview-linux", target_os = "linux"),
))]
mod webview_native;
#[cfg(target_arch = "wasm32")]
mod webview_web;
#[cfg(feature = "native")]
mod windows;

#[cfg(not(target_arch = "wasm32"))]
pub use app::WindowBackground;
pub use app::{App, AppOptions, FrameReport, Setup};
pub use files::{FileTransfer, FileTransferResult, OpenedFile};
#[cfg(feature = "native")]
pub use headless::Headless;
pub use images::Images;
pub use input::command_is_meta;
#[cfg(not(target_arch = "wasm32"))]
pub use noa_gpui_render_wgpu::RenderError;
pub use noa_gpui_render_wgpu::{GpuContext, ImageRect, InitError, wgpu};
pub use noa_gpui_render_wgpu::{PdfDocument, RgbaImage};
#[cfg(all(feature = "native", any(target_os = "macos", target_os = "linux")))]
pub use pty::Pty;
#[cfg(all(feature = "native", any(target_os = "macos", target_os = "linux")))]
pub use remote::{RemoteLabels, RemoteScreen, ServeError, ServeOptions};
#[cfg(feature = "native")]
pub use screen::{
    AlertLevel, AlertRequest, AlertResult, Detached, FileDialogRequest, FileDialogResult,
    WindowDrag, WindowRequest,
};
pub use screen::{Screen, advance, replay};
#[cfg(feature = "native")]
pub use stylesheet::{StyleSheetLoad, StyleSheetLoadError, StyleSheetWatcher};
#[cfg(not(target_arch = "wasm32"))]
pub use titlebar::Titlebar;
#[cfg(feature = "native")]
pub use view_state::{MAIN_WINDOW_KEY, MainWindowState, ViewStateFile};
pub use wake::{Wake, Waker};
pub use {noa_gpui_core, noa_gpui_render_wgpu, noa_gpui_scene, noa_gpui_text, winit};
