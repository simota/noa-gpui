//! Each window has its own surface, renderer and widget tree; the GPU device and the
//! text store are shared with the main window.

use std::sync::Arc;

use noa_gpui_render_wgpu::{AcquireError, GpuContext, Renderer, Viewport, WindowSurface, wgpu};
use noa_gpui_text::TextStore;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::Window;

use crate::accessibility::Accessibility;
use crate::images::Images;
use crate::input::InputState;
use crate::screen::{Screen, WindowRequest};

pub struct SecondaryWindow {
    pub window: Arc<Window>,
    accessibility: Accessibility,
    surface: WindowSurface,
    renderer: Renderer,
    screen: Box<dyn Screen>,
    input: InputState,
    needs_present: bool,
    ime_area: Option<noa_gpui_scene::Rect>,
    /// The pointer shape last given to the window.
    cursor: noa_gpui_core::Cursor,
    titlebar: crate::Titlebar,
    /// The native views of the screen's `WebView` widgets.
    web_views: Option<crate::webview::WebViews>,
}

impl SecondaryWindow {
    pub fn open(
        event_loop: &ActiveEventLoop,
        instance: &wgpu::Instance,
        gpu: &GpuContext,
        request: WindowRequest,
        waker: &crate::Waker,
        app_id: Option<&str>,
    ) -> Option<Self> {
        let attributes = crate::titlebar::apply(
            Window::default_attributes()
                .with_title(request.title)
                .with_inner_size(winit::dpi::LogicalSize::new(request.size.0, request.size.1))
                .with_visible(false),
            &request.titlebar,
            request.min_size,
        );
        let attributes = if request.floating {
            attributes
                .with_window_level(winit::window::WindowLevel::AlwaysOnTop)
                .with_resizable(false)
        } else {
            attributes
        };
        #[cfg(target_os = "linux")]
        let attributes = if let Some(id) = app_id {
            winit::platform::wayland::WindowAttributesExtWayland::with_name(attributes, id, id)
        } else {
            attributes
        };
        #[cfg(not(target_os = "linux"))]
        let _ = app_id;
        let window = Arc::new(
            event_loop
                .create_window(attributes)
                .inspect_err(|e| log::error!("could not open a window: {e}"))
                .ok()?,
        );
        crate::titlebar::follow(&window, &request.titlebar, None);
        let accessibility = Accessibility::attach(event_loop, &window);
        let surface = instance
            .create_surface(window.clone())
            .inspect_err(|e| log::error!("could not create a surface: {e}"))
            .ok()?;
        let size = window.inner_size();
        let surface = gpu
            .create_window_surface(surface, size.width, size.height)
            .inspect_err(|e| log::error!("could not configure a surface: {e}"))
            .ok()?;
        let renderer = Renderer::new(&gpu.device, &gpu.queue, surface.format());
        let mut screen = request.screen;
        screen
            .tree_mut()
            .set_clipboard(Box::new(crate::clipboard::SystemClipboard::new()));
        if let Some(theme) = window.theme() {
            screen.set_system_appearance(appearance(theme));
        }
        window.request_redraw();
        let web_views = crate::webview::WebViews::new(&window, waker);
        Some(Self {
            window,
            accessibility,
            surface,
            renderer,
            screen,
            input: InputState::default(),
            needs_present: true,
            ime_area: None,
            cursor: noa_gpui_core::Cursor::Default,
            titlebar: request.titlebar,
            web_views,
        })
    }

    /// Redraw if a web view reported something, for its widget to get it.
    pub fn redraw_for_web_view_reports(&self) {
        if self.web_views.as_ref().is_some_and(|w| w.has_reports()) {
            self.window.request_redraw();
        }
    }

    /// Whether the event loop must wake again soon for this window's web views.
    pub fn poll_web_views(&mut self) -> bool {
        self.web_views.as_mut().is_some_and(|w| w.poll())
    }

    /// When this window's tree next needs a frame for a timer (see
    /// [`noa_gpui_core::UiTree::next_timer`]).
    pub fn next_timer(&self) -> Option<f64> {
        self.screen.tree().next_timer()
    }

    pub fn take_detached(&mut self) -> Option<crate::screen::Detached> {
        self.screen.take_detached()
    }

    /// Close the window, releasing its widgets' text layouts from the shared store.
    pub fn close(mut self, text: &mut TextStore) {
        #[cfg(target_os = "macos")]
        crate::ime_macos::forget(&self.window);
        let tree = self.screen.tree_mut();
        let roots: Vec<_> = tree.root().into_iter().chain(tree.overlays()).collect();
        for id in roots {
            tree.remove(id, text);
        }
    }

    pub fn id(&self) -> winit::window::WindowId {
        self.window.id()
    }

