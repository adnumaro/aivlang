// Ask the painted pixel. For a device pixel of a frame, a press there activates
// the control whose fill that pixel shows, or nobody. This knows the colors and
// the order of the pieces, and nothing about the layout or its rule.
// Usage: observe.mjs DIR POINTS [SCENES] [ELF]
import assert from 'node:assert/strict'
import {execFileSync} from 'node:child_process'
import {pathToFileURL} from 'node:url'
import {resolve} from 'node:path'
import {chromium} from 'playwright-core'

const [dir,points,scenes = 6,elf] = process.argv.slice(2)
const url = file => pathToFileURL(resolve(dir,file)).href
const {facts} = await import(url('build/js/app.mjs'))
const pieces = n => [...facts(n)].map(([index,control,filled,rounded]) => ({index,control,filled,rounded}))
const problems = [], count = {}
// A wrong build only has to fail once.
const stop = () => process.env.AIV_FIRST === '1' && problems.length > 0
const tally = (name,n = 1) => { count[name] = (count[name] || 0)+n }
// Piece i is (20(i+1), (i+1)², b). The blend of two is not on that curve.
const PAGE = -1, BLEND = -2
const piece = color => {
  if (color === 0xffffff) return PAGE
  const i = (color>>16)/20, g = color>>8&255, b = color&255
  return Number.isInteger(i) && i > 0 && g === i*i && b < 3 ? i-1 : BLEND
}
// The blend of a round corner can hit the color of a third piece by chance. It
// is alone there, and a fill is not.
const fill = ({at},x,y) => {
  const own = at(x,y)
  let same = 0
  for (let j=-1; j<=1; j++) for (let i=-1; i<=1; i++) if (at(x+i,y+j) === own) same++
  return same > 1 ? piece(own) : BLEND
}
let state = 1
const random = n => { state = state*48271%2147483647; return state%n }

// A blend may have paint of the pressed control or its child, of panels and of
// the page in it. Of another control it may have only the smaller part.
const code = i => i === PAGE ? 0xffffff : ((i+1)*20<<16)+((i+1)*(i+1)<<8)
const mixes = (color,a,b) => {
  const part = c => [c>>16,c>>8&255,c&255], [x,y,z] = [color,a,b].map(part)
  const wide = [0,1,2].reduce((m,k) => Math.abs(y[k]-z[k]) > Math.abs(y[m]-z[m]) ? k : m), t = (x[wide]-z[wide])/(y[wide]-z[wide])
  return t > -.02 && t < 1.02 && x.every((v,k) => Math.abs(v-z[k]-t*(y[k]-z[k])) < 3)
}
const clean = (list,color,pressed) => {
  // Only pieces without a fill have black letters.
  const fills = [0,...[PAGE,...list.filter(p => p.index === pressed || p.filled && !p.control).map(p => p.index)].map(code)]
  return fills.some(a => fills.some(b => a !== b && mixes(color,a,b))) || list.some(p => p.control && p.index !== pressed && most(color,code(pressed),code(p.index)))
}
// A round corner blurs into the control under it, and an emulated scale like 1.5
// blurs every edge. The pressed control must be most of the paint in the pixel.
const most = (color,own,other) => {
  const paper = (color&255)/255, r = (color>>16)-255*paper, g = (color>>8&255)-255*paper
  const share = (r-(1-paper)*(other>>16))/((own>>16)-(other>>16))
  return share > (1-paper)/2 && Math.abs(g-share*(own>>8&255)-(1-paper-share)*(other>>8&255)) < 3
}

