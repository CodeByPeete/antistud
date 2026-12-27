# Building the rest

Temporary, for the time four builders work in parallel. Read first: `ARCHITECTURE.md`, `.agentfiles/plan.md` (sections
3, 4, 6, 7, 8), `.agentfiles/verify/README.md`, and the code of the module you build on.

What works today: open, see, type, select, drag a point, "Add edges" with preview, undo, save, on the page and on the
command line. `crates/tools/src/edges.rs` is the example for a tool, `crates/tools/tests/original.rs` for its proof.

## Who owns what

`.agentfiles/behaviours/owners.tsv` gives every behaviour to one of four owners. `.agentfiles/behaviours/check <owner>`
lists what is open; the full text, source and known fault of each is in `behaviours.jsonl` (use `jq`).

| Owner | Folders and files |
|---|---|
| `tools` | `crates/mesh`, `crates/decimal`, `crates/tools`, `crates/ldraw/src/solid*`, `crates/web/src/panels/tool*`, `oracle/` |
| `view` | `crates/viewport`, `crates/editor/src/{stage,painter,viewing}*`, `crates/editor/src/command/{view,select}*`, `crates/tools/src/{grip,selection}*`, `crates/web/src/{views,shell}*`, `crates/web/src/panels/selection*` |
| `text` | `crates/ldraw` (except solids and library), `crates/editor/src/command/edit*`, `crates/web/src/text*`, `crates/web/js/text.js`, panels for header and problems |
| `files` | `crates/ldraw/src/library*`, `crates/editor/src/{store,settings,project}*`, `crates/editor/src/command/file*`, `crates/web/src/{app,folder,library,overlays,settings,work}*`, `crates/web/src/panels/{parts,colours}*`, `crates/web/{build,index.html}`, `crates/cli` |

A small change in another owner's file is fine where a behaviour of yours needs it (one more field, one more line in a
list, a function made public); keep it small, since all four are merged. Never move or rename another owner's code.

## Rules

- The original's code is in `.reference/original/src`. Port what it computes, not how it is written.
- Every behaviour gets a proof named `proves: <ids>` in a test or walk. `proof` in the row says which kind is expected:
  comparison with the original, small test, picture, or walk. A walk must check something and fail if it is wrong.
- `verdict` and `was` tell what the row said wrongly before; `behaviour` is right. A `defect` is a fault of the original:
  it gets fixed after the rule in `ARCHITECTURE.md`. If a comparison then differs, list it in `oracle/fixes.tsv`.
- Results equal the original's within the precision of files, for every sample that the tool can work on.
- Speed: section 6 of the plan. Work follows what changed; look up by `VertexKey` or a tree instead of comparing all
  with all.
- The page follows the approved design in `.agentfiles/design/` (`app.js`, `body.html`, `style.css`; open
  `part-editor.html`): same places, words and measures. Plain names; the original's names go into `formerly`.
  Everything works by keyboard alone and every control has a name.
- Everything a user can do is a `Command` or a field of a tool, so that the command line and agents can do it too.
- Line budgets in section 8 of the plan are for the whole crate. Shorter is better.
- No `unsafe`, `unwrap`, `panic!`, global state, sleeping or timers. New dependencies only if the plan names them;
  `cargo` must stay on stable.
- Keep `ARCHITECTURE.md` (decisions only) and `.agentfiles/verify` true.
- Four builders share this machine: use at most 5 jobs for `cargo` (`-j 5`), one browser at a time, and stop what you
  started.

## Handing over

Commit on your branch in steps that each compile and pass. At the end: `cargo fmt --check`, both `clippy` calls without
a warning, the tests of the crates you touched, `check <owner>` empty except for rows you name with a reason, and the
walks you added passing in both graphics modes. Report: what is proven, what is not and why, speeds measured, and
anything in another owner's files that you changed.