    /// Handle one event for this window. Returns `false` when the window should close.
    pub fn window_event(
        &mut self,
        event: WindowEvent,
        instance: &wgpu::Instance,
        gpu: &GpuContext,
        text: &mut TextStore,
        now: f64,
    ) -> bool {
        self.accessibility.process_event(&self.window, &event);
        crate::titlebar::follow(&self.window, &self.titlebar, Some(&event));
        match event {
            WindowEvent::CloseRequested => {
                self.screen.close_requested();
                return false;
            }
            WindowEvent::Resized(size) => {
                self.surface.resize(&gpu.device, size.width, size.height);
                self.needs_present = true;
                self.window.request_redraw();
            }
            WindowEvent::RedrawRequested => self.redraw(instance, gpu, text, now),
            WindowEvent::Occluded(false) => self.window.request_redraw(),
            WindowEvent::ThemeChanged(theme) => {
                self.screen.set_system_appearance(appearance(theme));
                self.window.request_redraw();
            }
            event => {
                self.screen.tree_mut().set_now(now);
                crate::input::sync_multi_click(self.screen.tree_mut());
                let events = self.input.translate(&event, self.window.scale_factor());
                #[cfg(target_os = "macos")]
                let events = crate::app::with_ime_replacement(&self.window, &event, events);
                for event in events {
                    self.screen.dispatch(event, text);
                }
                crate::app::start_window_drags(&self.window, self.screen.as_mut());
                crate::app::sync_cursor(
                    &self.window,
                    &mut self.cursor,
                    self.screen.tree().cursor(),
                );
                if self.screen.needs_update(self.viewport().logical_size()) {
                    self.window.request_redraw();
                }
            }
        }
        !self.screen.wants_close()
    }

    /// Hand the files the OS dropped on this window to its tree as one drop.
    pub fn deliver_drop(&mut self, text: &mut TextStore, now: f64) {
        if let Some(drop) = self.input.take_drop() {
            self.screen.tree_mut().set_now(now);
            self.screen.dispatch(drop, text);
            self.window.request_redraw();
        }
    }

    fn viewport(&self) -> Viewport {
        let (width, height) = self.surface.size();
        Viewport {
            width,
            height,
            scale_factor: self.window.scale_factor() as f32,
        }
    }

    fn redraw(
        &mut self,
        instance: &wgpu::Instance,
        gpu: &GpuContext,
        text: &mut TextStore,
        now: f64,
    ) {
        let viewport = self.viewport();
        self.screen.tree_mut().set_now(now);
        if let Some(web_views) = &self.web_views {
            web_views.deliver_reports(self.screen.tree_mut());
        }
        let mut images = Images::gpu(&mut self.renderer, &gpu.device, &gpu.queue, viewport);
        let steps = crate::frame::Steps {
            main: false,
            animate: true,
        };
        if crate::frame::begin(self.screen.as_mut(), &mut images, text, || now, steps) {
            self.needs_present = true;
        }
        self.accessibility.run_actions(self.screen.as_mut(), text);
        let changed = self.screen.prepare(viewport.logical_size(), text);
        if changed {
            self.needs_present = true;
        }
        if let Some(web_views) = &mut self.web_views {
            web_views.sync(self.screen.tree_mut(), self.window.scale_factor(), changed);
        }
        self.accessibility
            .update(self.screen.as_ref(), changed, viewport.scale_factor as f64);
        crate::app::sync_ime(
            &self.window,
            &mut self.ime_area,
            self.screen.text_input_area(),
        );
        #[cfg(target_os = "macos")]
        crate::app::sync_ime_context(&self.window, self.screen.as_ref(), text, changed);
        crate::app::sync_cursor(&self.window, &mut self.cursor, self.screen.tree().cursor());
        let animating = self.screen.tree().wants_animation_frame();
        if !self.needs_present {
            if animating {
                self.window.request_redraw();
            }
            return;
        }
        if let Err(e) = self.renderer.prepare(
            &gpu.device,
            &gpu.queue,
            self.screen.display_list(),
            text,
            viewport,
        ) {
            log::error!("{e}");
            return;
        }
        let frame = match self.surface.acquire(&gpu.device) {
            Ok(frame) => frame,
            Err(AcquireError::Retry) => {
                crate::app::retry_unless_occluded(&self.window);
                return;
            }
            Err(AcquireError::SurfaceLost) => {
                if let Ok(surface) = instance.create_surface(self.window.clone()) {
                    self.surface.replace_surface(&gpu.device, surface);
                }
                self.window.request_redraw();
                return;
            }
        };
        let view = self.surface.view(&frame);
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        if let Err(e) = self
            .renderer
            .encode(&mut encoder, &view, self.screen.background())
        {
            log::error!("{e}");
            return;
        }
        gpu.queue.submit([encoder.finish()]);
        self.window.pre_present_notify();
        gpu.queue.present(frame);
        self.renderer.end_frame();
        self.needs_present = false;
        if animating {
            self.window.request_redraw();
        }
    }

    pub fn set_system_appearance(&mut self, theme: winit::window::Theme) {
        self.screen.set_system_appearance(appearance(theme));
        self.window.request_redraw();
    }
}

pub fn appearance(theme: winit::window::Theme) -> noa_gpui_core::Appearance {
    match theme {
        winit::window::Theme::Dark => noa_gpui_core::Appearance::Dark,
        winit::window::Theme::Light => noa_gpui_core::Appearance::Light,
    }
}
