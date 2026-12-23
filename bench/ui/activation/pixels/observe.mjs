// Ask the pixels. Aiv makes random views and this script looks at the frames.
// - One control is red and the rest is gray. If it takes a press, red shows.
// - Colors are mixed, some almost equal. If a control takes a press, the frame
//   differs from the same frame without the paint of that control.
// - Each piece has a flat fill. A press never goes under a later fill.
// No model of the layout stands between the code and the answer.
// Usage: observe.mjs DIR FRAMES [ARM64_RED ARM64_FLAT ARM64_MIXED ARM64_WITHOUT]
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {pathToFileURL,fileURLToPath} from 'node:url'
import {resolve} from 'node:path'
import {chromium} from 'playwright-core'

const [dir,frames,...streams] = process.argv.slice(2)
const load = file => import(pathToFileURL(resolve(dir,file)).href)
const [app,layout,design,ui,{project,html}] = await Promise.all(
  ['build/js/app.mjs','build/js/layout.mjs','build/js/design.mjs','build/js/ui.mjs','host/project.mjs'].map(load))
const W = 120, H = 90, STEP = 5, WIDE = 1000, PAGE = 80, first = app.base(), total = frames*8
const RED = 0, FLAT = 1, MIXED = 2
const tiles = Array.from({length:total},(_,i) => first+i)
const views = new Map(tiles.flatMap(n => [RED,MIXED].map(mode => [n+'/'+mode,app.tile(n,mode)])))
const aim = (n,mode) => {
  const key = app.target(app.seeds(n))
  const item = views.get(n+'/'+mode).toArray().find(({kind}) => kind instanceof design.Control && kind.key === key)
  return item && item.kind.open.toArray().length ? 'live' : item ? 'retired' : 'refused'
}
// Red over gray keeps green and blue equal. An emoji does not.
const pure = (data,r,g,b) => data[r] > data[g]+16 && Math.abs(data[g]-data[b]) <= 4
const problems = [], count = {}
const tally = name => { count[name] = (count[name] || 0)+1 }
const complain = text => { problems.push(text) }

// A surface gives four pictures and says where view n starts in each.
function ask(name,{red,flat,mixed,without},at,color,skip = () => false) {
  const [r,g,b] = color
  const some = (n,test) => { let found = 0; for (let y=0; y<H; y++) for (let x=0; x<W; x++) if (test(at(n)(x,y))) found++; return found }
  const shown = new Map()
  for (const n of tiles) {
    if (skip(n)) { tally(name+' skipped'); continue }
    const reds = some(n,p => pure(red,p+r,p+g,p+b)), state = aim(n,RED)
    tally(name+' '+(state === 'retired' && !reds ? 'hidden' : state))
    if (state === 'live' && !reds) complain('view '+n+' '+name+': a control takes a press and shows nothing')
    if (state === 'retired' && reds) shown.set(n,reds)
    const changed = some(n,p => Math.abs(mixed[p]-without[p])+Math.abs(mixed[p+1]-without[p+1])+Math.abs(mixed[p+2]-without[p+2]) > 24)
    if (aim(n,MIXED) === 'live') {
      tally(name+' live in mixed colors')
      if (!changed) complain('view '+n+' '+name+': a control takes a press and its paint changes nothing')
    } else if (aim(n,MIXED) === 'retired' && changed) tally(name+' retired in mixed colors')
    const items = views.get(n+'/'+RED)
    for (let y=0; y<H; y+=STEP) for (let x=0; x<W; x+=STEP) {
      const hit = layout.hit(items,x,y), p = at(n)(x,y)
      // The fill of piece i is i+1, 1 and a number below 8.
      if (hit instanceof design.Press && flat[p+g] === 1 && flat[p+b] < 8 && flat[p+r]-1 > hit.key)
        complain('view '+n+' '+name+': a press at '+x+','+y+' goes under a later layer')
    }
  }
  return shown
}

