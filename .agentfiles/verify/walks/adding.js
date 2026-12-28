// Adding shapes by hand: every kind, its keys, what it starts from, and how it ends.
async (page, url, pictures, table) => {
  const { check, same, shot, soon, run, click } = table;
  await table.fresh(); await table.open('cube.dat', table.cube);
  const at = await table.front(); const count = (await table.lines()).length;
  const added = async () => (await table.lines()).slice(count);

  // proves: GEA-050a: one kind at a time, by key and by button
  await page.keyboard.press('Control+a'); await soon(); await page.keyboard.press('8'); await soon();
  check('nothing is selected any more', !(await table.notes()).includes('quads'), await table.notes());
  // proves: INT-121a GEA-058
  await click(at(40, 0)); await page.mouse.move(...at(60, 0)); await soon(60); await shot('line');
  check('how long the line is', (await table.guide()).includes('20 LDU'), await table.guide());
  check('what Control and Shift do', (await table.guide()).includes('Ctrl'), await table.guide());
  await click(at(60, 0)); same('a line', await added(), ['2 24 40 0 0 60 0 0']);
  await click(at(60, 20)); same('the next one starts at its end', (await added())[1], '2 24 60 0 0 60 20 0');
  // proves: GEA-059: Escape drops the points first, and then ends it
  await page.keyboard.press('Escape'); await soon(); await click(at(40, 30)); await click(at(50, 30));
  same('it started anew', (await added())[2], '2 24 40 30 0 50 30 0');
  await page.keyboard.press('Escape'); await page.keyboard.press('Escape'); await soon(); await click(at(-70, 30)); await click(at(-80, 40));
  same('it is over', (await added()).length, 3);

  await page.keyboard.press('6'); for (const p of [[40, 40], [60, 40], [50, 50]]) await click(at(...p));
  check('a triangle', /^3 16 /.test((await added())[3]), await added());
  await page.keyboard.press('7'); for (const p of [[70, 40], [90, 40], [90, 50], [70, 50]]) await click(at(...p));
  check('a quad', /^4 16 /.test((await added())[4]), await added());
  await page.keyboard.press('9'); for (const p of [[-60, -40], [-40, -40], [-50, -50], [-50, -30]]) await click(at(...p));
  check('a conditional line', /^5 24 /.test((await added())[5]), await added());
  await page.keyboard.press('d'); for (const p of [[70, -10], [90, -10]]) await click(at(...p));
  check('a distance', /^0 !LPE DISTANCE /.test((await added())[6]), await added());
  await page.keyboard.press('p'); for (const p of [[70, -40], [90, -40], [90, -20]]) await click(at(...p));
  check('an angle', /^0 !LPE PROTRACTOR /.test((await added())[7]), await added());
  await page.keyboard.press('5'); await click(at(100, 0));
  check('a point', /^0 !LPE VERTEX 100 0 0/.test((await added())[8]), await added());
  await shot('all');

  // proves: GEA-059: the right button, if it may
  await run('The right button drops'); await page.keyboard.press('8'); await click(at(-90, 0)); await click(at(-80, 0), { button: 'right' }); await page.keyboard.press('Escape');
  await click(at(-90, 20)); await click(at(-60, 20)); same('the right button drops the first point', (await added())[9], '2 24 -90 20 0 -60 20 0');

  // proves: GEA-057 GEA-058: Shift starts at the nearest end, Control keeps what there is
  await page.keyboard.press('8'); await soon(); await page.keyboard.press('8'); await soon();
  await page.keyboard.press('8'); await click(at(100, 50));
  await page.keyboard.down('Shift'); await page.mouse.move(...at(39, 3)); await page.mouse.move(...at(38, 4)); await page.keyboard.up('Shift');
  await click(at(30, 10)); same('from the nearest end', (await added())[10], '2 24 40 0 0 30 10 0');

  // What the pointer selects ends adding, by key as by button.
  await page.keyboard.press('8'); await soon(); await page.keyboard.press('F3'); await soon(); same('a key for selecting ends adding', await page.locator('.dock button.on').allTextContents().then((all) => all.length), 1);
  same('and its button says so', await page.getByRole('button', { name: 'Select faces', exact: true }).getAttribute('aria-pressed'), 'true');
  // After the views were closed and opened again, a key still adds one point and not two.
  await run('Close the view'); await page.getByRole('button', { name: 'Show the part' }).click(); await soon(600);
  await page.keyboard.press('5'); await page.mouse.move(700, 200); await soon(); const before = (await added()).length; await page.keyboard.press('k'); await soon();
  same('one press of a key', (await added()).length, before + 1); await run('Undo'); await page.keyboard.press('Escape'); await page.keyboard.press('Escape'); await page.keyboard.press('8'); await soon();

  // proves: ADD-005
  await page.locator('.cm-line').first().click(); await soon(); await click(at(30, -50)); await click(at(50, -50));
  same('writing ends adding', (await added()).length, 11); await shot('end');
  return table.out;
}
