mod finder;
mod header;
mod lines;
mod problems;

use std::sync::Arc;

use dioxus::prelude::*;
use editor::Tab;
use ldraw::Issue;

use crate::app::{App, use_app, use_viewing};
use crate::controls::{IconButton, Tabs};
use finder::Finder;
use header::HeaderForm;
use lines::Writer;
use problems::Problems;

/// What is wrong with a part, for components.
#[derive(Clone)]
struct Issues(Arc<[Issue]>);

impl PartialEq for Issues {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

const TABS: [(Tab, &str); 3] = [(Tab::Text, "Text"), (Tab::Header, "Header"), (Tab::Problems, "Problems")];

/// What is written in the part: its lines, its header and what is wrong.
#[component]
pub fn TextPlace() -> Element {
    let mut app = use_app();
    let writer = use_context_provider(|| Writer::new(app));
    let issues = use_memo(move || Issues(app.editor.read().issues()));
    let writing = use_viewing(|viewing| viewing.writing);
    let size = use_viewing(|viewing| viewing.places.text_size);
    use_effect({
        let writer = writer.clone();
        move || {
            writer.follow(&app.editor.read(), &issues.read().0);
            if let Some(show) = writing.read().show {
                writer.show(show);
                app.viewing.write().writing.show = None;
            }
        }
    });
    use_effect({
        let writer = writer.clone();
        move || {
            size.read();
            writer.measure();
        }
    });
    let mount = move |event: Event<MountedData>| {
        if let Some(parent) = event.downcast::<web_sys::Element>() {
            writer.mount(parent);
            writer.follow(&app.editor.peek(), &issues.peek().0);
        }
    };
    let choose = move |at: usize| {
        app.viewing.with_mut(|viewing| (viewing.writing.tab, viewing.places.text) = (TABS[at].0, true));
    };
    let tab = writing.read().tab;
    let count = issues.read().0.len();
    rsx! {
        section { class: "text",
            div { class: "tabs-line",
                Tabs {
                    label: "What is written",
                    names: TABS.map(|(_, name)| name.to_owned()).to_vec(),
                    counts: vec![0, 0, count],
                    chosen: TABS.iter().position(|(other, _)| *other == tab).unwrap_or_default(),
                    onchoose: choose,
                }
                if tab == Tab::Text {
                    Place {}
                    div { class: "tabs", role: "toolbar", aria_label: "For the text",
                        for (id, name) in BUTTONS {
                            if let Some(command) = editor::commands().find(|command| command.id == id) {
                                button { key: "{id}", title: command.title, onclick: move |_| app.run(id), "{name}" }
                            }
                        }
                    }
                }
                IconButton { icon: "panel-bottom", label: "Show or hide the text", onclick: move |()| app.run("text") }
            }
            if let Some(search) = writing.read().search.filter(|_| tab == Tab::Text) {
                Finder { key: "{search}" }
            }
            div { class: "lines", hidden: tab != Tab::Text, style: "--size: {1.0 + f64::from(size()) / 2.0}", onmounted: mount }
            match tab {
                Tab::Text => rsx! {},
                Tab::Header => rsx! { HeaderForm { issues: issues() } },
                Tab::Problems => rsx! { Problems { issues: issues() } },
            }
        }
    }
}

/// The commands beside the text and what is on their buttons.
const BUTTONS: [(&str, &str); 3] = [("round", "Round"), ("sort", "Sort"), ("find", "Replace")];

/// Where the cursor is, and what else to know while typing.
#[component]
fn Place() -> Element {
    let app: App = use_app();
    let writer: Writer = use_context();
    let note = use_memo(move || {
        let editor = app.editor.read();
        let part = editor.part()?;
        match part.tied_points().len() {
            _ if part.is_read_only() => Some("Read only".to_owned()),
            0 => None,
            count => Some(format!("Same point in {count} line{}", if count == 1 { "" } else { "s" })),
        }
    });
    let (line, column) = (writer.cursor)();
    rsx! {
        span { class: "place", role: "status",
            if let Some(note) = note() {
                b { "{note}" }
            }
            "{line + 1} : {column + 1}"
        }
    }
}
