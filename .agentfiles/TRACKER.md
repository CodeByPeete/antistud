# Tracker

## Downloaded packages were partly committed

The ignore rule came after the first commit of `crates/web`, so 223 files of `node_modules` got in. They are still in the history and must leave it before the repository is published.

- **Tags:** bug
- **Priority:** medium
- **Status:** open
- **Area:** `.gitignore`, history
- **Opened:** 2026-12-28 at ccc3f35
- **Fix:** taken out of the current state; the history needs a rewrite, which the user decides at publishing

## Buttons and the help named commands that don't exist

"Duplicate" beside a selection only said that there is no such command, and the page with the most important keys left out points, lines, faces, subparts and "Select nothing".

- **Tags:** bug
- **Class:** a name that nobody checks
- **Priority:** high
- **Status:** fixed
- **Area:** `crates/editor/src/command.rs`, `crates/web/src/panels/selection.rs`, `crates/web/src/overlays/about.rs`
- **Opened:** 2026-12-28 at ce2c764
- **Evidence:** the checks "a copy lies on top" in `walks/panel.js` and "the keys for selecting are there" in `walks/settings.js` failed
- **Cause:** the page named commands by plain texts, and a wrong one was skipped or only failed when it was pressed
- **Fix:** the page names them with `command!`, which doesn't compile if there is none; the command `duplicate` is there now, as the design has it, test `a_duplicate_lies_on_top_and_leaves_what_was_copied`

## A file that is gone for a moment was never followed again

If somebody looked exactly while another program replaced the file of an open part, the part counted as "not saved yet" from then on and missed every later change.

- **Tags:** bug
- **Class:** a passing state taken for a lasting one
- **Priority:** high
- **Status:** fixed
- **Area:** `crates/editor/src/part.rs` (`File`), `crates/editor/src/project/files.rs` (`note_file`)
- **Opened:** 2026-12-28 at fe2ec9c
- **Evidence:** `walks/folders.js` failed about one run of ten; the recorded reads show `NotFoundError` at that moment
- **Cause:** a missing file made the part forget where its file was
- **Fix:** the part remembers it and follows the file as soon as it is back; test `a_part_whose_file_comes_back_follows_it_again`

## Background workers pile up and a dead one goes unnoticed

After every answer the busy worker became the spare one, and the spare one that was already waiting was dropped without being ended. A worker that died never answered, so the tool seemed to run forever.

- **Tags:** bug
- **Class:** something that was started has no owner that ends it
- **Priority:** high
- **Status:** fixed: 2026-12-28
- **Area:** `crates/web/src/work.rs`, `crates/web/js/worker.js`
- **Opened:** 2026-12-28 at dd37e9a
- **Evidence:** `.agentfiles/verify/walks/workers.js`: 12 workers before, never more than two now
- **Cause:** `own.spare = own.busy.take()` replaced a live worker; nobody listened to `onerror`, which doesn't hear rejected promises either
- **Fix:** 19a616c: a worker ends when nobody holds it any more; one that fails ends its tool with a sentence and is replaced

## The picture stayed blank after the browser took WebGL away

Browsers without WebGPU take the graphics chip away when they need it, most often on phones. Nothing was drawn anymore until the page was loaded again.

- **Tags:** bug
- **Class:** an outside resource is taken for granted
- **Priority:** high
- **Status:** fixed: 2026-12-28
- **Area:** `crates/web/src/views/canvas.rs`
- **Opened:** 2026-12-28 at db72678
- **Evidence:** `.agentfiles/verify/walks/graphics.js`
- **Cause:** `wgpu` tells a lost chip only with WebGPU; with WebGL only the canvas does, and it stays lost unless the page asks for it back
- **Fix:** the page asks for it back and sets the graphics up again. The walk proves the same for WebGPU.
- **Related:** The page stopped when the graphics chip went away

## Finding what is under the pointer took longer than a frame on big parts

Every shape was compared with the pointer: 55 ms for a press on the largest part, where a frame has 16 ms.

