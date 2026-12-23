// Replay the scenes of three reviews. Aiv states who owns each point.
import assert from 'node:assert/strict'
import {resolve} from 'node:path'
import {pathToFileURL} from 'node:url'
import {chromium} from 'playwright-core'

const url = file => pathToFileURL(resolve(process.argv[2],file)).href
const {probes} = await import(url('build/js/app.mjs'))
const browser = await chromium.launch({executablePath:process.env.AIV_CHROMIUM})
try {
  const page = await browser.newPage({viewport:{width:412,height:914}})
  const errors = []
  page.on('pageerror',error => errors.push(error.message))
  await page.goto(url('index.html'))
  const canvas = await page.locator('main').boundingBox(), taps = [...probes()]
  let scene = 0
  for (const [i,[x,y,expected]] of taps.entries()) {
    await page.mouse.click(canvas.x+x,canvas.y+y)
    const value = await page.locator('[data-token=status]').textContent()
    assert.equal(value,expected,'Tap '+(i+1)+' at '+x+','+y+' after '+scene+' scenes')
    if (x === 70) scene++
  }
  assert.deepEqual(errors,[])
  console.log(taps.length+' taps in '+scene+' scenes of the reviews passed in Chromium '+browser.version())
} finally {
  await browser.close()
}
