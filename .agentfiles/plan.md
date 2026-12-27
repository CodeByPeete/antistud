# Plan: LDPartEditor rebuilt as a Rust web app

Temporary. Once approved, the lasting parts move to `ARCHITECTURE.md` and `.agentfiles/verify`, and this file goes.

Words used as in the review skill's `DESIGN.md`: module, interface, implementation, depth, seam, adapter, leverage, locality.
"Original" means LDPartEditor 1.9.07-dev, commit `58369f1f`.

Name: working title only. LDraw.org asks programs not to use "LDraw" in name or address; an "LD" start is welcome. The app's name lives in one place.

## 1. Goal, and what "done" means

A web app that does everything the original does, on the same files, at least 20 times faster, with a new interface and a clean codebase.

Done is when all of these hold. Each one fails if the work is wrong.

| # | Check | State today |
|---|---|---|
| 1 | Every behaviour in the list (section 7) has a passing test or a recorded walk-through in the real app | 0 of 887 proven |
| 2 | Every official part (25,235 parts, 37,517 files) opens, and saving without edits gives back the same bytes | not built |
| 3 | On the reference files, every tool gives the original's result, or differs only by a listed, approved fix | original's results repeat exactly for 7 of 9 tools checked; harness fails after the work in 2 |
| 4 | Every row of the speed table (section 6) meets its limit in the browser | original measured |
| 5 | The production code stays within the line budget (section 8) | 158,000 lines today |
| 6 | Every command works by keyboard alone, and through the command line | not built |

## 2. The primitives

The original keeps the same part in four copies (text box, linked list of lines, vertex tables, screen buffers) and reconciles them with timers and flags. That one fact causes most of its slowness and a large share of its bugs. The rewrite has one truth and derives everything else from it.

1. **Document**: an ordered list of lines. Each line has a lasting id, its exact text and its parsed meaning. A Document never changes: an edit gives a new one that shares every untouched line with the old one.
2. **Edit**: the only thing that turns one Document into the next: "replace, insert, remove these lines". Typing, dragging, tools, quick fixes, paste, replace and reload all produce Edits.
3. **Definition and instance**: a file from the library is read once; every use of it is a position, a colour and a drawing context. Never a copy.
4. **Operation**: a tool. A pure function from Document, selection and typed settings to an Edit, a new selection and a report. No window, no clock, no chance.
5. **Command**: a named action with an id, title, icon, default key, typed settings and a rule for when it applies. The one list from which menus, toolbar, search, keys, command line and agents are all made.
6. **View**: a camera, display choices and the file it shows. Drawing it and asking "what is under this point?" are separate functions of the same data.

Undo is the list of past Documents with their selection. Text and 3D can't drift apart, because both are drawn from the same Document in the same frame.

## 3. Modules

Eight crates in one workspace. Arrows only point down; the compiler enforces it.

```
        web                 cli                 adapters and screens
          \                 /
            editor                              the app without a screen
          /        \
       tools      viewport                      operations | drawing
         |            |
       ldraw          |                         the file language
         \            /
            mesh                                geometry
             |
          decimal                               exact numbers
```

| Module | Interface | What it hides |
|---|---|---|
| `decimal` | a number type, arithmetic with 32 digits rounding half up, parse, print, `evaluate(formula)` | fixed-size 128-bit digits with 256-bit intermediates, no heap; the formula parser that replaces running typed text as Java |
| `mesh` | vectors, matrices, `VertexKey`, nearest and ray queries, triangulate, split, subdivide, simplify, solids (union, difference, intersection) | spatial index, exact predicates, tolerances, the solids' tree |
| `ldraw` | `parse`, `Document::apply(Edit)`, `print`, `Library::resolve(name)`, `flatten(Document)`, `check(Document) -> problems with fixes` | the whole grammar once, the traversal context (winding, inversion, colour, texture), header rules, colour table |
| `tools` | one `Operation` per tool, all with the same shape | the algorithms ported from the original |
| `viewport` | `Scene` (definitions, instances, lines), `draw(View)`, `pick(View, point or rectangle)` | WebGPU and WebGL2, thick lines, conditional lines, transparency, materials, textures |
| `editor` | `run(Command)`, `state()`, open, save, undo | history, selection rules, drag and add gestures, keymap, settings, projects, recovery copies, external changes |
| `web` | the page | panels, search, text editor adapter, browser files, background workers |
| `cli` | the same commands for files, folders and agents, with JSON in and out | native files, picture output |

