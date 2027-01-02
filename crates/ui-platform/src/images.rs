#[cfg(feature = "native")]
use noa_gpui_render_wgpu::SoftwareRenderer;
use noa_gpui_render_wgpu::{ImageRect, Renderer, Viewport, wgpu};
use noa_gpui_scene::ImageId;

/// The images a window draws, for a screen whose pictures change while it runs: a video
/// frame, a device's screen, a picture still being loaded. Handed to
/// [`crate::Screen::update_images`] before each frame.
///
/// An image belongs to the window it was made in: in another window its id stands for
/// another image, or for none. A change is drawn in the frame it is made before, also when
/// nothing else changed.
pub struct Images<'a> {
    target: Target<'a>,
    viewport: Viewport,
    changed: bool,
}

enum Target<'a> {
    Gpu {
        renderer: &'a mut Renderer,
        device: &'a wgpu::Device,
        queue: &'a wgpu::Queue,
    },
    #[cfg(feature = "native")]
    Software(&'a mut SoftwareRenderer),
}

impl std::fmt::Debug for Images<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Images")
            .field("viewport", &self.viewport)
            .field("changed", &self.changed)
            .finish_non_exhaustive()
    }
}

impl<'a> Images<'a> {
    pub(crate) fn gpu(
        renderer: &'a mut Renderer,
        device: &'a wgpu::Device,
        queue: &'a wgpu::Queue,
        viewport: Viewport,
    ) -> Self {
        Self {
            target: Target::Gpu {
                renderer,
                device,
                queue,
            },
            viewport,
            changed: false,
        }
    }

    #[cfg(feature = "native")]
    pub(crate) fn software(renderer: &'a mut SoftwareRenderer, viewport: Viewport) -> Self {
        Self {
            target: Target::Software(renderer),
            viewport,
            changed: false,
        }
    }

    /// The size in physical pixels and the scale of the frame about to be drawn.
    pub fn viewport(&self) -> Viewport {
        self.viewport
    }

    /// Make an image: RGBA8 in sRGB, straight alpha, rows top to bottom, tightly packed
    /// (as [`Renderer::create_image`]). Images are never freed: give one that changes other
    /// pixels instead of making another.
    pub fn create(&mut self, width: u32, height: u32, rgba: &[u8]) -> ImageId {
        match &mut self.target {
            Target::Gpu {
                renderer,
                device,
                queue,
            } => renderer.create_image(device, queue, width, height, rgba),
            #[cfg(feature = "native")]
            Target::Software(renderer) => renderer.create_image(width, height, rgba),
        }
    }

    /// Give image `id` other pixels, of any size. The id stays, so what draws it needs no
    /// change.
    ///
    /// # Panics
    ///
    /// If `id` is not an image of this window, or `rgba` does not hold `width * height`
    /// pixels.
    pub fn replace(&mut self, id: ImageId, width: u32, height: u32, rgba: &[u8]) {
        self.changed = true;
        match &mut self.target {
            Target::Gpu {
                renderer,
                device,
                queue,
            } => renderer.replace_image(device, queue, id, (width, height), rgba),
            #[cfg(feature = "native")]
            Target::Software(renderer) => renderer.replace_image(id, (width, height), rgba),
        }
    }

    /// Give the part `rect` of image `id` other pixels; only they are uploaded.
    ///
    /// # Panics
    ///
    /// If `id` is not an image of this window, `rect` reaches outside it, or `rgba` does
    /// not hold exactly its pixels.
    pub fn update(&mut self, id: ImageId, rect: ImageRect, rgba: &[u8]) {
        self.changed = true;
        match &mut self.target {
            Target::Gpu {
                renderer, queue, ..
            } => renderer.update_image(queue, id, rect, rgba),
            #[cfg(feature = "native")]
            Target::Software(renderer) => renderer.update_image(id, rect, rgba),
        }
    }

    /// Whether an image that may be on show got other pixels.
    pub(crate) fn changed(&self) -> bool {
        self.changed
    }
}
