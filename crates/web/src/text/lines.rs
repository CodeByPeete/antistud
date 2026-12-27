use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use dioxus::prelude::*;
use editor::{Editor, Keys, Mark, PartId, Show, Span, Step};
use js_sys::{Array, Uint16Array};
use ldraw::{Change, Colour, Document, Edit, Issue, IssueKind, Line, LineId, Meaning, Severity};
use wasm_bindgen::prelude::*;
use web_sys::KeyboardEvent;

use crate::app::App;
use crate::shell;

#[wasm_bindgen(module = "/js/text.js")]
extern "C" {
    /// The text editor, see `js/text.js`.
    type Text;

    #[wasm_bindgen(constructor)]
    fn new(parent: &web_sys::Element, label: &str, listener: Listener) -> Text;
    #[wasm_bindgen(method)]
    fn keep(this: &Text) -> JsValue;
    #[wasm_bindgen(method)]
    fn restore(this: &Text, kept: &JsValue);
    #[wasm_bindgen(method)]
    fn replace(this: &Text, changes: Array);
    #[wasm_bindgen(method)]
    fn mark(this: &Text, marks: Uint16Array);
    #[wasm_bindgen(method)]
    fn lock(this: &Text, is_locked: bool);
    #[wasm_bindgen(method)]
    fn selection(this: &Text) -> Vec<u32>;
    #[wasm_bindgen(method)]
    fn select(this: &Text, from_line: usize, from_column: usize, to_line: usize, to_column: usize);
    #[wasm_bindgen(method)]
    fn focus(this: &Text, suggests: bool);
    #[wasm_bindgen(method)]
    fn measure(this: &Text);
}

/// The marks of a line, as `js/text.js` knows them.
const HELD: u16 = 1;
const NEW: u16 = 2;
const HIDDEN: u16 = 4;
const TIED: u16 = 8;
const TIED_POINT: u32 = 4;
const SEVERITY: u32 = 6;
const REGION: u32 = 8;

/// The text editor of the page, which shows the part that is worked on.
#[derive(Clone)]
pub struct Writer {
    app: App,
    shown: Rc<RefCell<Option<Shown>>>,
    /// Where the cursor is: the line and how many letters are before it.
    pub cursor: Signal<(usize, usize)>,
}

/// The text editor and what it shows.
struct Shown {
    text: Text,
    part: Option<PartId>,
    document: Document,
    marks: Vec<u16>,
    /// What it showed of the other open parts.
    kept: HashMap<PartId, (JsValue, Document)>,
}

impl Writer {
    pub fn new(app: App) -> Self {
        Self { app, shown: Rc::default(), cursor: Signal::new((0, 0)) }
    }

    /// Puts the text editor into an element.
    pub fn mount(&self, parent: &web_sys::Element) {
        let text = Text::new(parent, "The text of the part", Listener(self.clone()));
        let (document, marks) = (Document::default(), Vec::new());
        *self.shown.borrow_mut() = Some(Shown { text, part: None, document, marks, kept: HashMap::new() });
    }

    /// Brings the text up to date with the part, or with what a tool would make of it.
    pub fn follow(&self, editor: &Editor, issues: &[Issue]) {
        if let Some(shown) = &mut *self.shown.borrow_mut() {
            shown.turn_to(editor);
            shown.follow(editor);
            shown.mark(editor, issues);
        }
    }

    /// Selects some text where it can be seen.
    pub fn show(&self, show: Show) {
        let Some(shown) = &*self.shown.borrow() else { return };
        let column = |mark: Mark| {
            shown.document.line_at(mark.line).map_or(0, |line| units(line.text().get(..mark.column).unwrap_or("")))
        };
        let Span { start, end } = show.span;
        shown.text.select(start.line, column(start), end.line, column(end));
        if show.keys != Keys::Stay {
            shown.text.focus(show.keys == Keys::Suggestions);
        }
    }

    /// Lets the keys go to the text.
    pub fn focus(&self) {
        if let Some(shown) = &*self.shown.borrow() {
            shown.text.focus(false);
        }
    }

    /// Looks again how large the letters are.
    pub fn measure(&self) {
        if let Some(shown) = &*self.shown.borrow() {
            shown.text.measure();
        }
    }

    /// The text that is selected.
    pub fn selection(&self) -> Span {
        let shown = self.shown.borrow();
        let Some(shown) = &*shown else { return Span::default() };
        let mark = |line: u32, column: u32| {
            let line = line as usize;
            let column = shown.document.line_at(line).map_or(0, |found| byte(found.text(), column));
            Mark { line, column }
        };
        match shown.text.selection()[..] {
            [line, column, last, end] => Span { start: mark(line, column), end: mark(last, end) },
            _ => Span::default(),
        }
    }

    /// The line at a position, as it is shown.
    fn line(&self, position: u32) -> Option<std::sync::Arc<Line>> {
        self.shown.borrow().as_ref()?.document.line_at(position as usize).cloned()
    }
}

