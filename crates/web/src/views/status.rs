use dioxus::prelude::*;

use crate::app::{use_app, use_viewing};

/// Where the pointer is, and what else is worth to know.
#[component]
pub fn Status() -> Element {
    let app = use_app();
    let unit = use_viewing(|viewing| viewing.unit);
    rsx! {
        div { class: "status idle",
            button { title: "Change the unit", onclick: move |_| app.run("next-unit"), "{unit().name()}" }
        }
    }
}
