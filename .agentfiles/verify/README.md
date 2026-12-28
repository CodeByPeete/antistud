# Checking the app

Once per checkout: `oracle/setup` (fetches the original, a JDK and the official library into `.reference`; a link named
`.reference` to one that exists does it too) and `npm ci` in `crates/web`. `wasm-bindgen` must have the version in
`Cargo.lock`.

| What | How |
|---|---|
| Everything without a page | `cargo test --release -p <crate>`; `cargo clippy --workspace --exclude web --all-targets` |
| The page compiles | `cargo clippy -p web --target wasm32-unknown-unknown` |
| Build the page into `dist/` | `crates/web/build`, or `crates/web/build quick` (35 s, with logs) |
| Use the page | `.agentfiles/verify/browser start [webgpu\|webgl\|firefox]`, then `walk NAME` or `cli …`, at the end `stop` |
| Use the command line | `cargo run --release -p cli -- help`; every answer is JSON |
| Make a library pack | `cargo run --release -p cli -- pack dist/packs --library .reference/library` (`browser start` does it once) |
| The relay for reviews | `node --test crates/web/relay` |
| Compare with the original | add a row to `oracle/jobs.tsv`, run `oracle/record`, then a test with `oracle::Job` |
| Which behaviours have no proof | `.agentfiles/behaviours/check [area or owner …]` |

- A walk is a function `async (page, url, pictures)` in `walks/`. Look at the pictures it makes.
- A walk begins with `start.js`: an empty browser, helpers for commands, waiting and checks. It must check something.
- A file window can't be used in a walk. Files come from the browser's own storage, or `showOpenFilePicker` and an input's
  `click` are replaced, see `openFile` in `start.js`, `walks/files.js` and `walks/folders.js`. Lists that load are waited
  for, never read at once.
- Each walk gets a new page. A page that would ask before it closes blocks `playwright-cli`; test that question with an
  event, as `walks/text.js` does.
- `dist/cases` are the example files of the editor's tests.
- A second visit gets the kept page: `start.js` removes it, a page opened by hand needs "Empty cache" after a build. The
  change to a new version can't be walked, as the browser that is driven keeps the old service worker.
- `walks/speed.js` measures the largest part (28,499 lines). An action must stay below 16 ms.
- The picture can't take the focus. To press a key outside of the text, call `blur()` on `document.activeElement` first.
- Moving the cursor while a tool is tried out starts the tool again; wait for its answer before the next step.
- Only one graphics device may open at a time in a test program: NVIDIA's driver hangs otherwise. Share one `Renderer`.
- Chrome without a window draws on the processor and loses the graphics chip after each picture; `browser` avoids that.
