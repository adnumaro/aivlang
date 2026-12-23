// Random views, made in Aiv. The oracle says who owns each point from boxes,
// fills and order. layout.hit, the pointer, the tab order and the list of
// faults must agree with it. Then the frames of each surface are asked:
// - One control is red and the rest is gray. If it owns a point, red shows.
// - Each piece has a flat fill. A press reaches no other control than the one
//   whose fill is on top at that point.
// Usage: observe.mjs DIR FRAMES [ARM64_RED ARM64_FLAT]
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {pathToFileURL,fileURLToPath} from 'node:url'
import {resolve} from 'node:path'
import {chromium} from 'playwright-core'
import oracle from '../oracle.mjs'

const [dir,frames,...streams] = process.argv.slice(2)
const load = file => import(pathToFileURL(resolve(dir,file)).href)
const [app,layout,design,ui,{project,html}] = await Promise.all(
  ['build/js/app.mjs','build/js/layout.mjs','build/js/design.mjs','build/js/ui.mjs','host/project.mjs'].map(load))
const W = 120, H = 90, STEP = 5, WIDE = 1000, PAGE = 80, first = app.base(), total = frames*8
const RED = 0, FLAT = 1
const press = (items,x,y) => layout.owner(items,new design.Rect(x,y,1,1))
const owners = oracle(design,ui), problems = [], count = {}
const tally = (name,n = 1) => { count[name] = (count[name] || 0)+n }
const complain = text => { problems.push(text) }
const tiles = Array.from({length:total},(_,i) => first+i).filter(n => {
  const good = app.tile(n,RED).toArray().length > 0
  tally(good ? 'views' : 'refused')
  return good
})
const facts = new Map(tiles.map(n => {
  const rule = owners(app.tree(n),app.sheet(n,RED),W,H), raw = app.tile(n,RED), items = layout.thin(raw,1), owns = new Map()
  for (let y=0; y<H; y++) for (let x=0; x<W; x++) {
    const owner = rule.at(x,y), hit = press(items,x,y), key = hit instanceof design.Press ? hit.key : -1
    if (owner) owns.set(owner.key,(owns.get(owner.key) || 0)+1)
    // The surface asks hit, which thins the items at every press.
    if (x%7 === 0 && y%7 === 0) assert.deepEqual(layout.hit(raw,x,y),hit)
    if (key !== (owner ? owner.key : -1)) complain('view '+n+' at '+x+','+y+': the layout says '+key+' and the rule '+(owner ? owner.key : -1))
  }
  const wrong = rule.controls.filter(c => rule.reason(c)).map(c => c.key+' '+rule.reason(c)).sort()
  const told = app.blame(n).toArray().filter(fault => fault instanceof design.Retired).map(fault => fault.key+' '+fault.reason).sort()
  if (wrong.join() !== told.join()) complain('view '+n+': the layout retires '+told+' and the rule '+wrong)
  const pairs = new Set(app.blame(n).toArray().filter(fault => fault instanceof design.Shares).map(fault => fault.key+' '+fault.other_key))
  const shared = rule.pairs()
  if ([...pairs].sort().join() !== [...shared].sort().join()) complain('view '+n+': the layout pairs '+[...pairs]+' and the rule '+[...shared])
  tally('controls',rule.controls.length)
  tally('retired',wrong.length)
  tally('pairs that share points',shared.size)
  return [n,{items,owns,controls:new Set(rule.controls.map(c => c.key))}]
}))

function ask(name,{red,flat},at,[r,g,b],skip = () => false) {
  for (const n of tiles) {
    if (skip(n)) continue
    const {items,owns,controls} = facts.get(n), aim = app.target(app.seeds(n))
    if (owns.has(aim)) {
      let shows = false
      // Red over gray keeps green and blue equal. An emoji does not.
      for (let y=0; y<H && !shows; y++) for (let x=0; x<W && !shows; x++) { const p = at(n)(x,y); shows = red[p+r] > red[p+g]+16 && Math.abs(red[p+g]-red[p+b]) <= 4 }
      tally(name+' controls asked')
      if (!shows) complain('view '+n+' '+name+': a control takes a press and shows nothing')
    }
    for (let y=0; y<H; y++) for (let x=0; x<W; x++) {
      const hit = press(items,x,y), p = at(n)(x,y)
      if (!(hit instanceof design.Press)) continue
      tally(name+' presses')
      // The fill of piece i is on a curve, so the blend of two at an edge is not.
      const i = flat[p+r]/36, piece = Number.isInteger(i) && flat[p+g] === i*i*7 && flat[p+b] < 8 ? i-1 : -1
      if (controls.has(piece) && piece !== hit.key) complain('view '+n+' '+name+': '+x+','+y+' shows '+piece+' and presses '+hit.key)
    }
  }
}

