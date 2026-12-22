// Drive the production pages. Expected actions and keyboard snapshots come from Aiv.
import assert from 'node:assert/strict'
import {resolve} from 'node:path'
import {pathToFileURL} from 'node:url'
import {chromium} from 'playwright-core'

const dir = process.argv[2]
const url = file => pathToFileURL(resolve(file)).href
const {keyboard} = await import(url(dir+'/build/js/app.mjs'))
const {samples} = await import(url(dir+'/build/js/points.mjs'))
const {Press} = await import(url(dir+'/build/js/design.mjs'))
const probes = [...samples()]
assert.equal(probes.length,5)
const browser = await chromium.launch({executablePath:process.env.AIV_CHROMIUM})
try {
  const page = await browser.newPage({viewport:{width:412,height:915}})
  const errors = []
  page.on('pageerror',error => errors.push(error.message))
  const resize = async width => {
    await page.setViewportSize({width,height:915})
    await page.evaluate(() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done))))
  }
  for (const profile of ['portable','index']) {
    await page.goto(url('target/ui/'+profile+'.html'))
    for (const [x,y,hit,night,edition] of probes) {
      await page.reload()
      await page.mouse.click(327,40)
      assert.equal(await page.locator('[aria-label="Espacio"]').getAttribute('aria-pressed'),'true')
      const target = await page.evaluate(([x,y]) =>
        document.elementFromPoint(x,y)?.closest('button')?.dataset.id ?? null,[x,y])
      assert.equal(target,hit instanceof Press ? JSON.stringify([hit.name,hit.key]) : null,
        profile+' target at '+x+','+y)
      const rounded = await page.locator('[data-token=mix]').evaluate(el => {
        const paint = getComputedStyle(el,'::before')
        return paint.content !== 'none' && parseFloat(paint.borderRadius) > 0 &&
          paint.backgroundColor !== 'rgba(0, 0, 0, 0)'
      })
      assert.ok(rounded,profile+' lost rounded paint')
      await page.mouse.click(x,y)
      const serial = await page.locator('[data-token=serial]').innerText()
      const space = await page.locator('[aria-label="Espacio"]').getAttribute('aria-pressed')
      assert.deepEqual([Number(serial.split('/').pop()),space],[edition,String(night)],profile+' at '+x+','+y)
    }
    for (const width of [320,360,390,412,899,900,1120,412]) {
      await resize(width)
      assert.ok(await page.locator('[data-token=brand]').evaluate(e =>
        e.textContent === 'Prisma' && e.clientWidth > 0 && e.scrollWidth <= e.clientWidth),
        profile+' clipped the brand at '+width)
    }
    console.log(profile+' passed Prisma point and brand checks')
  }

  const fixture = url(dir+'/index.html')
  const hidden = ['Empty','Thin','Outside','West','North','South']
  await page.goto(fixture)
  const snapshot = () => page.evaluate(() => [
    document.activeElement.getAttribute('aria-label') || '',
    document.querySelector('[data-token=status]').textContent
  ])
  const check = async step => {
    const [focus,value] = await snapshot()
    assert.ok(keyboard(step,focus,value),'Keyboard step '+step+' focus='+focus+' value='+value)
  }
  const checkScroll = async () => assert.deepEqual(
    await page.locator('main').evaluate(el => [el.scrollLeft,el.scrollTop]),[0,0])
  const flex = await page.locator('[aria-label="Flex"]').elementHandle()
  await page.keyboard.press('Tab')
  await check(0)
  await resize(320)
  await check(1)
  await page.keyboard.press('Enter')
  await check(1)
  for (const label of ['Flex',...hidden]) {
    const node = page.locator('[aria-label="'+label+'"]')
    assert.ok(await node.evaluate(el => el.disabled && el.inert),label+' enabled after resize')
    await node.evaluate(button => {
      button.focus()
      button.click()
      button.dispatchEvent(new MouseEvent('click',{bubbles:true}))
    })
    await check(1)
  }
  await page.keyboard.press('Tab')
  await page.keyboard.press('Enter')
  await check(2)
  await page.keyboard.press('Tab')
  await page.keyboard.press('Tab')
  await page.keyboard.press('Enter')
  await check(3)
  await checkScroll()
  await resize(412)
  // Edge must still own focus before any subsequent keyboard or focus command.
  await check(3)
  assert.ok(await flex.evaluate(el => el.isConnected))
  for (const step of [4,5,6]) {
    await page.keyboard.press('Tab')
    await page.keyboard.press('Enter')
    await check(step)
    await checkScroll()
  }
  const activateFlex = async () => {
    await flex.focus()
    await page.keyboard.press('Enter')
    await check(7)
  }
  // Record the current limit separately. Occlusion has no keyboard policy yet.
  for (const [token,count] of [['stack',4],['mask',3]]) {
    const layers = page.locator('[data-token="'+token+'"]')
    assert.equal(await layers.count(),count)
    const lower = await layers.first().boundingBox()
    const upper = layers.last()
    assert.deepEqual(await upper.boundingBox(),lower)
    assert.ok(await upper.evaluate(el => {
      const style = getComputedStyle(el)
      return style.backgroundColor.startsWith('rgb(') && style.opacity === '1' && style.visibility === 'visible'
    }))
    await page.keyboard.press('Tab')
    await page.keyboard.press('Enter')
    const [focus,value] = await snapshot()
    await activateFlex()
    await page.mouse.click(lower.x+lower.width/2,lower.y+lower.height/2)
    const [,clicked] = await snapshot()
    console.log(token+' observation: Tab focused '+focus+', Enter selected '+value+', click selected '+clicked)
  }
  await activateFlex()
  // The rounded front button overlaps Back. Its corner must not fall through.
  const front = await page.locator('[aria-label="Front"]').boundingBox()
  await page.mouse.click(front.x+1,front.y+1)
  await check(8)
  assert.deepEqual(errors,[])
  // Check generated HTML independently of hydration or a correcting resize.
  const initial = await browser.newPage({javaScriptEnabled:false})
  await initial.goto(fixture)
  for (const label of hidden) {
    const node = initial.locator('[aria-label="'+label+'"]')
    assert.ok(await node.evaluate(el => el.disabled && el.inert),label+' enabled in initial HTML')
  }
  console.log('Keyboard, clipped controls and retained identity passed in Chromium '+browser.version())
} finally {
  await browser.close()
}
