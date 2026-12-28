# Checking the app

Once per checkout: `oracle/setup` (fetches the original, a JDK and the official library into `.reference`; a link named
`.reference` to one that exists does it too) and `npm ci` in `crates/web`. `wasm-bindgen` must have the version in
`Cargo.lock`.

| What | How |
|---|---|
| Everything without a page | `cargo test --release -p <crate>`, with `-- --include-ignored` also the comparisons with the original and the speeds; `cargo clippy --workspace --exclude web --all-targets` |
| The page compiles | `cargo clippy -p web --target wasm32-unknown-unknown` |
| Build the page into `dist/` | `crates/web/build`, or `crates/web/build quick` (35 s, with logs) |
| Use the page | `.agentfiles/verify/browser start [webgpu\|webgl]`, then `walk NAME` or `cli …`, at the end `stop` |
| Look at a part without a page | `cargo run --release -p cli -- picture FILE OUT.png --faces real --lines black --theme dark --toggle show-points`; `help` tells the rest. What a page writes over a view (axes, rulers, lengths) is not in it |
| Compare with the original | add a row to `oracle/jobs.tsv`, run `oracle/record`, then a test with `oracle::Job` |
| Which behaviours have no proof | `.agentfiles/behaviours/check [area or owner …]` |

- A walk is a function `async (page, url, pictures, table)` in `walks/`. It answers with lines that begin with `ok`, `FAIL`
  or, for errors of the page, `ERR`. Look at the pictures it makes too. `table.js` has what walks need: opening a part,
  running a command by its name, finding a place of the part on the page, checks and colours of pixels.
- Files are opened in a walk through the browser's own storage, see `open` in `table.js`; a file window can't be used.
- Each walk gets a new page. A page with unsaved changes would ask before it closes, and that question blocks
  `playwright-cli`; `walks/text.js` tests it with an event instead.
- What the hand does: `views` (arrangements), `selecting`, `moving`, `adding`, `panel` (typed values of what is selected),
  `choices` (looks, colours, mouse, units). `first-steps` goes from opening a file to saving it.
- `walks/text.js` does everything in the text and with the row of open parts, `problems.js` search, tools that are tried
  out, header and problems, `looks.js` colours, dark theme and a small window.
- Tools: `every-tool` uses each one once, by a row with a part, settings and the lines that come out; a new tool only needs
  a row. `tool-form` tries every kind of field, `make` what is made from nothing, `solids` solid bodies.
- `walks/drawing.js` shows all that a view can draw. Do it with `webgpu` and with `webgl`: tests only draw with Vulkan.
- Samples of our own for the original are in `oracle/samples/`; `oracle/java/Views.java` reports what views calculate.
- `walks/workers.js` counts the workers beside the page and makes them fail; `walks/tool-speed.js` measures the slowest
  tools with a full build.
- `walks/speed.js` measures the largest part (28,499 lines) with a full build. An action must stay below 16 ms.
- The picture can't take the focus. To press a key outside of the text, call `blur()` on `document.activeElement` first.
- Moving the cursor while a tool is tried out starts the tool again; wait for its answer before the next step.
- Only one graphics device may open at a time in a test program: NVIDIA's driver hangs otherwise. Share one `Renderer`.
- Chrome without a window draws on the processor and loses the graphics chip after each picture; `browser` avoids that.
