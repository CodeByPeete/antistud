use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use dioxus::prelude::*;
use ldraw::{Drawn, FileKey, Kind, Layer, Library, LineId, reference_name};
use tools::Selection;
use wasm_bindgen_futures::spawn_local;

use crate::app::{App, Same, use_app};
use crate::controls::{Beside, Icon, IconButton, focus_beside};

/// How high every line of the tree is, in pixels.
const HEIGHT: f64 = 28.0;
/// So many lines are there above and below those that can be seen, so that the focus can go on to them.
const SPARE: usize = 12;

/// A group of files that can be unfolded: a library, or one kind of files in it.
type Group = (Layer, Option<Kind>);

/// A line of the tree.
#[derive(Clone, PartialEq)]
enum Entry {
    Heading(String),
    Group(Group, usize),
    File(FileKey),
    /// A file that the part uses, and the lines that do.
    Used(String, Vec<LineId>),
}

/// The files of the project, those that the part uses, and all of the library.
#[component]
pub fn Parts() -> Element {
    let app = use_app();
    let library = use_memo(move || Same(Arc::clone(app.editor.read().library())));
    let project = use_memo(move || app.settings.read().project.clone());
    let used = use_memo(move || used(app));
    let mut words = use_signal(String::new);
    let unfolded = use_signal(BTreeSet::<Group>::new);
    let mut seen = use_signal(|| (0.0, 900.0));
    let entries = use_memo(move || {
        let library = library.read();
        let words = words.read();
        if words.trim().is_empty() {
            tree(&library.0, &project.read(), &used.read(), &unfolded.read())
        } else {
            library.0.search(&words).into_iter().map(|(file, _)| Entry::File(file.clone())).collect()
        }
    });
    let entries = entries.read();
    let (top, height) = seen();
    let first = ((top / HEIGHT) as usize).saturating_sub(SPARE);
    let count = (height / HEIGHT) as usize + 2 * SPARE;
    let press = move |event: KeyboardEvent| {
        let step = match event.key() {
            Key::ArrowDown => Beside::After,
            Key::ArrowUp => Beside::Before,
            _ => return,
        };
        event.prevent_default();
        event.stop_propagation();
        focus_beside(step);
    };
    rsx! {
        div { class: "stacked",
            div { class: "input wide find",
                Icon { name: "search" }
                input {
                    aria_label: "Search the parts",
                    placeholder: "Number or name",
                    r#type: "search",
                    value: "{words}",
                    oninput: move |event| words.set(event.value()),
                }
            }
            div {
                class: "tree",
                role: "group",
                aria_label: "Parts",
                onscroll: move |event| seen.set((event.scroll_top(), f64::from(event.client_height()))),
                onresize: move |event| {
                    if let Ok(size) = event.get_content_box_size() {
                        let top = seen.peek().0;
                        seen.set((top, size.height));
                    }
                },
                onkeydown: press,
                if entries.is_empty() {
                    p { class: "note", "Nothing has this number or name." }
                }
                div { style: "height: {entries.len() as f64 * HEIGHT}px",
                    div { style: "transform: translateY({first as f64 * HEIGHT}px)",
                        for entry in entries.iter().skip(first).take(count) {
                            Line { key: "{key(entry)}", entry: entry.clone(), unfolded }
                        }
                    }
                }
            }
        }
    }
}

/// The files that the part uses, and the lines that do.
fn used(app: App) -> Vec<(String, Vec<LineId>)> {
    let editor = app.editor.read();
    let mut used: BTreeMap<String, Vec<LineId>> = BTreeMap::new();
    for line in editor.part().iter().flat_map(|part| part.document().lines()) {
        if let Some(Drawn::Reference(reference)) = Drawn::of(line.meaning()) {
            used.entry(reference.name.to_lowercase()).or_default().push(line.id());
        }
    }
    used.into_iter().collect()
}

fn key(entry: &Entry) -> String {
    match entry {
        Entry::Heading(title) => format!("heading {title}"),
        Entry::Group(group, _) => format!("group {group:?}"),
        Entry::File(file) => format!("file {file:?}"),
        Entry::Used(name, _) => format!("used {name}"),
    }
}

