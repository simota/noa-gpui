//! Built twice, once with `webgpu` and once with `webgl2`. `index.html` loads the
//! WebGPU build when an adapter is available and falls back to the WebGL2 build on a
//! fresh canvas when that fails. [`start`] rejects if the GPU cannot be initialized,
//! which triggers the fallback.

#[cfg(any(target_arch = "wasm32", test))]
mod query {
    use demo::Config;

    #[derive(Debug, PartialEq, Eq)]
    pub struct Refused {
        pub parameter: String,
        pub value: String,
        pub expected: String,
    }

    pub struct Parsed {
        pub config: Config,
        pub scene: String,
        pub view_state: Option<String>,
    }

    fn key_value(pair: &str) -> (&str, &str) {
        let pair = pair.trim_start_matches('-');
        pair.split_once('=').unwrap_or((pair, ""))
    }

    pub fn parse_query(query: &str) -> Result<Parsed, Refused> {
        let mut demo_pairs = Vec::new();
        let mut view_state = None;
        let mut scene = "ui";
        for pair in query.trim_start_matches('?').split('&') {
            if pair.is_empty() {
                continue;
            }
            let (key, value) = key_value(pair);
            if key == "view-state" {
                if value.is_empty() {
                    return Err(Refused {
                        parameter: "view-state".to_owned(),
                        value: String::new(),
                        expected: "view-state is off or a name, such as desk".to_owned(),
                    });
                }
                view_state = Some(value.to_owned());
                continue;
            }
            if key == "scene" {
                scene = value;
            }
            demo_pairs.push(pair);
        }
        let config = Config::parse(demo_pairs).map_err(|rejected| Refused {
            expected: rejected.accepted(&["view-state"]),
            parameter: rejected.key,
            value: rejected.value,
        })?;
        Ok(Parsed {
            config,
            scene: scene.to_owned(),
            view_state,
        })
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use std::cell::RefCell;
    use std::rc::Rc;

    use demo::{GpuContext, wgpu};
    use wasm_bindgen::prelude::*;

    use crate::query::parse_query;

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

        #[wasm_bindgen(js_namespace = ["window", "location"], js_name = reload)]
        fn reload_page();

        #[wasm_bindgen(catch, js_namespace = ["window", "sessionStorage"], js_name = getItem)]
        fn session_item(key: &str) -> Result<Option<String>, JsValue>;

        #[wasm_bindgen(catch, js_namespace = ["window", "sessionStorage"], js_name = setItem)]
        fn set_session_item(key: &str, value: &str) -> Result<(), JsValue>;

        type PageTransition;

        #[wasm_bindgen(method, getter)]
        fn persisted(this: &PageTransition) -> bool;

        #[wasm_bindgen(js_namespace = window, js_name = addEventListener)]
        fn listen_for_page_transition(event: &str, listener: &Closure<dyn Fn(PageTransition)>);
    }

    const LOOK_KEY: &str = "noa-gpui-demo.look";

    fn stored_look() -> Option<String> {
        session_item(LOOK_KEY)
            .inspect_err(|e| log::warn!("look not read: {e:?}"))
            .ok()
            .map(Option::unwrap_or_default)
    }

    fn store_look(look: &str) {
        if let Err(e) = set_session_item(LOOK_KEY, look) {
            log::warn!("look not saved: {e:?}");
        }
    }

    fn reload_when_restored_with_another_look(shown: Rc<RefCell<String>>) {
        let listener = Closure::new(move |event: PageTransition| {
            if event.persisted() && stored_look().is_some_and(|stored| stored != *shown.borrow()) {
                reload_page();
            }
        });
        listen_for_page_transition("pageshow", &listener);
        listener.forget();
    }

    #[wasm_bindgen(getter_with_clone)]
    pub struct RejectedParameter {
        pub parameter: String,
        pub value: String,
        pub expected: String,
    }

    #[wasm_bindgen]
    pub fn rejected_parameter(query: &str) -> Option<RejectedParameter> {
        let refused = parse_query(query).err()?;
        Some(RejectedParameter {
            parameter: refused.parameter,
            value: refused.value,
            expected: refused.expected,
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

        let parsed = parse_query(&query).map_err(|e| {
            JsValue::from_str(&format!("{}={}: {}", e.parameter, e.value, e.expected))
        })?;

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
        let look = stored_look();
        let shown_look = Rc::new(RefCell::new(look.clone().unwrap_or_default()));
        reload_when_restored_with_another_look(shown_look.clone());
        let mut app = demo::app_with_gpu(
            parsed.config,
            instance,
            ctx,
            canvas,
            move |scene| {
                open_address(&format!("?{}", demo::query_for_scene(&address, scene)));
            },
            look.as_deref(),
            move |look| {
                store_look(look);
                shown_look.replace(look.to_owned());
            },
        );
        if let Some(font) = font {
            app = app.with_font(font);
        }
        if parsed.view_state.as_deref() != Some("off") {
            let name = parsed.view_state.as_deref().unwrap_or(&parsed.scene);
            app = app.autosave_view_state_in_browser(format!("noa-gpui-demo.{name}"));
        }
        app.spawn().map_err(|e| JsValue::from_str(&e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use demo::SceneKind;

    use crate::query::{Refused, parse_query};

    #[test]
    fn view_state_accepts_dashed_form_and_bare_view_state_explains_its_value() {
        let off = parse_query("?--view-state=off&scene=catalog").unwrap();
        assert_eq!(off.config.scene, SceneKind::Catalog);
        assert_eq!(off.view_state.as_deref(), Some("off"));

        let named = parse_query("?view-state=desk&--scene=minios").unwrap();
        assert_eq!(named.config.scene, SceneKind::MiniOs);
        assert_eq!(named.scene, "minios");
        assert_eq!(named.view_state.as_deref(), Some("desk"));

        for query in ["?view-state", "?--view-state", "?view-state="] {
            let refused = parse_query(query).err().expect(query);
            assert_eq!(
                refused,
                Refused {
                    parameter: "view-state".into(),
                    value: String::new(),
                    expected: "view-state is off or a name, such as desk".into(),
                },
                "{query}"
            );
            assert!(
                !refused.expected.contains("the options are"),
                "must not list view-state as an unknown option: {query}"
            );
        }
    }

    #[test]
    fn repeated_scene_and_extra_question_marks_are_parsed_consistently() {
        let err = parse_query("??scene=nope").err().unwrap();
        assert_eq!(
            (err.parameter.as_str(), err.value.as_str()),
            ("scene", "nope")
        );

        let err = parse_query("?scene=catalog&scene=nope").err().unwrap();
        assert_eq!(
            (err.parameter.as_str(), err.value.as_str()),
            ("scene", "nope")
        );

        let ok = parse_query("?scene=ui&scene=catalog").unwrap();
        assert_eq!(ok.config.scene, SceneKind::Catalog);
        assert_eq!(ok.scene, "catalog");
    }
}
