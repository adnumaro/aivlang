// Run with playwright-cli run-code --filename=pages/browser-check.js on the local site.
async page => {
  const home = await page.evaluate(() => new URL('/aivlang/', location.href).href)
  const verify = (ok, message) => { if (!ok) throw Error(message + ' at ' + page.url()) }
  verify(/^http:\/\/127\.0\.0\.1:\d+\/aivlang\/$/.test(home), 'Open the local Pages preview first')
  const errors = []
  page.setDefaultTimeout(7500)
  page.on('pageerror', error => errors.push(error.message))
  const widths = [320, 390, 565, 760, 768, 800, 801, 1280]
  const resize = width => page.setViewportSize({width, height: 844})
  // The first link is the name of the language, which leads home too.
  const nav = page.locator('nav.aiv-site-nav')
  const destinations = ['index.html', 'index.html', 'docs/introduction.html', 'research.html']
  const [HOME, DOCS, RESEARCH] = [1, 2, 3]
  const visit = async index => {
    await nav.locator('a').nth(index).click()
    await page.waitForURL(home + destinations[index])
  }
  // The book and the tour have no entry of their own, so nothing is highlighted there.
  async function checkHeader(active, pilot = false) {
    const expected = destinations.map(path => home + path)
    const actual = await nav.locator('a').evaluateAll(links => links.map(a => a.href))
    verify(expected.every((url, i) => url === actual[i]), 'Check the cross-page links')
    const current = nav.locator('a[aria-current]')
    verify(await current.count() === Number(!!active), 'Wrong number of highlighted entries')
    if (active) verify(await current.getAttribute('aria-current') === (pilot ? 'location' : 'page') &&
      await current.evaluate(a => a.href) === expected[active], 'Wrong navigation highlight')
    for (const width of widths) {
      await resize(width)
      const ok = await nav.evaluate(bar => document.documentElement.scrollWidth <= innerWidth &&
        [...bar.querySelectorAll('a')].slice(0, 4).every(a => {
          const r = a.getBoundingClientRect()
          return r.left >= 0 && r.right <= innerWidth && a.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2))
        }) && [...document.querySelectorAll('.topic')].every(label =>
          label.offsetHeight <= Math.ceil(parseFloat(getComputedStyle(label).lineHeight))))
      verify(ok, 'Header obstruction, topic wrapping or overflow at ' + width)
    }
    await resize(390)
  }
  async function landed(selector) {
    // Hash navigation can finish before the guide reveals and scrolls the chapter.
    await page.waitForFunction(selector => {
      const el = document.querySelector(selector)
      if (!el) return false
      const r = el.getBoundingClientRect()
      return r.top >= 0 && r.top < innerHeight && el.contains(document.elementFromPoint(r.left + 5, r.top + 5))
    }, selector, { timeout: 5000 }).catch(() => verify(false, 'Destination is obscured or offscreen: ' + selector))
  }

  // A message quotes a line of the program and marks the place below it. A quoted line that wraps moves the mark.
  const marks = () => page.evaluate(() => [...document.querySelectorAll('.result code')].every(code => {
    const quotes = [...code.querySelectorAll('.quote')]
    return quotes.length === (code.textContent.match(/\n *\| *\^/g) ?? []).length && quotes.every(quote => {
      const lines = document.createRange()
      lines.selectNodeContents(quote)
      return new Set([...lines.getClientRects()].map(r => Math.round(r.top))).size === 2
    })
  }))

  await page.goto(home)
  await checkHeader(HOME)
  for (const width of widths) {
    await resize(width)
    verify(await marks(), 'A quoted line wraps at ' + width)
  }
  await resize(390)
  const latest = await page.locator('.latest .release-id h3').textContent()
  verify(!await page.locator('.study, .version').count(), 'Version notes leaked onto home')
  verify((await page.locator('.example .result').textContent()).includes('E201'), 'Missing refused program on home')
  await page.locator('.latest a[href="docs/changelog.html"]').click()
  await landed('main h1')
  verify((await page.locator('main h2').first().textContent()).startsWith(latest), 'Home and changelog disagree about the latest version')

  await visit(DOCS)
  await landed('main h1')
  await checkHeader(DOCS)
  await resize(1280)
  await page.locator('#menu .tabs a[data-tab="modules"]').click()
  verify(await page.locator('#tab-modules').isVisible() && await page.locator('#tab-pages').isHidden(), 'The tabs did not change the menu')
  await page.locator('#menu input').fill('operators')
  await page.locator('#menu li:not(.miss) > a[href="operators.html"]').click()
  await landed('main h1')
  verify(page.url() === home + 'docs/operators.html', 'The filtered menu led to another page')
  await resize(390)
  verify(await page.locator('#menu-lists').isHidden(), 'The menu covers the page on a phone')
  await page.locator('#menu-open').click()
  await page.locator('#tab-pages a[href="pattern-matching.html"]').click()
  await landed('main h1')
  await page.locator('.near a').last().click()
  await landed('main h1')
  const pages = await page.locator('#tab-pages li > a, #tab-pages li > div > a, #tab-modules li > a, #tab-modules li > div > a')
    .evaluateAll(links => [...new Set(links.map(a => a.href.split('#')[0]))])
  for (const url of pages) {
    await page.goto(url)
    for (const width of [320, 390, 801]) {
      await resize(width)
      verify(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), 'Overflow at ' + width)
      verify(await marks(), 'A quoted line wraps at ' + width)
    }
  }
  await resize(390)

  await visit(HOME)
  for (const old of ['Aiv.html', 'Aiv-tour.html']) {
    await page.goto(home + old, {waitUntil: 'commit'})
    await page.waitForURL(home + 'docs/introduction.html')
    await landed('main h1')
  }
  await visit(HOME)
  await page.locator('footer a[href="Aiv.html#current"]').click()
  await landed('#current h1')
  const groups = await page.locator('#map > section > h2').allTextContents()
  verify(groups.length && new Set(groups).size === groups.length, 'Missing or repeated book topics')
  await checkHeader()
  await page.locator('#menu').click()
  await page.locator('#map a[href="#status"]').click()
  await landed('#status h1')
  await page.locator('#findSmall').click()
  await page.locator('#q').fill('changelog')
  await page.locator('#q').press('Enter')
  await landed('#changelog h1')

  await visit(HOME)
  await page.locator('footer a[href="Aiv-tour.html#tour-hello"]').click()
  await checkHeader()
  await resize(320)
  await page.locator('.open-index').click()
  await page.locator('#tour-index a[href="#tour-hello"]').click()
  await landed('#tour-hello h2')
  // Capture the exact text sent to the clipboard without overwriting the user's clipboard.
  const lesson = page.locator('#tour-hello .program').first()
  await page.evaluate(() => Object.defineProperty(navigator, 'clipboard', {
    configurable: true, value: {writeText: async text => { window.copiedText = text }}
  }))
  await lesson.locator('.clip').click()
  verify(await lesson.evaluate(el => window.copiedText === el.querySelector('code').textContent + '\n'), 'Incorrect copy payload')
  await page.locator('.tour-tabs a[href="#tour-inventory"]').click()
  await landed('#tour-inventory h1')

  await visit(RESEARCH)
  await checkHeader(RESEARCH)
  verify(await page.locator('#ui-research').isVisible() && await page.locator('#data-security').isVisible() && await page.locator('#branching-stories').isVisible() && !await page.locator('.study, .version').count(), 'The research page lists something else')
  await visit(HOME)
  await page.locator('.latest a[href="version-notes.html"]').click()
  await page.waitForURL(home + 'version-notes.html')
  await checkHeader()
  const count = await page.locator('#count').textContent()
  const records = await page.locator('.study').count()
  const versions = await page.locator('.version').count()
  verify(count === records + ' notes · ' + versions + ' versions', 'Check the number of version notes')
  const firstBar = page.locator('.pagination').first()
  const secondBar = page.locator('.pagination').last()
  const firstRecord = page.locator('.study').first()
  verify(await firstBar.locator('.previous').isDisabled(), 'Unexpected page before the first result')
  await firstBar.locator('.next').click()
  verify(await firstRecord.isHidden() && await secondBar.locator('select').inputValue() === '2', 'Next page did not advance')
  await page.reload()
  verify(await firstBar.locator('select').inputValue() === '2', 'Reload lost the page')
  await secondBar.locator('.previous').click()
  verify(await firstRecord.isVisible(), 'Previous page did not return to the start')
  const last = await firstBar.locator('option').count()
  const ids = await page.locator('.study').evaluateAll(nodes => nodes.map(n => n.id))
  const seen = []
  for (let i = 1; i <= last; i++) {
    await firstBar.locator('select').selectOption(String(i))
    const rows = await page.locator('.study:visible').evaluateAll(nodes => nodes.map(n => n.id))
    verify(rows.length > 0 && rows.length <= 13, 'Unexpected number of notes on page ' + i)
    seen.push(...rows)
  }
  verify(seen.length === ids.length && seen.every((id, i) => ids[i] === id), 'Missing, repeated or reordered study')
  verify(await page.locator('.study').last().isVisible() && await secondBar.locator('.next').isDisabled(), 'Missing final page')
  await page.locator('#date').selectOption('2026-12-19')
  await page.locator('#version').selectOption('0.1.0')
  await page.locator('#topic').selectOption('Verification')
  verify(await page.locator('.study:visible').count() > 0, 'Filters lost the historical controls')
  await page.locator('#query').fill('zz-empty-control')
  verify(await page.locator('#empty').isVisible(), 'Missing empty state')
  await page.locator('#clear').click()
  verify(await page.locator('#count').textContent() === count && await firstRecord.isVisible(), 'Reset did not restore all studies')
  await page.locator('#query').fill('revision access')
  const study = page.locator('#study-revision-access')
  await study.locator('summary').focus()
  await page.keyboard.press('Enter')
  await study.getByRole('link', {name:'Permalink'}).click()
  await page.reload()
  verify(await study.locator('.expanded').isVisible(), 'Permalink did not reopen the note')
  await study.getByRole('link', {name:'View evidence'}).click()
  await landed('#advice-keep-a-quorum-change-in-scope')

  // Bookmarks from when the version notes were on the home page and on research.html, including a late note.
  const notes = ['method','v-0-1-0','study-pilot-closure'].flatMap(id =>
    ['index.html', 'research.html'].map(from => [from, id, 'version-notes.html']))
  for (const [from, id, to] of [...notes, ...['research','branching-stories'].map(id => ['index.html', id, 'research.html'])]) {
    await page.goto(home + from + '#' + id, {waitUntil:'commit'})
    await page.waitForURL(home + to + '#' + id)
    await landed('#' + id)
    if (id.startsWith('study-')) verify(await page.locator('#' + id + ' .expanded').isVisible(), 'Old study is closed')
  }
  await page.locator('#branching-stories a').click()
  await checkHeader(RESEARCH, true)
  for (const id of ['method','pairs','meter','prompt']) {
    await page.locator('.links a[href="#' + id + '"]').click()
    await landed('#' + id)
  }
  await visit(RESEARCH)
  await page.locator('#ui-research a').click()
  await checkHeader(RESEARCH, true)
  for (const id of ['author','method','results','decisions','references']) {
    await page.locator('.links a[href="#' + id + '"]').click()
    await landed('#' + id)
  }
  await visit(HOME)
  await landed('#headline')

  const context = await page.context().browser().newContext({javaScriptEnabled:false})
  try {
    const plain = await context.newPage()
    await plain.goto(home + 'version-notes.html')
    verify(await plain.locator('#count').textContent() === count && await plain.locator('form').isHidden() &&
      await plain.locator('.study:visible').count() === records, 'Missing notes on the script-free page')
    await plain.locator('.study summary').last().click()
    verify(await plain.locator('.expanded').last().isVisible(), 'Closed details without JavaScript')
  } finally {
    await context.close()
  }
  verify(!errors.length, 'Browser errors: ' + errors.join(', '))
  return {latest, count, pages: last, documentation: pages.length, widths, pilot: true, scriptFree: true, errors}
}