const browser = await chromium.launch({executablePath:process.env.AIV_CHROMIUM})
try {
  const css = readFileSync(fileURLToPath(new URL('../../../../packages/ui/web/base.css',import.meta.url)),'utf8')
  const page = await browser.newPage({viewport:{width:WIDE,height:PAGE/8*95}})
  const reader = await browser.newPage()
  const small = await browser.newPage({viewport:{width:WIDE,height:700}})
  for (const target of [page,small]) await target.setContent('<!doctype html><style>'+css+'body{display:block!important}main{position:absolute!important;width:'+W+'px;height:'+H+'px}'+
    '.flat>span{color:transparent!important}.alone{overflow:visible!important}.alone>span:first-child{background:none!important}</style><body></body>')
  const picture = async (view,items,name = '',left = i => i%8*125,top = i => Math.floor(i/8)*95,list = tiles,target = page) => {
    await target.evaluate(places => {
      document.body.innerHTML = places.map(([x,y,name,text]) => '<main class="'+name+'" style="left:'+x+'px;top:'+y+'px">'+text+'</main>').join('')
    },list.map((n,i) => {
      const drawn = items(n)
      return [left(i),top(i),name,drawn.toArray().length ? html(project(design,ui,view(n),drawn,{classes:{},commands:[],headings:{}})) : '']
    }))
    return Buffer.from(await reader.evaluate(async image => {
      const bitmap = await createImageBitmap(await (await fetch('data:image/png;base64,'+image)).blob())
      const canvas = new OffscreenCanvas(bitmap.width,bitmap.height).getContext('2d')
      canvas.drawImage(bitmap,0,0)
      const file = new FileReader()
      const read = new Promise(done => { file.onload = () => done(file.result.split(',')[1]) })
      file.readAsDataURL(new Blob([canvas.getImageData(0,0,bitmap.width,bitmap.height).data]))
      return read
    },(await target.screenshot()).toString('base64')),'base64')
  }
  const at = n => { const i = n-first, left = i%8*125, top = Math.floor(i/8)*95; return (x,y) => 4*((top+y)*WIDE+left+x) }
  // Large pages are slow to query. One picture under another keeps the index.
  const pictures = {red:[],flat:[],mixed:[],without:[]}, taps = [], stops = []
  for (let from=0; from<total; from+=PAGE) {
    const list = tiles.slice(from,from+PAGE)
    const add = async (name,items,style) => { pictures[name].push(await picture(app.tree,items,style,undefined,undefined,list)) }
    await add('flat',n => app.tile(n,FLAT),'flat')
    await add('mixed',n => views.get(n+'/'+MIXED))
    await add('without',app.without)
    await add('red',n => views.get(n+'/'+RED))
    // The red views are still on the page. The pointer and the tab order must
    // find the controls that the shared layout names.
    const [found,focused] = await page.evaluate(([W,H,STEP]) => {
      const key = button => JSON.parse(button.dataset.id)[1]
      const mains = [...document.querySelectorAll('main')]
      return [mains.map(main => {
        const {left,top} = main.getBoundingClientRect(), list = []
        for (let y=0; y<H; y+=STEP) for (let x=0; x<W; x+=STEP) {
          const button = document.elementFromPoint(left+x,top+y)?.closest('button')
          list.push(button && !button.disabled ? key(button) : -1)
        }
        return list
      }),mains.map(main => [...main.querySelectorAll('button')].filter(b => { b.focus(); return document.activeElement === b }).map(key))]
    },[W,H,STEP])
    taps.push(...found)
    stops.push(...focused)
  }
  for (const name in pictures) pictures[name] = Buffer.concat(pictures[name])
  for (const [i,n] of tiles.entries()) {
    const items = views.get(n+'/'+RED), keys = items.toArray().filter(({kind}) => kind instanceof design.Control && kind.open.toArray().length).map(({kind}) => kind.key)
    assert.deepEqual(new Set(stops[i]),new Set(keys),'view '+n+' tab order')
    for (let y=0, k=0; y<H; y+=STEP) for (let x=0; x<W; x+=STEP, k++) {
      const hit = layout.hit(items,x,y), key = hit instanceof design.Press ? hit.key : -1
      if (taps[i][k] !== key) complain('view '+n+' Chromium: the pointer finds '+taps[i][k]+' at '+x+','+y+' and the layout '+key)
    }
  }
  const shown = ask('Chromium',pictures,at,[0,1,2])
  // Compare what shows of a retired control with the whole control on its own.
  const share = [0,0,0,0]
  for (const [n,reds] of shown) {
    const solo = await picture(app.alone,app.solo,'alone',() => 400,() => 250,[n],small)
    let whole = 0
    for (let p=0; p<solo.length; p+=4) if (pure(solo,p,p+1,p+2)) whole++
    share[reds >= whole*.98 ? 3 : reds >= whole*.5 ? 2 : reds >= whole*.1 ? 1 : 0]++
  }
  if (streams.length) {
    const size = 412*915*4, [red,flat,mixed,without] = streams.map(file => readFileSync(file))
    for (const data of [red,flat,mixed,without]) assert.equal(data.length,size*frames,'incomplete ARM64 frames')
    const at = n => { const i = n-first, f = Math.floor(i/8), left = i%2*206+43, top = Math.floor(i%8/2)*200+45; return (x,y) => f*size+4*((top+y)*412+left+x) }
    // A view whose layers reach another view is left out of the frame.
    ask('ARM64',{red,flat,mixed,without},at,[2,1,0],n => [RED,MIXED].some(mode => !app.small(views.get(n+'/'+mode))))
  }
  console.log(total+' random views from '+first+': '+Object.entries(count).map(([name,n]) => name+' '+n).join(', '))
  console.log('Retired controls in sight: '+share[3]+' whole, '+share[2]+' at least half, '+share[1]+' at least a tenth, '+share[0]+' less')
  for (const text of problems.slice(0,8)) console.log(text)
  assert.equal(problems.length,0,problems.length+' presses that a person cannot explain')
} finally {
  await browser.close()
}
