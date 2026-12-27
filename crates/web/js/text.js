// The text editor: shows the lines of a part and tells what somebody does there. The part itself lives in the editor;
// this never changes anything by itself, and its own undo is off.
import { Annotation, Compartment, EditorState, Prec, StateEffect, StateField } from "@codemirror/state";
import { Decoration, EditorView, GutterMarker, ViewPlugin, WidgetType, drawSelection } from "@codemirror/view";
import { gutter, hoverTooltip, keymap } from "@codemirror/view";
import { acceptCompletion, autocompletion, completionStatus } from "@codemirror/autocomplete";
import { moveCompletionSelection, selectedCompletion, startCompletion } from "@codemirror/autocomplete";
import { defaultKeymap } from "@codemirror/commands";

/** Marks changes that come from the editor and not from the person who types. */
const outside = Annotation.define();

/** Two bytes of marks for each line. The same numbers are in `src/text/lines.rs`. */
const setMarks = StateEffect.define();
const HELD = 1;
const NEW = 2;
const HIDDEN = 4;
const TIED = 8;
const [tiedPoint, severity, region] = [4, 6, 8].map((bit) => (mark) => (mark >> bit) & 3);

const marks = StateField.define({
  create: () => new Uint16Array(),
  update(value, transaction) {
    for (const effect of transaction.effects) if (effect.is(setMarks)) value = effect.value;
    return value;
  },
});
const hasNewMarks = (update) => update.startState.field(marks) !== update.state.field(marks);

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

const wholeLine = (name) => Decoration.line({ class: `line-${name}` });
const lineMarks = [
  [HELD, wholeLine("held")],
  [NEW, wholeLine("new")],
  [HIDDEN, wholeLine("hidden")],
];
const currentLine = wholeLine("current");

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
const [COMMENT, TYPE, QUAD, WORD, FILE, TIED_POINT] = ["comment", "type", "quad", "word", "file", "tied"].map(token);
/** The two looks that the points of a line take in turns. */
const POINTS = ["point", "other-point"].map(token);
/** By severity, as in `ldraw::Severity`, from the mildest on. */
const PROBLEMS = [null, "hint", "warning", "error"].map((name) => name && token(name));

const wordsOf = (text) =>
  [...text.matchAll(/\S+/g)].map((word) => [word.index, word.index + word[0].length, word[0]]);

function* points(words) {
  for (let at = 0; words[at + 2]; at += 3) yield [words[at][0], words[at + 2][1], POINTS[(at / 3) % 2]];
}

/** Which words of a line look different: `[from, to, look]`. `colour` gives the CSS colour of a colour number. */
function* tokens(text, words, colour) {
  if (!words.length) return;
  const [[start, end, type], second, third] = words;
  if (type === "0") {
    if (!second || !/^(!.*|BFC|STEP|FILE|NOFILE|Name:|Author:)$/.test(second[2])) {
      yield [start, text.length, COMMENT];
      return;
    }
    yield [start, end, COMMENT];
    yield [second[0], second[1], WORD];
    const measures = second[2] === "!LPE" && /^(DISTANCE|PROTRACTOR)$/.test(third?.[2]);
    const hasWords = /^(BFC|!TEXMAP|!LPE|!COLOUR)$/.test(second[2]);
    for (const [from, to, word] of words.slice(2, measures ? 3 : undefined)) {
      yield [from, to, hasWords && /^[A-Z_]{2,}$/.test(word) ? WORD : COMMENT];
    }
    if (measures) yield* points(words.slice(4));
  } else if (/^[1-5]$/.test(type)) {
    yield [start, end, type === "4" ? QUAD : TYPE];
    const paint = second && colour(second[2]);
    if (paint) yield [second[0], second[0], Decoration.widget({ widget: new Swatch(paint) })];
    yield* points(words.slice(2, 14));
    if (type === "1" && words[14]) yield [words[14][0], text.length, FILE];
  }
}