impl Shown {
    /// Shows another part, with its cursor where it was the last time.
    fn turn_to(&mut self, editor: &Editor) {
        let next = editor.part().map(|part| part.id());
        if next == self.part {
            return;
        }
        if let Some(part) = self.part {
            self.kept.insert(part, (self.text.keep(), self.document.clone()));
        }
        self.kept.retain(|id, _| editor.parts().iter().any(|part| part.id() == *id));
        let kept = next.and_then(|part| self.kept.remove(&part));
        let (state, document) = kept.unwrap_or_else(|| (JsValue::UNDEFINED, Document::default()));
        self.text.restore(&state);
        (self.part, self.document, self.marks) = (next, document, Vec::new());
    }

    fn follow(&mut self, editor: &Editor) {
        let part = editor.part();
        let answer = part.and_then(|part| part.answer());
        self.text.lock(answer.is_some() || part.is_none_or(|part| part.is_read_only()));
        let Some(document) = answer.map(|answer| &answer.document).or(part.map(|part| part.document())) else {
            return;
        };
        if document.is_same(&self.document) {
            return;
        }
        let changes = Array::new();
        for (old, new) in document.changed_ranges(&self.document) {
            let texts: Vec<&str> = document.lines().skip(new.start).take(new.len()).map(|line| line.text()).collect();
            let text = if texts.is_empty() { JsValue::NULL } else { texts.join("\n").into() };
            changes.push(&Array::of3(&(old.start as u32).into(), &(old.end as u32).into(), &text));
        }
        if changes.length() > 0 {
            self.text.replace(changes);
        }
        self.document = document.clone();
    }

    fn mark(&mut self, editor: &Editor, issues: &[Issue]) {
        let mut marks = vec![0; self.document.len()];
        let mut mark = |id: LineId, change: &dyn Fn(u16) -> u16| {
            if let Some(at) = self.document.position(id) {
                marks[at] = change(marks[at]);
            }
        };
        if let Some(part) = editor.part() {
            for (lines, bit) in [
                (Some(&part.selection().lines), HELD),
                (editor.hidden(), HIDDEN),
                (part.answer().map(|answer| &answer.changed), NEW),
            ] {
                lines.into_iter().flatten().for_each(|id| mark(*id, &|old| old | bit));
            }
            for (id, point) in part.tied_points() {
                mark(*id, &|old| old | TIED | (*point as u16) << TIED_POINT);
            }
        }
        for issue in issues {
            let severity = match issue.kind.severity() {
                Severity::Hint => 1,
                Severity::Warning => 2,
                Severity::Error => 3,
            };
            let worse = |old: u16| if old >> SEVERITY & 3 >= severity { old } else { with(old, issue.kind, severity) };
            issue.line.into_iter().for_each(|id| mark(id, &worse));
        }
        if marks != self.marks {
            self.text.mark(Uint16Array::from(&marks[..]));
            self.marks = marks;
        }
    }
}

/// The mark for a line with an issue.
fn with(mark: u16, kind: IssueKind, severity: u16) -> u16 {
    use IssueKind as Kind;
    // Which part of the line it is about: all, the colour or the file.
    let region = match kind {
        Kind::Colour | Kind::EdgeColour | Kind::FaceColour | Kind::MixedColour => 1,
        Kind::Slash | Kind::MissingFile | Kind::Moved | Kind::NameWithSpace | Kind::UpperCase => 2,
        Kind::Circular | Kind::EmptyFile => 2,
        _ => 0,
    };
    mark & ((1 << SEVERITY) - 1) | severity << SEVERITY | region << REGION
}

/// What the text editor tells and asks. Columns count as in JavaScript.
#[wasm_bindgen]
pub struct Listener(Writer);

#[wasm_bindgen]
impl Listener {
    /// Somebody changed lines. Each change is `[from, to, text]`: the lines `from` to `to` (without `to`) of before now
    /// read `text`. `joins` says whether it goes on with the typing before.
    pub fn typed(&self, changes: Array, joins: bool) {
        let number = |value: JsValue| value.as_f64().unwrap_or_default() as usize;
        let changes: Vec<(Range<usize>, String)> = changes
            .iter()
            .map(|change| Array::from(&change))
            .map(|change| (number(change.get(0))..number(change.get(1)), change.get(2).as_string().unwrap_or_default()))
            .collect();
        let changes: Vec<(Range<usize>, Vec<&str>)> =
            changes.iter().map(|(lines, text)| (lines.clone(), text.split('\n').collect())).collect();
        if let Some(shown) = &mut *self.0.shown.borrow_mut() {
            // The text editor shows this already. What else comes of it, or that it can't be, follows.
            let edit: Edit = changes
                .iter()
                .flat_map(|(lines, texts)| shown.document.splice(lines.clone(), texts).changes)
                .collect::<Vec<Change>>()
                .into_iter()
                .collect();
            if let Ok(applied) = shown.document.apply(&edit) {
                shown.document = applied.document;
            }
        }
        self.0.app.change(|editor| editor.write(&changes, if joins { Step::Same } else { Step::New }));
    }