- **Tags:** bottleneck
- **Class:** work follows the size of the file instead of what is asked
- **Priority:** high
- **Status:** fixed: 2026-12-28
- **Area:** `crates/viewport/src/pick.rs`
- **Opened:** 2026-12-27 at 608ac96
- **Evidence:** `.agentfiles/verify/walks/speed.js`, row "press"
- **Fix:** every model has a tree of its shapes (`pick/tree.rs`), made with the first question; a press takes 6 to 10 ms

## The page stopped when the graphics chip went away

Sending new shapes to a lost chip ended the whole program; it should set the graphics up again.

- **Tags:** bug
- **Class:** an outside resource is taken for granted
- **Priority:** high
- **Status:** fixed: 2026-12-27
- **Area:** `crates/viewport/src/gpu.rs`, `crates/web/src/views.rs`
- **Opened:** 2026-12-27 at 6362c3d
- **Evidence:** `createBuffer failed … mappedAtCreation == true`
- **Cause:** buffers were filled through mapped memory, which fails on a lost chip, and nobody waited for the loss
- **Fix:** content goes through the queue; `keep_graphics` waits for `Lost` and starts again, ten times at most. `walks/graphics.js` proves it.

## The small build used features that browsers don't have

`wasm-opt --all-features` made a file that Chrome refuses, so the page stayed empty.

- **Tags:** bug
- **Priority:** high
- **Status:** fixed: 2026-12-27
- **Area:** `crates/web/build`
- **Opened:** 2026-12-27 at 6362c3d
- **Evidence:** `Invalid import kind 127, enable with --wasm-compact-imports`
- **Fix:** only the features that the Rust compiler names in the file

## Delete did nothing after settings of the original were taken over

The key was stored as `Del`, which no browser sends. In other languages every key would have had a wrong name.

- **Tags:** bug
- **Class:** a text for people read as data
- **Priority:** high
- **Status:** fixed
- **Area:** `crates/editor/src/settings/original.rs`
- **Opened:** 2026-12-28 at 8aa76d3
- **Evidence:** the settings walk left `delete: Del` in the stored keys, and pressing Delete started no command
- **Cause:** keys were taken from the names the original shows in the language of its user
- **Fix:** they come from the numbers beside those names (`key3DKeys`, `keyTextKeys`); tests `settings_of_the_original_are_taken_over`, `keys_of_the_original_are_named_like_browsers_do`

## Pictures can't be put into a part as text, nor taken out

The original turns a PNG into `!DATA` lines and writes such lines back as a PNG. Both conversions exist and are tested, but no command leads to them, on the page or the command line. The list of behaviours counts them as proven.

- **Tags:** missing
- **Class:** a test that proves a function and not what a user can do
- **Priority:** medium
- **Status:** fixed
- **Area:** `crates/ldraw/src/texture/data.rs`, `crates/editor/src/command.rs`
- **Opened:** 2026-12-28 at 458d968
- **Evidence:** TXT-043 and TXT-044 are proven only by `crates/ldraw/tests/texture.rs`; the search on the page finds no such command
- **Fix:** the commands `embed-picture` and `save-embedded-pictures`, also on the command line, proven by what a user does; the size limit is the setting `picture-limit` now, which nothing could change before

## Search results with the same name crashed the page

`p/2-8sphe.dat` and `p/8/2-8sphe.dat` have the same title. Builds with checks stopped as soon as the search showed both.

- **Tags:** bug
- **Class:** things told apart by what they are called
- **Priority:** medium
- **Status:** fixed
- **Area:** `crates/web/src/overlays/search.rs`
- **Opened:** 2026-12-28 at 458d968
- **Evidence:** the check "the same name and title in other folders" in `walks/files.js` failed: 0 rows instead of 3
- **Cause:** the rows were told apart by icon, name and note, since f9e1815
- **Fix:** they are told apart by where they lead

## The help for the mouse says what another button does

It says "Drag: Turn" and "Shift drag: Move the view". The left button draws a rectangle around what will be selected, and with Shift it moves what is selected; the middle one turns and the right one moves the view.

- **Tags:** bug
- **Priority:** medium
- **Status:** fixed
- **Area:** `crates/web/src/overlays/about.rs` (`CHEATS`)
- **Opened:** 2026-12-28 at ce2c764
- **Fix:** the help says what the buttons do, also after they were swapped; `walks/settings.js` compares both

