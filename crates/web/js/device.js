// What the browser offers besides the page itself: places for files, what stays for the next time, other windows.
// Everything here gives a promise or an answer at once, and nothing holds state that belongs to the editor.

/** All files below a folder as `[path, handle]`. */
export async function files(folder) {
  const found = [];
  const walk = async (folder, before) => {
    const inner = [];
    for await (const [name, handle] of folder.entries()) {
      if (handle.kind === "directory") inner.push(walk(handle, `${before}${name}/`));
      else found.push([before + name, handle]);
    }
    await Promise.all(inner);
  };
  await walk(folder, "");
  return found;
}

/** Follows a path of folders. */
export async function folderIn(folder, path, create) {
  for (const name of path.split("/").filter(Boolean)) folder = await folder.getDirectoryHandle(name, { create });
  return folder;
}

export async function removeFolder(folder, name) {
  await folder.removeEntry(name, { recursive: true });
}

/** The content of a file. */
export async function read(handle) {
  return new Uint8Array(await (await handle.getFile()).arrayBuffer());
}

/** Replaces a file. The browser writes beside it and puts all of it in place on `close`. */
export async function write(handle, content) {
  const stream = await handle.createWritable();
  try {
    await stream.write(content);
    await stream.close();
  } catch (error) {
    await stream.abort().catch(() => {});
    throw error;
  }
}

/** Whether a file or folder may be used, after asking if `ask` is set. Asking needs a press right before. */
export async function isAllowed(handle, ask) {
  if (!handle.queryPermission) return true;
  const mode = { mode: "readwrite" };
  return (await handle.queryPermission(mode)) === "granted" || (ask && (await handle.requestPermission(mode)) === "granted");
}

export const own = () => navigator.storage.getDirectory();

export const canPickFiles = () => "showOpenFilePicker" in window;
export const canPickFolders = () => "showDirectoryPicker" in window;

/**
 * Lets somebody choose files. Gives `[name, content, handle]` for each; without a handle it can't be written. Nothing
 * if they changed their mind.
 */
export async function pick(endings, many) {
  if (canPickFiles()) {
    const handles = await unlessAborted(window.showOpenFilePicker({ multiple: many }));
    return handles && Promise.all([...handles].map(async (handle) => [handle.name, await read(handle), handle]));
  }
  const input = Object.assign(document.createElement("input"), { type: "file", multiple: many, accept: endings });
  const chosen = new Promise((done) => {
    input.onchange = () => done([...input.files]);
    input.oncancel = () => done(null);
  });
  input.click();
  return contents(await chosen);
}

const contents = (files) =>
  files && Promise.all(files.map(async (file) => [file.name, new Uint8Array(await file.arrayBuffer()), undefined]));

/** The same for files that were dropped. It has to be asked for while the event is there. */
export async function dropped(event) {
  const items = [...event.dataTransfer.items].filter((item) => item.kind === "file");
  const all = items.map(async (item) => {
    const file = item.getAsFile();
    const handle = await item.getAsFileSystemHandle?.();
    if (handle?.kind === "directory") return null;
    return [file.name, new Uint8Array(await file.arrayBuffer()), handle ?? undefined];
  });
  return (await Promise.all(all)).filter(Boolean);
}

export const pickFolder = () => unlessAborted(window.showDirectoryPicker({ mode: "readwrite" }));

/** Lets somebody choose where a new file goes. */
export const pickNew = (name) => unlessAborted(window.showSaveFilePicker({ suggestedName: name }));

const unlessAborted = (choice) =>
  choice.catch((error) => {
    if (error.name === "AbortError") return null;
    throw error;
  });

/** Gives a file to the person, who finds it where downloads go. */
export function download(name, content) {
  const address = URL.createObjectURL(new Blob([content]));
  const link = Object.assign(document.createElement("a"), { href: address, download: name });
  link.click();
  // The browser has taken it over by the next turn.
  requestAnimationFrame(() => URL.revokeObjectURL(address));
}

// Files and folders that were allowed before, by name.

const store = () =>
  new Promise((done, fail) => {
    const opening = indexedDB.open("part-editor", 1);
    opening.onupgradeneeded = () => opening.result.createObjectStore("handles");
    opening.onsuccess = () => done(opening.result);
    opening.onerror = () => fail(opening.error);
  });

async function inStore(mode, use) {
  const database = await store();
  try {
    return await new Promise((done, fail) => {
      const change = database.transaction("handles", mode);
      const request = use(change.objectStore("handles"));
      change.oncomplete = () => done(request.result);
      change.onerror = change.onabort = () => fail(change.error);
    });
  } finally {
    database.close();
  }
}

export const remember = (name, handle) => inStore("readwrite", (store) => store.put(handle, name));
export const forget = (name) => inStore("readwrite", (store) => store.delete(name));
export const remembered = (name) => inStore("readonly", (store) => store.get(name));
export const allRemembered = () => inStore("readonly", (store) => store.getAllKeys());

// The parts library, which is fetched once and kept.

const LIBRARY = "library";

/** A file of the page. One that `stays` never changes under its name, so it is kept and fetched only once. */
export async function fetched(path, stays) {
  const kept = stays ? await caches.open(LIBRARY).catch(() => null) : null;
  const known = await kept?.match(path);
  if (known) return bytes(known);
  const answer = await fetch(path, { cache: stays ? "default" : "no-cache" });
  if (!answer.ok) throw new DOMException(`${path}: ${answer.status}`, "NotFoundError");
  await kept?.put(path, answer.clone()).catch((error) => console.warn("The library can't be kept:", error.message));
  return bytes(answer);
}

const bytes = async (answer) => new Uint8Array(await answer.arrayBuffer());

/** Whether something is kept already. */
export const isKept = async (path) => Boolean(await (await caches.open(LIBRARY)).match(path));

/** Throws away what is kept and doesn't begin with one of these. */
export async function keepOnly(beginnings) {
  const kept = await caches.open(LIBRARY);
  const base = new URL(".", location.href).href;
  for (const { url } of await kept.keys()) {
    if (!beginnings.some((beginning) => url.startsWith(base + beginning))) await kept.delete(url);
  }
}

/** Asks the browser not to throw anything away when it runs out of space. */
export const persist = async () => Boolean(await navigator.storage.persist?.());

// Windows of this program. Browsers do other work while they open or print one, which Rust can't take while it waits, so
// both begin after it is done.

/** Opens a window, or finds it again by its name. Says whether the browser allows it. */
export async function openWindow(address, name) {
  await null;
  const opened = window.open(address, name, "popup,width=1200,height=800");
  opened?.focus();
  return Boolean(opened);
}

export async function print() {
  await null;
  window.print();
}

/** Holds a name as long as this window lives. */
export const hold = (name) => new Promise((done) => void navigator.locks.request(name, () => (done(), new Promise(() => {}))));

/** All names that windows hold. */
export const held = async () => (await navigator.locks.query()).held.map((lock) => lock.name);

/** Tells whenever files below a folder change, where the browser can. */
export async function watch(folder, changed) {
  if (!("FileSystemObserver" in window)) return;
  await new FileSystemObserver(() => changed()).observe(folder, { recursive: true });
}

/** Tells about files that the system opens with this program. */
export function onOpened(opened) {
  window.launchQueue?.setConsumer(async ({ files }) => {
    if (files?.length) opened(await Promise.all(files.map(async (handle) => [handle.name, await read(handle), handle])));
  });
}

/** The path of a file as seen from a folder, if it is in there. */
export const pathIn = async (folder, handle) => (await folder.resolve(handle))?.join("/");
