use dioxus::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element as Node, HtmlDialogElement};

use crate::app::{Question, use_app};
use crate::controls::IconButton;

/// Something over the page. As long as it is there, keys and pointer reach nothing else. Escape closes it, and where
/// nothing has to be decided, also a press beside it.
#[component]
pub fn Modal(
    class: String,
    label: String,
    role: Option<String>,
    #[props(default)] is_fleeting: bool,
    children: Element,
) -> Element {
    let mut app = use_app();
    let show = move |event: Event<MountedData>| {
        let dialog = event.downcast::<Node>().and_then(|node| node.dyn_ref::<HtmlDialogElement>());
        if let Some(dialog) = dialog.filter(|dialog| !dialog.open()) {
            // It only fails for one that isn't on the page.
            let _ = dialog.show_modal();
        }
    };
    let press = move |event: MouseEvent| {
        let target = event.downcast::<web_sys::MouseEvent>().and_then(|event| event.target());
        if is_fleeting && target.is_some_and(|target| target.has_type::<HtmlDialogElement>()) {
            app.overlay.set(None);
        }
    };
    rsx! {
        dialog {
            class,
            role,
            aria_label: label,
            onmounted: show,
            onclick: press,
            oncancel: move |event| {
                event.prevent_default();
                app.overlay.set(None);
            },
            {children}
        }
    }
}

/// A box with a heading.
#[component]
pub fn Dialog(title: String, #[props(default)] is_wide: bool, children: Element) -> Element {
    let mut app = use_app();
    rsx! {
        Modal { class: if is_wide { "box wide" } else { "box" }, label: title.clone(),
            h3 { class: "title", "{title}" }
            {children}
            // The browser puts the focus on the first control, which shall not be this one.
            IconButton { icon: "close", label: "Close", onclick: move |()| app.overlay.set(None) }
        }
    }
}

/// What the user has to decide.
#[component]
pub fn Ask(question: Question) -> Element {
    let mut app = use_app();
    rsx! {
        Dialog { title: question.title.clone(),
            p { class: "note", "{question.text}" }
            footer {
                for (at , words) in question.answers.iter().copied().enumerate() {
                    button {
                        class: if at == 0 { "apply" } else { "push" },
                        onclick: {
                            let question = question.clone();
                            move |_| {
                                app.overlay.set(None);
                                question.reply.give(at);
                            }
                        },
                        "{words}"
                    }
                }
            }
        }
    }
}
