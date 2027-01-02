use noa_gpui_core::UiTree;
use noa_gpui_render_wgpu::{
    InitError, OffscreenRenderer, RenderError, RgbaImage, SoftwareRenderer, Viewport,
};
use noa_gpui_scene::{Color, DisplayList, ImageId};
use noa_gpui_text::TextStore;

use crate::app::Setup;
use crate::frame::{self, Steps};
use crate::images::Images;
use crate::screen::Screen;
use crate::wake::Waker;

/// Renders widget trees and screens to images without a window (desktop).
///
/// [`Headless::new`] draws on the GPU; [`Headless::software`] draws on the CPU, so it
/// works in a sandbox or on a CI runner without a GPU adapter, and
/// [`Headless::new_or_software`] takes the GPU when there is one. The CPU follows the
/// GPU's drawing closely but not to the pixel (see [`SoftwareRenderer`]).
///
/// ```no_run
/// # use noa_gpui_platform::Headless;
/// # use noa_gpui_platform::noa_gpui_core::UiTree;
/// # use noa_gpui_platform::noa_gpui_text::{FontOptions, TextStore};
/// # fn build() -> UiTree { UiTree::new() }
/// let mut headless = Headless::new().expect("a GPU adapter");
/// let mut text = TextStore::new(FontOptions::default());
/// let mut tree = build();
/// let image = headless
///     .render_tree(&mut tree, &mut text, (480, 320), 2.0)
///     .expect("render");
/// image.save_png("snapshot.png").expect("write");
/// ```
pub struct Headless {
    backend: Backend,
    waker: Waker,
}

enum Backend {
    Gpu(Box<OffscreenRenderer>),
    Software(Box<SoftwareRenderer>),
}

impl Headless {
    /// Open the default GPU adapter. Where there is none (a CI runner or sandbox
    /// without a GPU), this fails with [`InitError::Adapter`].
    pub fn new() -> Result<Self, InitError> {
        Self::with_waker(Waker::default())
    }

    /// [`Headless::new`], giving `waker` to what is built with [`Headless::setup`].
    pub(crate) fn with_waker(waker: Waker) -> Result<Self, InitError> {
        Ok(Self {
            backend: Backend::Gpu(Box::new(pollster::block_on(OffscreenRenderer::new())?)),
            waker,
        })
    }

    /// Draw on the CPU ([`SoftwareRenderer`]): no GPU needed. There is no
    /// [`Setup`] then (see [`Headless::try_setup`]); images for a tree are made
    /// with [`Headless::create_image`].
    pub fn software() -> Self {
        Self {
            backend: Backend::Software(Box::default()),
            waker: Waker::default(),
        }
    }

    /// The GPU if there is an adapter, else the CPU ([`Headless::software`]).
    pub fn new_or_software() -> Self {
        Self::new().unwrap_or_else(|e| {
            log::info!("headless: {e}; drawing on the CPU");
            Self::software()
        })
    }

    pub fn is_software(&self) -> bool {
        matches!(self.backend, Backend::Software(_))
    }