## Some modules are over their line budget

`editor`, `cli` and the styles were larger than planned, while the other modules were smaller.

- **Tags:** debt
- **Priority:** medium
- **Status:** fixed
- **Area:** `crates/editor`, `crates/painter`, `crates/store`
- **Opened:** 2026-12-28 at dd37e9a
- **Fix:** drawing and storing files are crates of their own now. The whole has 40,000 lines of the 42,000 that were planned; what is left in `editor` (9,058 of 6,000) is one topic, the abilities of the program

## Files could be opened before the page knew where they are

Right after the start, "Open again" said that a file doesn't exist.

- **Tags:** bug
- **Priority:** medium
- **Status:** fixed
- **Area:** `crates/web/src/projects.rs` (`places`)
- **Opened:** 2026-12-28 at fe2ec9c
- **Fix:** whoever needs the places of files waits until they are there; checked by `walks/folders.js`

## Two windows can take back each other's settings

A setting that changes in one window, such as which project is open, is lost if the other window writes its settings before it has heard of that.

- **Tags:** bug
- **Class:** the whole is written where only a part of it changed
- **Priority:** medium
- **Status:** fixed
- **Area:** `crates/web/src/settings.rs` (`use_kept`, `follow`)
- **Opened:** 2026-12-28 at eac4e88
- **Evidence:** `walks/safety.js`, last part, about one run of ten: the second window stores the project "Boats", and 20 ms later the first one stores its settings with "My parts"
- **Cause:** each window writes all settings whenever its own text of them changes, also what it doesn't know the latest state of
- **Fix:** every setting is stored under its own name, so a window writes only what it changed; checked by `walks/safety.js`

## The search preferred other commands to one with exactly the old name

"Top" gave the options for selecting instead of the view from above, although everything should be found by its name in the original.

- **Tags:** bug
- **Class:** the same rule applied to only some of the names
- **Priority:** medium
- **Status:** fixed: 2026-12-28
- **Area:** `crates/editor/src/naming.rs`, `crates/web/src/overlays/search.rs`
- **Opened:** 2026-12-28 at db72678
- **Evidence:** test `commands_are_found_by_their_new_and_their_old_names`
- **Cause:** only the title could match exactly or at the beginning
- **Fix:** one rule ranks all names of commands and settings

## Every change of the largest part cost more than a frame

Undo took 16 to 25 ms and moving everything 25 to 30 ms, where a frame has 16 ms.

- **Tags:** bottleneck
- **Class:** work follows the size of the file instead of what changed
- **Priority:** medium
- **Status:** fixed: 2026-12-28
- **Area:** `crates/editor/src/project/rescue.rs`, `crates/web/src/panels/parts.rs`
- **Opened:** 2026-12-28 at dd37e9a
- **Evidence:** `.agentfiles/verify/walks/speed.js`, rows "undo" and "move everything"
- **Cause:** the safety copy was written for every step of a movement, and the list of used files went through all lines
- **Fix:** what is held is copied once it is let go, the list takes the counts that the editor has, and
  the painter compares lines without copying them. Undo now takes 13.6 ms, typing 13.1 and moving everything 14.0 (medians;
  12 to 16.4 depending on which core of the processor the browser gets).
  A second window still hears every step, so it is slower while everything of such a part moves.

## Two cursors in one line tell the editor two overlapping changes

`js/text.js` reports each changed range by itself, although both ranges belong to the same line.

- **Tags:** bug
- **Priority:** medium
- **Status:** fixed: 2026-12-28
- **Area:** `crates/web/js/text.js`
- **Opened:** 2026-12-27 at 608ac96
- **Fix:** whole changed lines are told as one change; proven in `walks/text.js`

## "Fix all" signed a part with a made-up author

Without a name in the settings it wrote "Your Name [your-name]" and then reported no problem.

