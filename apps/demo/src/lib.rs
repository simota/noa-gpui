#[cfg(test)]
mod a11y_audit;
mod app;
mod assets;
mod bench;
mod catalog;
mod header;
mod mini_os;
#[cfg(all(
    test,
    feature = "native",
    any(target_os = "macos", target_os = "linux")
))]
mod remote_tests;
mod scene;
mod timing;
mod ui_demo;

#[cfg(not(target_arch = "wasm32"))]
pub use app::app;
#[cfg(target_arch = "wasm32")]
pub use app::app_with_gpu;
#[cfg(feature = "native")]
pub use app::snapshot;
pub use app::{Config, Rejected, Rejection, query_for_scene};
#[cfg(all(feature = "native", any(target_os = "macos", target_os = "linux")))]
pub use app::{serve, viewer};
pub use noa_gpui_platform::{App, GpuContext, InitError, wgpu, winit};
pub use scene::SceneKind;
