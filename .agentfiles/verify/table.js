// What every walk needs: a part on the table, places in it, and checks. Walks get it as their fourth argument.
(page, url, pictures, name) => {
  const out = [];
  page.removeAllListeners('pageerror'); page.removeAllListeners('console');
  page.on('pageerror', (e) => out.push('ERR ' + e.message));
  page.on('console', (m) => m.type() === 'error' && out.push('ERR ' + m.text().slice(0, 300)));
  const soon = (ms = 120) => page.waitForTimeout(ms);
  const table = {
    out, soon,
    // A cube without its left side, a stud, a measured distance and an edge.
    cube: ['0 Test cube', '0 Name: cube.dat', '0 BFC CERTIFY CCW', '4 4 -20 0 -20 20 0 -20 20 0 20 -20 0 20', '4 14 -20 0 20 20 0 20 20 24 20 -20 24 20',
      '1 16 0 0 0 1 0 0 0 1 0 0 0 1 stud.dat', '0 !LPE DISTANCE 24 0 0 0 30 0 0', '2 24 -20 0 -20 20 0 -20'],
    shot: (what) => page.screenshot({ path: `${pictures}/${name}-${what}.png` }),
    // The colours on the page in a place of this size around a point, in rows from the top.
    async pixels(x, y, width, height) {
      const picture = await page.screenshot({ clip: { x: Math.round(x - width / 2), y: Math.round(y - height / 2), width, height } });
      return page.evaluate(async (data) => {
        const image = await createImageBitmap(await (await fetch(`data:image/png;base64,${data}`)).blob());
        const canvas = new OffscreenCanvas(image.width, image.height), context = canvas.getContext('2d'); context.drawImage(image, 0, 0);
        const { data: all } = context.getImageData(0, 0, image.width, image.height); return Array.from({ length: all.length / 4 }, (_, i) => [...all.slice(i * 4, i * 4 + 3)]);
      }, picture.toString('base64'));
    },
    check(what, ok, found) { out.push(`${ok ? 'ok  ' : 'FAIL'} ${what}${ok ? '' : ': ' + JSON.stringify(found)}`); },
    same(what, found, wanted) { table.check(what, JSON.stringify(found) === JSON.stringify(wanted), { found, wanted }); },
    // Starts the page like the first time.
    async fresh() { await page.setViewportSize({ width: 1440, height: 900 }); await page.goto(url); await page.evaluate(() => localStorage.clear()); await page.goto(url); await soon(1500); },
    // Lets the next dialog for opening choose a file with these lines or, for a path, one from the library.
    async open(file, lines) {
      await page.evaluate(async ([file, lines]) => {
        const text = Array.isArray(lines) ? lines.join('\n') : await (await fetch(`library/${lines}`)).arrayBuffer();
        const root = await navigator.storage.getDirectory(), handle = await root.getFileHandle(file, { create: true });
        const w = await handle.createWritable(); await w.write(text); await w.close(); window.showOpenFilePicker = async () => [handle];
      }, [file, lines]);
      await page.keyboard.press('Control+o'); await soon(1000);
    },
    lines: async () => (await page.locator('.cm-content').innerText()).split('\n'),
    line: async (at) => (await table.lines())[at],
    // Runs a command by its name, as somebody without a mouse does. In the text the keys mean something else.
    async run(command) { await page.evaluate(() => document.activeElement?.blur()); await page.keyboard.press('Control+k'); await page.keyboard.type(command); await page.keyboard.press('Enter'); await soon(200); },
    press: async (button, within = page) => { await within.getByRole('button', { name: button, exact: true }).first().click(); await soon(); },
    box: (selector, nth = 0) => page.locator(selector).nth(nth).boundingBox(),
    notes: () => page.locator('.status .notes').innerText(),
    guide: () => page.locator('.guide').innerText(),
    position: async () => (await page.locator('.status .position b').allTextContents()).map(Number),
    // Looks from the front, with room around the part, and answers with a function that finds whole numbers x and y of the
    // part on the page.
    async front() {
      await table.run('Front'); await soon(400); await page.mouse.move(700, 200); await page.mouse.wheel(0, -400); await soon(200);
      const { x, y, width, height } = await table.box('.scene');
      const read = async (px, py) => { await page.mouse.move(px, py); await soon(60); return table.position(); };
      const [px, py, qx, qy] = [x + 60, y + 60, x + width - 60, y + height / 2];
      const [a, b] = [await read(px, py), await read(qx, qy)];
      // The page tells whole pixels only, so aim for the middle between two whole steps.
      await table.run('Coarse steps'); const inside = (value) => value + (value < 0 ? -0.5 : 0.5);
      const exact = (u, v) => [px + (u - a[0]) * (qx - px) / (b[0] - a[0]), py + (v - a[1]) * (qy - py) / (b[1] - a[1])];
      return Object.assign((u, v) => exact(inside(u), inside(v)), { exact });
    },
    async click(at, options) { await page.mouse.move(...at); await soon(30); await page.mouse.click(...at, options); await soon(60); },
    async drag(from, to, before = async () => {}) {
      await page.mouse.move(...from); await soon(30); await page.mouse.down();
      for (let i = 1; i <= 8; i++) await page.mouse.move(from[0] + (to[0] - from[0]) * i / 8, from[1] + (to[1] - from[1]) * i / 8);
      await soon(40); await before(); await page.mouse.up(); await soon();
    },
  };
  return table;
}
