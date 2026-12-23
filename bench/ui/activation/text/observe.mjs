// The shared layout says which texts have room. Count the ink of each text in
// Chromium and in the ARM64 frames. Usage: observe.mjs DIR STREAM PAGES
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {resolve} from 'node:path'
import {pathToFileURL} from 'node:url'
import {chromium} from 'playwright-core'

const [dir,stream,pages] = process.argv.slice(2)
const url = file => pathToFileURL(resolve(dir,file)).href
const [app,design] = await Promise.all(['app','design'].map(name => import(url('build/js/'+name+'.mjs'))))
const frames = readFileSync(stream), size = 412*915*4
assert.equal(frames.length,size*pages)
const browser = await chromium.launch({executablePath:process.env.AIV_CHROMIUM})
try {
  const page = await browser.newPage({viewport:{width:412,height:915},reducedMotion:'reduce'})
  await page.goto(url('index.html'))
  const reader = await browser.newPage()
  let model = app.start(0), shown = 0, dropped = 0
  for (let n=0; n<pages; n++) {
    const texts = [...app.draw(model,412,915)].filter(item => item.kind instanceof design.Caption)
    const image = (await page.screenshot()).toString('base64')
    const web = await reader.evaluate(async ([image,rects]) => {
      const bitmap = await createImageBitmap(await (await fetch('data:image/png;base64,'+image)).blob())
      const canvas = new OffscreenCanvas(412,915).getContext('2d')
      canvas.drawImage(bitmap,0,0)
      return rects.map(([x,y,w,h]) => canvas.getImageData(x,y,w,h).data.some((value,i) => i%4 === 0 && value < 250))
    },[image,texts.map(({rect:{x,y,w,h}}) => [x,y,w,h])])
    for (const [i,{kind,rect,rule}] of texts.entries()) {
      let native = false
      for (let y=rect.y; y<rect.y+rect.h; y++) for (let x=rect.x; x<rect.x+rect.w; x++) {
        if (frames[n*size+4*(y*412+x)] < 250) native = true
      }
      const room = kind.text !== ''
      const what = 'size '+rule.size+' pad '+rule.pad+' in '+rect.w+' × '+rect.h
      assert.equal(web[i],room,'Chromium, '+what)
      assert.equal(native,room,'ARM64, '+what)
      if (room) shown++; else dropped++
    }
    model = app.receive(model,'pick',1,'')
    await page.mouse.click(200,880)
    await page.mouse.move(5,914)
    await page.evaluate(() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done))))
  }
  console.log(shown+' texts with room show ink on both surfaces and '+dropped+' without room show none')
} finally {
  await browser.close()
}
