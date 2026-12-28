use std::collections::BTreeMap;

use dioxus::prelude::*;
use ldraw::Drawn;

use crate::app::use_app;
use crate::controls::Row;

/// The files that the part uses.
#[component]
pub fn Parts() -> Element {
    let app = use_app();
    let editor = app.editor.read();
    let mut used: BTreeMap<&str, usize> = BTreeMap::new();
    for line in editor.part().iter().flat_map(|part| part.document().lines()) {
        if let Some(Drawn::Reference(reference)) = Drawn::of(line.meaning()) {
            *used.entry(&reference.name).or_default() += 1;
        }
    }
    rsx! {
        h3 { "Used in this part" }
        for (name, count) in used {
            Row {
                key: "{name}",
                icon: "subpart",
                text: name.to_owned(),
                note: if count > 1 { count.to_string() } else { String::new() },
                hint: "Open it",
                line: format!("1 16 0 0 0 1 0 0 0 1 0 0 0 1 {name}"),
                onclick: {
                    let name = name.to_owned();
                    move |()| app.open_by_name(&name)
                },
            }
        }
    }
}