`decimal`, `mesh` and `viewport` know nothing of LDraw or this app, so each can serve another program. `ldraw` and `tools` know nothing of screens.

### Seams, only where something really varies

| Seam | Adapters |
|---|---|
| **Store**: list, read, replace atomically, watch | real folder in the browser; the browser's own storage; read-only library pack; native disk; memory for tests |
| **Jobs**: run an Operation, report progress, cancel | a pool of web workers; the current thread for the command line and tests |
| **Surface**: where drawing goes | a page canvas; an off-screen image for thumbnails, pictures and tests |

Layers of a Store answer "which file wins": open files, then project, unofficial, official. The rule exists once; the original has it five times.

### The library

library.ldraw.org doesn't let web pages of other sites load its files, only its list of releases. So:

- The command line turns the official downloads into one **library pack**: an index of names, titles, types and references, and the files in small compressed blocks. The page loads the index and then only the blocks a part needs, and keeps them on the device.
- A pack is made for each release (monthly) and for the unofficial files (daily). They stay separate, dated layers; mixing them is a known cause of broken parts.
- Part review reads single unofficial files through a small relay that reaches only library.ldraw.org and can only read.
- Every file keeps its own licence line; the pack carries the licence texts and credits. Parts are under CC BY 4.0, CC BY 2.0 or CC0, so no single label is put on the whole.

### Files and saving

- Runs as a website and, once loaded, without internet. Parts stay on the device.
- Chrome and Edge open the user's real folder. Firefox and Safari keep the parts in the browser's own storage, with open and save as files or as one archive.
- Every change is kept as a safety copy at once. The real file changes only on Save. Automatic saving, as in the original, is a setting.

### Threads

The page holds the Document, draws and handles input. Tools run in workers, each with its own copy of the program and no shared memory, so stable Rust is enough. A worker gets the text it needs and returns an Edit made for one Document version. If the Document moved on, the result is discarded and a live preview simply runs again. Cancel ends the worker, so it always works.

### Building blocks

| Part | Choice | Why |
|---|---|---|
| Page | **Dioxus** 0.7 | All Rust, so the compiler checks every button against its command. Real page elements, so screen readers and typing in every language work. A paid team, and its own accessible menus, sliders, tabs and long lists. Leptos fits as well, but its author announced "lightly maintained" in May 2026. Measured on the same screen with 2,000 rows: 102 KB against 31 KB, both answer within one frame. Canvas-drawn frameworks lose page text and accessibility. |
| Text editor | **CodeMirror 6**, the only JavaScript | No Rust editor is near it for other alphabets, phones and screen readers. It only shows the Document; its own undo is off. |
| Drawing | **wgpu** | One code for WebGPU and WebGL2. WebGL2 is still needed: Firefox on Linux has no WebGPU. The mock-up already draws thick and conditional lines in WebGL2. |
| Exact numbers | own, in `decimal` | No Rust library equals Java's rules; checked against Java. |
| Solids | port of the original's method | Rust libraries want closed shapes; existing files depend on the original's results. |
| Shared lines | `imbl` | Proven persistent list. |
| Triangulation, outlines, pictures | `spade`, `skrifa` with `lyon`, `png` | Maintained, pure Rust. |

### Numbers

