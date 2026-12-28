// What walks share. `browser walk` gives it to every walk as its fourth argument:
//   const { check, shot, done, … } = await start({ name: 'Ann Example' });
// opens the page with nothing stored, as at the first visit, and answers the first questions. `start({ keeps: true })`
// leaves everything where it is. A walk ends with `return done()`, which fails if a check did or the page had an error.
(page, url, pictures) => async ({ keeps = false, name = 'Ann Example', user = 'annex', address = '' } = {}) => {
  const failed = (page.failed = []); let passed = 0; page.setDefaultTimeout(10000);
  const hear = (text) => failed.push(text);
  page.removeAllListeners('pageerror'); page.on('pageerror', (error) => hear('page: ' + error.message));
  const check = (what, is) => { if (is) passed++; else failed.push(what); return is; };
  const same = (what, is, wanted) => check(`${what}: ${JSON.stringify(is)} instead of ${JSON.stringify(wanted)}`, JSON.stringify(is) === JSON.stringify(wanted));
  // Waits until something is as it should be, and notes it if it never is.
  const until = async (what, read, wanted) => {
    const goal = JSON.stringify(wanted); let is;
    for (let i = 0; i < 100; i++) { is = JSON.stringify(await read()); if (is === goal) break; await page.waitForTimeout(30); }
    return check(`${what}: ${is} instead of ${goal}`, is === goal);
  };
  const ready = () => page.getByRole('button', { name: /^Official parts [1-9]/ }).waitFor();
  if (!keeps) {
    await page.goto(url + 'icon.svg');
    await page.evaluate(async () => {
      localStorage.clear();
      const root = await navigator.storage.getDirectory();
      for await (const each of root.keys()) await root.removeEntry(each, { recursive: true });
      // Whatever was built last is what is looked at.
      for (const registration of await navigator.serviceWorker.getRegistrations()) await registration.unregister();
      for (const name of await caches.keys()) if (name.startsWith('page ')) await caches.delete(name);
      // The library stays, so that a walk doesn't take longer than needed.
      await new Promise((done) => { const gone = indexedDB.deleteDatabase('part-editor'); gone.onsuccess = gone.onerror = gone.onblocked = done; });
    });
  }
  await page.goto(url + address); await ready();
  if (!keeps && name) {
    await page.getByLabel('Your name', { exact: true }).fill(name); await page.keyboard.press('Tab');
    await page.getByLabel('Your name at LDraw.org').fill(user); await page.keyboard.press('Tab');
    await page.getByRole('button', { name: 'Start', exact: true }).click();
  }
  return {
    check, same, until, ready,
    shot: (picture) => page.screenshot({ path: `${pictures}/${picture}.png` }),
    // Runs a command by its name, as a user finds it.
    find: async (words) => { await page.keyboard.press('Control+k'); await page.getByRole('textbox', { name: 'Search' }).fill(words); await page.keyboard.press('Enter'); },
    // The lines of the text, however many of them are on the screen.
    text: () => page.locator('.cm-content').evaluate((element) => element.cmTile?.view?.state.doc.toString() ?? element.innerText),
    // Opens a file that lies in the browser's own storage, as if somebody had picked it.
    openFile: async (name, content) => {
      await page.evaluate(async ([name, content]) => {
        const file = await (await navigator.storage.getDirectory()).getFileHandle(name, { create: true });
        const writer = await file.createWritable(); await writer.write(content); await writer.close();
        window.showOpenFilePicker = async () => [file];
      }, [name, content]);
      await page.keyboard.press('Control+o'); await page.getByRole('tab', { name, exact: true }).waitFor();
    },
    // What was copied, as somebody gets it who pastes it.
    pasted: async () => {
      await page.evaluate(() => document.body.appendChild(Object.assign(document.createElement('textarea'), { id: 'pasted' })).focus());
      await page.keyboard.press('Control+v');
      return page.evaluate(() => { const place = document.getElementById('pasted'); place.remove(); return place.value; });
    },
    // The files in the browser's own storage by path.
    stored: () => page.evaluate(async () => {
      const found = {};
      const walk = async (folder, before) => {
        for await (const [name, handle] of folder.entries()) {
          if (handle.kind === 'directory') await walk(handle, before + name + '/');
          else await handle.getFile().then((file) => file.text()).then((text) => (found[before + name] = text), () => {}); // It may just go away.
        }
      };
      await walk(await navigator.storage.getDirectory(), '');
      return found;
    }),
    done: () => { if (failed.length) throw new Error('\n' + failed.join('\n')); return `${passed} checks passed`; },
  };
}
