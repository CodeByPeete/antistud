//! The language of the page, see `js/words.js`. The program itself speaks English.

use wasm_bindgen::prelude::*;

use crate::app::App;
use crate::device::failure;

#[wasm_bindgen(module = "/js/words.js")]
extern "C" {
    #[wasm_bindgen(catch)]
    async fn speak(language: &str) -> Result<JsValue, JsValue>;
    /// A text of the program as the user reads it.
    pub fn said(text: &str) -> String;
}

/// Shows the page in a language from now on.
pub async fn use_language(app: App, language: String) {
    if let Err(error) = speak(&language).await {
        app.fail(failure(&error));
    }
}