    /// The cursor is somewhere else. `from` to `to` (without `to`) are the lines with selected text or the cursor.
    /// `own` says whether a person put it there.
    pub fn placed(&self, from: u32, to: u32, line: u32, column: u32, own: bool) {
        let mut cursor = self.0.cursor;
        cursor.set((line as usize, column as usize));
        if !own {
            return;
        }
        let Some((lines, column)) = self.lines_in_part(from..to, line, column) else { return };
        self.0.app.change(|editor| editor.put_cursor(lines, column));
    }

    /// Runs the command for the text that belongs to the pressed keys. Says whether there was one.
    pub fn press(&self, event: &KeyboardEvent) -> bool {
        let app = self.0.app;
        let keys = shell::keys_of(event);
        let command = app.settings.peek().text_command(&keys);
        // One that can't be done says why. Single keys may mean something else.
        let command = command.filter(|command| keys.contains('+') || command.is_ready(&app.editor.peek()));
        if let Some(command) = &command {
            app.run(command.id);
        }
        command.is_some()
    }

    /// Works out the formulas in the line of the cursor. Says whether there were any.
    pub fn enter(&self) -> bool {
        self.0.app.editor.clone().write().calculate().unwrap_or(false)
    }

    /// Somebody tried to type where nobody can.
    pub fn refused(&self) {
        let is_tried = self.0.app.editor.peek().part().is_some_and(|part| part.answer().is_some());
        match is_tried {
            true => self.0.app.say("Apply the tool or leave it first"),
            false => drop(self.0.app.change(|editor| editor.write(&[], Step::New))),
        }
    }

    /// The CSS colour of a colour number, or nothing.
    pub fn colour(&self, word: &str) -> Option<String> {
        let (editor, viewing) = (self.0.app.editor.peek(), self.0.app.viewing.peek());
        let colour = Colour::parse(word)?;
        let [red, green, blue] = match colour {
            Colour::EDGE => editor.palette().edge(viewing.display.main),
            Colour::MAIN => editor.palette().surface(viewing.display.main)?.first_chunk().copied()?,
            _ => editor.palette().surface(colour)?.first_chunk().copied()?,
        };
        Some(format!("rgb({red} {green} {blue})"))
    }

    /// What can be written at a place in a line: the column from which on the text gives way, then `[text, about]`.
    pub fn complete(&self, line: u32, text: &str, column: u32) -> Array {
        let completion = self.0.app.editor.peek().complete(line as usize, text, byte(text, column));
        let start = units(text.get(..completion.start).unwrap_or(""));
        let suggestions = completion.suggestions.iter();
        let suggestions =
            suggestions.map(|suggestion| Array::of2(&(&*suggestion.text).into(), &(&*suggestion.about).into()).into());
        std::iter::once(JsValue::from(start as u32)).chain(suggestions).collect()
    }

    /// What is wrong with a line, or an empty text.
    pub fn about(&self, line: u32) -> String {
        let Some(line) = self.0.line(line) else { return String::new() };
        let editor = self.0.app.editor.peek();
        let Some(part) = editor.part() else { return String::new() };
        let issues = editor.issues();
        let own = issues.iter().filter(|issue| issue.line == Some(line.id()));
        own.map(|issue| issue.words(part.document())).collect::<Vec<_>>().join("\n")
    }

    /// Opens the file that a line refers to.
    pub fn follow(&self, line: u32) {
        if let Some(Meaning::Reference(reference)) = self.0.line(line).as_deref().map(Line::meaning) {
            self.0.app.open_by_name(&reference.name);
        }
    }

    /// Puts something that was dropped above a line.
    pub fn dropped(&self, line: u32, text: &str) {
        let mut app = self.0.app;
        let line = line as usize;
        let put = app.change(|editor| {
            editor.write(&[(line..line, vec![text])], Step::New)?;
            editor.put_cursor(line..line + 1, text.len())
        });
        if put.is_some() {
            app.viewing.write().writing.show = Some(Show { span: Span::at(line, text.len()), keys: Keys::Text });
        }
    }

    /// The positions of shown lines in the part, and the byte in the last of them. The text may show what a tool would
    /// do, with lines that aren't there yet.
    fn lines_in_part(&self, lines: Range<u32>, cursor: u32, column: u32) -> Option<(Range<usize>, usize)> {
        let shown = self.0.shown.borrow();
        let document = &shown.as_ref()?.document;
        let editor = self.0.app.editor.peek();
        let part = editor.part()?.document();
        let found = document.lines().skip(lines.start as usize).take(lines.len());
        let mut positions = found.filter_map(|line| part.position(line.id()));
        let first = positions.next()?;
        let last = positions.next_back().unwrap_or(first);
        let line = document.line_at(cursor as usize).filter(|_| cursor + 1 == lines.end);
        Some((first..last + 1, line.map_or(0, |line| byte(line.text(), column))))
    }
}

/// How long a text is for JavaScript.
fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The byte at a column of JavaScript.
fn byte(text: &str, column: u32) -> usize {
    let mut units = 0;
    let before = text.chars().take_while(|letter| {
        units += letter.len_utf16();
        units <= column as usize
    });
    before.map(char::len_utf8).sum()
}
