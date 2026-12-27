//! What stays for the next time in the browser, and settings as files.

use dioxus::prelude::*;
use editor::{OwnColours, Settings};
use js_sys::Uint8Array;
use wasm_bindgen_futures::spawn_local;
use web_sys::Storage;

use crate::app::App;
use crate::device::{self, Chosen, failure};
use crate::words;

/// The name under which the browser keeps the settings.
const NAME: &str = "settings";
/// The same for what went wrong.
const FAILURES: &str = "failures";
/// So many failures are kept.
const MOST_FAILURES: usize = 100;

fn storage() -> Option<Storage> {
    web_sys::window()?.local_storage().ok()?
}

/// A short text that the browser keeps.
pub fn read_text(name: &str) -> Option<String> {
    storage()?.get_item(name).ok()?
}

/// Lets the browser keep a short text.
pub fn write_text(name: &str, text: &str) {
    if storage().is_none_or(|storage| storage.set_item(name, text).is_err()) {
        tracing::warn!(name, "the browser doesn't keep this");
    }
}

/// What was chosen the last time.
pub fn load() -> Settings {
    read_text(NAME).and_then(|text| Settings::read(text.as_bytes())).unwrap_or_default()
}

/// What went wrong the last times.
pub fn load_failures() -> Vec<String> {
    read_text(FAILURES).and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

/// Keeps the settings whenever they change, and lets the page look like them.
pub fn use_kept(mut app: App) {
    // Windows have the same settings, but each has its own places.
    use_hook(|| {
        device::hear("storage", move |event: web_sys::StorageEvent| {
            if event.key().as_deref() == Some(NAME) {
                follow(app);
            }
        });
    });
    use_effect(move || {
        let places = app.viewing.read().places;
        if !app.is_second && app.settings.peek().places != places {
            app.settings.write().places = places;
        }
    });
    use_effect(move || {
        let settings = app.settings.read();
        write_text(NAME, &settings.write());
        if app.editor.peek().author != settings.author {
            app.editor.write().author = settings.author.clone();
        }
        if let Some(root) = web_sys::window().and_then(|window| window.document()?.document_element()) {
            let theme = tools::SettingValue::write(&settings.appearance);
            // These names and values are always allowed.
            let _ = root.set_attribute("data-theme", &theme);
            let _ = root.set_attribute("style", &format!("--icon: {}px", settings.icon_size));
        }
    });
    let language = use_memo(move || app.settings.read().language.clone());
    use_effect(move || spawn_local(words::use_language(app, language())));
    use_effect(move || {
        let failures = app.failures.read();
        let last = &failures[failures.len().saturating_sub(MOST_FAILURES)..];
        write_text(FAILURES, &serde_json::to_string(last).unwrap_or_default());
    });
}

/// Takes over what was chosen in another window.
fn follow(mut app: App) {
    let mut settings = load();
    let (places, project) = (app.viewing.peek().places, app.settings.peek().project.clone());
    if !app.is_second {
        settings.places = places;
    }
    if *app.settings.peek() == settings {
        return;
    }
    let other = settings.project.clone();
    app.settings.set(settings);
    if app.is_second && other != project {
        spawn_local(async move {
            app.use_project(&other).await;
        });
    }
}

/// Gives the settings to the user as a file.
pub fn save_file(app: App) {
    let content = app.settings.peek().write();
    device::download("part-editor-settings.json", Uint8Array::from(content.as_bytes()));
}

async fn choose(app: App, endings: &str) -> Option<Chosen> {
    match device::pick(endings, false).await {
        Ok(files) => Chosen::read(&files)?.into_iter().next(),
        Err(error) => {
            app.fail(failure(&error));
            None
        }
    }
}

/// Takes settings from a file, also from one of the original program.
pub async fn load_file(mut app: App) {
    let Some(file) = choose(app, ".json,.gz").await else { return };
    let Some(settings) = Settings::read(&file.content) else {
        return app.fail(format!("There are no settings in {}", file.name));
    };
    // The files that are open and where they are belong to this device.
    let (project, recent) = {
        let own = app.settings.peek();
        (own.project.clone(), own.recent.clone())
    };
    app.settings.set(Settings { project, recent, is_set_up: true, ..settings });
    app.say(format!("The settings of {} are in use", file.name));
}

/// Gives the own colours to the user as a file.
pub fn save_palette(app: App) {
    device::download("colours.dat", Uint8Array::from(&app.settings.peek().palette.to_file()[..]));
}

/// Takes own colours from a file.
pub async fn load_palette(mut app: App) {
    let Some(file) = choose(app, ".dat").await else { return };
    let palette = OwnColours::from_file(&file.content);
    if palette == OwnColours::from_file(&[]) {
        return app.fail(format!("There are no colours in {}", file.name));
    }
    app.settings.write().palette = palette;
}

/// Gives everything its usual value again, after asking. Parts and projects stay.
pub async fn reset(mut app: App) {
    let text = "Your name, keys, colours and look are asked for or chosen again. Parts and projects stay.";
    if app.ask("Reset all settings?", text, &["Reset", "Cancel"]).await == Some(0) {
        let project = app.settings.peek().project.clone();
        app.settings.set(Settings { project, ..Settings::default() });
    }
}