- A line keeps its exact text. Its numbers are exact decimals; drawing uses 32-bit copies relative to the part.
- New numbers are printed by one formatter with the original's rules (matrix 5 places, coordinates 3, the 9999/0000 rule, the fine-snap exceptions).
- **Vertex identity** is one function, `VertexKey`. The original multiplies by 1000 as a 32-bit float, rounds to two places and compares. The key reproduces that exactly, including the coarser steps far from the origin, and turns a comparison into a lookup. This is what makes merging, adjacency and edge finding fast.

## 4. The interface

Reference: the interactive design in `.agentfiles/design/part-editor.html` (sources beside it).

**Mental model, four places.** Left is what you take from (parts, primitives, colours). The centre is the part. Right is what you change (the selection, or a tool). Below is what is written (text, header, problems). Each behaviour of the list has one of these homes, and one search finds all of them by the new and the original name.

**Look: as quiet as the best current apps (Linear), with one idea of its own.**
- The part and its text sit in one raised work area. Everything around it is dimmer and has no frame, so it steps back.
- Neutral greys, near black or near white, with hairlines at 8 to 10 % strength. Structure is felt, not seen.
- One rule for colour: yellow (LDraw 14) is what you hold and what is about to happen: the selection, its text line, a tool's preview and the one button that applies it. Red with a shape is a problem. Nothing else is coloured, except the part and the three axes. If the part itself is yellow, the held colour turns blue. Text contrast is at least 4.5:1.
- The tools for the hand (select, move, rotate, scale, add, snap) are one small bar at the bottom of the view. The floor shows the stud grid of a baseplate, fading out, with a soft shadow under the part.
- Inter for words, JetBrains Mono for part text, 13 px. Icons are 16 px, one colour; what the tool makes is bright, the rest dim. Old tool names appear on hover and in search only.
- No pills, badges, glow, gradients or accent colours beyond this.

**Behaviour.**
- A tool shows its result in yellow, on the part and in the text, plus one sentence. The button says what will happen ("Add 8 lines"). Nothing changes until it is pressed; undo is offered after.
- Display choices are small live pictures of the open part.
- Fields take formulas and can be dragged by their letter. Text, handles and fields change together.
- Dividers show a grip that follows the pointer, the marker of a choice slides to the new one, panel buttons never move, every animation can be interrupted, and none runs if the system asks for less motion.
- Layout is the user's: one, two or four views, text below or beside, panel sizes, saved layouts, second window. "Four views, text beside" is the original's arrangement. Every key can be changed; the original's are the default.
- Below 1,000 px the left panel folds away, below 640 px the three outer places become one row of buttons.
- Every control is a real element with a name, so keyboards, screen readers and agents use the same page.

## 5. Future use-cases and how the design covers them

