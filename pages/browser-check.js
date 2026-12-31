// Run with playwright-cli run-code --filename=pages/browser-check.js on the local site.
async page => {
  const home = await page.evaluate(() => new URL('/aivlang/', location.href).href)
  const verify = (ok, message, tab = page) => { if (!ok) throw Error(message + ' at ' + tab.url()) }
  verify(/^http:\/\/127\.0\.0\.1:\d+\/aivlang\/$/.test(home), 'Open the local Pages preview first')
  const errors = []
  page.setDefaultTimeout(7500)
  page.on('pageerror', error => errors.push(error.message))
  const widths = [320, 390, 400, 401, 460, 461, 565, 566, 760, 761, 768, 800, 801, 1280]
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
    verify(await page.locator('head link[rel="icon"]').evaluate(link => link.href) === home + 'aiv-droid.svg',
      'Wrong tab icon')
    const logo = nav.getByRole('link', {name: 'Aiv home'}).locator('svg')
    verify(await logo.locator('#aiv-integrated-sloth').count() === 1, 'Missing sloth in the header')
    verify(await logo.evaluate(svg => {
      const droid = svg.querySelector('#aiv-integrated-droid')?.getBoundingClientRect()
      const stem = svg.querySelector('#aiv-integrated-i')?.getBoundingClientRect()
      return droid && stem && droid.bottom < stem.top &&
        Math.abs(droid.left + droid.width / 2 - stem.left - stem.width / 2) < stem.width / 8
    }), 'The droid must sit above the i')
    const current = nav.locator('a[aria-current]')
    verify(await current.count() === Number(!!active), 'Wrong number of highlighted entries')
    if (active) verify(await current.getAttribute('aria-current') === (pilot ? 'location' : 'page') &&
      await current.evaluate(a => a.href) === expected[active], 'Wrong navigation highlight')
    for (const width of widths) {
      await resize(width)
      const bounds = await logo.boundingBox()
      verify(bounds && bounds.width >= 70 && bounds.height <= 56, 'Check logo size at ' + width)
      const ok = await nav.evaluate(bar => document.documentElement.scrollWidth <= innerWidth &&
        bar.scrollWidth <= bar.clientWidth && [...bar.querySelectorAll('a')].every(a => {
          if (a.classList.contains('aiv-site-github') && innerWidth <= 400) return true
          const r = a.getBoundingClientRect()
          return r.width > 0 && r.left >= 0 && r.right <= innerWidth && a.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2))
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
  const marks = (tab = page) => tab.evaluate(() => [...document.querySelectorAll('.result code')].every(code => {
    const quotes = [...code.querySelectorAll('.quote')]
    return quotes.length === (code.textContent.match(/\n *\| *\^/g) ?? []).length && quotes.every(quote => {
      const lines = document.createRange()
      lines.selectNodeContents(quote)
      return new Set([...lines.getClientRects()].map(r => Math.round(r.top))).size === 2
    })
  }))

  // The tab icon faces the viewer. Keep the sloth avatar available at its original URL.
  await page.emulateMedia({reducedMotion: 'no-preference'})
  await page.goto(home + 'aiv-droid.svg')
  verify(await page.evaluate(() => {
    const box = document.documentElement.viewBox.baseVal
    const eyes = document.getElementById('aiv-droid-sensors').getBBox()
    const head = document.getElementById('aiv-droid-housing').getBBox()
    return box.width === box.height && !document.getAnimations().length &&
      Math.abs(eyes.x + eyes.width / 2 - head.x - head.width / 2) < 1
  }), 'Expected a square droid icon with centered eyes')
  await page.goto(home + 'aiv-sloth.svg')
  verify(await page.evaluate(() => {
    const box = document.documentElement.viewBox.baseVal
    const face = document.getElementById('aiv-sloth-face-patch')
    return box.width === box.height && face.getBBox().width > box.width * .65 && !document.getAnimations().length
  }), 'Expected a square close-up of the sloth')

  await page.goto(home + 'aiv-hero.svg')
  const chevron = await page.locator('#aiv-sloth-chevron').getAttribute('d')
  verify(await page.locator('#notebook').count() === 1 &&
    !await page.locator('#aiv-integrated-wordmark, #aiv-sloth-smile').count(), 'Check the laptop scene')
  verify(await page.evaluate(() => {
    const loop = document.getElementById('head').getAnimations()[0]
    const call = document.getElementById('call').getAnimations()[0]
    if (!loop || !call || loop.effect.getTiming().iterations !== Infinity) return false
    const hand = document.getElementById('left-key')
    const cable = document.getElementById('cable').getPointAtLength(0)
    const start = cable.matrixTransform(document.documentElement.getScreenCTM())
    const body = document.getElementById('housing')
    const animations = document.getAnimations()
    const sample = fraction => {
      for (const animation of animations) {
        animation.pause()
        animation.currentTime = fraction * loop.effect.getTiming().duration
      }
      return {
        attached: body.isPointInFill(start.matrixTransform(body.getScreenCTM().inverse())),
        typing: hand.getBoundingClientRect().bottom,
        opacity: Number(getComputedStyle(call.effect.target).opacity),
        top: loop.effect.target.getBoundingClientRect().top
      }
    }
    const [rest, key, alert, raised, nod, end] = [0, .03, .28, .45, .57, 1].map(sample)
    return [rest, key, alert, raised, nod, end].every(frame => frame.attached) &&
      key.typing > rest.typing && alert.opacity > 0 && raised.top < alert.top && nod.top > raised.top && end.top === rest.top
  }), 'Check the agent connection, typing, alert and sloth response')
  await page.emulateMedia({reducedMotion: 'reduce'})
  verify(await page.evaluate(() => !document.getAnimations().length), 'Home animation ignores reduced motion')
  await page.emulateMedia({reducedMotion: null})

  await page.goto(home)
  await checkHeader(HOME)
  verify(await nav.locator('#aiv-integrated-chevron').getAttribute('d') === chevron,
    'Different greater-than signs in the logo and home illustration')
  const illustration = page.locator('.hero img.figure')
  verify(await illustration.evaluate(img => img.naturalWidth > 0 && img.src.endsWith('/aiv-hero.svg')),
    'Missing home illustration')
  verify(await page.locator('footer .brand img').evaluate(img => img.naturalWidth > 0 && img.src.endsWith('/aiv-wordmark.svg')),
    'Missing footer wordmark')
  for (const width of widths) {
    await resize(width)
    verify(await illustration.evaluate(img => {
      const art = img.getBoundingClientRect()
      return art.width > 0 && art.left >= 0 && art.right <= innerWidth &&
        [...document.querySelectorAll('.hero h1, .hero p, .hero .buttons a')].every(node => {
          const text = document.createRange()
          text.selectNodeContents(node)
          return [...text.getClientRects()].every(r => r.right <= art.left || r.top >= art.bottom || r.bottom <= art.top)
        })
    }), 'Home illustration overlaps the text at ' + width)
    verify(await marks(), 'A quoted line wraps at ' + width)
  }
  await resize(390)
  const latest = await page.locator('.latest .release-id h3').textContent()
  verify(!await page.locator('.study, .version').count(), 'Version notes leaked onto home')
  verify((await page.locator('.example .result.refused').textContent()).includes('E201'), 'Missing refused program on home')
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
  // The package manifest is independent of the menu. A missing link must not shrink the check.
  const files = await page.evaluate(async url => (await fetch(url)).text(), home + 'SHA256SUMS')
  const expectedPages = files.split('\n').map(line => line.slice(66)).filter(path => /^docs\/[^/]+\.html$/.test(path))
  verify(pages.length && pages.length === expectedPages.length && expectedPages.every(path => pages.includes(home + path)),
    'Documentation menu differs from the package')
  const pending = pages.values()
  async function checkPages() {
    const tab = await page.context().newPage()
    tab.on('pageerror', error => errors.push(tab.url() + ': ' + error.message))
    try {
      for (const url of pending) {
        const response = await tab.goto(url)
        verify(response?.ok() && tab.url() === url && await tab.locator('main h1').count() === 1,
          'Missing documentation page', tab)
        for (const width of [320, 390, 801]) {
          await tab.setViewportSize({width, height: 844})
          verify(await tab.evaluate(() => document.documentElement.scrollWidth <= innerWidth), 'Overflow at ' + width, tab)
          verify(await marks(tab), 'A quoted line wraps at ' + width, tab)
        }
      }
    } finally {
      await tab.close()
    }
  }
  const checks = await Promise.allSettled([checkPages(), checkPages()])
  for (const result of checks) if (result.status === 'rejected') throw result.reason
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
  await page.locator('footer a[href="version-notes.html"]').click()
  await page.waitForURL(home + 'version-notes.html')
  // The tour is now reached through version notes. Its original bookmarks must still work.
  verify(await page.locator('a[href^="Aiv-tour.html#"]').count() > 0, 'Missing language tour links')
  await page.goto(home + 'Aiv-tour.html#tour-hello')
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
  for (const id of ['design-research', 'security-research', 'ui-research', 'branching-stories']) verify(await page.locator('#' + id).isVisible(), 'The research page lacks ' + id)
  verify(!await page.locator('.study, .version').count(), 'The research page lists something else')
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