const browser = await chromium.launch({executablePath:process.env.AIV_CHROMIUM})
try {
  const css = readFileSync(fileURLToPath(new URL('../../../../packages/ui/web/base.css',import.meta.url)),'utf8')
  const page = await browser.newPage({viewport:{width:WIDE,height:PAGE/8*95}}), reader = await browser.newPage()
  await page.setContent('<!doctype html><style>'+css+'body{display:block!important}main{position:absolute!important;width:'+W+'px;height:'+H+'px}.flat>span{color:transparent!important}</style><body></body>')
  const picture = async (list,mode) => {
    await page.evaluate(([texts,name]) => {
      document.body.innerHTML = texts.map((text,i) => '<main class="'+name+'" style="left:'+i%8*125+'px;top:'+Math.floor(i/8)*95+'px">'+text+'</main>').join('')
    },[list.map(n => html(project(design,ui,app.tree(n),layout.thin(app.tile(n,mode),1),{classes:{},commands:[],headings:{}}))),mode === FLAT ? 'flat' : ''])
    return Buffer.from(await reader.evaluate(async image => {
      const bitmap = await createImageBitmap(await (await fetch('data:image/png;base64,'+image)).blob())
      const canvas = new OffscreenCanvas(bitmap.width,bitmap.height).getContext('2d')
      canvas.drawImage(bitmap,0,0)
      const file = new FileReader()
      const read = new Promise(done => { file.onload = () => done(file.result.split(',')[1]) })
      file.readAsDataURL(new Blob([canvas.getImageData(0,0,bitmap.width,bitmap.height).data]))
      return read
    },(await page.screenshot()).toString('base64')),'base64')
  }
  // One picture under another keeps the index of a view.
  const red = [], flat = []
  for (let from=0; from<tiles.length; from+=PAGE) {
    const list = tiles.slice(from,from+PAGE)
    flat.push(await picture(list,FLAT))
    red.push(await picture(list,RED))
    const [taps,stops] = await page.evaluate(([W,H,STEP]) => {
      const key = button => JSON.parse(button.dataset.id)[1], mains = [...document.querySelectorAll('main')]
      return [mains.map(main => {
        const {left,top} = main.getBoundingClientRect(), list = []
        for (let y=0; y<H; y+=STEP) for (let x=0; x<W; x+=STEP) {
          const button = document.elementFromPoint(left+x,top+y)?.closest('button')
          list.push(button && !button.disabled ? key(button) : -1)
        }
        return list
      }),mains.map(main => [...main.querySelectorAll('button')].filter(b => { b.focus(); return document.activeElement === b }).map(key))]
    },[W,H,STEP])
    for (const [i,n] of list.entries()) {
      const {items,owns} = facts.get(n)
      if ([...stops[i]].sort().join() !== [...owns.keys()].sort().join()) complain('view '+n+' Chromium: Tab reaches '+stops[i]+' and points belong to '+[...owns.keys()])
      for (let y=0, k=0; y<H; y+=STEP) for (let x=0; x<W; x+=STEP, k++) {
        const hit = press(items,x,y), key = hit instanceof design.Press ? hit.key : -1
        if (taps[i][k] !== key) complain('view '+n+' Chromium: the pointer finds '+taps[i][k]+' at '+x+','+y+' and the layout '+key)
      }
    }
  }
  const place = new Map(tiles.map((n,i) => [n,i]))
  ask('Chromium',{red:Buffer.concat(red),flat:Buffer.concat(flat)},n => { const i = place.get(n), left = i%8*125, top = Math.floor(i/8)*95; return (x,y) => 4*((top+y)*WIDE+left+x) },[0,1,2])
  if (streams.length) {
    const size = 412*915*4, [red,flat] = streams.map(file => readFileSync(file))
    for (const data of [red,flat]) assert.equal(data.length,size*frames,'incomplete ARM64 frames')
    // A view whose layers reach another view is left out of the frame.
    ask('ARM64',{red,flat},n => { const i = n-first, f = Math.floor(i/8), left = i%2*206+43, top = Math.floor(i%8/2)*200+45; return (x,y) => f*size+4*((top+y)*412+left+x) },[2,1,0],
      n => !app.small(app.tile(n,RED)))
  }
  console.log('From '+first+': '+Object.entries(count).map(([name,n]) => name+' '+n).join(', '))
  for (const text of problems.slice(0,8)) console.log(text)
  assert.equal(problems.length,0,problems.length+' disagreements')
} finally {
  await browser.close()
}
