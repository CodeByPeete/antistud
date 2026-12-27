# Tracker

## Finding what is under the pointer takes longer than a frame on big parts

Every shape is compared with the pointer: 55 ms for a press on the largest part, where a frame has 16 ms.

- **Tags:** bottleneck
- **Class:** work follows the size of the file instead of what is asked
- **Priority:** high
- **Status:** open
- **Area:** `crates/viewport/src/pick.rs`
- **Opened:** 2026-12-27 at 608ac96
- **Evidence:** `.agentfiles/verify/walks/speed.js`, row "press"
- **Fix:** look up in a tree of the shapes; given to the owner `view`

## Two cursors in one line tell the editor two overlapping changes

`js/text.js` reports each changed range by itself, although both ranges belong to the same line.

- **Tags:** bug
- **Priority:** medium
- **Status:** open
- **Area:** `crates/web/js/text.js`
- **Opened:** 2026-12-27 at 608ac96
- **Fix:** join ranges that share a line; given to the owner `text`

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
- **Fix:** content goes through the queue; `keep_graphics` waits for `Lost` and starts again, ten times at most. The restart itself has no test yet.

## The small build used features that browsers don't have

`wasm-opt --all-features` made a file that Chrome refuses, so the page stayed empty.

- **Tags:** bug
- **Priority:** high
- **Status:** fixed: 2026-12-27
- **Area:** `crates/web/build`
- **Opened:** 2026-12-27 at 6362c3d
- **Evidence:** `Invalid import kind 127, enable with --wasm-compact-imports`
- **Fix:** only the features that the Rust compiler names in the file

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