| # | Scenario | Covered by |
|---|---|---|
| 1 | Two authors edit one part live from two countries, one on a train that loses signal | Edits speak about line ids, not positions, so they can be exchanged and merged; a sync adapter feeds them in |
| 2 | A 500,000-line scanned part is opened on a phone | shared lines, one definition per file, drawing cost follows what changed; limits per device reported, never a crash |
| 3 | An agent repairs 2,000 unofficial parts overnight and hands back one readable change per part | commands run without a screen; an Edit is the reviewable change |
| 4 | A blind author corrects a part with a screen reader alone | every command has a name and result text; the text view is a real text field; selection is described in words |
| 5 | LDraw.org adds a new line type; old programs' files must still come back byte for byte | unknown lines keep their text; one grammar to extend |
| 6 | The tab dies in the middle of a save to a flaky network drive | Store replaces atomically; the recovery copy holds every Edit |
| 7 | The same file is open here and in Notepad, and both change it | Store watches; both sides become Edits on the common ancestor and are merged by line or asked about |
| 8 | One brick is edited in place inside a 30,000-part model | instances are positions of shared definitions; the edited one is the only one that changes |
| 9 | The part is inspected in a headset with hand controllers | a View is a camera plus display choices; one more adapter for Surface and input |
| 10 | A 3D scanner streams triangles while the author replaces regions with clean primitives | a stream is a series of Edits; fitting is an Operation |
| 11 | Thirty school tablets work offline and pass work on by a code on the screen | library pack kept on the device; a Document is small text |
| 12 | Renaming a subpart changes 140 other files, and one undo takes it all back | a history step holds a set of Edits across Documents |
| 13 | A result from 2026 must be reproduced to the byte in 2036 | Operations are pure, with no clock or chance; a recipe is the list of commands with settings |
| 14 | The making of a part is turned into a film | history is a list of Documents; the off-screen Surface draws each |
| 15 | The parts tracker checks every upload on its server, 1,000 files a second | `ldraw::check` has no screen and no global state |
| 16 | A shop shows only the 3D view on its own page | `viewport` stands alone |
| 17 | An author with a tremor uses one switch and large targets | every drag has a command with typed values; sizes come from one scale setting |
| 18 | A 3D mouse turns the view while a pen draws lines | gestures are state machines fed by input events; camera and drawing are separate ones |
| 19 | A part is printed as a solid with 0.1 mm play | solids and offsets live in `mesh`; export is one more printer for a flattened Document |
| 20 | A slider changes a constant and 5,000 dependent lines follow at 60 frames a second | constants belong to the Document; only dependent lines are evaluated again |
| 21 | A hostile file doubles itself through 40 levels, with a giant picture and an endless formula | definitions are not copied; depth, size, step and memory limits at every entry |
| 22 | The interface runs in Arabic with a Japanese keyboard and decimal commas | texts in one catalogue; layout by start and end, not left and right; number entry separate from number format in files |
| 23 | A stranger's tool, written in another language, appears in the search and can be undone, but can't touch files | an Operation is data in, Edit out; it can run as a sandboxed worker |
| 24 | A reviewer sees in 3D what changed between two versions | the Edit between two Documents marks exactly the changed lines |
| 25 | The graphics chip resets while the laptop is undocked from two 5K screens during a drag | the Scene can be rebuilt from Documents at any time; the gesture is not in the graphics layer |
| 26 | A library update arrives with 12 parts open; one was moved and two now clash | the library is a versioned layer; open files stay on top and problems are checked again |
| 27 | A 4,000-colour picture becomes triangles without gaps | triangulation and exact predicates in `mesh`; new Operation only |
| 28 | A lab without internet installs from a USB stick | the program is static files plus one library pack; the command line can serve them |
| 29 | A colour-blind author presents on a washed-out projector | colours are named by role in one table; every state also has a shape |
| 30 | In five years the drawing layer or the page framework is replaced | only `viewport` or `web` changes; nothing below knows them |

## 6. Speed

Limits are for the web build on this computer, original best of three. "At least 20 times faster, or under 8 ms", since nobody can notice less than one frame.

| Work | Original | Limit | Seen in the trial |
|---|---|---|---|
| Open 28,499-line part (4510086c) | 5,116 ms | 250 ms | 8.4 ms (reading only, checks left out) |
| Open 24,446-line part (6362614a) | 4,704 ms | 235 ms | 7.3 ms (same) |
| Open brick 3001 | 20.3 ms | 8 ms | 0.5 ms (same) |
| Unify vertices, 4510086c | 38.6 s | 1.9 s | |
| Add edges, 4510086c | not finished in 100 s | 5 s | |
| Add edges, 1,293 lines | 253 ms | 13 ms | |
| Find gaps (T-junctions), 1,010 lines | 16 s | 800 ms | |
| Lines where shapes cross, 1,293 lines | 17 s | 850 ms | |
| Reduce mesh, 1,293 lines | 3.0 s | 150 ms | |
| Type one character or drag one vertex, 28,499 lines, until text and view agree | up to 1.8 s wait by design | 16 ms | |

Drawing speed, start time and memory of the original are not measured yet: that needs its window on the real graphics chip. Step 1 does it and adds the rows. First page load: under 3 MB before the library.

How the speed is earned: work follows what changed instead of the whole file; lookups by key instead of comparing everything; definitions used many times instead of copied; no waiting timers.

