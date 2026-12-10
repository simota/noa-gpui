#[cfg(test)]
mod a11y_audit;
mod app;
mod assets;
mod bench;
mod catalog;
mod header;
mod mini_os;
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
pub use noa_gpui_platform::{GpuContext, InitError, wgpu, winit};
pub use scene::SceneKind;
