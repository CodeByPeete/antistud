use std::collections::BTreeSet;
use std::sync::Arc;

use dioxus::prelude::*;
use editor::{Keys, Span};
use ldraw::{Issue, IssueKind, Repair, Severity};
use wasm_bindgen_futures::{JsFuture, spawn_local};

use super::looks::level;
use super::show;
use crate::app::{App, use_app};
use crate::controls::Icon;

/// How many problems of a kind are shown at first, and how many more each time.
const MOST: usize = 100;

/// A longer list of one kind begins closed.
const FEW: usize = 8;

/// What is wrong with the part, with a way to repair it.
#[component]
pub fn Problems(issues: Arc<[Issue]>) -> Element {
    let app = use_app();
    if app.editor.read().part().is_none() {
        return rsx! { p { class: "note", "Open a part to begin." } };
    }
    let count = |severity: Severity| {
        let count = issues.iter().filter(|issue| issue.kind.severity() == severity).count();
        (count > 0).then(|| format!("{count} {}{}", level(severity), if count == 1 { "" } else { "s" }))
    };
    let counts = [Severity::Error, Severity::Warning, Severity::Hint].into_iter().filter_map(count);
    let counts = counts.collect::<Vec<_>>().join(", ");
    let kinds: BTreeSet<(Severity, IssueKind)> =
        issues.iter().map(|issue| (issue.kind.severity(), issue.kind)).collect();
    rsx! {
        div { class: "text-panel",
            if issues.is_empty() {
                div { class: "row",
                    Icon { name: "ok" }
                    span { "No problems" }
                }
            } else {
                div { class: "problem-counts",
                    span { role: "status", "{counts}" }
                    button { class: "text-action", title: "Everything that can be repaired without a loss", onclick: move |_| app.run("fix-all"), "Fix all" }
                    button { class: "text-action",
                        title: "The list as text, for other programs",
                        onclick: {
                            let issues = issues.clone();
                            move |_| {
                                let text = app.editor.peek().describe(&issues);
                                spawn_local(copy(app, text));
                            }
                        },
                        "Copy"
                    }
                }
            }
            for (_, kind) in kinds {
                Kind { key: "{kind:?}", kind, issues: issues.clone() }
            }
        }
    }
}

/// All problems of one kind. If there are several, a line above them stands for all.
#[component]
fn Kind(kind: IssueKind, issues: Arc<[Issue]>) -> Element {
    let app = use_app();
    let own: Vec<Issue> = issues.iter().filter(|issue| issue.kind == kind).cloned().collect();
    let mut is_open = use_signal(|| own.len() <= FEW);
    let mut most = use_signal(|| MOST);
    if let [only] = &own[..] {
        return rsx! { Problem { issue: only.clone() } };
    }
    let shown = if is_open() { own.len().min(most()) } else { 0 };
    let rest = own.len() - shown;
    let lines = own.clone();
    let inspect = move |_| {
        app.change(|editor| editor.inspect(&lines));
    };
    rsx! {
        div { class: "row problem level-{level(kind.severity())}",
            button { class: "problem-go", aria_expanded: is_open(), onclick: move |_| is_open.toggle(),
                Icon { name: "problem" }
                small { "{own.len()} ×" }
                span { {kind.words().replace("{}", "…")} }
            }
            button { class: "text-action", title: "Select all lines with it", onclick: inspect, "Select" }
            FixButton { issues: own.clone() }
        }
        div { class: "problem-group", hidden: !is_open(),
            for issue in own.iter().take(shown) {
                Problem { key: "{issue.line:?} {issue.detail:?}", issue: issue.clone() }
            }
            if rest > 0 {
                button { class: "row", onclick: move |_| most += MOST, "{rest} more" }
            }
        }
    }
}

#[component]
fn Problem(issue: Issue) -> Element {
    let app = use_app();
    let editor = app.editor.read();
    let Some(part) = editor.part() else { return rsx! {} };
    let document = part.document();
    let position = issue.line.and_then(|line| document.position(line));
    let number = position.map(|position| (position + 1).to_string()).unwrap_or_default();
    // Without a line it is about the beginning.
    let position = position.unwrap_or_default();
    let end = issue.line.and_then(|line| document.line(line)).map_or(0, |line| line.text().len());
    rsx! {
        div { class: "row problem level-{level(issue.kind.severity())}",
            button { class: "problem-go", title: "Go to the line", onclick: move |_| show(app, Span::within(position, 0..end), Keys::Text),
                Icon { name: "problem" }
                small { "{number}" }
                span { "{issue.words(document)}" }
            }
            FixButton { issues: vec![issue.clone()] }
        }
    }
}

/// Repairs problems of one kind.
#[component]
fn FixButton(issues: Vec<Issue>) -> Element {
    let app = use_app();
    let Some(repair) = issues.first().map(|issue| issue.kind.repair()) else { return rsx! {} };
    let Some(words) = repair.words() else { return rsx! {} };
    let count = issues.len();
    let label = if count == 1 { words.to_owned() } else { format!("{words}, all {count}") };
    let hint = if matches!(repair, Repair::Loses(_)) { "Something of the part is gone then" } else { "" };
    let fix = move |_| match app.change(|editor| editor.fix(&issues)) {
        Some(1) => app.say_done("Problem fixed"),
        Some(count) => app.say_done(format!("{count} problems fixed")),
        None => {}
    };
    rsx! {
        button { class: "text-action", title: hint, onclick: fix, "{label}" }
    }
}

async fn copy(app: App, text: String) {
    let Some(window) = web_sys::window() else { return };
    let written = JsFuture::from(window.navigator().clipboard().write_text(&text)).await;
    app.say(if written.is_ok() { "Copied" } else { "The browser doesn't allow copying" });
}
