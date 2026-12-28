// The text editor: shows the lines of a part and tells what somebody types. The part itself lives in the editor; this
// never changes anything by itself, and its own undo is off.
import { Annotation, EditorState, RangeSet, StateEffect, StateField } from "@codemirror/state";
import { Decoration, EditorView, GutterMarker, ViewPlugin, WidgetType, drawSelection } from "@codemirror/view";
import { gutterLineClass, keymap, lineNumbers } from "@codemirror/view";
import { defaultKeymap } from "@codemirror/commands";

/** Marks changes that come from the editor and not from the person who types. */
const outside = Annotation.define();

/** One byte of marks for each line, see the constants below. */
const setMarks = StateEffect.define();
const HELD = 1;
const NEW = 2;
const PROBLEM = 4;

const marks = StateField.define({
  create: () => new Uint8Array(),
  update(value, transaction) {
    for (const effect of transaction.effects) if (effect.is(setMarks)) value = effect.value;
    return value;
  },
});

/** Calls `visit` with every line on the screen. */
function visibleLines(view, visit) {
  for (const { from, to } of view.visibleRanges) {
    for (let at = from; at <= to; ) {
      const line = view.state.doc.lineAt(at);
      visit(line);
      at = line.to + 1;
    }
  }
}

const lineMarks = [
  [HELD, Decoration.line({ class: "line-held" })],
  [NEW, Decoration.line({ class: "line-new" })],
];

class Swatch extends WidgetType {
  constructor(colour) {
    super();
    this.colour = colour;
  }
  eq(other) {
    return other.colour === this.colour;
  }
  toDOM() {
    const chip = document.createElement("i");
    chip.className = "chip";
    chip.style.background = this.colour;
    return chip;
  }
}

const token = (name) => Decoration.mark({ class: `token-${name}` });
const [COMMENT, TYPE, WORD, FILE] = ["comment", "type", "word", "file"].map(token);

/** Which words of a line look different: `[from, to, look]`. `colour` gives the CSS colour of a colour number. */
function* tokens(text, colour) {
  const words = [...text.matchAll(/\S+/g)].map((word) => [word.index, word.index + word[0].length, word[0]]);
  if (!words.length) return;
  const [[start, end, type], second] = words;
  if (type === "0") {
    if (second && /^(!|BFC$|STEP$)/.test(second[2])) {
      yield [start, end, COMMENT];
      yield [second[0], second[1], WORD];
      if (words[2]) yield [words[2][0], text.length, COMMENT];
    } else yield [start, text.length, COMMENT];
  } else if (/^[1-5]$/.test(type)) {
    yield [start, end, TYPE];
    const paint = second && colour(second[2]);
    if (paint) yield [second[0], second[0], Decoration.widget({ widget: new Swatch(paint) })];
    if (type === "1" && words[14]) yield [words[14][0], text.length, FILE];
  }
}

const looks = (colour) =>
  ViewPlugin.fromClass(
    class {
      constructor(view) {
        this.decorations = this.build(view);
      }
      update(update) {
        const hasNewMarks = update.startState.field(marks) !== update.state.field(marks);
        if (update.docChanged || update.viewportChanged || hasNewMarks) this.decorations = this.build(update.view);
      }
      build(view) {
        const all = view.state.field(marks);
        const found = [];
        visibleLines(view, (line) => {
          for (const [bit, look] of lineMarks) if (all[line.number - 1] & bit) found.push(look.range(line.from));
          for (const [from, to, look] of tokens(line.text, colour)) {
            found.push(from === to ? look.range(line.from + from) : look.range(line.from + from, line.from + to));
          }
        });
        return Decoration.set(found, true);
      }
    },
    { decorations: (plugin) => plugin.decorations },
  );

class NumberMark extends GutterMarker {
  constructor(name) {
    super();
    this.elementClass = name;
  }
}
const numberMarks = [
  [NEW, new NumberMark("number-new")],
  [PROBLEM, new NumberMark("number-problem")],
];