## 7. Safety: how nothing gets lost

1. **The behaviour list.** The whole source was read, then every row was confirmed again in the code: of 1,459 rows, 317 had a wrong detail and were corrected, 133 were missing and were added. Merged, that is 887 distinct behaviours, checked against all 132 keys, 1,424 texts, 1,106 handlers, 211 settings and 41 open issues. Each names its source and its proof: 378 by comparing with the original, 167 by small tests, 88 by pictures, 254 by a walk through the app. The list is a file in the repository, and a check fails if one has no proof. Screen and menu rows were read, not yet clicked, in the original; step 1 records those.
2. **The original as judge.** It already runs without a window and gives its results as text. The same files go through both programs and every difference is either a mistake or a listed fix.
3. **The official library as test data**: every part must open, look the same in numbers, and save unchanged.
4. **Random input** against the parser, the formula reader and every Operation: never a crash, never a broken Document.
5. **Way back at any time.** Both programs use the same files. The original stays untouched.

### Rule for the original's faults

284 are listed. One rule decides them, so they need no case-by-case judgement:

- What a **saved file means** stays. Lines defined by the LDraw standard follow the standard; lines the original invented (`!LPE`) keep the meaning the original gave them.
- What the **program does wrong** gets fixed: lost edits, wrong counts, results that change from run to run.

Each fix is listed with its row, so any of them can be turned back.

### What is left out

Only what does nothing today: the plug-in interface without a loader, the unfinished Vulkan switch, the debug menu and an unused teapot. Adding wishes from the issue list is a separate task, except those the design answers anyway: command line (#1204), pictures of parts (#1189), a colour-blind palette (#185), unhide the last hidden (#519), correct transparency (#632).

## 8. Rules for the build

**Line budget, production code: 42,000** (27 % of the original). Per module, Rust unless noted:

| decimal | mesh | ldraw | tools | viewport | editor | web | cli | WGSL, CSS, JS |
|---|---|---|---|---|---|---|---|---|
| 900 | 5,500 | 6,500 | 8,000 | 4,000 | 6,000 | 8,500 | 600 | 2,000 |

A module over budget is redesigned, not granted more.

- Stable Rust. No `unsafe` in our code. No global changeable state. No `unwrap` or panic in production; every function that can fail says how.
- Every tool has one shape, every command one entry, every tolerance and rounding rule one place.
- At most 20 direct dependencies, each named in `ARCHITECTURE.md` with its reason.
- JavaScript only inside the text editor adapter.
- Every input is limited: file size, nesting, picture size, formula steps, job time, undo memory.
- The page may only load its own files and talk to the one address that brings LDraw data. File access only to folders the user picked.
- No sleep, no timer and no chance in tests.
- Debug logs at every seam, never with file contents.

### Fit

Reuses: the original's algorithms and texts (MIT, credited), its sample files, its default keys and settings files (imported once). Standards ratified after the original are followed too: today that is the CC0 licence line. Replaces: everything else. Removes nothing outside this folder. `icon.svg` stays the icon.

## 9. Building it

1. **Judge first.** Repository, behaviour list, original's results and speeds stored, checks running and failing.
2. **One thin line through everything.** Open a real part, see it, type, drag a vertex, add edges, save to a folder. The riskiest pieces come first: exact numbers against Java, 28,000 lines at 16 ms, drawing in both graphics modes, the text editor joined to the Document. The interfaces of all modules are settled here. The approved design (section 4) is the target for every screen.
3. **Four builders in parallel**, each with its own rows and folders: tools and solids; drawing and interaction; text, checks and header; files, library, projects and settings. Each delivers the screens for its rows. Merged one at a time, all checks green.
4. **Whole check.** Every row proven, speeds measured, one walk through the app as a part author, clean-pass, `ARCHITECTURE.md` and `.agentfiles/verify` final.
5. **You try it**, on the finished app.
6. **Name and publishing** only when you say so.
