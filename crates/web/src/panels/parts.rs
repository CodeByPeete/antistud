use dioxus::prelude::*;

use crate::app::use_app;
use crate::controls::{IconButton, Row};

/// The files that the part uses.
#[component]
pub fn Parts() -> Element {
    let app = use_app();
    let editor = app.editor.read();
    let used = editor.part().map(|part| part.contents().files.clone()).unwrap_or_default();
    rsx! {
        h3 { "Used in this part" }
        for (name, count) in used {
            div { key: "{name}", class: "row-with",
            Row {
                icon: "subpart",
                text: name.clone(),
                note: if count > 1 { count.to_string() } else { String::new() },
                hint: "Open it",
                line: format!("1 16 0 0 0 1 0 0 0 1 0 0 0 1 {name}"),
                onclick: {
                    let name = name.to_owned();
                    move |()| app.open_by_name(&name)
                },
            }
            IconButton {
                icon: "plus",
                label: "Add {name} once more",
                onclick: {
                    let file = name.clone();
                    move |()| app.run_with("add-subpart", &[("file".to_owned(), file.clone())].into())
                },
            }
            }
        }
    }
}
