use dioxus::prelude::*;
use web_sys::{Element as Node, HtmlDialogElement};

use crate::app::{App, Overlay, Question, use_app};
use crate::controls::IconButton;

/// A box over the page. As long as it is there, keys and pointer reach nothing else; Escape closes it.
#[component]
pub fn Dialog(title: String, #[props(default)] is_wide: bool, onclose: EventHandler, children: Element) -> Element {
    let show = move |event: Event<MountedData>| {
        let dialog = event.downcast::<Node>().and_then(|node| wasm_bindgen::JsCast::dyn_ref::<HtmlDialogElement>(node));
        if let Some(dialog) = dialog.filter(|dialog| !dialog.open()) {
            // It only fails for one that isn't on the page.
            let _ = dialog.show_modal();
        }
    };
    rsx! {
        dialog {
            class: if is_wide { "box wide" } else { "box" },
            aria_label: "{title}",
            onmounted: show,
            oncancel: move |event| {
                event.prevent_default();
                onclose.call(());
            },
            h3 { class: "title", "{title}" }
            {children}
            // The browser puts the focus on the first control, which shall not be this one.
            IconButton { icon: "close", label: "Close", onclick: move |()| onclose.call(()) }
        }
    }
}

/// What the user has to decide.
#[component]
pub fn Ask(question: Question) -> Element {
    let mut app: App = use_app();
    let answer = {
        let question = question.clone();
        move |at| {
            app.overlay.set(None::<Overlay>);
            question.answer(at);
        }
    };
    rsx! {
        Dialog { title: question.title.clone(), onclose: move |()| app.overlay.set(None),
            p { class: "note", "{question.text}" }
            footer {
                for (at , words) in question.answers.iter().copied().enumerate() {
                    button {
                        class: if at == 0 { "apply" } else { "push" },
                        onclick: { let answer = answer.clone(); move |_| answer.clone()(at) },
                        "{words}"
                    }
                }
            }
        }
    }
}
