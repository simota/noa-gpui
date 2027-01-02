//! Everything stays within WebGL2 limits: no compute shaders, no storage buffers, and
//! no `first_instance`.
//!
//! Enable exactly the backends an app needs with the `native`, `webgpu` or `webgl2`
//! features.

mod backdrop;
mod buffers;
mod faded;
#[cfg(not(target_arch = "wasm32"))]
pub mod golden;
pub mod gpu;
mod icons;
mod images;
#[cfg(not(target_arch = "wasm32"))]
mod offscreen;
mod pdf;
mod pipelines;
mod png;
mod renderer;
mod rgba;
#[cfg(not(target_arch = "wasm32"))]
mod software;

pub use glyphon;
#[cfg(not(target_arch = "wasm32"))]
pub use golden::{GoldenError, ImageDiff, Tolerance, check_golden};
pub use gpu::{
    AcquireError, GpuContext, GpuOptions, InitError, SurfaceFormats, WindowSurface, limits_with,
    required_limits, surface_formats,
};
pub use images::ImageRect;
#[cfg(not(target_arch = "wasm32"))]
pub use offscreen::{OFFSCREEN_FORMAT, OffscreenRenderer};
pub use pdf::PdfDocument;
pub use renderer::{FrameStats, RenderError, Renderer, Viewport};
pub use rgba::RgbaImage;
#[cfg(not(target_arch = "wasm32"))]
pub use software::SoftwareRenderer;
pub use wgpu;