// What may a press on this pixel activate?
function judge(list,frame,x,y,pressed) {
  const color = frame.at(x,y), shown = piece(color) === PAGE ? PAGE : fill(frame,x,y)
  if (pressed === null) return ''
  const it = list[pressed], under = shown === PAGE || shown >= 0 && !list[shown].control && shown < pressed
  if (shown === pressed) return ''
  if (shown === BLEND) return clean(list,color,pressed) ? '' : 'another blend'
  // Only the paint of a radius is round. An empty control shows what is under it.
  if (under && (it.rounded || !it.filled)) return ''
  return shown === PAGE ? 'the page' : 'L'+'abcdefghijk'[shown]
}
// Pixels next to another color, and some of the rest.
function choose({at,w,h},total) {
  const edges = [], rest = []
  for (let y=2; y<h-3; y++) for (let x=2; x<w-3; x++) {
    const own = at(x,y)
    let edge = false
    for (let j=-2; j<=2 && !edge; j++) for (let i=-2; i<=2 && !edge; i++) edge = at(x+i,y+j) !== own
    if (edge) edges.push([x,y])
    else if (piece(at(x,y)) !== PAGE) rest.push([x,y])
  }
  const take = (list,n) => Array.from({length:Math.min(n,list.length)},() => list[random(list.length)])
  return [...take(edges,Math.round(total*.8)),...take(rest,Math.round(total*.2))]
}
// Deep inside one fill, a press must work unless something without a fill is there.
const deep = ({at,w,h},x,y,reach) => {
  const own = at(x,y)
  for (let j=-reach; j<=reach; j++) for (let i=-reach; i<=reach; i++) if (x+i < 0 || y+j < 0 || x+i >= w || y+j >= h || at(x+i,y+j) !== own) return false
  return true
}
function check(where,list,frame,[x,y],pressed) {
  const wrong = judge(list,frame,x,y,pressed)
  tally(where+(pressed === null ? ' nobody' : ' presses'))
  where += ' scene '+frame.scene
  // Where every piece has a fill, a visible control owns the point that shows
  // it, except in a round corner. No pixel beside it may activate another one.
  if (pressed !== null && !wrong && !list[pressed].rounded && list.every(p => p.filled)) for (let j=-1; j<=1; j++) for (let i=-1; i<=1; i++) {
    const other = fill(frame,x+i,y+j)
    if (other >= 0 && other !== pressed && list[other].control && !list[other].rounded) return problems.push(where+' pixel '+x+','+y+' activates L'+'abcdefghijk'[pressed]+' beside L'+'abcdefghijk'[other])
  }
  if (wrong) problems.push(where+' pixel '+x+','+y+' (#'+frame.at(x,y).toString(16).padStart(6,'0')+') shows '+wrong+' and activates L'+'abcdefghijk'[pressed])
}

