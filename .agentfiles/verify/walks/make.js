// Makes primitives, rings and cones, and a text on the page, and checks the lines they give.
// proves: GEB-118 GEB-119 GEB-120 GEB-121 GEB-122 GEB-123 GEB-124 GEB-126 GEB-126A GEB-133 GEA-154 GEA-157
async (page, url, pictures) => {
  const out = []; const shot = (name) => page.screenshot({ path: `${pictures}/make-${name}.png` });
  const is = (what, found, wanted) => { const same = JSON.stringify(found) === JSON.stringify(wanted); out.push(`${same ? 'ok' : 'WRONG'} ${what}: ${JSON.stringify(found)}${same ? '' : ', not ' + JSON.stringify(wanted)}`); };
  page.on('pageerror', (e) => out.push('ERR ' + e.message)); page.on('console', (m) => m.type() === 'error' && out.push('ERR ' + m.text().slice(0, 300)));
  await page.goto(url); await page.evaluate(() => localStorage.clear()); await page.reload(); await page.waitForTimeout(1500);
  await page.evaluate(async () => {
    const root = await navigator.storage.getDirectory(); const file = await root.getFileHandle('make.dat', { create: true });
    const w = await file.createWritable(); await w.write('0 Test\n0 BFC CERTIFY CCW'); await w.close(); window.showOpenFilePicker = async () => [file];
  });
  await page.keyboard.press('Control+o'); await page.waitForTimeout(700);
  const right = page.locator('.right');
  const tool = async (name) => { await page.getByRole('tab', { name: 'Tools' }).click(); const back = page.getByRole('button', { name: 'All tools' }); if (await back.count()) await back.click(); await right.getByRole('button', { name, exact: true }).click(); await page.waitForTimeout(400); };
  const type = async (name, value) => { await right.getByRole('textbox', { name, exact: true }).fill(value); };
  const pick = async (name, label) => { const list = right.getByRole('combobox', { name, exact: true }); if (await list.count()) await list.selectOption({ label }); else await right.getByRole('tablist', { name, exact: true }).getByRole('tab', { name: label, exact: true }).click(); };
  const settled = async () => { await page.waitForFunction(() => !document.querySelector('.busy')); await page.waitForTimeout(150); };
  const said = async () => { await settled(); return await page.locator('.result').innerText(); };
  const path = async () => { await settled(); return [await right.locator('.taken code').innerText(), await right.locator('.taken small').innerText()]; };
  const lines = async () => (await page.locator('.cm-content').innerText()).split('\n').filter(Boolean);

  await tool('Primitive');
  is('a quarter of a circle at first', await path(), ['p/1-4edge.dat', 'Official size']); is('its edges', await said(), '4 edges.'); await shot('primitive');
  await pick('Edges of a full circle', '48, high'); is('finer', await path(), ['p/48/1-4edge.dat', 'Official size']); is('finer edges', await said(), '12 edges.');
  await pick('Edges of a full circle', 'Other'); await type('Number of edges', '20'); is('any number', await path(), ['p/20/1-4edge.dat', 'Not an official size']);
  await pick('Edges of a full circle', '16, normal'); await pick('Part of the circle', 'All of it'); is('whole', await said(), '16 edges.');
  await pick('Part of the circle', 'Other'); await type('Edges of this part', '3'); is('some edges', await path(), ['p/3-16edge.dat', 'Official size']);
  await pick('Shape', 'Ring'); await type('Inner radius', '7'); await type('Width', '2'); is('ring', await said(), '3 surfaces.'); out.push('ring ' + await path());
  await pick('Shape', 'Torus'); await pick('Part of the circle', 'All of it'); await pick('Part of the tube', 'Whole tube'); await type('Radius', '5'); await type('Radius of the tube', '2');
  await pick('Part of the tube', 'Inside'); await type('Radius', '2'); is('no inside in a narrow torus', await said(), 'The inside of a torus needs a radius larger than that of its tube.'); await type('Radius', '5'); await pick('Part of the tube', 'Whole tube');
  out.push('torus ' + await path() + ' ' + await said()); await shot('torus');
  await right.getByRole('switch', { name: 'Other number of edges for the tube' }).click(); await type('Edges around the tube', '8'); out.push('coarser tube ' + await path() + ' ' + await said());
  // from above, as the original could show it
  await page.locator('.view-name').first().click().catch(() => {}); await page.waitForTimeout(200); await shot('views');
  await page.keyboard.press('Escape');
  await tool('Primitive'); await right.getByRole('button', { name: 'Open as a part of its own' }).click(); await page.waitForTimeout(400);
  out.push('opened ' + await page.locator('.open-part.on').innerText() + ': ' + (await lines()).slice(0, 4).join(' / ')); await shot('own');
  await page.getByRole('tab', { name: 'make.dat' }).click(); await page.waitForTimeout(300);

  await tool('Rings and cones'); out.push('rings ' + await said()); await shot('rings');
  await type('First radius', '3'); out.push('rings ' + await said());

  await tool('Text'); is('no text yet', await said(), 'There is no text yet.'); await type('Text', 'LEGO'); await page.waitForTimeout(300); out.push('text ' + await said()); await shot('text');
  await page.locator('.apply').click(); await page.waitForTimeout(400); out.push('lines ' + (await lines()).slice(0, 7).join(' / ')); await shot('written');

  // Work that takes long shows that, and ends as soon as nobody wants it any more.
  const before = (await lines()).length; await tool('Text'); await type('Font size', '1000'); await type('Coarseness of curves', '0'); await type('Text', '8SOG&@'.repeat(60)); await page.waitForSelector('.busy');
  is('it says that it works', await page.locator('.apply').isDisabled(), true); await shot('busy'); await right.getByRole('button', { name: 'All tools' }).click(); is('stopped', await page.locator('.busy').count(), 0);
  await tool('Text'); await type('Text', 'I'); await page.waitForFunction(() => /surface/.test(document.querySelector('.result')?.innerText)); is('ready for other work', await page.locator('.busy').count(), 0);
  await page.getByRole('button', { name: 'All tools' }).click(); is('nothing was written', (await lines()).length, before);
  return out;
}
