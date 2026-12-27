use std::cell::RefCell;
use std::collections::BTreeSet;

use dioxus::prelude::WritableExt;
use editor::StoreError;
use ldraw::{Document, FileKey, Layer, Palette};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::Response;

use crate::app::App;

/// Where the library is, seen from the page.
const PLACE: &str = "library";

/// Gets the colours and the names of all files.
pub fn start(app: App) {
    spawn_local(async move {
        let mut app = app;
        let names = async { Ok::<_, StoreError>((fetch("LDConfig.ldr").await?, fetch("files.txt").await?)) };
        match names.await {
            Ok((colours, files)) => {
                let mut editor = app.editor.write();
                editor.set_palette(Palette::read(&String::from_utf8_lossy(&colours)));
                editor.update_library(|library| {
                    let files = String::from_utf8_lossy(&files);
                    files.lines().for_each(|file| library.list(FileKey::new(Layer::Official, file)));
                });
            }
            Err(error) => app.say(format!("The parts library is missing: {error}")),
        }
    });
}

/// The content of a file of the library.
pub async fn read(path: &str) -> Result<Document, StoreError> {
    Ok(Document::read(&fetch(path).await?))
}

thread_local! {
    /// Files that are on their way.
    static ASKED: RefCell<BTreeSet<FileKey>> = const { RefCell::new(BTreeSet::new()) };
}

/// Brings files into the editor, all at once.
pub fn load(app: App, files: BTreeSet<FileKey>) {
    let new: Vec<FileKey> =
        ASKED.with_borrow_mut(|asked| files.into_iter().filter(|file| asked.insert(file.clone())).collect());
    if new.is_empty() {
        return;
    }
    spawn_local(async move {
        let mut app = app;
        let reads: Vec<_> = new.into_iter().map(|file| async { (read(&file.path).await, file) }).collect();
        let mut loaded = Vec::new();
        for read in reads {
            loaded.push(read.await);
        }
        let mut editor = app.editor.write();
        editor.update_library(|library| {
            for (content, file) in loaded {
                match content {
                    Ok(document) => library.insert(file, document),
                    Err(error) => {
                        tracing::debug!(%error, "a file of the library is missing");
                        library.remove(&file);
                    }
                }
            }
        });
    });
}

async fn fetch(path: &str) -> Result<Vec<u8>, StoreError> {
    let failed = |error: wasm_bindgen::JsValue| StoreError::Failed(format!("{error:?}"));
    let window = web_sys::window().ok_or_else(|| StoreError::Failed("no page".into()))?;
    let response = JsFuture::from(window.fetch_with_str(&format!("{PLACE}/{path}"))).await.map_err(failed)?;
    let response: Response = response.dyn_into().map_err(failed)?;
    if !response.ok() {
        return Err(StoreError::Missing(path.to_owned()));
    }
    let content = JsFuture::from(response.array_buffer().map_err(failed)?).await.map_err(failed)?;
    Ok(js_sys::Uint8Array::new(&content).to_vec())
}