/** The part of a line that a problem is about: the whole line, its colour or its file. */
function place(words, mark) {
  const last = words.at(-1);
  const [from, to] = [
    [words[0], last],
    [words[1], words[1]],
    [words[14], last],
  ][region(mark)];
  return from && [from[0], to[1]];
}

const looks = (colour) =>
  ViewPlugin.fromClass(
    class {
      constructor(view) {
        this.decorations = this.build(view);
      }
      update(update) {
        if (update.docChanged || update.viewportChanged || update.selectionSet || hasNewMarks(update)) {
          this.decorations = this.build(update.view);
        }
      }
      build(view) {
        const all = view.state.field(marks);
        const { main } = view.state.selection;
        const found = [];
        visibleLines(view, (line) => {
          const mark = all[line.number - 1];
          const words = wordsOf(line.text);
          const add = (from, to, look) => found.push(look.range(line.from + from, line.from + to));
          for (const [bit, look] of lineMarks) if (mark & bit) found.push(look.range(line.from));
          if (main.empty && main.head >= line.from && main.head <= line.to) found.push(currentLine.range(line.from));
          for (const [from, to, look] of tokens(line.text, words, colour)) {
            if (from === to) found.push(look.range(line.from + from));
            else add(from, to, look);
          }
          const about = severity(mark) && place(words, mark);
          if (about) add(...about, PROBLEMS[severity(mark)]);
          const first = 2 + 3 * tiedPoint(mark);
          if (mark & TIED && words[first + 2]) add(words[first][0], words[first + 2][1], TIED_POINT);
        });
        return Decoration.set(found, true);
      }
    },
    { decorations: (plugin) => plugin.decorations },
  );

class LineNumber extends GutterMarker {
  constructor(number, mark = 0) {
    super();
    this.number = number;
    this.elementClass = `${mark & NEW ? "number-new" : ""} ${PROBLEMS[severity(mark)]?.class ?? ""}`;
  }
  eq(other) {
    return other.number === this.number && other.elementClass === this.elementClass;
  }
  toDOM() {
    return document.createTextNode(this.number);
  }
}

const isControl = (event) => event.ctrlKey || event.metaKey;

const numbers = gutter({
  class: "cm-lineNumbers",
  lineMarker(view, { from }) {
    const { number } = view.state.doc.lineAt(from);
    return new LineNumber(number, view.state.field(marks)[number - 1]);
  },
  lineMarkerChange: hasNewMarks,
  initialSpacer: (view) => new LineNumber(view.state.doc.lines),
  updateSpacer: (_, update) => new LineNumber(update.state.doc.lines),
  domEventHandlers: {
    // A line with its break, the second time without; with Ctrl everything up to that line.
    mousedown(view, { from }, event) {
      const { doc, selection } = view.state;
      const line = doc.lineAt(from);
      const { anchor, from: start, to } = selection.main;
      const end = Math.min(line.to + 1, doc.length);
      const isTaken = start === line.from && to === end;
      const next = isControl(event)
        ? { anchor, head: line.from < anchor ? line.from : end }
        : { anchor: line.from, head: isTaken ? line.to : end };
      view.dispatch({ selection: next, userEvent: "select.pointer" });
      view.focus();
      return true;
    },
  },
});

/** Whole lines that changed: `[from, to, text]`, the lines `from` to `to` (without `to`) of before now read `text`. */
function changedLines({ changes, startState: { doc: before }, state: { doc: after } }) {
  const found = [];
  changes.iterChangedRanges((fromA, toA, fromB, toB) => {
    const from = [before.lineAt(fromA).number - 1, after.lineAt(fromB).number - 1];
    const to = [before.lineAt(toA).number, after.lineAt(toB).number];
    const last = found.at(-1);
    // Several cursors may be in one line.
    if (last && (from[0] < last.to[0] || from[1] < last.to[1])) last.to = to;
    else found.push({ from, to });
  });
  return found.map(({ from, to }) => [
    from[0],
    to[0],
    after.sliceString(after.line(from[1] + 1).from, after.line(to[1]).to, "\n"),
  ]);
}

