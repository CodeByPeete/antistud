// Uses every tool once on the page: writes a part, selects lines of it, fills the form, reads the sentence, applies it
// and reads the part. One row per tool. The other walks have the tools that make something from nothing.
async (page, url, pictures, table) => {
  const square = '4 16 -20 0 -20 -20 0 20 20 0 20 20 0 -20';
  const wall = '4 16 -20 0 -20 20 0 -20 20 20 -20 -20 20 -20';
  const across = '4 16 0 -10 -30 0 -10 30 0 10 30 0 10 -30';
  const outline = ['2 24 0 0 0 20 0 0', '2 24 20 0 0 20 0 20', '2 24 20 0 20 0 0 20', '2 24 0 0 20 0 0 0'];
  const rows = [
    // tool, part, first and last selected line, settings, lines of the part afterwards, from where it is seen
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
    ['Edges where parts cross', [square, across], [1, 2], {}, `${square} | ${across} | 2 24 0 0 20 0 0 -20`],
    ['Points where lines cross', ['2 24 -10 0 0 10 0 0', '2 24 0 0 -10 0 0 10'], [1, 2], {}, '2 24 -10 0 0 10 0 0 | 2 24 0 0 -10 0 0 10 | 0 !LPE VERTEX 0 0 0'],
    ['Cut where faces cross', [square, across], [1, 1], {},
      `${across} | 3 16 -20 0 -20 -20 0 20 0 0 20 | 3 16 20 0 20 20 0 -20 0 0 -20 | 3 16 -20 0 -20 0 0 20 0 0 -20 | 3 16 20 0 20 0 0 -20 0 0 20`],
    ['Cut with a stencil', ['4 4 -5 -5 -20 5 -5 -20 5 5 -20 -5 5 -20', '4 16 -20 -20 0 20 -20 0 20 20 0 -20 20 0'], [1, 1], {},
      '4 4 -5 -5 -20 5 -5 -20 5 5 -20 -5 5 -20 | 3 4 -5 -5 0 5 -5 0 5 5 0 | 3 4 5 5 0 -5 5 0 -5 -5 0', 'Front'],
    ['Pattern from lines', outline, [1, 4], {}, [...outline, '3 16 0 0 0 20 0 0 20 0 20', '3 16 0 0 0 20 0 20 0 0 20'].join(' | ')],
    ['Halve and mirror', [square, '2 24 0 0 5 1 0 5'], [1, 1], {},
      `0 !LPE TODO SymSplitter: Section in front of the plane. | 2 24 0 0 5 1 0 5 | 0 !LPE TODO SymSplitter: Section between the plane. | ${square} | 0 !LPE TODO SymSplitter: Section behind the plane.`],
    ['Find overlapping faces', [square, '4 16 -10 0 -10 -10 0 10 10 0 10 10 0 -10'], [1, 1], {}, `${square} | 4 16 -10 0 -10 -10 0 10 10 0 10 10 0 -10`],
    ['Sort lines', ['3 16 0 0 0 1 0 0 0 1 0', '2 24 0 0 0 1 0 0'], [1, 2], {}, '2 24 0 0 0 1 0 0 | 3 16 0 0 0 1 0 0 0 1 0'],
  ];
  const { out } = table; page.setDefaultTimeout(5000); await table.fresh(); await table.open('tools.dat', ['0 Tools']);
  await page.getByRole('tab', { name: 'Tools', exact: true }).click();
  const right = page.locator('.right'); const line = (n) => page.locator('.cm-line').nth(n);
  for (const [tool, part, [first, last], settings, wanted, seen = 'Three quarters'] of rows) {
    await table.run(seen);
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
    table.check(`${tool}: ${sentence} [${button}]`, found === wanted, { found, wanted });
  }
  return out;
}
