// How long the page works for each action on a big part, in milliseconds.
async (page, url, pictures) => {
  // Needs a full build; `build quick` is slower.
  const cdp = await page.context().newCDPSession(page); await cdp.send('Performance.enable');
  const read = async () => { const { metrics } = await cdp.send('Performance.getMetrics'); const at = (n) => metrics.find((m) => m.name === n).value * 1000; return [at('TaskDuration'), at('ScriptDuration'), at('LayoutDuration') + at('RecalcStyleDuration')]; };
  const measure = async (name, times, action) => { const before = await read(); for (let i = 0; i < times; i++) await action(i); await page.waitForTimeout(100); const after = await read(); out[name] = after.map((v, i) => +((v - before[i]) / times).toFixed(2)).join(' / '); };
  const out = { _: 'task / script / layout, each action' };
  await page.goto(url); await page.waitForTimeout(1500);
  await page.evaluate(async () => { const c = await (await fetch('library/parts/4510086c.dat')).arrayBuffer(); const root = await navigator.storage.getDirectory(); const f = await root.getFileHandle('big.dat', { create: true }); const w = await f.createWritable(); await w.write(c); await w.close(); window.showOpenFilePicker = async () => [f]; });
  await measure('open', 1, async () => { await page.keyboard.press('Control+o'); await page.waitForTimeout(2500); });
  await page.screenshot({ path: `${pictures}/big.png` });
  await page.mouse.move(600, 300); await page.mouse.down(); await measure('turn', 60, async (i) => { await page.mouse.move(600 + i * 3, 300 + i); await page.waitForTimeout(16); }); await page.mouse.up();
  await page.locator('.cm-line').nth(2).click(); await page.keyboard.press('End');
  await measure('type', 30, async () => { await page.keyboard.type('x'); await page.waitForTimeout(16); });
  await measure('undo', 1, async () => { await page.keyboard.press('Control+z'); await page.waitForTimeout(50); });
  await page.getByRole('button', { name: 'Select points' }).click(); await page.waitForTimeout(500);
  await page.mouse.wheel(0, -1200); await page.waitForTimeout(300); await page.screenshot({ path: `${pictures}/big-points.png` });
  await measure('press', 5, async (i) => { await page.mouse.click(620 + i * 20, 330); await page.waitForTimeout(50); });
  return out;
}
