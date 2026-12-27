//! The device is requested with WebGL2-level limits and no optional features, so the
//! same renderer runs on Direct3D 12, Metal, Vulkan, GLES, WebGPU and WebGL2.

use std::fmt;

#[derive(Debug)]
pub enum InitError {
    /// No adapter can present to the surface (for example, WebGPU is exposed but unusable).
    Adapter(wgpu::RequestAdapterError),
    Device(wgpu::RequestDeviceError),
    NoSurfaceFormat,
}

impl fmt::Display for InitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InitError::Adapter(e) => write!(f, "no suitable GPU adapter: {e}"),
            InitError::Device(e) => write!(f, "failed to create GPU device: {e}"),
            InitError::NoSurfaceFormat => write!(f, "surface has no supported format"),
        }
    }
}

impl std::error::Error for InitError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcquireError {
    /// The surface was reconfigured or is temporarily unavailable; try again next frame.
    Retry,
    /// The surface is gone and must be recreated from the window.
    SurfaceLost,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GpuOptions {
    /// Largest texture side to allow. Bounds the glyph atlases (which grow from 256 px
    /// up to this size) and the largest image. A larger window is drawn at the size that
    /// fits, which the system scales to it. `None` uses what the adapter supports.
    pub max_texture_size: Option<u32>,
    /// The window shows what is behind it where the frame is not opaque (the clear
    /// color's alpha and what is drawn over it). Off: the surface is opaque.
    pub transparent: bool,
}

/// How the compositor blends a surface with what is behind the window. The frame holds
/// premultiplied colors (see [`crate::Renderer`]), so a transparent surface takes
/// `PreMultiplied`. Metal offers only `PostMultiplied`, which is how it names a
/// non-opaque layer (Core Animation composites it premultiplied): that comes second.
/// Elsewhere `PostMultiplied` would multiply by alpha twice.
pub fn alpha_mode(
    modes: &[wgpu::CompositeAlphaMode],
    transparent: bool,
) -> wgpu::CompositeAlphaMode {
    use wgpu::CompositeAlphaMode as Mode;
    let wanted: &[Mode] = if transparent {
        &[Mode::PreMultiplied, Mode::PostMultiplied]
    } else {
        &[]
    };
    wanted
        .iter()
        .copied()
        .find(|mode| modes.contains(mode))
        .or_else(|| modes.first().copied())
        .unwrap_or(Mode::Auto)
}

/// Limits every backend must satisfy: the WebGL2 baseline, with resolution limits
/// raised to what the adapter supports.
pub fn required_limits(adapter: &wgpu::Adapter) -> wgpu::Limits {
    limits_with(adapter, GpuOptions::default())
}

pub fn limits_with(adapter: &wgpu::Adapter, options: GpuOptions) -> wgpu::Limits {
    let mut limits = wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits());
    if let Some(max) = options.max_texture_size {
        limits.max_texture_dimension_2d = limits.max_texture_dimension_2d.min(max);
    }
    limits
}

/// The format a surface is configured with, and the format the renderer draws in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurfaceFormats {
    pub surface: wgpu::TextureFormat,
    pub render: wgpu::TextureFormat,
}

impl SurfaceFormats {
    fn view_formats(self) -> Vec<wgpu::TextureFormat> {
        if self.render == self.surface {
            Vec::new()
        } else {
            vec![self.render]
        }
    }
}

/// Picks the surface format from those a surface offers (`formats`, preferred first),
/// and the format to draw in. The renderer blends in linear space only when it draws
/// into an sRGB format; into any other format it blends sRGB-encoded colors, and
/// translucent fills, anti-aliased edges and text come out different from the
/// desktop. So an sRGB format is taken when one is offered. A WebGPU canvas offers
/// none (only `bgra8unorm`, `rgba8unorm` and `rgba16float`), but takes the sRGB form
/// of its format as a view format when `view_formats` (the adapter's
/// [`wgpu::DownlevelFlags::SURFACE_VIEW_FORMATS`]) allows it: the surface keeps its
/// format, and the renderer draws through an sRGB view of each frame.
pub fn surface_formats(
    formats: &[wgpu::TextureFormat],
    view_formats: bool,
) -> Option<SurfaceFormats> {
    if let Some(&srgb) = formats.iter().find(|f| f.is_srgb()) {
        return Some(SurfaceFormats {
            surface: srgb,
            render: srgb,
        });
    }
    if view_formats && let Some(&surface) = formats.iter().find(|f| f.add_srgb_suffix() != **f) {
        return Some(SurfaceFormats {
            surface,
            render: surface.add_srgb_suffix(),
        });
    }
    formats.first().map(|&surface| SurfaceFormats {
        surface,
        render: surface,
    })
}

/// `width` × `height`, scaled down to fit `max` on both sides.
fn fitting(width: u32, height: u32, max: u32) -> (u32, u32) {
    let longest = u64::from(width.max(height).max(max));
    let fit = |side: u32| ((u64::from(side) * u64::from(max) / longest) as u32).max(1);
    (fit(width), fit(height))
}