const numbers = gutterLineClass.compute([marks, "doc"], (state) => {
  const all = state.field(marks);
  const found = [];
  for (let at = 0; at < Math.min(all.length, state.doc.lines); at++) {
    if (!(all[at] & (NEW | PROBLEM))) continue;
    const from = state.doc.line(at + 1).from;
    for (const [bit, mark] of numberMarks) if (all[at] & bit) found.push(mark.range(from));
  }
  return RangeSet.of(found, true);
});

/**
 * Puts a text editor into an element.
 *
 * `typed(from, to, text, joins)` is told that the lines `from` to `to` (without `to`) now read `text`; `joins` says
 * whether it goes on with the typing before. `moved(from, to)` is told on which lines the cursor or selection is when
 * a person put it there. `colour(word)` gives the CSS colour of a colour number, or nothing.
 */
export class Text {
  constructor(parent, label, typed, moved, colour) {
    let last = null;
    const listener = EditorView.updateListener.of((update) => {
      const own = update.transactions.filter((transaction) => !transaction.annotation(outside));
      if (!own.length) return;
      if (update.docChanged) {
        const ranges = [];
        update.changes.iterChangedRanges((fromA, toA, fromB, toB) => ranges.push([fromA, toA, fromB, toB]));
        const [before, after] = [update.startState.doc, update.state.doc];
        const types = own.every((transaction) => transaction.isUserEvent("input.type"));
        // From the end, so that the positions of the others stay right.
        for (const [fromA, toA, fromB, toB] of ranges.reverse()) {
          const from = before.lineAt(fromA).number - 1;
          const text = after.sliceString(after.lineAt(fromB).from, after.lineAt(toB).to, "\n");
          typed(from, before.lineAt(toA).number, text, types && last === from);
          last = types ? from : null;
        }
      } else last = null;
      if (update.docChanged || update.selectionSet) {
        const { from, to } = update.state.selection.main;
        moved(update.state.doc.lineAt(from).number - 1, update.state.doc.lineAt(to).number);
      }
    });
    this.view = new EditorView({
      parent,
      state: EditorState.create({
        extensions: [
          marks,
          lineNumbers(),
          numbers,
          drawSelection(),
          looks(colour),
          listener,
          keymap.of(defaultKeymap),
          EditorView.contentAttributes.of({ "aria-label": label, spellcheck: "false" }),
        ],
      }),
    });
  }

  /**
   * Makes changes `[from, to, text]`: the lines `from` to `to` (without `to`) give way to the lines in `text`, or to
   * nothing if it is null. Only the characters that differ are written, so that the cursor stays where it is.
   */
  replace(changes) {
    const { doc } = this.view.state;
    const change = ([from, to, text]) => {
      const start = (line) => doc.line(line + 1).from;
      if (text !== null && from < to) return { from: start(from), to: doc.line(to).to, insert: text };
      if (text !== null) {
        const isEnd = from === doc.lines;
        return isEnd ? { from: doc.length, insert: `\n${text}` } : { from: start(from), insert: `${text}\n` };
      }
      if (to < doc.lines) return { from: start(from), to: start(to) };
      return { from: from > 0 ? doc.line(from).to : 0, to: doc.length };
    };
    const shorten = ({ from, to = from, insert = "" }) => {
      const old = doc.sliceString(from, to, "\n");
      const longest = Math.min(old.length, insert.length);
      let [start, end] = [0, 0];
      while (start < longest && old[start] === insert[start]) start++;
      while (end < longest - start && old.at(-1 - end) === insert.at(-1 - end)) end++;
      return { from: from + start, to: to - end, insert: insert.slice(start, insert.length - end) };
    };
    const shortest = changes.map(change).map(shorten);
    this.view.dispatch({ changes: shortest, annotations: outside.of(true) });
  }

  /** Sets the marks of all lines. */
  mark(bytes) {
    this.view.dispatch({ effects: setMarks.of(bytes), annotations: outside.of(true) });
  }

  /** Scrolls so that a line is in the middle. */
  show(line) {
    const { doc } = this.view.state;
    const at = doc.line(Math.min(line + 1, doc.lines)).from;
    this.view.dispatch({ effects: EditorView.scrollIntoView(at, { y: "center" }), annotations: outside.of(true) });
  }

  /** Takes the editor off the page. */
  remove() {
    this.view.destroy();
  }
}