// A scale above 0 is emulated, which rounds the paint to CSS pixels. A scale
// below 0 is given to a browser of its own, which rounds to device pixels. The
// third number is a margin, for a page that puts the canvas on a fraction.
const windows = [[320,1],[412,1],[500,1],[501,1],[413,1],[1281,1],[200,1],[241,1],[287,1],[319,1],[320,2],[501,2],[260,2],[320,3],[415,3],[233,3],[501,1.5],[375,1.25],[700,.5],[501,.8],[501,-1.5],[640,-1.25],[501,-2],[533,-3],[500,1,1.2],[412,1,.7],[501,-2,.7],[533,-3,4/3]]
const browser = await chromium.launch({executablePath:process.env.AIV_CHROMIUM})
try {
  const reader = await browser.newPage()
  const decode = async png => {
    const [w,h,data] = await reader.evaluate(async image => {
      const bitmap = await createImageBitmap(await (await fetch('data:image/png;base64,'+image)).blob())
      const canvas = new OffscreenCanvas(bitmap.width,bitmap.height).getContext('2d')
      canvas.drawImage(bitmap,0,0)
      const file = new FileReader()
      const read = new Promise(done => { file.onload = () => done(file.result.split(',')[1]) })
      file.readAsDataURL(new Blob([canvas.getImageData(0,0,bitmap.width,bitmap.height).data]))
      return [bitmap.width,bitmap.height,await read]
    },png.toString('base64'))
    const bytes = Buffer.from(data,'base64')
    return {w,h,at:(x,y) => bytes.readUIntBE(4*(y*w+x),3)}
  }
  const visit = async (width,given,margin = 0) => {
    const scale = Math.abs(given), height = 260+width%2, where = width+' at '+(given < 0 ? 'a real ' : '')+scale+(margin ? ' with a margin' : '')
    const own = given < 0 && await chromium.launch({executablePath:process.env.AIV_CHROMIUM,args:['--force-device-scale-factor='+scale,'--window-size='+width+','+height]})
    const context = await (own || browser).newContext(own ? {viewport:null,hasTouch:true} : {viewport:{width,height},deviceScaleFactor:scale,hasTouch:true})
    const page = await context.newPage(), errors = []
    assert.deepEqual(await page.evaluate(() => [innerWidth,Math.round(devicePixelRatio*1000)/1000]),[width,scale],where)
    page.on('pageerror',error => errors.push(error.message))
    await page.goto(url('index.html'))
    // Only the test hides the texts and the marks of a press. The fills stay.
    await page.addStyleTag({content:'main>span{color:transparent!important}button{-webkit-tap-highlight-color:transparent;transition:none!important;filter:none!important;outline:none!important}main{margin-left:'+margin+'px}'})
    const got = () => page.evaluate(() => getComputedStyle(document.querySelector('[data-token=got]')).backgroundColor.match(/\d+/g).reduce((n,c) => n*256+ +c,0))
    for (let scene=0; scene<scenes && !stop(); scene++) {
      const list = pieces(scene), box = await page.locator('main').boundingBox()
      const full = await decode(await page.screenshot())
      // Keep the pixels above the row that shows the last press.
      const last = Math.floor((box.y+200*box.width/Math.max(320,Math.min(412,width)))*scale)
      const frame = {...full,scene,h:Math.min(full.h,last)}, chosen = choose(frame,+points)
      const places = chosen.map(([x,y]) => [x,y].map(p => (p+[.02,.5,.98][random(3)])/scale))
      const found = await page.evaluate(places => {
        const token = document.querySelector('[data-token=got]')
        let last = token.style.cssText
        return places.map(([x,y]) => {
          const target = document.elementFromPoint(x,y)
          if (!target) return null
          target.dispatchEvent(new PointerEvent('pointerup',{clientX:x,clientY:y,isPrimary:true,bubbles:true}))
          target.dispatchEvent(new PointerEvent('click',{clientX:Math.floor(x),clientY:Math.floor(y),detail:1,bubbles:true}))
          const now = token.style.cssText, changed = now !== last
          last = now
          return changed ? getComputedStyle(token).backgroundColor.match(/\d+/g).reduce((n,c) => n*256+ +c,0) : null
        })
      },places)
      const solid = list.every(p => p.filled)
      for (const [i,color] of found.entries()) {
        const pressed = color === null ? null : piece(color)
        check(where,list,frame,chosen[i],pressed)
        const [x,y] = chosen[i], shown = piece(frame.at(x,y))
        if (solid && shown >= 0 && list[shown].control && !list[shown].rounded && deep(frame,x,y,3+2*Math.ceil(scale))) {
          tally('deep pixels')
          if (pressed !== shown) problems.push(where+' pixel '+x+','+y+' is deep inside a control and activates '+pressed)
        }
      }
      // The events above are made by hand. Real input must agree with them. On
      // the rim of a pixel the browser's own target can be the next one: nobody.
      for (let i=0; i<chosen.length; i+=Math.ceil(chosen.length/12)) for (const touch of [false,true]) {
        const [x,y] = places[i], old = await got()
        await (touch ? page.touchscreen.tap(x,y) : page.mouse.click(x,y))
        const now = await got(), pressed = now === old ? null : piece(now)
        check(touch ? 'finger' : 'mouse',list,frame,chosen[i],pressed)
        const middle = [x,y].every(p => Math.abs(p*scale%1-.5) < .1), hand = found[i] === null ? null : piece(found[i])
        if (pressed !== hand && (middle || pressed !== null)) problems.push(where+' '+(touch ? 'finger' : 'mouse')+' at '+x+','+y+' activates '+pressed+' and the event made by hand '+hand)
      }
      await page.mouse.move(0,0)
      await page.locator('button[data-token=next]').focus()
      await page.keyboard.press('Enter')
      await page.evaluate(() => document.activeElement.blur())
    }
    assert.deepEqual(errors,[])
    await context.close()
    if (own) await own.close()
  }
  const queue = [...windows]
  await Promise.all(Array.from({length:4},async () => { while (queue.length && !stop()) await visit(...queue.shift()) }))
  if (elf) {
    const W = 412, H = 915, size = W*H*4
    const run = taps => {
      const data = execFileSync('bash',['bench/ui/frame/run.sh',elf],{input:taps.map(([x,y]) => x+' '+y+'\n').join(''),maxBuffer:size*66})
      assert.equal(data.length,size*(taps.length+1),'incomplete ARM64 frames')
      return i => ({w:W,h:200,at:(x,y) => { const p = size*i+4*(y*W+x); return data.readUIntLE(p,3) }})
    }
    const start = run(Array.from({length:+scenes},() => [230,220]))
    for (let scene=0; scene<scenes; scene++) {
      const list = pieces(scene), frame = {...start(scene),scene}, chosen = choose(frame,64-scene)
      const after = run([...Array.from({length:scene},() => [230,220]),...chosen])
      for (const [i,point] of chosen.entries()) {
        const [old,now] = [scene+i,scene+i+1].map(n => after(n).at(50,220))
        check('ARM64',list,frame,point,old === now ? null : piece(now))
      }
    }
  }
  if (!problems.length) console.log('A press activated another control nowhere')
  console.log(Object.entries(count).map(([name,n]) => name+' '+n).join(', '))
  for (const text of problems.slice(0,+(process.env.SHOW || 8))) console.log(text)
  assert.equal(problems.length,0,problems.length+' wrong pixels')
} finally {
  await browser.close()
}
