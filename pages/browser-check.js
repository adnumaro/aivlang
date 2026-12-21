// Run with playwright-cli run-code --filename=pages/browser-check.js on the local site.
async page => {
  const home = await page.evaluate(() => new URL('/aivlang/', location.href).href)
  const verify = (ok, message) => { if (!ok) throw Error(message) }
  verify(/^http:\/\/127\.0\.0\.1:\d+\/aivlang\/$/.test(home), 'Open the local Pages preview first')
  const errors = []
  page.on('pageerror', error => errors.push(error.message))
  await page.goto(home)
  const count = await page.locator('#count').textContent()
  const records = await page.locator('.study').count()
  const versions = await page.locator('.version').count()
  verify(count === (records + 1) + ' records · ' + versions + ' versions', 'Check the featured study count')
  const widths = [320, 390, 565, 768, 1280]
  for (const width of widths) {
    await page.setViewportSize({width, height: 844})
    const ok = await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth &&
      [...document.querySelectorAll('.topic')].every(label => label.offsetHeight <= Math.ceil(parseFloat(getComputedStyle(label).lineHeight))))
    verify(ok, 'Check topic wrapping or horizontal overflow at ' + width)
  }
  await page.setViewportSize({width: 390, height: 844})
  await page.getByRole('link', {name:'Research', exact:true}).click()
  await page.locator('#date').selectOption('2026-12-19')
  await page.locator('#version').selectOption('0.1.0')
  await page.locator('#topic').selectOption('Verification')
  verify(await page.locator('.study:visible').count() > 0, 'Filters lost the historical controls')
  await page.locator('#query').fill('zz-empty-control')
  verify(await page.locator('#empty').isVisible(), 'Missing empty state')
  await page.locator('#clear').click()
  verify(await page.locator('#count').textContent() === count, 'Reset did not restore all studies')
  await page.locator('#query').fill('quorum')
  const study = page.locator('#study-revision-access')
  await study.locator('summary').focus()
  await page.keyboard.press('Enter')
  await study.getByRole('link', {name:'Permalink'}).click()
  await page.reload()
  verify(await study.locator('.expanded').isVisible(), 'Permalink did not reopen the record')
  await study.getByRole('link', {name:'View evidence'}).click()
  await page.locator('#advice-keep-a-quorum-change-in-scope').waitFor({state:'visible'})
  await page.goto(home)
  await page.getByRole('link', {name:'Language tour'}).click()
  await page.locator('#tour-syntax-review').waitFor({state:'visible'})
  await page.goto(home)
  await page.getByRole('link', {name:'Product book'}).click()
  await page.locator('#current').waitFor({state:'visible'})
  await page.goto(home)
  await page.locator('#branching-stories a').click()
  const brand = page.locator('nav .brand')
  verify(await brand.textContent() === 'Aiv' && await brand.getAttribute('href') === '../index.html', 'Check pilot branding')
  for (const width of widths) {
    await page.setViewportSize({width, height: 844})
    verify(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), 'Pilot overflow at ' + width)
  }
  await page.setViewportSize({width: 390, height: 844})
  for (const id of ['method','pairs','meter','prompt']) {
    await page.locator('nav a[href="#' + id + '"]').click()
    verify(await page.evaluate(() => document.querySelector(':target')?.getBoundingClientRect().top < innerHeight),
      'Check pilot section ' + id)
  }
  await page.locator('nav a[href="../index.html#research"]').click()
  verify(page.url() === home + 'index.html#research', 'Check return link from pilot')
  const context = await page.context().browser().newContext({javaScriptEnabled:false})
  try {
    const plain = await context.newPage()
    await plain.goto(home)
    verify(await plain.locator('#count').textContent() === count && await plain.locator('form').isHidden(),
      'Check the script-free archive')
    await plain.locator('.study summary').first().click()
    verify(await plain.locator('.expanded').first().isVisible(), 'Closed details without JavaScript')
  } finally {
    await context.close()
  }
  verify(!errors.length, 'Browser errors: ' + errors.join(', '))
  return {count, widths, pilot: true, scriptFree: true, errors}
}