/** The changes that turn a line into another one word by word, so that the cursor stays at its word. */
function* rewrite(line, text) {
  const [old, now] = [line.text, text].map((text) => text.split(/(\s+)/));
  if (old.length !== now.length) {
    yield { from: line.from, to: line.to, insert: text };
    return;
  }
  let at = line.from;
  for (const [index, piece] of old.entries()) {
    if (piece !== now[index]) yield { from: at, to: at + piece.length, insert: now[index] };
    at += piece.length;
  }
}

/** Up to this many lines are rewritten word by word. */
const MOST_REWRITTEN = 500;

function* changesFor(doc, [from, to, text]) {
  const start = (line) => doc.line(line + 1).from;
  if (text === null) {
    if (to < doc.lines) yield { from: start(from), to: start(to) };
    else yield { from: from > 0 ? doc.line(from).to : 0, to: doc.length };
  } else if (from === to) {
    if (from === doc.lines) yield { from: doc.length, insert: `\n${text}` };
    else yield { from: start(from), insert: `${text}\n` };
  } else {
    const texts = text.split("\n");
    if (texts.length === to - from && texts.length <= MOST_REWRITTEN) {
      for (const [at, text] of texts.entries()) yield* rewrite(doc.line(from + at + 1), text);
    } else yield { from: start(from), to: doc.line(to).to, insert: text };
  }
}

/** Typing of one kind at the same place goes on with the step before. */
const GOES_ON = ["input.type", "delete.backward", "delete.forward"];

/** Takes the suggestion that is chosen, or else the first one. */
const take = (view) =>
  (selectedCompletion(view.state) || moveCompletionSelection(true)(view)) && acceptCompletion(view);

function extensions(label, listener, locked) {
  let last = null;
  const told = EditorView.updateListener.of((update) => {
    const own = update.transactions.filter((transaction) => !transaction.annotation(outside));
    if (update.docChanged) {
      const changed = own.length ? changedLines(update) : [];
      const kind = GOES_ON.find((kind) => own.length && own.every((transaction) => transaction.isUserEvent(kind)));
      const now = kind && [kind, ...changed.map(([from]) => from)].join();
      if (own.length) listener.typed(changed, now === last);
      last = now ?? null;
    } else if (update.selectionSet) last = null;
    if (update.docChanged || update.selectionSet) {
      const { doc, selection } = update.state;
      const { from, to, head, empty } = selection.main;
      const [cursor, end] = [head, to].map((at) => doc.lineAt(at));
      // A line that the selection only touches doesn't count.
      const behind = !empty && to === end.from ? end.number - 1 : end.number;
      const first = doc.lineAt(from).number - 1;
      listener.placed(first, behind, cursor.number - 1, head - cursor.from, own.length > 0);
    }
  });

  const complete = ({ state, pos, explicit }) => {
    const line = state.doc.lineAt(pos);
    const column = pos - line.from;
    const [start, ...found] = listener.complete(line.number - 1, line.text, column);
    if (!found.length || (!explicit && start === column)) return null;
    const options = found.map(([label, detail]) => ({ label, detail }));
    return { from: line.from + start, options, filter: false };
  };

  const lineUnder = (event, view) => view.state.doc.lineAt(view.posAtCoords(event, false)).number - 1;
  const showLinks = (event, view) => {
    view.dom.parentElement.classList.toggle("follows", isControl(event) && event.shiftKey);
  };
  const handlers = Prec.high(
    EditorView.domEventHandlers({
      keydown(event, view) {
        showLinks(event, view);
        const closesList = event.key === "Escape" && completionStatus(view.state) === "active";
        return !event.isComposing && !closesList && listener.press(event);
      },
      keyup: showLinks,
      mousemove: showLinks,
      mousedown(event, view) {
        if (!isControl(event) || !event.shiftKey) return false;
        listener.follow(lineUnder(event, view));
        return true;
      },
      beforeinput(_, view) {
        if (view.state.readOnly) listener.refused();
        return view.state.readOnly;
      },
      dragover: (event) => event.dataTransfer.types.includes("text/x-ldraw"),
      drop(event, view) {
        const text = event.dataTransfer.getData("text/x-ldraw");
        if (text) listener.dropped(lineUnder(event, view), text);
        // Files are for the page.
        return Boolean(text) || event.dataTransfer.files.length > 0;
      },
    }),
  );

  const tip = hoverTooltip((view, pos) => {
    const text = listener.about(view.state.doc.lineAt(pos).number - 1);
    const dom = document.createElement("div");
    dom.className = "tip";
    dom.textContent = text;
    return text ? { pos, create: () => ({ dom }) } : null;
  });

  return [
    marks,
    numbers,
    drawSelection(),
    looks((word) => listener.colour(word)),
    told,
    handlers,
    tip,
    locked.of(EditorState.readOnly.of(false)),
    autocompletion({ override: [complete], selectOnOpen: false, interactionDelay: 0, icons: false }),
    keymap.of([{ key: "Tab", run: take }, { key: "Enter", run: () => listener.enter() }, ...defaultKeymap]),
    EditorState.allowMultipleSelections.of(true),
    // Only spaces are between words, so that `-1.5` is one.
    EditorState.languageData.of(() => [{ wordChars: "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~" }]),
    EditorView.contentAttributes.of({ "aria-label": label, spellcheck: "false" }),
  ];
}

