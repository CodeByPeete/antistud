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

/// How many lines are written again while they move. More take longer than a frame, so they wait until they are there.
const AT_ONCE: usize = 2_000;

/// The text editor and what it shows.
struct Shown {
    text: Text,
    document: Document,
}

impl Shown {
    /// Brings the text up to date with a part, or with what a tool would make of it.
    fn follow(&mut self, part: &Part) {
        let document = part.shown();
        if !document.is_same(&self.document) {
            let ranges = document.changed_ranges(&self.document);
            if part.is_moving() && ranges.iter().map(|(_, new)| new.len()).sum::<usize>() > AT_ONCE {
                return;
            }
            let changes = Array::new();
            for (old, new) in ranges {
                let texts: Vec<&str> =
                    document.lines().skip(new.start).take(new.len()).map(|line| line.text()).collect();
                let text = if texts.is_empty() { JsValue::NULL } else { texts.join("\n").into() };
                changes.push(&Array::of3(&(old.start as u32).into(), &(old.end as u32).into(), &text));
            }
            self.text.replace(changes);
            self.document = document.clone();
        }
        let mut marks = vec![0; document.len()];
        let mut mark = |id, bit| {
            if let Some(at) = document.position(id) {
                marks[at] |= bit;
            }
        };
        part.selection().lines.iter().for_each(|id| mark(*id, HELD));
        part.answer().iter().flat_map(|answer| &answer.changed).for_each(|id| mark(*id, NEW));
        self.text.mark(&marks);
    }
}

/// Takes over what somebody typed. The lines are those of the text editor, which may show what a tool would make.
fn typed(app: App, shown: &RefCell<Option<Shown>>, lines: Range<usize>, text: &str, joins: bool) {
    let Some(shown) = &mut *shown.borrow_mut() else { return };
    let step = if joins { Step::Same } else { Step::New };
    let texts: Vec<&str> = text.split('\n').collect();
    app.change(|editor| {
        let Some(part) = editor.part() else { return Ok(()) };
        let own = part.document().positions_from(&shown.document, lines.clone());
        editor.write(own, &texts, step)
    });
    // The text editor shows this already, whatever became of the part.
    if let Ok(applied) = shown.document.apply(&shown.document.splice(lines, &texts)) {
        shown.document = applied.document;
    }
}

/// Selects the lines that the cursor is on.
fn moved(app: App, shown: &RefCell<Option<Shown>>, lines: Range<usize>) {
    let (editor, shown) = (app.editor.peek(), shown.borrow());
    let (Some(part), Some(shown)) = (editor.part(), &*shown) else { return };
    let own = part.document().positions_from(&shown.document, lines);
    let ids = part.document().lines().skip(own.start).take(own.len());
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
            if let (Some(part), Some(shown)) = (editor.part(), &mut *shown.borrow_mut()) {
                shown.follow(part);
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
        let moved = {
            let shown = Rc::clone(&shown);
            Closure::<dyn Fn(u32, u32)>::new(move |from, to| moved(app, &shown, from as usize..to as usize))
        };
        let colour = Closure::<dyn Fn(String) -> Option<String>>::new(move |word: String| {
            let editor = app.editor.peek();
            let colour = Colour::parse(&word)?;
            let [red, green, blue] = match colour {
                Colour::EDGE => editor.palette().edge(app.viewing.peek().main),
                Colour::MAIN => editor.palette().surface(app.viewing.peek().main)?.first_chunk().copied()?,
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
                IconButton { icon: "panel-bottom", label: "Text", onclick: move |()| app.run("text-panel") }
            }
            div { class: "lines", onmounted: mount }
        }
    }
}
