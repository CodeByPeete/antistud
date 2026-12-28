# Architecture

A part editor for LDraw files as a web page, with the same abilities on the command line. It is a rewrite of
LDPartEditor by Nils Schmidt (MIT). "The original" means that program, version 1.9.07-dev, commit `58369f1f`.

## Primitives

- **Document**: an ordered list of lines, each with a lasting id, its exact text and its meaning. It never changes; an
  edit gives a new one that shares every untouched line. The original kept four copies of a part and reconciled them
  with timers, which caused most of its slowness and lost edits. Here text, drawing and tools all read the one Document.
- **Edit**: replace, insert or remove lines by id. Typing, dragging, tools and reloading all produce Edits, so undo,
  merging and "what changed" exist once.
- **Library file and instance**: a file is read once; every use of it is a placement, a colour and a winding.
- **Operation**: a tool, a pure function from Document, selection and typed settings to an Edit and a report. Its
  settings are declared once and give the form, the command line options and the checks.
- **Command**: everything a user can do, in one list. Buttons, search, keys, command line and agents are made from it.
- **Home**: the layer and the path of a part's file. Layers hide each other in this order: files beside the part, the
  project, the unofficial library, the official one. A part is changed as soon as its Home or its text differs from what
  its file last said; moving to another layer makes a version of its own there and leaves the old file.
- **Preference**: something the user has chosen, declared once. The settings screen, the command line and the reader of
  the original's settings are made from the list.
- **Viewing**: how somebody looks at parts. It says nothing about the parts.

## Crates

Arrows only point down.

| Crate | Owns | Knows nothing of |
|---|---|---|
| `decimal` | exact numbers with the original's rules, formulas | everything else |
| `mesh` | points, planes, placements, `VertexKey`, geometry | LDraw |
| `ldraw` | the file language, colours, the library, drawing context, `flatten`, inlining, checks and repairs | screens |
| `tools` | Operations, `Selection`, moving what is selected | screens |
| `viewport` | drawing models and finding what is under a point | LDraw, this app |
| `editor` | open parts, history, commands, settings, `Stage` (parts to models), jobs, `Store` | pages, files |
| `web` | the page, browser files, workers | |
| `cli` | files on disk, JSON answers, pictures | |

`oracle` compares with the original and is only used by tests.

## Seams

- `Store`: where files are (disk, a folder in the browser, the browser's own storage, a pack, memory). A write replaces
  a file whole or not at all; everything about lost files rests on that one promise. `Shelves` says which Stores have the
  files of which layer, and is the only one that reads, saves and looks for changed files.
- `Job`: work that may happen elsewhere. The page gives it to a worker, others do it at once. A worker is a second copy
  of the program without shared memory, so stable Rust is enough and cancelling always works: the worker ends.
- `SurfaceTarget`: where drawing goes. Pictures and tests draw off-screen with the same code.

## Decisions

- **Vertex identity** is `VertexKey`, which repeats the original's rounding exactly, as files were made with it. A
  comparison becomes a lookup, which is what makes the tools fast.
- **What a saved file means stays; what the original's program does wrong is fixed.** Lines of the LDraw standard follow
  the standard, `!LPE` lines the original. Every difference on purpose is in `oracle/fixes.tsv`.
- **Checks follow the Document.** `Checks` keeps what it learned about each line by its id and looks only at what changed,
  so the text, the header, the command line and typing ask the same thing at no cost. An issue is a kind and a line, never
  a text; `fix` answers with an Edit like any tool, so repairs are undone and previewed like everything else.
- **The text editor owns nothing.** `js/text.js` tells whole changed lines, `editor` turns them into one Edit, and the
  page shows what came of it. So several cursors, tied points and tools that are tried out need no second way to write.
  For each line on the screen it asks how it looks; only `ldraw` knows what the words of a line are.
- **One selection.** The lines of the text cursor are the selection of the part. Commands for lines work on the same
  lines whether they were chosen in the text or in the picture. If a change takes the line of the cursor away, the part
  itself moves the cursor to where the text shows it.
- **One row for each kind.** Kinds of issues, statements of the header and commands for the text are rows of a table with
  everything that belongs to them, so a new one is a row and can't be forgotten anywhere.
- **Files of the official library can only be looked at**, as in the original; they change on `library.ldraw.org`.
- **Drawing caches by chunk**: `Painter` cuts a part where the ids of its lines say so, so that a change draws one chunk
  again, wherever it happens.
- **Colours are mixed as they are written**, without gamma, like in every other LDraw program.
- **Content reaches the graphics chip through the queue**, as mapping memory fails if the chip went away. The page then
  gets it ready again.
- **The editor never waits.** Whatever takes time is prepared by it, done with a Store, and noted by it again
  (`saving` → `Shelves::save` → `note_written`). What only the program around it can do, a Command asks for with a
  `Request`.
- **Saving looks before it writes**, and compares with what the file said last, so that nobody's work is replaced
  unasked. No clock or date is trusted.
- **Every change has a copy at once** (`Safety`): all of a part, then each change as a file of its own. Files are only
  added, and removed in an order in which whatever is left fits together, so an end at any moment loses nothing. A copy
  knows its project, as a part can only come back where its file is.
- **Every window has its own project**: the Editor holds it, the stored settings only say which one to begin with. So
  windows don't change the project of each other.
- **The library is a pack**: an index with titles and references, and compressed blocks, which never change under their
  name. A part loads the index and the few blocks it needs. The command line makes packs.
- **One window owns the parts**, their past and their files. A second one is a `Mirror`: it gets every change as an Edit,
  sends its own as errands, and closes when the first one ends, which a lock of the browser tells. So two windows never
  write the same file.
- **English is the key of every text.** A language is one table (`languages/<code>.json`) laid over the finished page, so
  no code knows about languages. What people wrote themselves carries `translate="no"`.
- **The page works without a net**: `sw.js` keeps the page as one version and never mixes two. It is registered after the
  start, so that it can't stop one. A new version waits until no page of the old one is open, which still needs its worker.
- **A version of the page is one folder**, named after its content, and only `index.html` says which. So a browser or host
  that keeps old files can't pair them with new ones. Code asks for its files with `beside`.
- **The page talks to its own address only**, and the browser enforces it. Parts under review come through `relay/`, a
  small program for whoever hosts the page, as LDraw.org doesn't let pages of others read its files.
- **What stops the program until somebody answers** (`print`, new windows) starts in JavaScript, outside of the program's
  own work: Firefox would begin other work of the program in the middle of it, which Rust forbids.
- **The name of the program** is written in `index.html` only.
- **Settings of a tool are text**, which may be a formula, until the tool reads them. The page, the command line and
  stored settings share that form.

## Dependencies

| Crate | Why |
|---|---|
| `dioxus` | the page in Rust with real elements, so that keyboards and screen readers work |
| CodeMirror 6 (JavaScript) | no Rust text editor is near it for other alphabets, phones and screen readers; it only shows the Document. Modules: state, view, commands, autocomplete |
| `wgpu`, `bytemuck` | one drawing code for WebGPU and WebGL2 |
| `imbl` | persistent lists and tables behind Document, History and the library |
| `ethnum` | 256-bit steps of exact numbers |
| `serde`, `serde_json` | jobs, settings, command line answers |
| `miniz_oxide` | packs, archives and the original's settings, which are all Deflate |
| `png` | pictures |
| `tracing`, `tracing-wasm`, `console_error_panic_hook` | logs, never with contents of files |
| `futures-channel`, `pollster` | waiting for the graphics chip, files and answers of people |
| `wasm-bindgen`, `wasm-bindgen-futures`, `js-sys`, `web-sys` | the browser |
