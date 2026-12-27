use std::collections::BTreeSet;

use dioxus::prelude::*;
use editor::{Keys, Mark, Show, Span, Tab};
use ldraw::{Issue, IssueKind, Repair, Severity};
use wasm_bindgen_futures::{JsFuture, spawn_local};

use super::Issues;
use crate::app::{App, use_app};
use crate::controls::Icon;

/// How many problems of a kind are shown at first, and how many more each time.
const MOST: usize = 100;

/// A longer list of one kind begins closed.
const FEW: usize = 8;

/// What is wrong with the part, with a way to repair it.
#[component]
pub fn Problems(issues: Issues) -> Element {
    let app = use_app();
    if app.editor.read().part().is_none() {
        return rsx! { p { class: "note", "Open a part to begin." } };
    }
    let count = |severity: Severity, one: &str, several: &str| {
        let count = issues.0.iter().filter(|issue| issue.kind.severity() == severity).count();
        (count > 0).then(|| format!("{count} {}", if count == 1 { one } else { several }))
    };
    let counts = [
        count(Severity::Error, "error", "errors"),
        count(Severity::Warning, "warning", "warnings"),
        count(Severity::Hint, "hint", "hints"),
    ];
    let counts = counts.into_iter().flatten().collect::<Vec<_>>().join(", ");
    let mut kinds: Vec<IssueKind> =
        issues.0.iter().map(|issue| issue.kind).collect::<BTreeSet<_>>().into_iter().collect();
    kinds.sort_by_key(|kind| kind.severity());
    rsx! {
        div { class: "text-panel",
            if issues.0.is_empty() {
                div { class: "row",
                    Icon { name: "ok" }
                    span { "No problems" }
                }
            } else {
                div { class: "problem-counts",
                    span { role: "status", "{counts}" }
                    button { title: "Everything that can be repaired without a loss", onclick: move |_| app.run("fix-all"), "Fix all" }
                    button {
                        title: "The list as text, for other programs",
                        onclick: {
                            let issues = issues.clone();
                            move |_| {
                                let text = app.editor.peek().describe(&issues.0);
                                spawn_local(copy(app, text));
                            }
                        },
                        "Copy"
                    }
                }
            }
            for kind in kinds {
                Kind { key: "{kind:?}", kind, issues: issues.clone() }
            }
        }
    }
}

/// All problems of one kind. If there are several, a line above them stands for all.
#[component]
fn Kind(kind: IssueKind, issues: Issues) -> Element {
    let app = use_app();
    let own: Vec<Issue> = issues.0.iter().filter(|issue| issue.kind == kind).cloned().collect();
    let mut is_open = use_signal(|| own.len() <= FEW);
    let mut most = use_signal(|| MOST);
    if let [only] = &own[..] {
        return rsx! { Problem { issue: only.clone() } };
    }
    let shown = if is_open() { own.len().min(most()) } else { 0 };
    let rest = own.len() - shown;
    let inspect = {
        let own = own.clone();
        move |_| {
            app.change(|editor| editor.inspect(&own));
        }
    };
    rsx! {
        div { class: "row problem {level(kind)}",
            button { class: "problem-go", aria_expanded: is_open(), onclick: move |_| is_open.toggle(),
                Icon { name: "problem" }
                small { "{own.len()} ×" }
                span { {kind.words().replace("{}", "…")} }
            }
            button { title: "Select all lines with it", onclick: inspect, "Select" }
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
    let position = issue.line.and_then(|line| part.document().position(line));
    let line = position.map(|position| (position + 1).to_string()).unwrap_or_default();
    rsx! {
        div { class: "row problem {level(issue.kind)}",
            button { class: "problem-go", title: "Go to the line", onclick: move |_| go_to(app, position),
                Icon { name: "problem" }
                small { "{line}" }
                span { "{issue.words(part.document())}" }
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
    let done = if count == 1 { "Problem fixed".to_owned() } else { format!("{count} problems fixed") };
    let fix = move |_| {
        if app.change(|editor| editor.fix(&issues)).is_some() {
            app.say_done(&*done);
        }
    };
    rsx! {
        button { title: hint, onclick: fix, "{label}" }
    }
}

/// Selects a line in the text, or shows the beginning of the part.
fn go_to(mut app: App, line: Option<usize>) {
    let position = line.unwrap_or_default();
    app.change(|editor| editor.put_cursor(position..position + 1, 0));
    let end = app.editor.peek().part().and_then(|part| Some(part.document().line_at(line?)?.text().len()));
    let span =
        Span { start: Mark { line: position, column: 0 }, end: Mark { line: position, column: end.unwrap_or(0) } };
    app.viewing.with_mut(|viewing| {
        viewing.writing.tab = Tab::Text;
        viewing.writing.show = Some(Show { span, keys: Keys::Text });
    });
}

const fn level(kind: IssueKind) -> &'static str {
    match kind.severity() {
        Severity::Error => "level-error",
        Severity::Warning => "level-warning",
        Severity::Hint => "level-hint",
    }
}

async fn copy(app: App, text: String) {
    let Some(window) = web_sys::window() else { return };
    let written = JsFuture::from(window.navigator().clipboard().write_text(&text)).await;
    app.say(if written.is_ok() { "Copied" } else { "The browser doesn't allow copying" });
}
