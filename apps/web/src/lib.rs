//! Built twice, once with `webgpu` and once with `webgl2`. `index.html` loads the
//! WebGPU build when an adapter is available and falls back to the WebGL2 build on a
//! fresh canvas when that fails. [`start`] rejects if the GPU cannot be initialized,
//! which triggers the fallback.

#[cfg(target_arch = "wasm32")]
mod web {
    use demo::{Config, GpuContext, wgpu};
    use wasm_bindgen::prelude::*;

    #[cfg(all(feature = "webgpu", feature = "webgl2"))]
    compile_error!("build the web app with exactly one of the `webgpu` or `webgl2` features");

    #[cfg(feature = "webgpu")]
    const BACKENDS: wgpu::Backends = wgpu::Backends::BROWSER_WEBGPU;
    #[cfg(feature = "webgl2")]
    const BACKENDS: wgpu::Backends = wgpu::Backends::GL;

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = ["window", "location"], js_name = assign)]
        fn open_address(url: &str);
    }

    fn demo_options(query: &str) -> impl Iterator<Item = &str> {
        query
            .trim_start_matches('?')
            .split('&')
            .filter(|p| !p.starts_with("view-state="))
    }

    #[wasm_bindgen(getter_with_clone)]
    pub struct RejectedParameter {
        pub parameter: String,
        pub value: String,
        pub expected: String,
    }

    #[wasm_bindgen]
    pub fn rejected_parameter(query: &str) -> Option<RejectedParameter> {
        let rejected = Config::parse(demo_options(query)).err()?;
        Some(RejectedParameter {
            expected: rejected.accepted(&["view-state"]),
            parameter: rejected.key,
            value: rejected.value,
        })
    }

    /// `query` is `location.search`: the demo's options (see `demo::Config::parse`),
    /// and `view-state=off|NAME` for the view state kept in the browser between
    /// visits. `font` is a font for the characters the bundled Latin font lacks
    /// (Japanese), if the loader could fetch one: the Web has no system fonts to fall
    /// back to.
    #[wasm_bindgen]
    pub async fn start(
        canvas: web_sys::HtmlCanvasElement,
        query: String,
        font: Option<Vec<u8>>,
    ) -> Result<(), JsValue> {
        console_error_panic_hook::set_once();
        let _ = console_log::init_with_level(log::Level::Info);

        let pairs: Vec<&str> = query.trim_start_matches('?').split('&').collect();
        // `view-state=off` forgets the arrangement; `view-state=NAME` keeps it under
        // its own name. By default each scene keeps its own.
        let view_state = pairs.iter().find_map(|p| p.strip_prefix("view-state="));
        let scene = pairs
            .iter()
            .find_map(|p| p.strip_prefix("scene="))
            .unwrap_or("ui");
        let config =
            Config::parse(demo_options(&query)).map_err(|e| JsValue::from_str(&e.to_string()))?;

        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        descriptor.backends = BACKENDS;
        let instance = wgpu::Instance::new(descriptor);
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas.clone()))
            .map_err(|e| JsValue::from_str(&format!("create surface: {e}")))?;
        let ctx = GpuContext::new(&instance, surface, canvas.width(), canvas.height())
            .await
            .map_err(|e| JsValue::from_str(&e.to_string()))?;

        let address = query.clone();
        let mut app = demo::app_with_gpu(config, instance, ctx, canvas, move |scene| {
            open_address(&format!("?{}", demo::query_for_scene(&address, scene)));
        });
        if let Some(font) = font {
            app = app.with_font(font);
        }
        if view_state != Some("off") {
            let name = view_state.unwrap_or(scene);
            app = app.autosave_view_state_in_browser(format!("noa-gpui-demo.{name}"));
        }
        app.spawn().map_err(|e| JsValue::from_str(&e.to_string()))
    }
}
