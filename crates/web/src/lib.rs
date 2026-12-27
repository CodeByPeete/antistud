//! The part editor as a page: its places, what is drawn in them, and the ways to files and background work.
#![cfg(target_arch = "wasm32")]

mod app;
mod controls;
mod device;
mod files;
mod folder;
mod library;
mod overlays;
mod panels;
mod projects;
mod review;
mod safety;
mod settings;
mod shell;
mod text;
mod views;
mod welcome;
mod window;
mod words;
mod work;

use wasm_bindgen::prelude::wasm_bindgen;

/// What the program is called.
const NAME: &str = "Part editor";

/// Shows the app in the element `main`.
#[wasm_bindgen]
pub fn start_page() {
    console_error_panic_hook::set_once();
    if cfg!(debug_assertions) {
        let settings = tracing_wasm::WASMLayerConfigBuilder::new().set_max_level(tracing::Level::DEBUG).build();
        tracing_wasm::set_as_global_default_with_config(settings);
    }
    dioxus::web::launch::launch_cfg(shell::Shell, dioxus::web::Config::new());
}

/// Does packed work, in a worker beside the page. Both texts are JSON.
#[wasm_bindgen]
pub fn do_job(job: &str) -> Option<String> {
    work::do_packed(job)
}