/** A text editor in an element. It tells a `Listener` (see `src/text/lines.rs`) everything that somebody does. */
export class Text {
  constructor(parent, label, listener) {
    this.locked = new Compartment();
    this.empty = EditorState.create({ extensions: extensions(label, listener, this.locked) });
    this.view = new EditorView({ parent, state: this.empty });
  }

  #dispatch(change) {
    this.view.dispatch({ ...change, annotations: outside.of(true) });
  }

  /** What is shown now, with the cursor and the place, for `restore`. */
  keep() {
    return { state: this.view.state, scroll: this.view.scrollSnapshot() };
  }

  /** Shows again what was kept, or an empty text. */
  restore(kept) {
    this.view.setState(kept?.state ?? this.empty);
    this.#dispatch({ selection: this.view.state.selection, effects: kept?.scroll ?? [] });
  }

  /**
   * Makes changes `[from, to, text]`: the lines `from` to `to` (without `to`) give way to the lines in `text`, or to
   * nothing if it is null.
   */
  replace(changes) {
    const { doc } = this.view.state;
    this.#dispatch({ changes: changes.flatMap((change) => [...changesFor(doc, change)]) });
  }

  /** Sets the marks of all lines. */
  mark(marks) {
    this.#dispatch({ effects: setMarks.of(marks) });
  }

  /** Whether nobody can type. */
  lock(isLocked) {
    if (isLocked === this.view.state.readOnly) return;
    this.#dispatch({ effects: this.locked.reconfigure(EditorState.readOnly.of(isLocked)) });
  }

  /** What is selected: the first line and column, then the last ones. */
  selection() {
    const { doc, selection } = this.view.state;
    return [selection.main.from, selection.main.to].flatMap((at) => {
      const line = doc.lineAt(at);
      return [line.number - 1, at - line.from];
    });
  }

  /** Selects some text and shows it in the middle. */
  select(fromLine, fromColumn, toLine, toColumn) {
    const { doc } = this.view.state;
    const [anchor, head] = [[fromLine, fromColumn], [toLine, toColumn]].map(([number, column]) => {
      const line = doc.line(Math.min(number + 1, doc.lines));
      return Math.min(line.from + column, line.to);
    });
    const effects = EditorView.scrollIntoView(head, { y: "center" });
    this.#dispatch({ selection: { anchor, head }, effects });
  }

  /** Lets the keys go here, and offers what can be written at the cursor if wanted. */
  focus(suggests) {
    this.view.focus();
    if (suggests) startCompletion(this.view);
  }

  /** Looks again how large the letters are. */
  measure() {
    this.view.requestMeasure();
  }
}