fn tree(library: &Library, project: &str, used: &[(String, Vec<LineId>)], unfolded: &BTreeSet<Group>) -> Vec<Entry> {
    let mut files: BTreeMap<Group, Vec<&FileKey>> = BTreeMap::new();
    let mut counts: BTreeMap<Layer, usize> = BTreeMap::new();
    for file in library.files().filter(|file| file.path.ends_with(".dat")) {
        // Whatever is in no known folder is shown among the parts.
        let kind = Kind::of_path(&file.path).unwrap_or(Kind::Part);
        files.entry((file.layer, Some(kind))).or_default().push(file);
        *counts.entry(file.layer).or_default() += 1;
    }
    let mut entries = vec![Entry::Heading(project.to_owned())];
    let kinds = |layer| Kind::ALL.into_iter().map(move |kind| (layer, Some(kind)));
    let entry = |file: &&FileKey| Entry::File((*file).clone());
    for group in kinds(Layer::Project) {
        entries.extend(files.get(&group).into_iter().flatten().map(entry));
    }
    if !used.is_empty() {
        entries.push(Entry::Heading("Used in this part".into()));
        entries.extend(used.iter().map(|(name, lines)| Entry::Used(name.clone(), lines.clone())));
    }
    entries.push(Entry::Heading("Library".into()));
    for layer in [Layer::Unofficial, Layer::Official] {
        entries.push(Entry::Group((layer, None), counts.get(&layer).copied().unwrap_or_default()));
        for group in kinds(layer).filter(|_| unfolded.contains(&(layer, None))) {
            let Some(files) = files.get(&group) else { continue };
            entries.push(Entry::Group(group, files.len()));
            if unfolded.contains(&group) {
                entries.extend(files.iter().map(entry));
            }
        }
    }
    entries
}

#[component]
fn Line(entry: Entry, unfolded: Signal<BTreeSet<Group>>) -> Element {
    let app = use_app();
    match entry {
        Entry::Heading(title) => rsx! { h3 { "{title}" } },
        Entry::Group(group, count) => {
            let (layer, kind) = group;
            let title =
                kind.map_or(if layer == Layer::Official { "Official parts" } else { "Unofficial parts" }, Kind::title);
            let is_open = unfolded.read().contains(&group);
            let mut unfolded = unfolded;
            rsx! {
                button {
                    class: if kind.is_some() { "row inner" } else { "row" },
                    aria_expanded: is_open,
                    onclick: move |_| {
                        let mut unfolded = unfolded.write();
                        if !unfolded.remove(&group) {
                            unfolded.insert(group);
                        }
                    },
                    Icon { name: if kind.is_none() { "folder" } else { "fold" } }
                    span { "{title}" }
                    small { "{count}" }
                }
            }
        }
        Entry::File(file) => rsx! { FileLine { file } },
        Entry::Used(name, lines) => {
            let count = lines.len();
            let select = move |_| {
                let selection = Selection { lines: lines.iter().copied().collect(), ..Selection::default() };
                app.change(|editor| editor.select(selection));
            };
            rsx! {
                div { class: "with-button",
                    button { class: "row", title: "Select it", onclick: select,
                        Icon { name: "subpart" }
                        span { translate: "no", "{name}" }
                        if count > 1 {
                            small { "{count}" }
                        }
                    }
                    IconButton {
                        icon: "open",
                        label: "Open {name}",
                        onclick: move |()| {
                            let name = name.clone();
                            spawn_local(async move { app.open_reference(&name).await });
                        },
                    }
                }
            }
        }
    }
}

/// A file with its title and whether it is open or changed. It can be carried into the view.
#[component]
fn FileLine(file: FileKey) -> Element {
    let app = use_app();
    let editor = app.editor.read();
    let open = editor.parts().iter().find(|part| part.file() == Some(&file));
    let is_shown = open.is_some_and(|open| editor.part().map(|part| part.id()) == Some(open.id()));
    let title = open.map_or_else(|| editor.library().title(&file), |open| Some(ldraw::title(open.document())));
    let title = title.unwrap_or_default().to_owned();
    let name =
        open.map_or_else(|| file.path.rsplit('/').next().unwrap_or_default().to_owned(), |open| open.name().to_owned());
    let is_lost = file.layer == Layer::Project && Kind::of_path(&file.path).is_none();
    let state = open
        .filter(|open| open.is_changed())
        .map(|open| if open.is_new() { "New, not saved yet" } else { "Not saved yet" });
    let hint = if is_lost {
        format!("{} isn't in a folder where other parts find it", file.path)
    } else {
        format!("{name}: {title}")
    };
    let carried = reference_name(&file.path);
    rsx! {
        button {
            class: if is_shown { "row file open" } else { "row file" },
            title: hint,
            aria_current: is_shown,
            onpointerdown: move |event| app.pick_up(carried.clone(), &event),
            onclick: move |_| spawn_local(app.open_file(file.clone())),
            Icon { name: if is_lost { "problem" } else { "file" } }
            span { translate: "no", "{name}" }
            small { translate: "no", "{title}" }
            if let Some(state) = state {
                i { class: "stud", title: state }
            }
        }
    }
}