fn surface_size(device: &wgpu::Device, width: u32, height: u32) -> (u32, u32) {
    fitting(width, height, device.limits().max_texture_dimension_2d)
}

fn surface_view_formats(adapter: &wgpu::Adapter) -> bool {
    adapter
        .get_downlevel_capabilities()
        .flags
        .contains(wgpu::DownlevelFlags::SURFACE_VIEW_FORMATS)
}

fn render_format(config: &wgpu::SurfaceConfiguration) -> wgpu::TextureFormat {
    config
        .view_formats
        .first()
        .copied()
        .unwrap_or(config.format)
}

fn view(frame: &wgpu::SurfaceTexture, config: &wgpu::SurfaceConfiguration) -> wgpu::TextureView {
    frame.texture.create_view(&wgpu::TextureViewDescriptor {
        format: Some(render_format(config)),
        ..Default::default()
    })
}

pub struct GpuContext {
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub surface: wgpu::Surface<'static>,
    pub config: wgpu::SurfaceConfiguration,
}

impl GpuContext {
    pub async fn new(
        instance: &wgpu::Instance,
        surface: wgpu::Surface<'static>,
        width: u32,
        height: u32,
    ) -> Result<Self, InitError> {
        Self::with_options(instance, surface, width, height, GpuOptions::default()).await
    }

    pub async fn with_options(
        instance: &wgpu::Instance,
        surface: wgpu::Surface<'static>,
        width: u32,
        height: u32,
        options: GpuOptions,
    ) -> Result<Self, InitError> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .map_err(InitError::Adapter)?;

        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("noa-gpui device"),
                required_features: wgpu::Features::empty(),
                required_limits: limits_with(&adapter, options),
                ..Default::default()
            })
            .await
            .map_err(InitError::Device)?;

        let caps = surface.get_capabilities(&adapter);
        let formats = surface_formats(&caps.formats, surface_view_formats(&adapter))
            .ok_or(InitError::NoSurfaceFormat)?;

        let (width, height) = surface_size(&device, width, height);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: formats.surface,
            width,
            height,
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode: alpha_mode(&caps.alpha_modes, options.transparent),
            view_formats: formats.view_formats(),
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        surface.configure(&device, &config);

        let info = adapter.get_info();
        log::info!(
            "GPU: {} ({:?}), surface format {:?}{}, alpha {:?}",
            info.name,
            info.backend,
            formats.surface,
            if formats.render == formats.surface {
                String::new()
            } else {
                format!(" drawn through {:?}", formats.render)
            },
            config.alpha_mode
        );

        Ok(Self {
            adapter,
            device,
            queue,
            surface,
            config,
        })
    }

    /// The format to render into: the surface's own, or the sRGB view of it that the
    /// surface was configured with (see [`surface_formats`]). Build the
    /// [`crate::Renderer`] with it and draw into [`GpuContext::view`].
    pub fn format(&self) -> wgpu::TextureFormat {
        render_format(&self.config)
    }

    /// A view of a frame acquired from this surface, in [`GpuContext::format`].
    pub fn view(&self, frame: &wgpu::SurfaceTexture) -> wgpu::TextureView {
        view(frame, &self.config)
    }

    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        (self.config.width, self.config.height) = surface_size(&self.device, width, height);
        self.surface.configure(&self.device, &self.config);
    }

    /// Keeps the device and all GPU resources.
    pub fn replace_surface(&mut self, surface: wgpu::Surface<'static>) {
        self.surface = surface;
        self.surface.configure(&self.device, &self.config);
    }

    pub fn acquire(&mut self) -> Result<wgpu::SurfaceTexture, AcquireError> {
        acquire(&self.surface, &self.device, &self.config)
    }

    /// Uses the main surface's format when the window supports it, so one
    /// [`crate::Renderer`] configuration fits both.
    pub fn create_window_surface(
        &self,
        surface: wgpu::Surface<'static>,
        width: u32,
        height: u32,
    ) -> Result<WindowSurface, InitError> {
        let caps = surface.get_capabilities(&self.adapter);
        let (format, view_formats) = if caps.formats.contains(&self.config.format) {
            (self.config.format, self.config.view_formats.clone())
        } else {
            let formats = surface_formats(&caps.formats, surface_view_formats(&self.adapter))
                .ok_or(InitError::NoSurfaceFormat)?;
            (formats.surface, formats.view_formats())
        };
        let (width, height) = surface_size(&self.device, width, height);
        let config = wgpu::SurfaceConfiguration {
            format,
            view_formats,
            width,
            height,
            alpha_mode: caps.alpha_modes[0],
            ..self.config.clone()
        };
        surface.configure(&self.device, &config);
        Ok(WindowSurface { surface, config })
    }
}

pub struct WindowSurface {
    pub surface: wgpu::Surface<'static>,
    pub config: wgpu::SurfaceConfiguration,
}

impl WindowSurface {
    /// The format to render into (see [`GpuContext::format`]).
    pub fn format(&self) -> wgpu::TextureFormat {
        render_format(&self.config)
    }

