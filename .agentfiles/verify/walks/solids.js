// Shows solid bodies, selects one by a click on its surface in the combined body, and moves it.
// proves: GEB-098 FMT-066a
async (page, url, pictures) => {
  const out = []; const shot = (name) => page.screenshot({ path: `${pictures}/solids-${name}.png` });
  const is = (what, found, wanted) => out.push(`${JSON.stringify(found) === JSON.stringify(wanted) ? 'ok' : 'WRONG, not ' + JSON.stringify(wanted)} ${what}: ${JSON.stringify(found)}`);
  page.on('pageerror', (e) => out.push('ERR ' + e.message)); page.on('console', (m) => m.type() === 'error' && out.push('ERR ' + m.text().slice(0, 300)));
  page.setDefaultTimeout(5000); await page.goto(url); await page.evaluate(() => localStorage.clear()); await page.reload(); await page.waitForTimeout(1200);
  const open = async (name, text) => {
    await page.evaluate(async ([name, text]) => {
      const root = await navigator.storage.getDirectory(); const file = await root.getFileHandle(name, { create: true });
      const w = await file.createWritable(); await w.write(text); await w.close(); window.showOpenFilePicker = async () => [file];
    }, [name, text]);
    await page.keyboard.press('Control+o'); await page.waitForTimeout(700);
  };
  const held = () => page.locator('.line-held').allInnerTexts();
  const die = '0 Solids\n0 !LPE CSG_QUALITY 48\n0 !LPE CSG_CUBOID box 4 0 0 0 20 0 0 0 20 0 0 0 20\n0 !LPE CSG_ELLIPSOID ball 1 0 0 0 26 0 0 0 26 0 0 0 26\n0 !LPE CSG_INTERSECTION box ball die\n0 !LPE CSG_COMPILE die';
  const row = (setting) => `0 Row\n0 !LPE CSG_${setting}\n0 !LPE CSG_CUBOID a 4 0 0 0 10 0 0 0 10 0 0 0 10\n0 !LPE CSG_CUBOID b 4 20 0 0 10 0 0 0 10 0 0 0 10\n0 !LPE CSG_UNION a b row\n0 !LPE CSG_COMPILE row`;
  await open('die.dat', die); await page.keyboard.press('Home'); await page.waitForTimeout(300); await shot('shown');
  // the flat side on top comes from the box
  await page.getByRole('button', { name: 'Subparts' }).click();
  const view = await page.locator('canvas').first().boundingBox(); const middle = [view.x + view.width / 2, view.y + view.height / 2];
  await page.mouse.click(middle[0], middle[1] - 110); await page.waitForTimeout(200); await shot('selected');
  is('one body', (await held()).map((line) => line.trim().slice(0, 21)), ['0 !LPE CSG_CUBOID box']);

  // what one part says about reducing doesn't count for another one
  const triangles = async () => {
    await page.getByRole('tab', { name: 'Tools', exact: true }).click(); const back = page.getByRole('button', { name: 'All tools' }); if (await back.count()) await back.click();
    await page.locator('.right').getByRole('button', { name: 'Combine solids', exact: true }).click(); await page.waitForTimeout(600); return page.locator('.result').innerText();
  };
  await open('one.dat', row('EDGE_COLLAPSE_EPSILON 0.9999')); const before = await triangles(); await shot('combine');
  await open('two.dat', row('DONT_OPTIMIZE')); const other = await triangles();
  await page.getByRole('tab', { name: 'one.dat' }).click(); await page.waitForTimeout(300);
  is('the first part stays', await triangles(), before); is('different ones', [before, other], ['12 triangles.', '20 triangles.']);
  return out;
}
