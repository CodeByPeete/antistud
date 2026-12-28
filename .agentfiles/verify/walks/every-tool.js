// Uses every tool once on the page: writes a part, selects lines of it, fills the form, reads the sentence, applies it
// and reads the part. One row per tool. The other walks have the tools that make something from nothing.
async (page, url, pictures) => {
  const square = '4 16 -20 0 -20 -20 0 20 20 0 20 20 0 -20';
  const wall = '4 16 -20 0 -20 20 0 -20 20 20 -20 -20 20 -20';
  const rows = [
    // tool, part, first and last selected line, settings, lines of the part afterwards
    ['Set X, Y, Z', [square], [1, 1], { 'To Y': '8' }, '4 16 -20 8 -20 -20 8 20 20 8 20 20 8 -20'],
    ['Swap axes', ['2 24 1 2 3 4 5 6'], [1, 1], {}, '2 24 2 1 3 5 4 6'],
    ['Move', ['2 24 1 2 3 4 5 6'], [1, 1], { 'Distance X': '1./4' }, '2 24 1.25 2 3 4.25 5 6'],
    ['Rotate', ['2 24 0 1 0 0 2 0'], [1, 1], { Angle: '90' }, '2 24 0 0 1 0 0 2'],
    ['Scale', ['2 24 1 2 3 4 5 6'], [1, 1], { 'Factor X': '2' }, '2 24 2 2 3 8 5 6'],
    ['Round numbers', ['2 24 1.23456 0 0 2.34567 0 0'], [1, 1], {}, '2 24 1.235 0 0 2.346 0 0'],
    ['Align', ['2 24 1 0 0 2 0 0', '2 24 5 1 0 6 1 0'], [1, 2], {}, '2 24 1 0 0 2 0 0 | 2 24 1 1 0 2 1 0'],
    ['Space evenly', ['2 24 0 0 0 0 1 0', '2 24 1 0 0 1 1 0', '2 24 9 0 0 9 1 0'], [1, 3], {}, '2 24 0 0 0 0 1 0 | 2 24 4.5 0 0 4.5 1 0 | 2 24 9 0 0 9 1 0'],
    ['Snap to grid', ['2 24 1.23456 0 0 2.34567 0 0'], [1, 1], {}, '2 24 1.23 0 0 2.35 0 0'],
    ['Colour', [square], [1, 1], { Colour: 4 }, '4 4 -20 0 -20 -20 0 20 20 0 20 20 0 -20'],
    ['Random colours', [square, wall], [1, 2], {}, '4 0x2E4C21E -20 0 -20 -20 0 20 20 0 20 20 0 -20 | 4 0x20BA499 -20 0 -20 20 0 -20 20 20 -20 -20 20 -20'],
    ['Remove colours', ['3 4 0 0 0 1 0 0 0 1 0'], [1, 1], {}, '3 16 0 0 0 1 0 0 0 1 0'],
    ['Flip direction', [square], [1, 1], {}, '4 16 -20 0 -20 20 0 -20 20 0 20 -20 0 20'],
    ['Sweep along paths', ['2 1 0 0 0 0 0 40', '2 2 0 10 0 0 10 40', '2 4 0 0 0 0 1 0', '2 5 -5 0 0 5 0 0'], [1, 4], {}, '2 1 0 0 0 0 0 40 | 2 2 0 10 0 0 10 40 | 2 4 0 0 0 0 1 0 | 2 5 -5 0 0 5 0 0 | 4 16 50 0 0 -50 0 0 -50 0 40 50 0 40'],
    ['Combine solids', ['0 !LPE CSG_QUALITY 3', '0 !LPE CSG_CIRCLE disc 4 0 0 0 10 0 0 0 1 0 0 0 10', '0 !LPE CSG_COMPILE disc'], [2, 2], {},
      '0 !LPE CSG_QUALITY 3 | 0 !LPE CSG_CIRCLE disc 4 0 0 0 10 0 0 0 1 0 0 0 10 | 0 // Inlined: 0 !LPE CSG_COMPILE disc | 3 4 8.6602545 .001 -5 -8.6602545 .001 -5 0 .001 10 | 3 4 0 0 10 -8.6602545 0 -5 8.6602545 0 -5 | 3 4 0 0 10 8.6602545 .001 -5 0 .001 10 | 3 4 0 0 10 8.6602545 0 -5 8.6602545 .001 -5 | 3 4 8.6602545 0 -5 -8.6602545 .001 -5 8.6602545 .001 -5 | 3 4 8.6602545 0 -5 -8.6602545 0 -5 -8.6602545 .001 -5 | 3 4 -8.6602545 0 -5 0 .001 10 -8.6602545 .001 -5 | 3 4 -8.6602545 0 -5 0 0 10 0 .001 10 | 0 // Inlined end: 0 !LPE CSG_COMPILE disc'],
    ['Extrude', ['2 24 0 0 0 10 0 0'], [1, 1], { 'Distance or position': '8' }, '2 24 0 0 0 10 0 0 | 4 16 0 0 0 10 0 0 10 8 0 0 8 0 | 2 24 0 0 0 0 8 0 | 2 24 10 0 0 10 8 0'],
  ];
  const out = [];
  page.on('pageerror', (e) => out.push('ERR ' + e.message)); page.on('console', (m) => m.type() === 'error' && out.push('ERR ' + m.text().slice(0, 300)));
  page.setDefaultTimeout(5000); await page.goto(url); await page.evaluate(async () => {
    localStorage.clear();
    const root = await navigator.storage.getDirectory(); const file = await root.getFileHandle('tools.dat', { create: true });
    const w = await file.createWritable(); await w.write('0 Tools'); await w.close();
  });
  await page.reload(); await page.waitForTimeout(1200);
  await page.evaluate(async () => { const root = await navigator.storage.getDirectory(); const file = await root.getFileHandle('tools.dat'); window.showOpenFilePicker = async () => [file]; });
  await page.keyboard.press('Control+o'); await page.waitForTimeout(500);
  await page.getByRole('tab', { name: 'Tools', exact: true }).click();
  const right = page.locator('.right'); const line = (n) => page.locator('.cm-line').nth(n);
  for (const [tool, part, [first, last], settings, wanted] of rows) {
    await line(0).click(); await page.keyboard.press('Control+a'); await page.keyboard.insertText(['0 Tools', ...part].join('\n')); await page.waitForTimeout(150);
    await line(first).click(); for (let n = first; n < last; n++) await page.keyboard.press('Shift+ArrowDown'); await page.waitForTimeout(150);
    const back = page.getByRole('button', { name: 'All tools' }); if (await back.count()) await back.click();
    await right.getByRole('button', { name: tool, exact: true }).click(); await page.waitForTimeout(150);
    for (const [name, value] of Object.entries(settings)) {
      if (name === 'Colour') { await page.locator('.beside button').click(); await page.locator('.popover .swatches button').nth(value).click(); continue; }
      await right.getByRole('textbox', { name, exact: true }).click(); await page.keyboard.type(value); }
    await page.waitForTimeout(250);
    const sentence = await page.locator('.result').innerText(); const button = await page.locator('.apply span').innerText();
    await page.screenshot({ path: `${pictures}/tool-${tool.toLowerCase().replace(/[^a-z]+/g, '-')}.png` });
    await page.locator('.apply').click(); await page.waitForTimeout(200);
    const found = (await page.locator('.cm-line').allInnerTexts()).slice(1).map((text) => text.trim()).join(' | ');
    out.push(`${found === wanted ? 'ok' : 'WRONG'} ${tool}: ${sentence} [${button}] ${found}`);
  }
  // What is typed below lines that a tool would make goes to the line that it is typed in.
  const solid = ['0 !LPE CSG_CIRCLE disc 4 0 0 0 10 0 0 0 1 0 0 0 10', '0 !LPE CSG_COMPILE disc', '0 last'];
  await line(0).click(); await page.keyboard.press('Control+a'); await page.keyboard.insertText(['0 Tools', ...solid].join('\n'));
  await line(1).click(); const back = page.getByRole('button', { name: 'All tools' }); if (await back.count()) await back.click();
  await right.getByRole('button', { name: 'Combine solids', exact: true }).click(); await page.waitForTimeout(300);
  const shown = await page.locator('.cm-line').count();
  await page.locator('.cm-content').press('Control+End'); await page.keyboard.type('ing', { delay: 40 }); await page.waitForTimeout(300);
  const behind = (await page.locator('.cm-line').last().innerText()).trim();
  await page.screenshot({ path: `${pictures}/typing-in-a-preview.png` });
  await back.click(); await page.waitForTimeout(200);
  const kept = (await page.locator('.cm-line').allInnerTexts()).slice(1).map((text) => text.trim()).join(' | ');
  out.push(`${shown > 10 && behind === '0 lasting' && kept === [...solid.slice(0, 2), '0 lasting'].join(' | ') ? 'ok' : 'WRONG'} typing below ${shown} lines: ${behind}, ${kept}`);
  return out;
}
