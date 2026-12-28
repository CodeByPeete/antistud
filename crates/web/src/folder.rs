use std::cell::RefCell;
use std::collections::HashMap;

use dioxus::prelude::{ReadableExt, WritableExt};
use editor::{PartId, StoreError};
use js_sys::{Array, Function, Promise, Reflect};
use ldraw::Document;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{DataTransfer, DataTransferItem, File, FileSystemFileHandle, FileSystemWritableFileStream};

use crate::app::App;

thread_local! {
    /// The files of open parts that the user allowed to write.
    static FILES: RefCell<HashMap<PartId, FileSystemFileHandle>> = RefCell::new(HashMap::new());
}

/// Lets the user choose parts and opens them.
pub async fn open(app: App) {
    match choose().await {
        Ok(files) => {
            for file in files {
                match content(&file).await {
                    Ok(bytes) => open_file(app, file, &bytes),
                    Err(error) => app.say(error.to_string()),
                }
            }
        }
        Err(StoreError::Forbidden(_)) => {} // The user closed the window.
        Err(error) => app.say(error.to_string()),
    }
}

/// Lets the user choose a picture and shows it behind the part.
pub async fn choose_picture(app: App) {
    let read = async {
        let file = choose().await?.into_iter().next();
        let file = file.ok_or_else(|| StoreError::Forbidden("Nothing was chosen".into()))?;
        Ok((file.name(), content(&file).await?))
    };
    match read.await {
        Ok((name, content)) => {
            app.change(|editor| editor.use_picture(&name, &content));
        }
        Err(StoreError::Forbidden(_)) => {} // The user closed the window.
        Err(error) => app.say(error.to_string()),
    }
}

/// The first part among dropped files.
pub fn part_in(dropped: &DataTransfer) -> Option<DataTransferItem> {
    let items = dropped.items();
    let is_part = |item: &DataTransferItem| {
        item.get_as_file().ok().flatten().is_some_and(|file| file.name().to_lowercase().ends_with(".dat"))
    };
    (0..items.length()).filter_map(|at| items.get(at)).find(is_part)
}

/// Opens a dropped file. The browser gives it only as long as nobody has waited for something else.
pub fn open_dropped(app: App, item: &DataTransferItem) -> impl Future<Output = ()> + use<> {
    let file = item.get_as_file().ok().flatten();
    // Browsers without this only let the file be read.
    let handle = Reflect::get(item, &"getAsFileSystemHandle".into()).and_then(JsCast::dyn_into::<Function>);
    let handle = handle.and_then(|get| get.call0(item)?.dyn_into::<Promise>());
    async move {
        let handle = match handle {
            Ok(handle) => JsFuture::from(handle).await.ok().and_then(|handle| handle.dyn_into().ok()),
            Err(_) => None,
        };
        let Some(file) = file else { return };
        match (handle, read(&file).await) {
            (Some(handle), Ok(bytes)) => open_file(app, handle, &bytes),
            (None, Ok(bytes)) => drop(app.open(file.name(), None, Document::read(&bytes))),
            (_, Err(error)) => app.say(error.to_string()),
        }
    }
}

fn open_file(app: App, file: FileSystemFileHandle, bytes: &[u8]) {
    let part = app.open(file.name(), None, Document::read(bytes));
    FILES.with_borrow_mut(|files| files.insert(part, file));
}

/// Writes a part into its file.
pub async fn save(mut app: App, part: PartId) {
    let file = FILES.with_borrow(|files| files.get(&part).cloned());
    let document = app.editor.peek().parts().iter().find(|open| open.id() == part).map(|open| open.document().clone());
    let (Some(file), Some(document)) = (file, document) else {
        app.say("This part has no file yet");
        return;
    };
    match write(&file, &document.write()).await {
        Ok(()) => {
            app.editor.write().note_saved(part, document);
            app.say("Saved");
        }
        Err(error) => app.say(error.to_string()),
    }
}

async fn choose() -> Result<Vec<FileSystemFileHandle>, StoreError> {
    let window = web_sys::window().ok_or_else(|| StoreError::Failed("no page".into()))?;
    let picker: Function = Reflect::get(&window, &"showOpenFilePicker".into())
        .and_then(JsCast::dyn_into)
        .map_err(|_| StoreError::Failed("This browser can't open files here yet".into()))?;
    let options = js_sys::Object::new();
    let many = Reflect::set(&options, &"multiple".into(), &JsValue::TRUE);
    many.map_err(|error| failure(&error))?;
    let promise: Promise =
        picker.call1(&window, &options).and_then(JsCast::dyn_into).map_err(|error| failure(&error))?;
    let files: Array = JsFuture::from(promise).await.map_err(|error| failure(&error))?.unchecked_into();
    Ok(files.iter().map(JsCast::unchecked_into).collect())
}

async fn content(file: &FileSystemFileHandle) -> Result<Vec<u8>, StoreError> {
    let file = JsFuture::from(file.get_file()).await.and_then(JsCast::dyn_into).map_err(|error| failure(&error))?;
    read(&file).await
}

async fn read(file: &File) -> Result<Vec<u8>, StoreError> {
    let content = JsFuture::from(file.array_buffer()).await.map_err(|error| failure(&error))?;
    Ok(js_sys::Uint8Array::new(&content).to_vec())
}

/// The browser writes beside the file and puts it in place on `close`, so that a failure leaves the old content.
async fn write(file: &FileSystemFileHandle, content: &[u8]) -> Result<(), StoreError> {
    let write = async {
        let stream: FileSystemWritableFileStream = JsFuture::from(file.create_writable()).await?.dyn_into()?;
        JsFuture::from(stream.write_with_u8_array(content)?).await?;
        JsFuture::from(stream.close()).await?;
        Ok(())
    };
    write.await.map_err(|error: JsValue| failure(&error))
}

fn failure(error: &JsValue) -> StoreError {
    let text = |name: &str| Reflect::get(error, &name.into()).ok().and_then(|value| value.as_string());
    let message = text("message").unwrap_or_else(|| "The browser gave no reason".into());
    match text("name").as_deref() {
        Some("AbortError" | "NotAllowedError") => StoreError::Forbidden(message),
        Some("NotFoundError") => StoreError::Missing(message),
        _ => StoreError::Failed(message),
    }
}
