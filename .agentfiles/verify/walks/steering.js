// How the views are moved: what is held stays held as long as its button, Escape gives it up, and nothing jumps.
async (page, url, pictures, start) => {
  const { check, same, soon, shot, openFile, run, box, done } = await start();
  await openFile('brick.dat', { library: 'parts/3010.dat' }); await soon(1200); await run('Axes');
  const { x, y, width, height } = await box('.scene'), middle = [x + width / 2, y + height / 2];
  const at = (right, down) => [middle[0] + right, middle[1] + down], move = async (...by) => { await page.mouse.move(...at(...by)); await soon(60); };
  // Where the ends of the small axes are, seen from their corner.
  const axes = () => page.evaluate(() => {
    const places = [...document.querySelectorAll('.sketches text')].filter((letter) => 'XYZ'.includes(letter.textContent));
    return places.map((letter) => letter.textContent + ' ' + ['x', 'y'].map((name) => Math.round(letter.getAttribute(name))).join(' ')).sort().join(', ');
  });
  const name = () => page.locator('.view-name').first().textContent(), look = async (from) => { await run(from); await soon(400); };
  const selected = () => page.locator('.side.right').innerText().then((text) => !text.includes('This part'));

  // A button that is let go lets go, also while another one is pressed.
  await look('Look from the front'); await move(0, 0); await page.mouse.down({ button: 'middle' }); await move(60, 20); const turned = await axes();
  await page.mouse.down(); await page.mouse.up({ button: 'middle' }); await move(120, 90); same('let go under another button', await axes(), turned); await page.mouse.up(); await move(200, 10); same('and stays', await axes(), turned);
  // A key that acts like the button, in a page that is left meanwhile.
  await page.evaluate(() => document.activeElement?.blur()); await page.keyboard.down('m'); await move(240, 60); check('the key turns', await axes() !== turned); const left = await axes();
  await page.evaluate(() => dispatchEvent(new Event('blur'))); await move(100, 100); same('a page that was left holds nothing', await axes(), left); await page.keyboard.up('m');

  // Escape gives up what was begun.
  await look('Look from the front'); const front = await axes(); await move(0, 0); await page.mouse.down({ button: 'middle' }); await move(150, 70); await page.keyboard.press('Escape'); await soon();
  same('back in front', [await name(), await axes()], ['Front', front]); await move(50, 0); await page.mouse.up({ button: 'middle' }); same('it is over', await axes(), front);
  await move(-300, -180); await page.mouse.down(); await move(300, 150); check('a rectangle', await page.locator('.band').count() === 1); await page.keyboard.press('Escape'); await soon();
  check('no rectangle', await page.locator('.band').count() === 0); await page.mouse.up(); await soon(); check('nothing is selected', !await selected());

  // What lies over the view goes along when it is sent somewhere.
  await page.keyboard.press('Control+Numpad4'); const seen = new Set(); for (let i = 0; i < 12; i++) { seen.add(await axes()); await page.evaluate(() => new Promise(requestAnimationFrame)); }
  check('the axes go along', seen.size > 3, [...seen]); await soon(300); await shot('steering-left');

  // What is seen from near stays there.
  await look('Look from the front'); await page.mouse.move(...middle); for (let i = 0; i < 8; i++) await page.mouse.wheel(0, 100); await soon(200); await shot('steering-near');
  await page.mouse.down({ button: 'middle' }); await move(120, 60); await page.mouse.up({ button: 'middle' }); await soon(); await shot('steering-near-turned');

  // The controls of the original are the usual ones; the new ones keep the part upright, whatever way the pointer goes.
  const middleDrag = async (...ways) => { await move(0, 0); await page.mouse.down({ button: 'middle' }); for (const way of ways) await move(...way); await page.mouse.up({ button: 'middle' }); await soon(); };
  const leans = async () => { const [, x] = (await axes()).match(/Y (\d+)/); return Math.abs(x - corner) > 1; };
  await look('Look from the next corner'); const [, corner] = (await axes()).match(/Y (\d+)/); await middleDrag([300, 0]); check('it leans as in the original', await leans(), await axes());
  await run('Settings'); await page.getByRole('switch', { name: 'New controls' }).click(); await soon(); await shot('steering-settings'); await page.keyboard.press('Escape');
  await look('Look from the next corner'); await run('Show the whole part'); await soon(400); const from = await axes(); await shot('steering-new'); await middleDrag([300, 0]); check('it stays upright', !await leans(), await axes()); await shot('steering-new-side');
  await middleDrag([-180, 60], [-300, 0]); same('back again', await axes(), from); await middleDrag([200, 0], [200, 120], [-150, -40]); check('upright on every way', !await leans(), await axes()); await shot('steering-new-both');
  await look('Look from the front'); await run('Show the whole part'); await soon(400);
  // The place of the pointer is where it was, and nearer.
  const place = () => page.locator('.status .position b').allTextContents().then((all) => all.map((each) => Math.round(+each))), zoom = () => page.locator('.status .zoom').innerText().then(parseFloat);
  await move(-200, 90); const [pointed, far] = [await place(), await zoom()]; for (let i = 0; i < 5; i++) await page.mouse.wheel(0, -100); await soon(200); await move(-199, 90);
  const now = await place(); check('nearer to the pointer', await zoom() > far * 2 && now.every((value, axis) => Math.abs(value - pointed[axis]) <= 1), [pointed, now, far, await zoom()]);
  await run('Look from above'); await soon(400); await move(-198, 90); check('another side of the same place', Math.abs((await place())[0] - now[0]) <= 2, [now, await place()]); await shot('steering-new-top');
  return done();
}
