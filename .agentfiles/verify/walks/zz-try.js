async (page, url, pictures, start) => {
  const { find } = await start();
  const cdp = await page.context().newCDPSession(page); await cdp.send('Debugger.enable');
  for (const n of ['one','two']) { await page.keyboard.press('Control+n'); await page.getByLabel('File name').fill(n); await page.keyboard.press('Enter'); }
  await page.getByRole('tab', { name: 'one.dat', exact: true }).click(); await find('Changed blocks of subfiles');
  await page.getByRole('dialog').getByRole('switch').click(); await page.keyboard.press('Escape');
  await page.locator('.cm-content').click(); await page.keyboard.press('Control+End'); await page.keyboard.type('\n0 !LPE INLINE 1 16 0 0 0 1 0 0 0 1 0 0 0 1 two.dat\n0 From the block\n0 !LPE INLINE_END');
  const seen = [];
  cdp.on('Debugger.paused', (e) => { seen.push(e.callFrames.map(f => f.functionName.slice(0,130))); cdp.send('Debugger.resume').catch(()=>{}); });
  page.getByRole('tab', { name: 'two.dat', exact: true }).click({timeout:6000}).catch(()=>{});
  await new Promise(r => setTimeout(r, 2500));
  for (let i = 0; i < 4; i++) { cdp.send('Debugger.pause').catch(()=>{}); await new Promise(r => setTimeout(r, 700)); }
  return seen.map(s => s.slice(0,70).join('\n')).join('\n=====\n');
}
