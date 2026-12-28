// Opens a file from the browser's own storage, types, selects, drags, adds edges, undoes and saves.
async (page, url, pictures, start) => {
  const { check, same, openFile, text, done } = await start(); const shot = (name) => page.screenshot({ path: `${pictures}/${name}.png` });
  const cube = '0 Test cube\n0 Name: cube.dat\n0 BFC CERTIFY CCW\n4 4 -20 0 -20 20 0 -20 20 0 20 -20 0 20\n4 14 -20 0 20 20 0 20 20 24 20 -20 24 20\n4 1 20 0 20 20 0 -20 20 24 -20 20 24 20\n4 2 20 0 -20 -20 0 -20 -20 24 -20 20 24 -20\n4 16 -20 0 -20 -20 0 20 -20 24 20 -20 24 -20\n4 16 -20 24 20 20 24 20 20 24 -20 -20 24 -20';
  await openFile('cube.dat', cube); await page.waitForTimeout(500); await shot('open');
  // type in the text
  await page.locator('.cm-line').nth(3).click(); await page.keyboard.press('End');
  await page.keyboard.press('Enter'); await page.keyboard.type('2 24 -20 -10 -20 20 -10 -20'); await page.waitForTimeout(300); await shot('typed');
  await page.keyboard.press('Control+z'); await page.waitForTimeout(200); same('one undo takes the typed line back, but not the break before it', (await text()).split('\n').length, 10);
  // point mode, press the corner, drag it
  await page.getByRole('button', { name: 'Select points' }).click(); await page.waitForTimeout(200); await shot('points');
  // empty press, then the front corner
  await page.mouse.click(300, 600); await page.mouse.click(633, 367); await page.waitForTimeout(200); await shot('corner');
  await page.mouse.move(633, 367); await page.mouse.down(); for (let i = 1; i <= 10; i++) { await page.mouse.move(633, 367 + i * 8); await page.waitForTimeout(16); }
  await shot('dragging'); await page.mouse.up(); await page.waitForTimeout(200);
  const [, dragged, far] = (await text()).match(/^4 4 (-?\d+) (-?\d+)/m).map(Number); check('the corner went along', dragged < -20 && far > 0);
  check('in all lines that have it', (await text()).split(`${dragged} ${far} `).length > 3 && !(await text()).includes('-20 0 -20'));
  await page.keyboard.press('Control+z');
  await page.getByRole('tab', { name: 'Tools' }).click(); await page.getByRole('button', { name: 'Add edges' }).click(); await page.waitForTimeout(800); await shot('tool');
  await page.locator('.apply').click(); await page.waitForTimeout(500); await shot('applied');
  await page.keyboard.press('Control+s'); await page.waitForTimeout(500); await shot('saved');
  const saved = await page.evaluate(async () => (await (await window.showOpenFilePicker())[0].getFile()).text());
  check('saved with the new edges', saved.match(/^2 24 /gm)?.length === 12 && saved.startsWith('0 Test cube\r\n')); same('no mark any more', await page.locator('.open-part .stud').count(), 0);
  return done();
}
