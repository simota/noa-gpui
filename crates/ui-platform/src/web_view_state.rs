//! The view state kept in the browser's `localStorage` between visits (see
//! [`crate::App::autosave_view_state_in_browser`]).

use noa_gpui_core::ViewState;
use web_sys::Storage;

pub(crate) struct BrowserViewState {
    key: String,
    /// The text last read or written, so an unchanged state is not written again.
    saved: String,
}

impl BrowserViewState {
    /// The state saved under `key`; empty on the first visit, or where the page may not
    /// use storage (storage turned off, some private windows), which is logged.
    pub(crate) fn load(key: String) -> (Self, ViewState) {
        let saved = match storage() {
            Ok(storage) => storage.get_item(&key).ok().flatten().unwrap_or_default(),
            Err(e) => {
                log::warn!("view state not read: {e}");
                String::new()
            }
        };
        let state = ViewState::parse(&saved);
        (Self { key, saved }, state)
    }

    /// Write `state` unless it is what was read or written last. A full or refused
    /// storage is logged; the page goes on without it.
    pub(crate) fn save(&mut self, state: &ViewState) {
        let text = state.to_text();
        if text == self.saved {
            return;
        }
        let written = storage().and_then(|storage| {
            storage
                .set_item(&self.key, &text)
                .map_err(|e| format!("{e:?}"))
        });
        match written {
            Ok(()) => self.saved = text,
            Err(e) => log::warn!("view state not saved: {e}"),
        }
    }
}

fn storage() -> Result<Storage, String> {
    let window = web_sys::window().ok_or("no window")?;
    // Throws where the page may not use storage.
    window
        .local_storage()
        .map_err(|e| format!("{e:?}"))?
        .ok_or_else(|| "the browser has no local storage".to_owned())
}