    /// What building a screen needs (to upload its images), as the app passes it.
    ///
    /// # Panics
    ///
    /// When drawing on the CPU, which has no GPU device to give: use
    /// [`Headless::try_setup`] where that can be.
    pub fn setup(&mut self) -> Setup<'_> {
        self.try_setup()
            .expect("Headless::setup needs the GPU; this one draws on the CPU")
    }

    /// What building a screen needs, or `None` when drawing on the CPU.
    pub fn try_setup(&mut self) -> Option<Setup<'_>> {
        let Backend::Gpu(offscreen) = &mut self.backend else {
            return None;
        };
        let OffscreenRenderer {
            device,
            queue,
            renderer,
            ..
        } = &mut **offscreen;
        Some(Setup {
            renderer,
            device,
            queue,
            waker: self.waker.clone(),
        })
    }

    /// Make an image (RGBA8 in sRGB, straight alpha, rows top to bottom) to show
    /// with [`noa_gpui_core::widgets::Image`], on the GPU or the CPU.
    pub fn create_image(&mut self, width: u32, height: u32, rgba: &[u8]) -> ImageId {
        match &mut self.backend {
            Backend::Gpu(o) => o
                .renderer
                .create_image(&o.device, &o.queue, width, height, rgba),
            Backend::Software(s) => s.create_image(width, height, rgba),
        }
    }

    fn render(
        &mut self,
        list: &DisplayList,
        text: &mut TextStore,
        viewport: Viewport,
        background: Color,
    ) -> Result<RgbaImage, RenderError> {
        match &mut self.backend {
            Backend::Gpu(o) => o.render(list, text, viewport, background),
            Backend::Software(s) => Ok(s.render(list, text, viewport, background)),
        }
    }

    /// Lay out and draw `tree` at `size` logical points times `scale`, on its theme's
    /// window background.
    pub fn render_tree(
        &mut self,
        tree: &mut UiTree,
        text: &mut TextStore,
        size: (u32, u32),
        scale: f32,
    ) -> Result<RgbaImage, RenderError> {
        let viewport = viewport(size, scale);
        tree.prepare(viewport.logical_size(), text);
        let background = tree.theme().background;
        self.render(tree.display_list(), text, viewport, background)
    }

    /// Lay out and draw `screen` as the app would show it in a window of `size`
    /// logical points times `scale`.
    pub fn render_screen(
        &mut self,
        screen: &mut dyn Screen,
        text: &mut TextStore,
        size: (u32, u32),
        scale: f32,
    ) -> Result<RgbaImage, RenderError> {
        let viewport = viewport(size, scale);
        let mut images = self.images(viewport);
        let steps = Steps {
            main: true,
            animate: false,
        };
        frame::begin(screen, &mut images, text, || 0.0, steps);
        screen.prepare(viewport.logical_size(), text);
        self.draw(screen, text, viewport)
    }

    /// Draw `screen` as it was laid out last.
    pub(crate) fn draw(
        &mut self,
        screen: &dyn Screen,
        text: &mut TextStore,
        viewport: Viewport,
    ) -> Result<RgbaImage, RenderError> {
        self.render(screen.display_list(), text, viewport, screen.background())
    }

    /// The images of what this draws, before a frame of `viewport`.
    pub(crate) fn images(&mut self, viewport: Viewport) -> Images<'_> {
        match &mut self.backend {
            Backend::Gpu(o) => Images::gpu(&mut o.renderer, &o.device, &o.queue, viewport),
            Backend::Software(s) => Images::software(s, viewport),
        }
    }
}

/// What [`crate::App::serve`] draws with.
#[cfg(any(target_os = "macos", target_os = "linux"))]
impl Headless {
    /// The most physical pixels along a side of what this can draw.
    pub(crate) fn largest_side(&self) -> u32 {
        match &self.backend {
            Backend::Gpu(o) => o.device.limits().max_texture_dimension_2d,
            Backend::Software(_) => u32::MAX,
        }
    }

    pub(crate) fn backend_name(&self) -> String {
        match &self.backend {
            Backend::Gpu(o) => format!("{:?}", o.device.adapter_info().backend),
            Backend::Software(_) => "CPU".into(),
        }
    }

    /// What the last frame took; nothing is counted on the CPU.
    pub(crate) fn stats(&self) -> noa_gpui_render_wgpu::FrameStats {
        match &self.backend {
            Backend::Gpu(o) => o.renderer.stats(),
            Backend::Software(_) => Default::default(),
        }
    }

    /// [`crate::App::serve`] for a screen that is built already, also where there is no
    /// GPU: the demos' tests run it on the CPU. `waker` is the one `screen` was given.
    /// Returns the screen as it ended.
    #[doc(hidden)]
    pub fn serve(
        self,
        screen: Box<dyn Screen>,
        text: TextStore,
        waker: Waker,
        connections: std::os::unix::net::UnixListener,
        options: crate::ServeOptions,
    ) -> (Box<dyn Screen>, Result<(), crate::ServeError>) {
        let settings = crate::remote::Settings {
            title: String::new(),
            lease: options.lease,
            stylesheet: None,
        };
        crate::remote::Host::new(screen, self, text, waker, settings).run(connections)
    }
}

fn viewport(size: (u32, u32), scale: f32) -> Viewport {
    Viewport {
        width: (size.0 as f32 * scale).round() as u32,
        height: (size.1 as f32 * scale).round() as u32,
        scale_factor: scale,
    }
}

#[cfg(test)]
mod tests {
    use noa_gpui_core::widgets::Image;
    use noa_gpui_core::{Message, UiTree, WidgetId};
    use noa_gpui_render_wgpu::{ImageRect, Viewport};
    use noa_gpui_scene::{ImageId, Size};
    use noa_gpui_text::TextStore;

