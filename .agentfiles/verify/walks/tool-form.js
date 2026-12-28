// Fills the fields of tools in every way: letter by letter, as a formula, with keys, wheel and drags, and from what is
// selected.
// proves: INT-358 DLG-004 DLG-006 GEA-160 GEB-036A GEB-047B
async (page, url, pictures) => {
  const out = []; const shot = (name) => page.screenshot({ path: `${pictures}/form-${name}.png` });
  const is = (what, found, wanted) => out.push(`${JSON.stringify(found) === JSON.stringify(wanted) ? 'ok' : 'WRONG'} ${what}: ${JSON.stringify(found)}${JSON.stringify(found) === JSON.stringify(wanted) ? '' : ', not ' + JSON.stringify(wanted)}`);
  page.on('pageerror', (e) => out.push('ERR ' + e.message)); page.on('console', (m) => m.type() === 'error' && out.push('ERR ' + m.text().slice(0, 300)));
  await page.goto(url); await page.waitForTimeout(1500);
  const part = '0 Test\n2 4 0 0 0 1 0 0\n2 2 0 0 0 0 1 0\n4 16 -20 0 -20 -20 0 20 20 0 20 20 0 -20\n4 16 -20 0 -20 20 0 -20 20 20 -20 -20 20 -20';
  await page.evaluate(async (text) => {
    const root = await navigator.storage.getDirectory(); const file = await root.getFileHandle('form.dat', { create: true });
    const w = await file.createWritable(); await w.write(text); await w.close(); window.showOpenFilePicker = async () => [file];
  }, part);
  await page.keyboard.press('Control+o'); await page.waitForTimeout(700);
  const tool = async (name) => { await page.getByRole('tab', { name: 'Tools' }).click(); const back = page.getByRole('button', { name: 'All tools' }); if (await back.count()) await back.click(); await page.locator('.right').getByRole('button', { name, exact: true }).click(); await page.waitForTimeout(400); };
  const field = (name) => page.getByRole('textbox', { name, exact: true });
  const value = (name) => field(name).inputValue();
  const said = async () => { await page.waitForTimeout(400); return [await page.locator('.result').innerText(), await page.locator('.apply span').innerText()]; };
  await page.getByRole('tab', { name: 'Tools' }).click(); await shot('list');

  await tool('Add edges'); await shot('edges');
  is('missing edges', await said(), ['1 edge.', 'Add 1 line']);
  // the first click takes everything, the second one sets the cursor
  await field('Sharp from').click(); await page.keyboard.type('95');
  is('typed over', await value('Sharp from'), '95'); is('counts at once', await said(), ['1 edge and 1 conditional line.', 'Add 2 lines']);
  await field('Sharp from').click(); await page.keyboard.press('End'); await page.keyboard.press('Backspace'); is('cursor at the end', await value('Sharp from'), '9');
  await page.keyboard.press('ArrowUp'); is('key', await value('Sharp from'), '10');
  await field('Sharp from').hover(); await page.mouse.wheel(0, -100); await page.waitForTimeout(100); is('wheel', await value('Sharp from'), '11');
  await page.keyboard.press('Control+a'); await page.keyboard.type('500'); await page.keyboard.press('Tab'); is('limit', await value('Sharp from'), '180');
  await field('Sharp from').click(); await page.keyboard.type('30*'); await page.keyboard.press('Enter'); await page.waitForTimeout(100); await shot('wrong');
  is('wrong', await field('Sharp from').getAttribute('aria-invalid'), 'true');
  await page.keyboard.type('2'); await page.keyboard.press('Enter'); await page.waitForTimeout(100); is('formula', await value('Sharp from'), '60');
  is('its result', await said(), ['1 edge.', 'Add 1 line']);
  await page.keyboard.press('Enter'); await page.waitForTimeout(400); is('Enter applies', await page.locator('.cm-line').count(), 6);
  await page.keyboard.press('Escape'); await page.keyboard.press('Control+z');

  // axes from the selected lines, and a text to take along
  await page.context().grantPermissions(['clipboard-read', 'clipboard-write']);
  await page.locator('.cm-line').nth(1).click(); await page.keyboard.press('Shift+ArrowDown'); await page.waitForTimeout(200);
  await tool('Slanted matrix'); await shot('slant');
  is('axes', [await page.locator('.xyz input').evaluateAll((all) => all.map((one) => one.value).join(' '))], ['0 0 0 1 0 0 0 0 0 0 1 0']);
  await page.getByRole('button', { name: 'Copy' }).click(); await page.waitForTimeout(200);
  is('copied', await page.evaluate(() => navigator.clipboard.readText()), '1 16 .5 .5 0 .5 0 0 0 .5 0 0 0 1 ');

  // a place, dragged by its letter, from the handles, and for the handles
  await page.locator('.cm-line').nth(3).click(); await page.waitForTimeout(200);
  await tool('Set X, Y, Z'); await shot('set');
  await field('To X').click(); await page.keyboard.type('5'); await page.waitForTimeout(200);
  is('typing marks the axis', await page.getByRole('button', { name: 'X', exact: true }).getAttribute('aria-pressed'), 'true');
  const letter = await page.locator('.xyz .axis.y').first().boundingBox();
  await page.mouse.move(letter.x + 4, letter.y + 8); await page.mouse.down(); await page.mouse.move(letter.x + 26, letter.y + 8, { steps: 6 }); await page.mouse.up();
  await page.waitForTimeout(200); out.push('dragged to ' + await value('To Y'));
  await field('To Y').click(); await page.keyboard.press('Control+a'); await page.keyboard.type('10*10');
  await page.mouse.move(letter.x + 4, letter.y + 8); await page.mouse.down(); await page.mouse.move(letter.x + 26, letter.y + 8, { steps: 6 }); await page.mouse.up();
  await page.waitForTimeout(200); const dragged = await value('To Y'); is(`a drag goes on from what was typed: ${dragged}`, dragged > 100 && dragged < 101, true);
  const lines = await page.locator('.cm-content').innerText();
  await page.getByRole('button', { name: 'Take from' }).first().click(); await page.waitForTimeout(200); await shot('offers');
  await page.getByRole('button', { name: 'Put the handles here' }).click(); await page.waitForTimeout(300); await shot('handles');
  is('the part is the same', await page.locator('.cm-content').innerText(), lines);
  await field('To X').click(); await page.keyboard.type('0'); await page.getByRole('button', { name: 'Take from' }).first().click();
  await page.getByRole('button', { name: 'Handles', exact: true }).click(); await page.waitForTimeout(200); is('from the handles', await value('To X'), '5');

  await tool('Colour'); await shot('colour');
  await page.locator('.beside button').click(); await page.waitForTimeout(200); await shot('colours');
  await page.locator('.popover .swatches button').nth(4).click(); is('coloured', (await said())[1], 'Change 1 line');
  await tool('Rotate'); await shot('rotate');
  await tool('Align'); await shot('align');
  await tool('Snap to grid'); await shot('snap');
  await page.getByRole('button', { name: 'All tools' }).click(); await page.getByRole('tab', { name: 'Colours' }).click(); await shot('panel');
  await page.locator('.left .swatches button').nth(4).click(); await page.waitForTimeout(200);
  is('the panel colours the selection', (await page.locator('.cm-line').nth(3).innerText()).startsWith('4 4 '), true);

  // turning the wheel is one step for undo, and another one after something was typed
  await page.getByRole('tab', { name: 'Selection' }).click(); await page.waitForTimeout(200);
  const x = field('X of point 1'), wheel = async () => { await page.mouse.wheel(0, -100); await page.waitForTimeout(100); };
  await x.click(); await x.hover(); await wheel(); await wheel(); await page.keyboard.press('Control+a'); await page.keyboard.type('7'); await page.keyboard.press('Enter');
  await wheel(); await wheel(); is('turned', Number(await x.inputValue()) > 7, true);
  await page.evaluate(() => document.activeElement.blur()); await page.keyboard.press('Control+z'); await page.waitForTimeout(200); is('undo brings back what was typed', await x.inputValue(), '7');
  return out;
}