    /// A view of a frame acquired from this surface, in [`WindowSurface::format`].
    pub fn view(&self, frame: &wgpu::SurfaceTexture) -> wgpu::TextureView {
        view(frame, &self.config)
    }

    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    pub fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        (self.config.width, self.config.height) = surface_size(device, width, height);
        self.surface.configure(device, &self.config);
    }

    pub fn replace_surface(&mut self, device: &wgpu::Device, surface: wgpu::Surface<'static>) {
        self.surface = surface;
        self.surface.configure(device, &self.config);
    }

    pub fn acquire(&mut self, device: &wgpu::Device) -> Result<wgpu::SurfaceTexture, AcquireError> {
        acquire(&self.surface, device, &self.config)
    }
}

fn acquire(
    surface: &wgpu::Surface<'static>,
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
) -> Result<wgpu::SurfaceTexture, AcquireError> {
    match surface.get_current_texture() {
        wgpu::CurrentSurfaceTexture::Success(frame) => Ok(frame),
        wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
            drop(frame);
            surface.configure(device, config);
            Err(AcquireError::Retry)
        }
        wgpu::CurrentSurfaceTexture::Outdated => {
            surface.configure(device, config);
            Err(AcquireError::Retry)
        }
        wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
            Err(AcquireError::Retry)
        }
        wgpu::CurrentSurfaceTexture::Lost => Err(AcquireError::SurfaceLost),
        wgpu::CurrentSurfaceTexture::Validation => {
            panic!("surface validation error while acquiring a frame")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wgpu::CompositeAlphaMode as Mode;

    #[test]
    fn a_transparent_surface_takes_a_blending_alpha_mode() {
        // Metal offers these two.
        let metal = [Mode::Opaque, Mode::PostMultiplied];
        assert_eq!(alpha_mode(&metal, true), Mode::PostMultiplied);
        assert_eq!(alpha_mode(&metal, false), Mode::Opaque);
        let vulkan = [Mode::Opaque, Mode::PreMultiplied, Mode::Inherit];
        assert_eq!(alpha_mode(&vulkan, true), Mode::PreMultiplied);
        // Where both are offered, premultiplied is what the frame holds.
        let both = [Mode::Opaque, Mode::PostMultiplied, Mode::PreMultiplied];
        assert_eq!(alpha_mode(&both, true), Mode::PreMultiplied);
        // Where nothing blends, the window stays opaque.
        assert_eq!(alpha_mode(&[Mode::Opaque], true), Mode::Opaque);
        assert_eq!(alpha_mode(&[], false), Mode::Auto);
    }

    #[test]
    fn a_surface_with_an_srgb_format_is_drawn_in_it() {
        use wgpu::TextureFormat as F;
        // What desktop surfaces and WebGL2 canvases offer.
        let desktop = [F::Bgra8Unorm, F::Bgra8UnormSrgb, F::Rgba16Float];
        for view_formats in [true, false] {
            let formats = surface_formats(&desktop, view_formats).unwrap();
            assert_eq!(formats.surface, F::Bgra8UnormSrgb);
            assert_eq!(formats.render, F::Bgra8UnormSrgb);
            assert!(formats.view_formats().is_empty());
        }
    }

    #[test]
    fn a_webgpu_canvas_is_drawn_through_an_srgb_view() {
        use wgpu::TextureFormat as F;
        // A WebGPU canvas: the preferred format first, never an sRGB one.
        let canvas = [F::Rgba8Unorm, F::Bgra8Unorm, F::Rgba16Float];
        let formats = surface_formats(&canvas, true).unwrap();
        assert_eq!(formats.surface, F::Rgba8Unorm);
        assert_eq!(formats.render, F::Rgba8UnormSrgb);
        assert_eq!(formats.view_formats(), [F::Rgba8UnormSrgb]);
        // A format with no sRGB form is passed over for one that has it.
        let float_first = [F::Rgba16Float, F::Bgra8Unorm];
        let formats = surface_formats(&float_first, true).unwrap();
        assert_eq!(formats.surface, F::Bgra8Unorm);
        assert_eq!(formats.render, F::Bgra8UnormSrgb);
    }

    #[test]
    fn without_view_formats_the_surface_format_is_drawn_in_as_it_is() {
        use wgpu::TextureFormat as F;
        let formats = surface_formats(&[F::Rgba8Unorm, F::Bgra8Unorm], false).unwrap();
        assert_eq!(formats.surface, F::Rgba8Unorm);
        assert_eq!(formats.render, F::Rgba8Unorm);
        assert!(formats.view_formats().is_empty());
        // Nothing with an sRGB form: the first format, as before.
        let formats = surface_formats(&[F::Rgba16Float], true).unwrap();
        assert_eq!(formats.render, F::Rgba16Float);
        assert_eq!(surface_formats(&[], true), None);
    }

    #[test]
    fn a_surface_fits_the_texture_limit_in_the_windows_proportions() {
        assert_eq!(fitting(1280, 800, 2048), (1280, 800));
        assert_eq!(fitting(0, 0, 2048), (1, 1));
        assert_eq!(fitting(1280, 800, 1024), (1024, 640));
        assert_eq!(fitting(u32::MAX, 700, 16384), (16384, 1));
    }
}
