// What a view shows: pictures, transparency, materials, floor, grids and styles. Do it once with WebGPU and once with
// WebGL2, and compare its pictures: `browser start webgl` draws with the other one.
async (page, url, pictures, table) => {
  const { check, same, shot, soon, run } = table;
  const colour = async ([x, y]) => {
    const png = (await page.screenshot({ clip: { x: Math.round(x), y: Math.round(y), width: 1, height: 1 } })).toString('base64');
    return page.evaluate(async (png) => {
      const picture = await createImageBitmap(await (await fetch(`data:image/png;base64,${png}`)).blob());
      const pen = new OffscreenCanvas(1, 1).getContext('2d'); pen.drawImage(picture, 0, 0);
      return [...pen.getImageData(0, 0, 1, 1).data].slice(0, 3);
    }, png);
  };
  const near = (a, b, by = 3) => a.every((value, i) => Math.abs(value - b[i]) <= by);
  const square = (x, z, colour) => `4 ${colour} ${x - 10} -10 ${z} ${x - 10} 10 ${z} ${x + 10} 10 ${z} ${x + 10} -10 ${z}`;
  await table.fresh();

  // Red, blue, green and yellow in one picture; red and blue glass written in both orders.
  await table.open('drawing.dat', ['0 Drawing', '0 Name: drawing.dat', '0 !DATA four.png',
    '0 !: iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEklEQVR4nGP4zwAE/0Ho/38GAB7vBPzpVsU+AAAAAElFTkSuQmCC',
    '0 BFC NOCERTIFY', '0 !TEXMAP START PLANAR -50 -10 0 -30 -10 0 -50 10 0 four.png', square(-40, 0, 16), '0 !TEXMAP END',
    square(0, -5, 36), square(0, 5, 33), square(40, 5, 33), square(40, -5, 36),
    '1 334 -40 40 0 10 0 0 0 10 0 0 0 10 48\\8-8sphe.dat', '1 80 0 40 0 10 0 0 0 10 0 0 0 10 48\\8-8sphe.dat', '1 297 40 40 0 10 0 0 0 10 0 0 0 10 48\\8-8sphe.dat']);
  await run('Faces: as in reality'); await run('Light'); await run('Lines: none');
  const at = await table.front(); await page.mouse.move(5, 5); await soon(300); await shot('front');
  const corners = []; for (const p of [[-47, -7], [-33, -7], [-47, 7], [-33, 7]]) corners.push(await colour(at(...p)));
  check('a picture in the file', near(corners[0], [255, 0, 0]) && near(corners[1], [0, 0, 255]) && near(corners[2], [0, 255, 0]) && near(corners[3], [255, 255, 0]), corners);
  const [one, other, empty] = [await colour(at(0, 5)), await colour(at(40, 5)), await colour(at(20, 5))];
  check('glass looks the same in any order', near(one, other, 1) && !near(one, empty, 20), { one, other, empty });

  // proves: RND-072: what is about to be added is seen before it is there
  await page.keyboard.press('8'); await table.click(at(-60, 20)); await page.mouse.move(...at(60, 20)); await soon(200);
  await shot('adding'); check('a line that is about to be added', !near(await colour(at.exact(0, 20)), empty, 20), await colour(at.exact(0, 20)));
  await page.keyboard.press('Escape'); await page.keyboard.press('Escape');

  // Pictures to look at.
  await page.evaluate(() => localStorage.clear());
  for (const scheme of ['light', 'dark']) {
    await page.emulateMedia({ colorScheme: scheme }); await table.fresh();
    await table.open('head.dat', 'parts/3626cpx0.dat'); await run('Faces: as in reality'); await soon(600); await shot(`${scheme}-head`);
    await table.open('brick.dat', 'parts/3001.dat'); await soon(500); await shot(`${scheme}-brick`);
    await run('Points'); await run('Mesh lines'); await run('Stud logo'); await soon(300); await shot(`${scheme}-points`);
    await run('Points'); await run('Mesh lines'); await run('Axes'); await run('Rulers'); await run('Grid'); await soon(300); await shot(`${scheme}-axes`);
    await run('For glasses in red and cyan'); await soon(300); await shot(`${scheme}-glasses`);
    await run('For glasses in red and cyan'); await page.locator('.cm-line').filter({ hasText: /^1 16/ }).first().click(); await soon(300); await shot(`${scheme}-held`);
  }
  await page.emulateMedia({ colorScheme: null });
  return table.out;
}