    use super::Headless;
    use crate::{Images, Screen};

    /// A picture whose pixels arrive after it is on show.
    struct Video {
        tree: UiTree,
        root: WidgetId,
        image: Option<ImageId>,
        next: Vec<(ImageRect, [u8; 4])>,
        calls: Vec<&'static str>,
        viewport: Option<Viewport>,
    }

    impl Video {
        fn new() -> Self {
            let mut tree = UiTree::new();
            let root = tree.insert(
                None,
                noa_gpui_core::widgets::Container::new(Default::default()),
            );
            Self {
                tree,
                root,
                image: None,
                next: Vec::new(),
                calls: Vec::new(),
                viewport: None,
            }
        }
    }

    impl Screen for Video {
        fn tree(&self) -> &UiTree {
            &self.tree
        }
        fn tree_mut(&mut self) -> &mut UiTree {
            &mut self.tree
        }
        fn handle(&mut self, _message: Message, _text: &mut TextStore) {}
        fn update_images(&mut self, images: &mut Images<'_>) {
            self.calls.push("images");
            self.viewport = Some(images.viewport());
            let id = *self.image.get_or_insert_with(|| {
                let id = images.create(8, 8, &[0, 0, 255, 255].repeat(64));
                let size = Size::new(8.0, 8.0);
                self.tree.insert(Some(self.root), Image::new(id, size));
                id
            });
            for (rect, color) in self.next.drain(..) {
                let pixels = color.repeat((rect.width * rect.height) as usize);
                if (rect.x, rect.y) == (0, 0) {
                    images.replace(id, rect.width, rect.height, &pixels);
                } else {
                    images.update(id, rect, &pixels);
                }
            }
        }
        fn before_frame(&mut self, _text: &mut TextStore) {
            self.calls.push("before");
        }
        fn prepare(&mut self, viewport: Size, text: &mut TextStore) -> bool {
            self.calls.push("prepare");
            self.tree.prepare(viewport, text).is_some()
        }
    }

    #[test]
    fn a_screen_changes_its_images_before_it_is_laid_out() {
        let mut headless = Headless::software();
        let mut text = TextStore::new(Default::default());
        let mut video = Video::new();
        let mut draw = |video: &mut Video| {
            headless
                .render_screen(video, &mut text, (8, 8), 1.0)
                .unwrap()
        };
        let first = draw(&mut video);
        assert_eq!(video.calls, ["images", "before", "prepare"]);
        assert_eq!(
            first.pixel(7, 7),
            [0, 0, 255, 255],
            "made before this frame"
        );
        assert_eq!(
            video.viewport,
            Some(Viewport {
                width: 8,
                height: 8,
                scale_factor: 1.0
            })
        );

        let list = video.tree.display_list().revision();
        video.next = vec![(ImageRect::new(4, 4, 4, 4), [255, 0, 0, 255])];
        let part = draw(&mut video);
        assert_eq!(part.pixel(1, 1), [0, 0, 255, 255]);
        assert_eq!(part.pixel(6, 6), [255, 0, 0, 255]);

        video.next = vec![(ImageRect::new(0, 0, 2, 2), [0, 255, 0, 255])];
        let replaced = draw(&mut video);
        assert_eq!(replaced.pixel(6, 6), [0, 255, 0, 255], "a smaller picture");
        assert_eq!(
            video.tree.display_list().revision(),
            list,
            "the display list stayed the same"
        );
    }

    #[test]
    fn only_a_changed_image_asks_for_the_frame_to_be_presented() {
        use noa_gpui_render_wgpu::SoftwareRenderer;
        let mut renderer = SoftwareRenderer::new();
        let mut text = TextStore::new(Default::default());
        let mut video = Video::new();
        let viewport = super::viewport((8, 8), 1.0);
        let mut begin = |video: &mut Video| {
            let mut images = Images::software(&mut renderer, viewport);
            let steps = super::Steps {
                main: false,
                animate: true,
            };
            crate::frame::begin(video, &mut images, &mut text, || 0.0, steps)
        };
        assert!(!begin(&mut video), "a new image is not on show yet");
        assert!(!begin(&mut video));
        video.next = vec![(ImageRect::new(4, 4, 4, 4), [255, 0, 0, 255])];
        assert!(begin(&mut video));
        assert!(!begin(&mut video));
        assert_eq!(
            video.calls, ["images"; 4],
            "no before_frame: not the main window"
        );
    }
}
