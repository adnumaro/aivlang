// Node and Playwright instrument the Kit's own host and browser. The pages ship no script.
const {chromium} = require('playwright')
const {spawn} = require('node:child_process')
const {createInterface} = require('node:readline')
const {once} = require('node:events')
const assert = require('node:assert/strict')
const modes = ['request', 'hover', 'local'], runs = 7

// The frame clock from tools/cli/tests/page_script/measure.rs, also for a native change.
function clock() {
  const now = () => performance.timeOrigin + performance.now()
  addEventListener('click', () => {
    sessionStorage.start = now()
    delete sessionStorage.elapsed
  }, true)
  const frame = () => requestAnimationFrame(() => {
    const channel = new MessageChannel()
    channel.port1.onmessage = () => {
      sessionStorage.elapsed = now() - (sessionStorage.start || performance.timeOrigin)
    }
    channel.port2.postMessage(0)
  })
  addEventListener('pageshow', frame)
  addEventListener('change', frame)
}

async function visit(browser, home, mode, latency) {
  const page = await browser.newPage()
  const cdp = await page.context().newCDPSession(page)
  await cdp.send('Network.enable')
  await cdp.send('Network.emulateNetworkConditions', {offline: false, latency, downloadThroughput: -1, uploadThroughput: -1})
  const traffic = [], requests = new Map(), failures = []
  let attempts = 0
  cdp.on('Network.requestWillBeSent', ({requestId, request, type}) => {
    attempts++
    requests.set(requestId, {path: new URL(request.url).pathname, type})
  })
  cdp.on('Network.loadingFailed', event => failures.push(event.errorText))
  // ExtraInfo includes the physical 304 and excludes memory hits and reuse of a prefetch.
  cdp.on('Network.responseReceivedExtraInfo', ({requestId, headersText, headers, statusCode}) => {
    const body = statusCode === 304 ? 0 : Number(headers['Content-Length'])
    traffic.push({requestId, statusCode, body, bytes: body + Buffer.byteLength(headersText)})
  })
  await page.addInitScript(clock)
  await page.goto(home + (mode === 'local' ? 'local/' : ''))
  const steps = []
  for (let i = 0; i <= 4; i++) {
    if (i) {
      const control = page.locator(mode === 'local' ? '#titles' : 'a')
      if (mode === 'hover') {
        await control.hover()
        await page.waitForTimeout(500)
      }
      assert.equal(traffic.length, Number(mode === 'hover'), 'Unexpected response count before click')
      await control.evaluate(node => node.click())
      await page.mouse.move(700, 500)
    }
    await page.waitForFunction(() => sessionStorage.elapsed)
    const {ms, visible} = await page.evaluate(() => ({
      ms: +sessionStorage.elapsed,
      visible: [...document.querySelectorAll('#results h2, #results p')].filter(el => el.checkVisibility()).map(el => el.innerText)
    }))
    await page.waitForTimeout(50)
    const responses = traffic.splice(0).map(({requestId, ...row}) => ({...requests.get(requestId), ...row}))
    assert.deepEqual(failures, [])
    if (i && mode === 'local') assert.equal(attempts, 0)
    steps.push({ms, visible, attempts, traffic: responses.sort((a, b) => a.path.localeCompare(b.path))})
    attempts = 0
  }
  await page.close()
  return steps
}

const median = values => +values.sort((a, b) => a - b)[values.length >> 1].toFixed(1)
async function measure(browser, home, latency) {
  const byMode = {request: [], hover: [], local: []}
  for (let run = 0; run < runs; run++) {
    for (let n = 0; n < modes.length; n++) {
      const mode = modes[(run + n) % modes.length]
      const steps = await visit(browser, home, mode, latency)
      const reference = byMode.request[0] || steps
      for (const [i, step] of steps.entries()) {
        assert.equal(step.visible.length, i % 2 ? 3 : 6)
        assert.deepEqual(step.visible, reference[i % 2].visible)
        assert.ok(step.traffic.every(r => [200, 304].includes(r.statusCode) && Number.isFinite(r.bytes)))
        assert.equal(step.traffic.length, i ? Number(mode !== 'local') : 3)
        if (i && mode !== 'local') {
          assert.equal(step.traffic[0].path, i % 2 ? '/titles/' : '/')
          assert.equal(step.traffic[0].type, mode === 'hover' ? 'Prefetch' : 'Document')
        }
      }
      byMode[mode].push(steps)
      console.log(JSON.stringify({latency, mode, run, steps}))
    }
  }
  for (const [mode, all] of Object.entries(byMode)) {
    const traffic = all[0].map(step => step.traffic)
    for (const steps of all) assert.deepEqual(steps.map(step => step.traffic), traffic)
    const bytes = traffic.map(list => list.reduce((sum, r) => sum + r.bytes, 0))
    const entry = median(all.map(steps => steps[0].ms)), first = median(all.map(steps => steps[1].ms))
    const later = median(all.flatMap(steps => steps.slice(2).map(step => step.ms)))
    console.error({latency, mode, entry, first, later, bytes})
  }
}

async function main() {
  const kit = spawn(process.argv[2] || 'bin/aivk', ['serve', __dirname], {stdio: ['ignore', 'pipe', 'inherit']})
  const lines = createInterface({input: kit.stdout})
  let browser
  try {
    const [home] = await Promise.race([once(lines, 'line'), once(kit, 'exit')])
    assert.match(home, /^http:\/\/127\.0\.0\.1:\d+\/$/)
    browser = await chromium.launch({executablePath: process.env.AIV_CHROMIUM})
    console.log(JSON.stringify({chromium: browser.version(), runs}))
    for (const latency of [0, 80]) await measure(browser, home, latency)
  } finally {
    kit.kill('SIGINT')
    await browser?.close()
  }
}
main().catch(error => { console.error(error); process.exitCode = 1 })