- **Tags:** bug
- **Class:** a placeholder counts as an answer
- **Priority:** medium
- **Status:** fixed: 2026-12-28
- **Area:** `crates/ldraw/src/header.rs`, `crates/editor/src/text.rs`
- **Opened:** 2026-12-28 at dd37e9a
- **Evidence:** test `signs_only_with_a_real_name`
- **Cause:** the repair of a missing author always gave a text, also when there was no name
- **Fix:** 0b98841: it changes nothing then, and says that a name is needed

## Messages put the browser's words where a file name belongs

Opening a file that is gone said "A requested file or directory could not be found at the time an operation was processed. doesn't exist".

- **Tags:** bug
- **Class:** a text that means different things
- **Priority:** medium
- **Status:** fixed
- **Area:** `crates/web/js/device.js`, `crates/web/src/device.rs`
- **Opened:** 2026-12-28 at e68d395
- **Evidence:** picture of `walks/text.js`: "It is gone doesn't exist"
- **Cause:** `StoreError::Missing` holds a path, and the message of the browser was put there
- **Fix:** every error of a file says which one it is about (`about`); without that, the browser's own sentence stands alone

## Files of an older build stayed in the page

`dist/` still had the page of a former layout, so everybody would have loaded twice as much for the time without a net.

- **Tags:** bug
- **Priority:** medium
- **Status:** fixed
- **Area:** `crates/web/build`
- **Opened:** 2026-12-28 at e68d395
- **Cause:** a build only removed what it makes itself today, and the list for the time without a net has whatever is there
- **Fix:** a build begins with nothing but the packs and what links in, and fails if the first visit gets larger than 3 MB

## Shapes inside of subparts couldn't be changed, and nothing said why

Delete did nothing and tools asked to select something, although a shape was selected.

- **Tags:** bug
- **Class:** an action that ends without a word
- **Priority:** medium
- **Status:** fixed
- **Area:** `crates/editor/src/clipboard.rs`, `form.rs`, `movement.rs`
- **Opened:** 2026-12-28 at 8aa76d3
- **Evidence:** seen in part 3001.dat
- **Cause:** an edit without changes counted as done
- **Fix:** `Problem::InSubpart` and `Problem::OnlyPoints` say it; test `what_cannot_be_deleted_or_moved_says_why`

## “Light or dark” had no effect when the look follows the device

It went through three choices, of which two looked the same.

- **Tags:** bug
- **Class:** a switch of the stored value instead of what is seen
- **Priority:** medium
- **Status:** fixed
- **Area:** `crates/web/src/app.rs`, `crates/editor/src/command/file.rs`
- **Opened:** 2026-12-28 at 8aa76d3
- **Evidence:** `walks/settings.js` checks it for both schemes of the device
- **Cause:** only the page knows what the device wants, but the editor chose
- **Fix:** `Request::SwitchLight`: the page chooses the opposite of what is seen

## Of points behind each other the hidden one was taken

The original does the same: it takes the one with the lowest coordinates.

- **Tags:** bug
- **Class:** a choice by order instead of by meaning
- **Priority:** medium
- **Status:** fixed
- **Area:** `crates/editor/src/adding.rs` (`press`)
- **Opened:** 2026-12-28 at 8aa76d3
- **Evidence:** edges drawn over a box ended at its back
- **Cause:** points that fall together on the screen were merged in the order of their keys
- **Fix:** the nearest comes first; test `of_points_behind_each_other_the_one_in_front_is_taken`

## The panel showed another edge colour than the text and the views

With a main colour other than 16, the panel showed the edge colour of 16 for a line with colour 24.

- **Tags:** bug
- **Class:** one thing worked out in two places
- **Priority:** low
- **Status:** fixed
- **Area:** `crates/ldraw/src/colour.rs`, `crates/web/src/panels/colours.rs`
- **Opened:** 2026-12-28 at ce2c764
- **Evidence:** the check "one edge colour" in `walks/panel.js` failed: `rgb(51 51 51)` instead of `rgb(128 128 128)`
- **Cause:** the panel and the text each found the colour by themselves
- **Fix:** both ask `Palette::seen`

## The first opening of the largest part is just over its limit

254 ms in a new browser where 250 ms are allowed; later openings take 216 to 238 ms.

