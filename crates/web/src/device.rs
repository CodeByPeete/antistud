use editor::StoreError;
use js_sys::{Array, Reflect, Uint8Array};
use wasm_bindgen::prelude::*;
use web_sys::{FileSystemDirectoryHandle, FileSystemFileHandle};

#[wasm_bindgen(module = "/js/device.js")]
extern "C" {
    #[wasm_bindgen(catch)]
    pub async fn files(folder: &FileSystemDirectoryHandle) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = folderIn)]
    pub async fn folder_in(folder: &FileSystemDirectoryHandle, path: &str, create: bool) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = removeFolder)]
    pub async fn remove_folder(folder: &FileSystemDirectoryHandle, name: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    pub async fn read(file: &FileSystemFileHandle) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    pub async fn write(file: &FileSystemFileHandle, content: Uint8Array) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = pathIn)]
    pub async fn path_in(folder: &FileSystemDirectoryHandle, handle: &JsValue) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = isAllowed)]
    pub async fn is_allowed(handle: &JsValue, ask: bool) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    pub async fn own() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = canPickFiles)]
    pub fn can_pick_files() -> bool;
    #[wasm_bindgen(js_name = canPickFolders)]
    pub fn can_pick_folders() -> bool;
    #[wasm_bindgen(catch)]
    pub async fn pick(endings: &str, many: bool) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    pub async fn dropped(event: &JsValue) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = pickFolder)]
    pub async fn pick_folder() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = pickNew)]
    pub async fn pick_new(name: &str) -> Result<JsValue, JsValue>;
    pub fn download(name: &str, content: Uint8Array);
    #[wasm_bindgen(catch)]
    pub async fn remember(name: &str, handle: &JsValue) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    pub async fn forget(name: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    pub async fn remembered(name: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = allRemembered)]
    pub async fn all_remembered() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    pub async fn fetched(path: &str, stays: bool) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = isKept)]
    pub async fn is_kept(path: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = keepOnly)]
    pub async fn keep_only(beginnings: Array) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    pub async fn persist() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = openWindow)]
    pub async fn open_window(address: &str, name: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    pub async fn print() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    pub async fn hold(name: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    pub async fn held() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    pub async fn watch(folder: &FileSystemDirectoryHandle, changed: &JsValue) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = onOpened)]
    pub fn on_opened(opened: &JsValue);
}

/// A file that somebody chose.
#[derive(Clone, Debug)]
pub struct Chosen {
    pub name: String,
    pub content: Vec<u8>,
    /// Where it can be written, if the browser allows that.
    pub handle: Option<FileSystemFileHandle>,
}

impl Chosen {
    /// Reads what `pick` and its like give. Nothing if the user changed their mind.
    pub fn read(files: &JsValue) -> Option<Vec<Self>> {
        let file = |file: JsValue| {
            let file: Array = file.dyn_into().ok()?;
            let handle = file.get(2);
            Some(Self {
                name: file.get(0).as_string()?,
                content: Uint8Array::new(&file.get(1)).to_vec(),
                handle: (!handle.is_undefined()).then(|| handle.unchecked_into()),
            })
        };
        Some(files.dyn_ref::<Array>()?.iter().filter_map(file).collect())
    }
}

/// Texts out of a list.
pub fn texts(list: &JsValue) -> Vec<String> {
    list.dyn_ref::<Array>().into_iter().flat_map(Array::iter).filter_map(|text| text.as_string()).collect()
}

/// What the browser says went wrong.
pub fn failure(error: &JsValue) -> StoreError {
    let text = |name: &str| Reflect::get(error, &name.into()).ok().and_then(|value| value.as_string());
    let message = text("message").unwrap_or_else(|| "The browser gave no reason".into());
    match text("name").as_deref() {
        Some("AbortError" | "NotAllowedError" | "NoModificationAllowedError" | "SecurityError") => {
            StoreError::Forbidden(message)
        }
        Some("NotFoundError" | "TypeMismatchError") => StoreError::Missing(message),
        Some("QuotaExceededError") => StoreError::Failed("There is no space left on this device".into()),
        _ => StoreError::Failed(message),
    }
}

/// Hears something that happens to the whole window, as long as it is there.
pub fn hear<E: JsCast + 'static>(name: &str, act: impl Fn(E) + 'static) {
    let act = Closure::<dyn Fn(web_sys::Event)>::new(move |event: web_sys::Event| act(event.unchecked_into()));
    if let Some(window) = web_sys::window() {
        // It only fails for things that are no functions.
        let _ = window.add_event_listener_with_callback(name, act.into_js_value().unchecked_ref());
    }
}
