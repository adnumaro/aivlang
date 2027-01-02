// Run with playwright-cli run-code --filename=pages/browser-check.js on the local site.
async page => {
  const home = await page.evaluate(() => new URL('/aivlang/', location.href).href)
  const verify = (ok, message, tab = page) => { if (!ok) throw Error(message + ' at ' + tab.url()) }
  verify(/^http:\/\/127\.0\.0\.1:\d+\/aivlang\/$/.test(home), 'Open the local Pages preview first')
  const errors = []
  page.setDefaultTimeout(7500)
  page.on('pageerror', error => errors.push(error.message))
  const widths = [320, 390, 400, 401, 460, 461, 565, 566, 760, 761, 768, 800, 801, 909, 1280]
  const resize = width => page.setViewportSize({width, height: 844})
  // The first link is the name of the language, which leads home too.
  const nav = page.locator('nav.aiv-site-nav')
  const destinations = ['index.html', 'index.html', 'docs/introduction.html', 'research.html']
  const repository = 'https://github.com/aiv-lang/aiv'
  const [HOME, DOCS, RESEARCH] = [1, 2, 3]
  const visit = async index => {
    await nav.locator('a').nth(index).click()
    await page.waitForURL(home + destinations[index])
  }
  async function checkHeader(active, pilot = false) {
    const expected = destinations.map(path => home + path)
    const actual = await nav.locator('a').evaluateAll(links => links.map(a => a.href))
    verify([...expected, repository].every((url, i) => url === actual[i]), 'Check the links of the header')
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
      const size = await nav.locator('a').nth(HOME).evaluate(a => parseFloat(getComputedStyle(a).fontSize))
      verify(size < 17, 'The menu is larger than on the other pages at ' + width)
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

  // The footer stays light even when the visitor prefers a dark theme.
  const wordmark = page.locator('footer .brand img')
  await page.emulateMedia({colorScheme: 'light', reducedMotion: 'reduce'})
  await page.goto(home)
  verify(await wordmark.evaluate(img => img.naturalWidth > 0 && img.src.endsWith('/aiv-wordmark.svg')),
    'Missing footer wordmark')
  const light = await wordmark.screenshot()
  await page.emulateMedia({colorScheme: 'dark', reducedMotion: 'reduce'})
  await page.reload()
  verify(light.equals(await wordmark.screenshot()), 'Footer wordmark changed on a light background in dark mode')
  await page.emulateMedia({colorScheme: null, reducedMotion: 'reduce'})

  // Scrub the same timeline as a visitor, without a test clock or real-time waits.
  const seek = page.locator('#seek')
  const toggle = page.locator('#toggle')
  const corrected = async tab => (await tab.locator('#lineA').textContent()).trim() === 'main!Print = greeting("Ada")' &&
    (await tab.locator('#lineB').textContent()).trim() === 'greeting!Print name = print(f"Hello, $name!")' &&
    (await tab.locator('#logB').innerText()).includes('Hello, Ada!')
  verify(await toggle.getAttribute('aria-label') === 'Play' && await seek.inputValue() === '16500' &&
    await corrected(page), 'Reduced motion must start at the successful result')
  await page.emulateMedia({reducedMotion: 'no-preference'})
  await page.reload()
  await checkHeader(HOME)
  verify(await nav.locator('#aiv-integrated-chevron').getAttribute('d') === chevron &&
    await page.locator('#scene #aiv-sloth-chevron').getAttribute('d') === chevron,
    'Different greater-than signs in the logo and home illustration')
  const links = async selector => page.locator(selector).evaluateAll(nodes => nodes.map(a => a.getAttribute('href')).join(' '))
  verify(await links('.topics a') === ['functions', 'effects', 'modules-and-permissions', 'pattern-matching', 'access-and-roles', 'contracts']
    .map(name => 'docs/' + name + '.html').join(' '), 'Check the six language guide links')
  verify(await links('#research .reports a') === 'design-research/index.html security-research/index.html ui-research/index.html',
    'Check the three featured reports')
  for (const selector of ['#research a[href="research.html"]', 'footer a[href="docs/trust-and-known-limits.html"]', 'footer a[href="#top"]', 'footer a[href="' + repository + '"]']) {
    verify(await page.locator(selector).isVisible(), 'Missing home link ' + selector)
  }

  await toggle.click()
  verify(await toggle.getAttribute('aria-label') === 'Play', 'Pause did not stop the example')
  const jump = ms => seek.evaluate((slider, time) => {
    slider.value = time
    slider.dispatchEvent(new Event('input'))
  }, ms)
  // The lower edge extends outside the SVG viewport. Check the paint on the
  // terminal itself, since the perch has the same bounds even when clipped.
  async function checkOutline(width) {
    const png = await page.locator('.terminal').screenshot({scale: 'css'})
    verify(await page.evaluate(async bytes => {
      const image = await createImageBitmap(new Blob([new Uint8Array(bytes)], {type: 'image/png'}))
      const context = document.createElement('canvas').getContext('2d')
      context.canvas.width = image.width
      context.drawImage(image, 0, 0)
      // Sample the flat part of the chevron above the prompt, between its corners.
      for (let y = 5; y < 20; y++) {
        const row = context.getImageData(image.width * .48, y, image.width * .07, 1)
        if (row.data.every(channel => channel > 200)) return true
      }
      return false
    }, [...png]), 'Missing white chevron edge over the terminal at ' + width)
  }
  await jump(8120)
  verify((await page.locator('#lineA').textContent()).includes('greting("Ada")') &&
    (await page.locator('#logA').innerText()).includes('T001 · greting does not exist.') &&
    (await page.locator('#logB').innerText()).includes('greting → greeting'), 'Missing typo, diagnostic or Kit suggestion')
  // A laptop shows the way to the documentation and the answer of the Kit without scrolling.
  await page.setViewportSize({width: 1280, height: 720})
  await page.evaluate(() => { document.activeElement?.blur(); scrollTo(0, 0) })
  for (const selector of ['.actions a[href="docs/introduction.html"]', '#logB']) {
    const box = await page.locator(selector).boundingBox()
    verify(box && box.y >= 0 && box.y + box.height <= 720, 'Outside the first screen at 1280x720: ' + selector)
  }
  // Space scrolls, as on every page. The buttons of the example have their own keys.
  await page.keyboard.press('Space')
  await page.waitForFunction(() => scrollY > 0).catch(() => verify(false, 'Space does not scroll the page'))
  verify(await toggle.getAttribute('aria-label') === 'Play', 'Space started the example')
  await page.evaluate(() => scrollTo(0, 0))
  for (const width of widths) {
    await resize(width)
    verify(await page.locator('.hero .demo').evaluate(demo => {
      const boxes = ['#scene', '.terminal'].map(selector => demo.querySelector(selector).getBoundingClientRect())
      return boxes.every(box => box.width > 0 && box.height > 0 && box.left >= -0.5 && box.right <= innerWidth + 0.5 &&
        [...document.querySelectorAll('.hero h1, .hero .copy p, .hero .actions a')].every(node => {
          const text = document.createRange()
          text.selectNodeContents(node)
          return [...text.getClientRects()].every(r => r.right <= box.left || r.top >= box.bottom || r.bottom <= box.top)
        })) && [...demo.querySelectorAll('.terminal, #lineA, #lineB, #logA, #logB')].every(el => el.scrollWidth <= el.clientWidth + 1)
    }), 'Home illustration overlaps the text or clips the example at ' + width)
    if ([390, 909, 1280].includes(width)) await checkOutline(width)
    verify(await page.locator('.topics a').evaluateAll(links => {
      const icons = links.map(link => link.querySelector('svg'))
      const size = icons[0].getBoundingClientRect().width
      return icons.length === 6 && size > 0 && icons.every((icon, i) => {
        const box = icon.getBoundingClientRect()
        return box.width === size && box.height === size &&
          getComputedStyle(icon).strokeWidth === getComputedStyle(icons[0]).strokeWidth &&
          links[i].querySelector('h3 span')?.textContent.trim() === '→'
      })
    }), 'Topic icons or link arrows differ between the two rows at ' + width)
    verify(await page.locator('.topics p').evaluateAll(nodes => nodes.length === 6 && nodes.every(p => {
      const expected = [...p.childNodes].map(node => node.textContent.trim()).filter(Boolean).join(' ')
      return p.innerText.replace(/\s+/g, ' ') === expected
    })), 'A line break joined words in a topic at ' + width)
    verify(await marks(), 'A quoted line wraps at ' + width)
  }
  await jump(10100)
  verify((await page.locator('#logA').innerText()).includes('Apply the fix.'), 'The agent must accept the suggested edit')
  await jump(11300)
  verify((await page.locator('#logB').innerText()).includes('Fix applied.'), 'Missing repair confirmation')
  const inserted = page.locator('#lineA #resize-e')
  verify(await inserted.evaluate(e => {
    const letter = document.createRange()
    letter.selectNodeContents(e)
    return Math.abs(e.getBoundingClientRect().width - letter.getBoundingClientRect().width) < .5
  }), 'The inserted letter leaves a gap in greeting')
  const normalInk = await page.locator('#lineB .fn').first().evaluate(name => getComputedStyle(name).color)
  await jump(12410)
  verify(await inserted.evaluate(e => getComputedStyle(e).color) !== normalInk, 'Missing repair highlight')
  await jump(12420)
  verify(await inserted.evaluate((e, ink) => getComputedStyle(e).color === ink &&
    getComputedStyle(e.parentElement).color === ink, normalInk), 'Inserted e stayed highlighted after greeting')
  await jump(14000)
  verify(await corrected(page), 'The corrected example must greet Ada')

  // Count complete blinks separately from the nod. Normalize motion to the size of the nose.
  verify(await seek.evaluate(slider => {
    const nose = document.getElementById('aiv-sloth-nose')
    const lids = document.getElementById('sloth-closed')
    function scrub(ms) {
      slider.value = ms
      slider.dispatchEvent(new Event('input'))
    }
    const sample = ms => {
      scrub(ms)
      return nose.getBoundingClientRect()
    }
    const blinks = []
    let closed = false
    for (let ms = 0; ms < 16500; ms += 40) {
      scrub(ms)
      const now = Number(lids.getAttribute('opacity')) > .97
      if (now && !closed) blinks.push(ms)
      if (now && ms >= 12700 && ms <= 14200) return false
      closed = now
    }
    const nod = sample(13320)
    return blinks.length === 4 && nod.top > Math.max(sample(12900).top, sample(13900).top) + nod.width / 4 &&
      blinks.every((ms, i) => {
        const gap = (blinks[i + 1] ?? 16500 + blinks[0]) - ms
        const atBlink = sample(ms)
        return gap > 3000 && gap < 4700 && [sample(ms - 160), sample(ms + 200)]
          .every(r => Math.abs(r.top - atBlink.top) < atBlink.width / 10)
      })
  }), 'Expected four independent blinks and an open-eyed nod on success')
  await page.locator('#restart').click()
  verify(await toggle.getAttribute('aria-label') === 'Pause' && Number(await seek.inputValue()) < 3000,
    'Replay did not start the example again')
  await page.emulateMedia({reducedMotion: 'reduce'})
  await page.locator('#toggle[aria-label="Play"]').waitFor()
  verify(await corrected(page), 'Changing to reduced motion did not reveal the result')
  await page.emulateMedia({reducedMotion: null})
  await resize(390)
  const latest = (await page.locator('.hero a.release-id').textContent()).trim()
  verify(!await page.locator('.study, .version').count(), 'Version notes leaked onto home')
  await page.locator('.hero a.release-id[href="docs/changelog.html"]').click()
  await landed('main h1')
  verify((await page.locator('main h2').first().textContent()).startsWith(latest), 'Home and changelog disagree about the latest version')
  verify(!await page.locator('main a[href*="/docs/research/README.md"], main a[href*="/docs/research/tour.md"]').count(),
    'Changelog links to a retired guide')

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
  const retired = ['Aiv.html', 'Aiv.sha256', 'Aiv-tour.html', 'Aiv-tour.sha256']
  for (const name of retired) {
    verify(!files.includes('  ' + name + '\n'), 'Retired file in manifest: ' + name)
    verify((await page.request.get(home + name)).status() === 404, 'Retired file still served: ' + name)
  }
  verify(!await page.locator('footer a[href^="Aiv"]').count(), 'Retired download in footer')
  await page.locator('footer a[href="version-notes.html"]').click()
  await page.waitForURL(home + 'version-notes.html')
  const evidence = await page.getByRole('link', {name:'View evidence', includeHidden:true}).evaluateAll(links => links.map(a => a.href))
  verify(evidence.length > 0 && evidence.length === await page.locator('.study').count() &&
    evidence.every(url => url.startsWith('https://github.com/aiv-lang/aiv/blob/v')), 'Each note needs a tagged source')

  await visit(RESEARCH)
  await checkHeader(RESEARCH)
  for (const id of ['design-research', 'security-research', 'ui-research', 'branching-stories']) verify(await page.locator('#' + id).isVisible(), 'The research page lacks ' + id)
  verify(!await page.locator('.study, .version').count(), 'The research page lists something else')
  await visit(HOME)
  await page.locator('footer a[href="#top"]').click()
  await landed('#headline')
  await page.locator('footer a[href="version-notes.html"]').click()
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
  const evidenceLink = await study.getByRole('link', {name:'View evidence'}).getAttribute('href')
  verify(evidenceLink.endsWith('/docs/research/advice.md#keep-a-quorum-change-in-scope'), 'Wrong evidence for the revision note')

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
    await plain.goto(home)
    verify(await corrected(plain) && !await plain.locator('#toggle:visible, #restart:visible, #seek:visible').count(),
      'Expected a static example without inert controls when JavaScript is off', plain)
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