- **Tags:** bottleneck
- **Priority:** low
- **Status:** fixed
- **Area:** `crates/web`
- **Opened:** 2026-12-28 at d0376f7
- **Evidence:** `.agentfiles/verify/walks/speed.js`, row "open"
- **Fix:** it takes 200 to 230 ms since drawing works piece by piece; `walks/speed.js` opens the part five times in a new page and fails if the middle time is over 250 ms

## One run of "Fix all" can leave problems that a repair uncovered

A repair can bring up the next problem, for example a copy that only became one, and that waits for a second run. Of 240 parts damaged at random, 156 came to rest after one run, 71 after two and 13 after three or four; none loops and none crashes.

- **Tags:** challenge
- **Priority:** low
- **Status:** fixed
- **Area:** `crates/ldraw/src/repair.rs`
- **Opened:** 2026-12-28 at 109f2f4
- **Fix:** "Fix all" goes on with what a repair brings up, all as one step for undo; test `fixing_all_goes_on_with_what_a_repair_brings_up`

## Pasting right after copying can bring what was copied before

Ctrl+V within a few milliseconds of Ctrl+C, as a macro sends it, inserts the lines that were in the clipboard before.

- **Tags:** bug
- **Class:** a deed counts as done before it is
- **Priority:** low
- **Status:** fixed
- **Area:** `crates/web/src/app.rs` (`give`), `crates/web/src/shell.rs` (`press`, `paste`)
- **Opened:** 2026-12-28 at 4b9cf3d
- **Evidence:** `walks/moving.js` with both keys at once and LDraw lines in the clipboard: 2 of about 12 runs failed
- **Cause:** `navigator.clipboard.writeText` ends some time after the key
- **Fix:** the copy, cut and paste events of the browser are used, which are done at once; checked by `walks/moving.js`

## Drawing tests hang when several graphics devices open at once

- **Tags:** challenge
- **Priority:** low
- **Status:** fixed: 2026-12-27
- **Area:** `crates/viewport/tests/picture.rs`
- **Opened:** 2026-12-27 at 6362c3d
- **Cause:** NVIDIA's Vulkan driver blocks itself
- **Fix:** all tests of a program share one `Renderer`

## Chrome without a window can't show or keep graphics

It draws on the processor and loses the chip after each picture, or leaves the graphics out of screenshots.

- **Tags:** challenge
- **Priority:** low
- **Status:** fixed: 2026-12-27
- **Area:** `.agentfiles/verify/browser`
- **Opened:** 2026-12-27 at 6362c3d
- **Fix:** a normal Chrome on an invisible screen (`sway`) with the real graphics chip

## The original could not be started after a worktree was removed

The list of its libraries pointed into the checkout in which `oracle/setup` had been run.

- **Tags:** bug
- **Priority:** low
- **Status:** fixed
- **Area:** `oracle/setup`
- **Opened:** 2026-12-28 at 2a62772
- **Cause:** paths were written as seen through the link `.reference`
- **Fix:** they are written as where the files really are

## Four views could show the same direction twice

Two corners were different directions, but both looked like and were named “Three quarters”.

- **Tags:** bug
- **Class:** two names for the same
- **Priority:** low
- **Status:** fixed
- **Area:** `crates/editor/src/viewing.rs` (`arrange`)
- **Opened:** 2026-12-28 at 8aa76d3
- **Evidence:** seen after a corner view
- **Cause:** directions were compared by themselves and not by their names
- **Fix:** test `new_views_look_from_where_no_other_does`

## Small flaws of the look

A stray baseplate in the pictures of basic forms, coordinates and their unit under the toolbar, an empty search that said nothing, and “Three quarters” that the search didn't know.

- **Tags:** bug
- **Class:** only seen by eye
- **Priority:** low
- **Status:** fixed
- **Area:** `crates/editor/src/gallery.rs`, `crates/web/style/views.css`, `crates/web/src/overlays/search.rs`
- **Opened:** 2026-12-28 at 8aa76d3
- **Evidence:** seen while making a part by hand
- **Cause:** each its own
- **Fix:** test `every_picture_stays_in_its_cell_however_it_is_turned` and the walks
