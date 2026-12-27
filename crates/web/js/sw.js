// Keeps the page itself on the device, so that it opens without a net. The library is kept by the page, see device.js.
// `build` puts in VERSION, which belongs to the content of all files, and FILES.
const KEPT = "page ";
const NAME = KEPT + VERSION;

addEventListener("install", (event) => {
  const files = FILES.map((file) => new Request(file, { cache: "no-cache" }));
  // A page asks for this only after it has all of its own files, so a newer version can begin at once.
  event.waitUntil(caches.open(NAME).then((kept) => kept.addAll(files)).then(() => skipWaiting()));
});

addEventListener("activate", (event) => {
  const tidy = async () => {
    const old = (await caches.keys()).filter((name) => name.startsWith(KEPT) && name !== NAME);
    await Promise.all(old.map((name) => caches.delete(name)));
    await clients.claim();
  };
  event.waitUntil(tidy());
});

addEventListener("fetch", (event) => {
  const { url, method } = event.request;
  const path = url.startsWith(registration.scope) && url.slice(registration.scope.length).split(/[?#]/)[0];
  const file = path === "" ? "index.html" : path;
  if (method !== "GET" || !FILES.includes(file)) return;
  event.respondWith(caches.open(NAME).then(async (kept) => (await kept.match(file)) ?? fetch(event.request)));
});
