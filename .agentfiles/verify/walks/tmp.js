async (page, url, pictures, table) => { await table.fresh(); await table.open('cube.dat', table.cube); 
 await table.press('Add'); await table.shot('add'); await page.keyboard.press('Escape');
 await table.press('Display'); await table.shot('display');await page.keyboard.press('Escape');
 await page.keyboard.press('Control+g'); await table.press('Display'); await table.soon(200); await table.shot('display2'); await page.keyboard.press('Escape');
 await table.run('Unit converter'); await table.shot('units');await page.keyboard.press('Escape');
 await page.locator('.side.left .row').first().hover(); await table.shot('parts');
 return table.out; }
