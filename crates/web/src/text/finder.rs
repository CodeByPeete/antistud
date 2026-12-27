use dioxus::prelude::*;
use editor::{Editor, Keys, Query, Show, Span};
use ldraw::Document;

use super::lines::Writer;
use crate::app::{App, use_app};
use crate::controls::IconButton;

/// Finds text and puts other text in its place.
#[component]
pub fn Finder() -> Element {
    let mut app = use_app();
    let writer: Writer = use_context();
    let mut query = use_signal(|| {
        let selected = writer.selection();
        let is_part_of_line = selected.start.line == selected.end.line;
        let editor = app.editor.peek();
        let line = editor.part().and_then(|part| part.document().line_at(selected.start.line));
        let text = line.filter(|_| is_part_of_line).map(|line| line.text());
        let text = text.and_then(|text| text.get(selected.start.column..selected.end.column));
        Query { find: text.unwrap_or_default().to_owned(), ..Query::default() }
    });
    let count = use_memo(move || {
        let editor = app.editor.read();
        editor.part().map_or(0, |part| query.read().replace_all(part.document()).1)
    });
    let selection = {
        let writer = writer.clone();
        use_callback(move |()| writer.selection())
    };
    let mut go = move |backward: bool| {
        query.write().backward = backward;
        next(app, &query.peek(), selection.call(()));
    };
    let replace = move |goes_on: bool| {
        let query = Query { backward: false, ..query.peek().clone() };
        let from = selection.call(());
        match app.change(|editor| editor.replace(&query, from)) {
            Some(Some(new)) if goes_on => next(app, &query, new),
            Some(Some(new)) => show(app, new),
            Some(None) => next(app, &query, from),
            None => {}
        }
    };
    let replace_all = move |_| {
        if let Some(count) = app.change(|editor: &mut Editor| editor.replace_all(&query.peek())) {
            app.say_done(format!("{count} replaced"));
        }
    };
    let close = {
        let writer = writer.clone();
        move || {
            app.viewing.write().writing.search = None;
            writer.focus();
        }
    };
    let press = {
        let mut close = close.clone();
        move |event: KeyboardEvent| {
            if event.key() == Key::Escape {
                close();
            }
        }
    };
    let found = match count() {
        _ if query.read().find.is_empty() => String::new(),
        0 => "Nothing found".into(),
        count => format!("{count} found"),
    };
    let is_empty = count() == 0;
    rsx! {
        div { class: "finder", role: "search", onkeydown: press,
            label { class: "input",
                input {
                    r#type: "text",
                    aria_label: "Find",
                    placeholder: "Find",
                    value: "{query.read().find}",
                    onmounted: move |event| async move { drop(event.set_focus(true).await) },
                    oninput: move |event| {
                        query.with_mut(|query| (query.find, query.backward) = (event.value(), false));
                        next(app, &query.peek(), Span { end: selection.call(()).start, ..selection.call(()) });
                    },
                    onkeydown: move |event| if event.key() == Key::Enter { go(event.modifiers().shift()) },
                }
                small { role: "status", "{found}" }
            }
            label { class: "input",
                input {
                    r#type: "text",
                    aria_label: "Replace with",
                    placeholder: "Replace with",
                    oninput: move |event| query.write().replacement = event.value(),
                    onkeydown: move |event| if event.key() == Key::Enter { replace(true) },
                }
            }
            div { class: "finder-buttons",
                button { aria_pressed: query.read().exact_case, title: "Capital and small letters are different",
                    onclick: move |_| query.with_mut(|query| query.exact_case = !query.exact_case), "Aa" }
                button { aria_pressed: query.read().within.is_some(), title: "Only in the lines that are selected now",
                    onclick: move |_| {
                        let lines = selection.call(());
                        query.with_mut(|query| query.within = match query.within {
                            Some(_) => None,
                            None => Some(lines.start.line..lines.end.line + 1),
                        });
                    }, "In selection" }
                button { disabled: is_empty, title: "Shift+Enter", onclick: move |_| go(true), "Previous" }
                button { disabled: is_empty, title: "Enter", onclick: move |_| go(false), "Next" }
                button { disabled: is_empty, onclick: move |_| replace(false), "Replace" }
                button { disabled: is_empty, title: "Enter in \"Replace with\"", onclick: move |_| replace(true), "Replace and next" }
                button { disabled: is_empty, onclick: replace_all, "Replace all" }
            }
            IconButton { icon: "close", label: "Close the search", keys: "Escape", onclick: { let mut close = close.clone(); move |()| close() } }
        }
    }
}

/// Goes to the next match, and from the last one to the first.
fn next(app: App, query: &Query, from: Span) {
    let find =
        |document: &Document| query.next(document, from).or_else(|| query.next(document, query.restart(document)));
    let found = app.editor.peek().part().and_then(|part| find(part.document()));
    if let Some(found) = found {
        show(app, found);
    }
}

fn show(mut app: App, span: Span) {
    app.change(|editor| editor.put_cursor(span.start.line..span.start.line + 1, span.end.column));
    app.viewing.write().writing.show = Some(Show { span, keys: Keys::Stay });
}
