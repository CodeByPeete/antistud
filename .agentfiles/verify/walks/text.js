// Everything that is done in the text: typing with several cursors, commands by keys, completion, search, links, marks.
async (page, url, pictures) => {
  const out = []; const shot = (name) => page.screenshot({ path: `${pictures}/text-${name}.png` });
  const is = (what, found, expected) => { const [a, b] = [found, expected].map((value) => JSON.stringify(value)); out.push(a === b ? `ok ${what}` : `WRONG ${what}: ${a} instead of ${b}`); };
  page.on('pageerror', (e) => out.push('ERR ' + e.message)); page.on('console', (m) => m.type() === 'error' && out.push('ERR ' + m.text().slice(0, 300)));
  const settle = () => page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  const press = async (keys) => { await page.keyboard.press(keys); await settle(); };
  const type = async (text) => { await page.keyboard.type(text); await settle(); };
  const open = async (name, text) => {
    await page.evaluate(async ([name, text]) => {
      const root = await navigator.storage.getDirectory(); const file = await root.getFileHandle(name, { create: true });
      const w = await file.createWritable(); await w.write(text); await w.close(); window.showOpenFilePicker = async () => [file];
    }, [name, text]);
    await page.keyboard.press('Control+o'); await page.getByRole('tab', { name }).waitFor(); await settle();
  };
  const line = (number) => page.locator('.cm-line').nth(number - 1);
  const lines = () => page.locator('.cm-line').allInnerTexts().then((all) => all.map((text) => text.replace(/\n$/, '')));
  const go = async (number, end = 'End') => { await line(number).click(); await press(end); };
  const place = () => page.locator('.place').innerText().then((text) => text.replace(/\s+/g, ' ').trim());

  await page.goto(url); await page.waitForFunction(() => document.querySelector('.tabs-line')); await page.waitForTimeout(1500);
  await open('lines.dat', ['0 Lines', '2 24 0 0 0 1 0 0', '2 24 0 0 0 0 1 0', '4 4 0 0 0 1 0 0 1 1 0 0 1 0', '1 16 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat', '0 end'].join('\n'));

  const asks = () => page.evaluate(() => !dispatchEvent(new Event('beforeunload', { cancelable: true })));
  is('leaves without changes', await asks(), false);

  // proves: TXT-034 TXT-028 FMT-088
  is('no mark before a change', await page.locator('.open-part .stud').count(), 0);
  await go(6); await type(' here');
  is('typed', (await lines())[5], '0 end here');
  is('place of the cursor', await place(), '6 : 11');
  is('mark for changes', await page.locator('.open-part .stud').count(), 1);
  await press('Control+z'); is('typing is one step', (await lines())[5], '0 end');
  is('no mark after going back', await page.locator('.open-part .stud').count(), 0);

  // Two cursors in one line, and in several lines. proves: TXT-025a
  await line(2).click({ position: { x: 60, y: 8 } });
  await go(2, 'Home');
  const at = async (number, column) => { // The place of a letter.
    return page.evaluate(([number, column]) => { const range = document.createRange(); const walker = document.createTreeWalker(document.querySelectorAll('.cm-line')[number - 1], NodeFilter.SHOW_TEXT); let left = column; for (let node; (node = walker.nextNode()); left -= node.length) if (left <= node.length) { range.setStart(node, left); range.setEnd(node, left); const { x, y, height } = range.getBoundingClientRect(); return [x, y + height / 2]; } }, [number, column]);
  };
  const click = async (number, column, modifiers = []) => { const [x, y] = await at(number, column); for (const key of modifiers) await page.keyboard.down(key); await page.mouse.click(x, y); for (const key of modifiers) await page.keyboard.up(key); await settle(); };
  await click(2, 6); await click(2, 12, ['Control']); await click(3, 6, ['Control']); await type('5');
  is('several cursors', (await lines()).slice(1, 3), ['2 24 05 0 0 15 0 0', '2 24 05 0 0 0 1 0']);
  await press('Control+z'); is('they are one step', (await lines()).slice(1, 3), ['2 24 0 0 0 1 0 0', '2 24 0 0 0 0 1 0']);

  // Words are what is between spaces. proves: TXT-029
  await go(6); await type(' -1.5,x'); await press('Control+Backspace'); is('a word goes at once', (await lines())[5], '0 end ');
  await press('Control+z'); await press('Control+z');

  // proves: INT-366
  await press('Control+a'); is('everything is selected', await page.evaluate(() => getSelection().toString().split('\n').length), 6);
  // The line numbers. proves: TXT-026
  const number = (n) => page.locator('.cm-lineNumbers .cm-gutterElement', { hasText: new RegExp(`^${n}$`) });
  const selected = () => page.evaluate(() => getSelection().toString());
  await number(2).click(); await settle(); is('line with its end', await selected(), '2 24 0 0 0 1 0 0\n');
  await number(2).click(); await settle(); is('line without its end', await selected(), '2 24 0 0 0 1 0 0');
  await number(4).click({ modifiers: ['Control'] }); await settle(); is('up to a line', (await selected()).trim().split('\n').length, 3);
  is('selected in the picture too', await page.locator('.line-held').count(), 3);
  await shot('lines');

  // Commands by keys. proves: INT-377 GEA-179
  await go(3); await press('Alt+ArrowUp'); is('moved up', (await lines())[1], '2 24 0 0 0 0 1 0');
  await press('Alt+ArrowDown'); is('moved down', (await lines())[2], '2 24 0 0 0 0 1 0');
  await press('Control+/'); is('commented', (await lines())[2], '0 // 2 24 0 0 0 0 1 0'); await press('Control+/');
  await press('Control+h'); is('history', /^0 !HISTORY \d{4}-\d\d-\d\d $/.test((await lines())[3]), true); await press('Control+z');

  // Copy and cut without a selection take the line. proves: TXT-042
  await page.context().grantPermissions(['clipboard-read', 'clipboard-write']);
  await go(6); await press('Control+c'); await press('Control+v'); is('line copied', (await lines()).slice(5), ['0 end', '0 end']);
  await press('Control+x'); is('line cut', (await lines()).slice(5).filter(Boolean), ['0 end']);
  while ((await lines()).length > 6) await press('Control+z');

  // Formulas. proves: TXT-023
  await go(2); await press('End'); await press('Control+Backspace'); await type('1/4.0+1'); await press('Enter');
  is('calculated', (await lines())[1], '2 24 0 0 0 1 0 1.25'); is('no new line', (await lines()).length, 6); is('cursor behind it', await place(), '2 : 20');
  await press('Enter'); is('new line', (await lines()).length, 7); await press('Control+z');

  // After undo the cursor is where the change was, and commands work there.
  await go(6); await press('Enter'); await press('Control+z'); is('cursor back behind the line', await place(), '6 : 6');
  await press('Control+/'); is('a command after undo', (await lines())[5], '0 // 0 end'); await press('Control+z');
  await click(6, 2); await press('Enter'); await press('Control+z'); is('cursor back in the line', await place(), '6 : 3');
  await type(' 7'); await press('Control+z'); is('cursor back at the word', [await place(), (await lines())[5]], ['6 : 3', '0 end']);

  // Completion. proves: TXT-035
  await go(6); await press('Enter'); await type('1 16 0 0 0 1 0 0 0 1 0 0 0 1 3024'); await page.locator('.cm-tooltip-autocomplete').waitFor(); await shot('files');
  is('files are offered', await page.locator('.cm-tooltip-autocomplete li').first().innerText(), '3024.dat');
  await press('Tab'); is('taken with Tab', (await lines())[6], '1 16 0 0 0 1 0 0 0 1 0 0 0 1 3024.dat');
  await press('Enter'); await type('mirrored'); await page.locator('.cm-tooltip-autocomplete').waitFor(); await press('ArrowDown'); await press('Enter');
  is('found by what it does', (await lines())[7], '1 16 0 0 0 -1 0 0 0 1 0 0 0 1 ');
  await press('Escape'); await press('Control+z'); await press('Control+z'); await press('Control+z');
  while ((await lines()).length > 6) await press('Control+z');

  // One point in all lines. proves: TXT-163
  await click(2, 6); await press('Alt+Shift+R'); is('told in how many lines', (await place()).startsWith('Same point in 3 lines'), true); await shot('tied');
  await click(2, 6); await type('7'); is('all follow', (await lines()).slice(1, 4), ['2 24 07 0 0 1 0 1.25', '2 24 7 0 0 0 1 0', '4 4 7 0 0 1 0 0 1 1 0 0 1 0']);
  await press('Escape'); is('no longer tied', (await place()).startsWith('Same'), false); await press('Control+z');

  // Larger letters. proves: INT-378
  const size = () => page.evaluate(() => parseFloat(getComputedStyle(document.querySelector('.cm-content')).fontSize));
  await press('Control++'); is('larger', await size(), 18); await press('Control+='); await press('Control++'); is('largest', await size(), 24); await shot('large');
  await press('Control+-'); await press('Control+-'); await press('Control+-'); is('smallest', await size(), 12);

  // The file of a reference, from the text. proves: INT-379 TXT-062
  await page.keyboard.down('Control'); await page.keyboard.down('Shift'); await page.mouse.move(...(await at(5, 35))); await settle();
  is('files look like links', await page.locator('.lines.follows').count(), 1); await shot('links'); await page.keyboard.up('Shift'); await page.keyboard.up('Control');
  const before = await place(); await click(5, 35, ['Control', 'Shift']); await page.getByRole('tab', { name: '3001.dat' }).waitFor(); await page.waitForTimeout(500);
  is('opened', (await lines())[0], '0 Brick  2 x  4'); is('only to look at', (await place()).startsWith('Read only'), true); await shot('opened');
  await go(1); await type('x'); is('nothing is typed there', (await lines())[0], '0 Brick  2 x  4');
  is('and it says why', (await page.locator('.toast').innerText()).startsWith("Files of the library can't be changed"), true);

  // Back, with the cursor where it was; then the tab goes to another place. proves: INT-329
  const names = () => page.locator('.open-part [role=tab]').allInnerTexts();
  await page.getByRole('tab', { name: 'lines.dat' }).click(); await settle(); is('cursor where it was', await place(), before);
  await page.locator('.open-part').nth(1).dragTo(page.locator('.open-part').nth(0)); await settle(); is('tabs in another order', await names(), ['3001.dat', 'lines.dat']);
  await page.getByRole('button', { name: 'Close 3001.dat' }).click(); await settle(); is('closed', await names(), ['lines.dat']);

  // Long texts stay where they are, whatever is shown meanwhile. Only the middle button closes a tab.
  const top = () => page.evaluate(() => Math.round(document.querySelector('.cm-scroller').scrollTop));
  await open('long.dat', Array.from({ length: 400 }, (_, at) => `0 // ${at + 1}`).join('\n')); await go(1); await type('x\n');
  await page.evaluate(() => { document.querySelector('.cm-scroller').scrollTop = 4000; }); await settle();
  await page.locator('.cm-line', { hasText: /^0 \/\/ 205$/ }).click(); await settle(); const [seen, there] = [await top(), await place()];
  await press('Control+z'); is('undo above keeps the cursor', [there, await place()], ['206 : 9', '205 : 9']); is('and the view', Math.abs(seen - (await top())) < 40, true); const kept = await top();
  await page.getByRole('tab', { name: 'Header' }).click(); await settle(); await page.getByRole('tab', { name: 'lines.dat' }).click(); await settle(); await page.getByRole('tab', { name: 'long.dat' }).click(); await settle();
  await page.getByRole('tab', { name: 'Text' }).click(); await settle(); is('back at the same place', await top(), kept);
  await page.locator('.open-part').nth(0).click({ button: 'right' }); await settle(); is('the right button closes nothing', await names(), ['lines.dat', 'long.dat']);
  await page.locator('.open-part').nth(0).click(); await page.getByRole('button', { name: 'Close long.dat' }).click(); await settle(); is('the shown part stays', [await names(), (await lines())[0]], [['lines.dat'], '0 Lines']);
  is('asks for a closed part with changes', await asks(), true);

  // A file of the list is dropped on the text. proves: TXT-031
  await page.locator('.left .row', { hasText: '3001.dat' }).dragTo(line(1)); await settle();
  is('dropped above the line', (await lines())[0], '1 16 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat'); await press('Control+z');
  // Files of the system are dropped on the page. proves: TXT-082
  const drop = () => page.evaluate(() => { const data = new DataTransfer(); for (const [name, text] of [['notes.txt', 'x'], ['Dropped.DAT', '0 Dropped'], ['b.dat', '0 b']]) data.items.add(new File([text], name)); document.querySelector('.cm-content').dispatchEvent(new DragEvent('drop', { dataTransfer: data, bubbles: true, cancelable: true })); });
  await drop(); await page.getByRole('tab', { name: 'Dropped.DAT' }).waitFor(); await settle(); is('dropped file is open', await lines(), ['0 Dropped']); is('only the first one', await names(), ['lines.dat', 'Dropped.DAT']);
  is('other files are refused', await page.evaluate(() => { const data = new DataTransfer(); data.items.add(new File(['x'], 'notes.txt')); const event = new DragEvent('drop', { dataTransfer: data, bubbles: true, cancelable: true }); document.querySelector('.left').dispatchEvent(event); return event.defaultPrevented; }), true);
  await settle(); is('and it says which can be opened', await page.locator('.toast').innerText(), 'Only .dat files can be opened');
  // A file that can't be read. proves: TXT-036
  await page.evaluate(() => { window.showOpenFilePicker = async () => [{ name: 'gone.dat', getFile: async () => { throw new DOMException('It is gone', 'NotFoundError'); } }]; });
  await press('Control+o'); await page.waitForTimeout(200); is('says that it is gone', /gone/.test(await page.locator('.toast').innerText()), true); is('and opens nothing', (await names()).length, 2);

  // Leaving with changes. proves: TXT-084
  await go(1); await type('!'); is('asks before leaving', await asks(), true);
  await page.locator('.open-part').nth(1).click({ button: 'middle' }); await settle(); is('the middle button closes', await names(), ['lines.dat']);
  return out;
}
