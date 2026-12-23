// U8a. Is there a device pixel that activates one lone control?
// If not, does the library list the control? Prints closed or a reason.
// Usage: thin.mjs DIR KEY WIDTH SCALE [zoom]. With zoom the scale is given to
// the browser, as its own zoom does. Without it the scale is emulated.
import {createRequire} from 'node:module'
import {pathToFileURL} from 'node:url'
import {resolve} from 'node:path'

const [dir,key,width,scale,zoom] = process.argv.slice(2)
const url = file => pathToFileURL(resolve(dir,file)).href
const driver = createRequire(resolve('bench/ui/activation/observe.mjs')).resolve('playwright-core')
const {chromium} = (await import(pathToFileURL(driver).href)).default
const {told} = await import(url('build/js/app.mjs'))
const listed = [...told(Math.max(320,Math.min(412,+width)),240)].some(fault => fault.key === +key)
const browser = await chromium.launch({executablePath:process.env.AIV_CHROMIUM,args:zoom ? ['--force-device-scale-factor='+scale,'--window-size='+width+',350'] : []})
try {
  const page = await browser.newPage(zoom ? {viewport:null} : {viewport:{width:+width,height:350},deviceScaleFactor:+scale})
  await page.goto(url('index.html'))
  const answers = await page.evaluate(key => {
    const button = [...document.querySelectorAll('button')].find(b => JSON.parse(b.dataset.id)[1] === +key), box = button.getBoundingClientRect(), ratio = devicePixelRatio
    const state = () => document.querySelector('[data-token=got]').style.cssText
    for (let y=Math.floor(box.top*ratio)-1; y<=box.bottom*ratio+1; y++) for (let x=Math.floor(box.left*ratio)-1; x<=box.right*ratio+1; x++) {
      const place = {clientX:(x+.5)/ratio,clientY:(y+.5)/ratio,bubbles:true}, before = state()
      const target = document.elementFromPoint(place.clientX,place.clientY)
      target?.dispatchEvent(new PointerEvent('pointerup',{...place,isPrimary:true}))
      target?.dispatchEvent(new PointerEvent('click',{...place,detail:1}))
      if (state() !== before) return true
    }
    return false
  },key)
  console.log(answers || listed ? 'closed' : 'no pixel activates it and faults is silent')
} finally {
  await browser.close()
}
