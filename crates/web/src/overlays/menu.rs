use dioxus::prelude::*;

use crate::app::{Overlay, use_app};
use crate::controls::{Beside, Icon, focus_beside};

/// What can be done with files, and with the program itself. A gap is `""`.
const ITEMS: &[&str] =
    &["new", "open", "recent", "save", "export", "review", "import", "", "theme", "settings", "keys", "help", "about"];

/// The menu at the top left. Arrows go through it.
#[component]
pub fn Menu() -> Element {
    let mut app = use_app();
    let is_review = app.review.read().is_some();
    let editor = app.editor.read();
    let settings = app.settings.read();
    let items: Vec<_> = ITEMS
        .iter()
        .map(|id| {
            // A review ends where it began.
            let id = if is_review && *id == "review" { "end-review" } else { id };
            (id, editor::commands().find(|command| command.id == id))
        })
        .collect();
    let press = move |event: KeyboardEvent| {
        let step = match event.key() {
            Key::Escape => {
                event.prevent_default();
                return app.overlay.set(None);
            }
            Key::ArrowDown => Beside::After,
            Key::ArrowUp => Beside::Before,
            _ => return,
        };
        event.prevent_default();
        event.stop_propagation();
        focus_beside(step);
    };
    rsx! {
        div { class: "behind", onclick: move |_| app.overlay.set(None) }
        div { class: "popover menu", role: "menu", aria_label: "Menu", onkeydown: press,
            for (at , (id , command)) in items.into_iter().enumerate() {
                if let Some(command) = command {
                    button {
                        key: "{id}",
                        class: "row",
                        role: "menuitem",
                        disabled: !command.is_ready(&editor),
                        onmounted: move |event| async move {
                            if at == 0 {
                                drop(event.set_focus(true).await);
                            }
                        },
                        onclick: move |_| {
                            if app.overlay.peek().as_ref() == Some(&Overlay::Menu) {
                                app.overlay.set(None);
                            }
                            app.run(id);
                        },
                        Icon { name: id }
                        span { "{command.title}" }
                        kbd { {settings.keys(&command).first().map(|keys| keys.replace('+', " ")).unwrap_or_default()} }
                    }
                } else {
                    div { key: "gap {at}", class: "gap", role: "separator" }
                }
            }
        }
    }
}
