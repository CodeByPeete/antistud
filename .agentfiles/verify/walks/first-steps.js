// Opens a file from the browser's own storage, types, selects, drags, adds edges, undoes and saves.
async (page, url, pictures) => {
  const out = []; const shot = (name) => page.screenshot({ path: `${pictures}/${name}.png` });
  page.on('pageerror', (e) => out.push('ERR ' + e.message)); page.on('console', (m) => m.type() === 'error' && out.push('ERR ' + m.text().slice(0, 300)));
  await page.goto(url); await page.waitForTimeout(1500);
  const cube = '0 Test cube\n0 Name: cube.dat\n0 BFC CERTIFY CCW\n4 4 -20 0 -20 20 0 -20 20 0 20 -20 0 20\n4 14 -20 0 20 20 0 20 20 24 20 -20 24 20\n4 1 20 0 20 20 0 -20 20 24 -20 20 24 20\n4 2 20 0 -20 -20 0 -20 -20 24 -20 20 24 -20\n4 16 -20 0 -20 -20 0 20 -20 24 20 -20 24 -20\n4 16 -20 24 20 20 24 20 20 24 -20 -20 24 -20';
  await page.evaluate(async (text) => {
    const root = await navigator.storage.getDirectory(); const file = await root.getFileHandle('cube.dat', { create: true });
    const w = await file.createWritable(); await w.write(text); await w.close(); window.showOpenFilePicker = async () => [file];
  }, cube);
  await page.keyboard.press('Control+o'); await page.waitForTimeout(700); await shot('open');
  // type in the text
  await page.locator('.cm-line').nth(3).click(); await page.keyboard.press('End');
  await page.keyboard.press('Enter'); await page.keyboard.type('2 24 -20 -10 -20 20 -10 -20'); await page.waitForTimeout(300); await shot('typed');
  await page.keyboard.press('Control+z'); await page.waitForTimeout(200); out.push('lines after one undo ' + await page.locator('.cm-line').count());
  // point mode, press the corner, drag it
  await page.getByRole('button', { name: 'Select points' }).click(); await page.waitForTimeout(200); await shot('points');
  // empty press, then the front corner
  await page.mouse.click(300, 600); await page.mouse.click(633, 367); await page.waitForTimeout(200); await shot('corner');
  await page.mouse.move(633, 367); await page.mouse.down(); for (let i = 1; i <= 10; i++) { await page.mouse.move(633, 367 + i * 8); await page.waitForTimeout(16); }
  await shot('dragging'); await page.mouse.up(); await page.waitForTimeout(200);
  out.push(await page.locator('.cm-content').innerText());
  await page.keyboard.press('Control+z');
  await page.getByRole('tab', { name: 'Tools' }).click(); await page.getByRole('button', { name: 'Add edges' }).click(); await page.waitForTimeout(800); await shot('tool');
  await page.locator('.apply').click(); await page.waitForTimeout(500); await shot('applied');
  await page.keyboard.press('Control+s'); await page.waitForTimeout(500); await shot('saved');
  out.push(await page.evaluate(async () => (await (await window.showOpenFilePicker())[0].getFile()).text()));
  return out;
}
