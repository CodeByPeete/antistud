use dioxus::prelude::*;
use editor::Settings;
use web_sys::Storage;

use crate::app::App;

/// The name under which the browser keeps them.
const NAME: &str = "settings";

fn storage() -> Option<Storage> {
    web_sys::window()?.local_storage().ok()?
}

/// What was chosen the last time.
pub fn load() -> Settings {
    let stored = storage().and_then(|storage| storage.get_item(NAME).ok()?);
    stored
        .and_then(|text| {
            serde_json::from_str(&text).map_err(|error| tracing::warn!(%error, "unreadable settings")).ok()
        })
        .unwrap_or_default()
}

/// Keeps the settings whenever they change.
pub fn use_kept(mut app: App) {
    use_effect(move || {
        let places = app.viewing.read().places;
        if app.settings.peek().places != places {
            app.settings.write().places = places;
        }
    });
    use_effect(move || {
        let Ok(text) = serde_json::to_string(&*app.settings.read()) else { return };
        if storage().is_none_or(|storage| storage.set_item(NAME, &text).is_err()) {
            tracing::warn!("the browser doesn't keep settings");
        }
    });
}
