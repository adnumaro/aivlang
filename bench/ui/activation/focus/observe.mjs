// Count the pixels of the focus ring that a person sees when a control shows
// only a sliver. This records what Chromium draws. It accepts or rejects nothing.
import assert from 'node:assert/strict'
import {resolve} from 'node:path'
import {pathToFileURL} from 'node:url'
import {chromium} from 'playwright-core'

const browser = await chromium.launch({executablePath:process.env.AIV_CHROMIUM})
try {
  // The ring fades in unless the page prefers reduced motion.
  const page = await browser.newPage({viewport:{width:412,height:914},reducedMotion:'reduce'})
  await page.goto(pathToFileURL(resolve(process.argv[2])).href)
  const reader = await browser.newPage()
  for (const label of ['Free','Same','Deep','Gap']) {
    await page.keyboard.press('Tab')
    assert.equal(await page.evaluate(() => document.activeElement.getAttribute('aria-label')),label)
    const box = await page.locator('[aria-label="'+label+'"]').boundingBox()
    const image = (await page.screenshot()).toString('base64')
    const [inside,outside] = await reader.evaluate(async ([image,{x,y,width,height}]) => {
      const bitmap = await createImageBitmap(await (await fetch('data:image/png;base64,'+image)).blob())
      const canvas = new OffscreenCanvas(bitmap.width,bitmap.height).getContext('2d')
      canvas.drawImage(bitmap,0,0)
      const {data} = canvas.getImageData(0,0,bitmap.width,bitmap.height)
      const count = [0,0]
      for (let i=0;i<data.length;i+=4) {
        // #4473ee in base.css
        if (data[i] !== 68 || data[i+1] !== 115 || data[i+2] !== 238) continue
        const px = i/4%bitmap.width, py = Math.floor(i/4/bitmap.width)
        count[px>=x && px<x+width && py>=y && py<y+height ? 0 : 1]++
      }
      return count
    },[image,box])
    console.log(label+': '+outside+' ring pixels around the control, '+inside+' inside it')
  }
  console.log('Observed in Chromium '+browser.version())
} finally {
  await browser.close()
}
