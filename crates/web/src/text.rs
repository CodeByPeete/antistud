use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use dioxus::prelude::*;
use editor::{Part, Step};
use js_sys::Array;
use ldraw::{Colour, Document};
use tools::Selection;
use wasm_bindgen::prelude::*;

use crate::app::{App, use_app};
use crate::controls::{IconButton, Tabs};

#[wasm_bindgen(module = "/js/text.js")]
extern "C" {
    /// The text editor, see `js/text.js`.
    type Text;

    #[wasm_bindgen(constructor)]
    fn new(parent: &web_sys::Element, label: &str, typed: &JsValue, moved: &JsValue, colour: &JsValue) -> Text;
    #[wasm_bindgen(method)]
    fn replace(this: &Text, changes: Array);
    #[wasm_bindgen(method)]
    fn mark(this: &Text, marks: &[u8]);
    #[wasm_bindgen(method)]
    fn show(this: &Text, line: u32);
}

/// The marks of a line, as `js/text.js` knows them.
const HELD: u8 = 1;
const NEW: u8 = 2;

/// The text editor and what it shows.
struct Shown {
    text: Text,
    document: Document,
}

impl Shown {
    /// Brings the text up to date, but not its marks.
    fn write(&mut self, document: &Document) {
        if !document.is_same(&self.document) {
            let changes = Array::new();
            for (old, new) in document.changed_ranges(&self.document) {
                let texts: Vec<&str> =
                    document.lines().skip(new.start).take(new.len()).map(|line| line.text()).collect();
                let text = if texts.is_empty() { JsValue::NULL } else { texts.join("\n").into() };
                changes.push(&Array::of3(&(old.start as u32).into(), &(old.end as u32).into(), &text));
            }
            self.text.replace(changes);
            self.document = document.clone();
        }
    }

    /// Brings the text up to date with a part, or with what a tool would make of it.
    fn follow(&mut self, part: &Part) {
        let answer = part.answer();
        let document = answer.map_or(part.document(), |answer| &answer.document);
        self.write(document);
        let mut marks = vec![0; document.len()];
        let mut mark = |id, bit| {
            if let Some(at) = document.position(id) {
                marks[at] |= bit;
            }
        };
        part.selection().lines.iter().for_each(|id| mark(*id, HELD));
        answer.iter().flat_map(|answer| &answer.changed).for_each(|id| mark(*id, NEW));
        self.text.mark(&marks);
    }
}

/// Takes over what somebody typed.
fn typed(app: App, shown: &Rc<RefCell<Option<Shown>>>, lines: Range<usize>, text: &str, joins: bool) {
    let step = if joins { Step::Same } else { Step::New };
    let texts: Vec<&str> = text.split('\n').collect();
    let after = app.change(|editor| {
        editor.write(lines, &texts, step)?;
        Ok(editor.part().map(|part| part.document().clone()))
    });
    // The text editor shows this already.
    if let (Some(Some(document)), Some(shown)) = (after, &mut *shown.borrow_mut()) {
        shown.document = document;
    }
}

/// Selects the lines that the cursor is on.
fn moved(app: App, lines: Range<usize>) {
    let editor = app.editor.peek();
    let Some(part) = editor.part() else { return };
    let ids = part.document().lines().skip(lines.start).take(lines.len());
    let drawn = ids.filter(|line| ldraw::Drawn::of(line.meaning()).is_some()).map(|line| line.id());
    let selection = Selection { lines: drawn.collect(), ..Selection::default() };
    drop(editor);
    app.change(|editor| editor.select(selection));
}

/// What is written in the part.
#[component]
pub fn TextPlace() -> Element {
    let app = use_app();
    let shown = use_hook(|| Rc::new(RefCell::new(None::<Shown>)));
    use_effect({
        let shown = Rc::clone(&shown);
        move || {
            let editor = app.editor.read();
            let Some(shown) = &mut *shown.borrow_mut() else { return };
            match editor.part() {
                Some(part) => shown.follow(part),
                None => shown.write(&Document::default()),
            }
        }
    });
    let mount = move |event: Event<MountedData>| {
        let Some(parent) = event.downcast::<web_sys::Element>() else { return };
        let typed = {
            let shown = Rc::clone(&shown);
            Closure::<dyn Fn(u32, u32, String, bool)>::new(move |from, to, text: String, joins| {
                typed(app, &shown, from as usize..to as usize, &text, joins);
            })
        };
        let moved = Closure::<dyn Fn(u32, u32)>::new(move |from, to| moved(app, from as usize..to as usize));
        let colour = Closure::<dyn Fn(String) -> Option<String>>::new(move |word: String| {
            let editor = app.editor.peek();
            let colour = Colour::parse(&word)?;
            let [red, green, blue] = match colour {
                Colour::EDGE => editor.palette().edge(app.viewing.peek().display.main),
                Colour::MAIN => editor.palette().surface(app.viewing.peek().display.main)?.first_chunk().copied()?,
                _ => editor.palette().surface(colour)?.first_chunk().copied()?,
            };
            Some(format!("rgb({red} {green} {blue})"))
        });
        // They live as long as the page, like the text editor itself.
        let [typed, moved, colour] = [typed.into_js_value(), moved.into_js_value(), colour.into_js_value()];
        let text = Text::new(parent, "The text of the part", &typed, &moved, &colour);
        *shown.borrow_mut() = Some(Shown { text, document: Document::default() });
        if let (Some(part), Some(shown)) = (app.editor.peek().part(), &mut *shown.borrow_mut()) {
            shown.follow(part);
        }
    };
    rsx! {
        section { class: "text",
            div { class: "tabs-line",
                Tabs { label: "What is written", names: vec!["Text".into()], chosen: 0, onchoose: |_| {} }
                IconButton { icon: "panel-bottom", label: "Text", onclick: move |()| app.run("text") }
            }
            div {
                class: "lines",
                translate: "no",
                onmounted: mount,
                onpaste: move |_| {
                    if app.settings.peek().pasted_text_is_free && app.editor.peek().moves_neighbours {
                        app.editor.clone().write().moves_neighbours = false;
                    }
                },
            }
        }
    }
}
