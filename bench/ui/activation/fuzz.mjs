// Random views against a painter that knows nothing about open parts. For every
// pixel it finds the control whose own paint a person can see and whose
// rectangle holds that pixel. layout.hit, the DOM and the tab order must agree.
// Adapted from the independent review of 4c33dde. Usage: fuzz.mjs DIR TREES SEED
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {pathToFileURL,fileURLToPath} from 'node:url'
import {resolve} from 'node:path'
import {chromium} from 'playwright-core'

const [dir,trees='1000',first='1'] = process.argv.slice(2)
const load = file => import(pathToFileURL(resolve(dir,file)).href)
const [layout,design,ui,{toList},{project,html}] = await Promise.all(
  ['build/js/layout.mjs','build/js/design.mjs','build/js/ui.mjs','build/js/aiv-runtime.mjs','host/project.mjs'].map(load))
const W = 40, H = 30
let seed = Number(first)
const below = n => { seed = (Math.imul(seed,1103515245)+12345) & 0x7fffffff; return (seed >> 8) % n }

// A tree with its style rules. Buttons never nest.
function random() {
  const rules = [], buttons = new Set()
  let key = 0
  const style = root => {
    const token = 't'+rules.length
    const axis = [design.Down,design.Across,design.Layer][root ? 2 : below(3)]
    rules.push(new design.Rule(token,new axis(),root || !below(4) ? 0 : below(25),root || !below(4) ? 0 : below(20),
      below(3) ? below(8) : 0,below(3),below(6),below(2) ? below(9) : -1,0,[4,6,14][below(3)],new design.Start(),below(40)-12,below(30)-10,400))
    return token
  }
  const nodes = (n,depth,inside) => toList(Array.from({length:n},() => node(depth,inside)))
  const node = (depth,inside) => {
    const kind = below(10)
    if (kind === 0) return new ui.Empty()
    if (kind < 3) return new ui.Text(style(),below(4) ? 'x' : ' ')
    if (kind > 6 || inside) return new ui.Box(style(),depth > 2 ? toList([]) : nodes(below(4),depth+1,inside))
    const token = style(), id = ++key
    buttons.add(token)
    return new ui.Action(token,'L'+id,'pick',id,'v',false,nodes(below(3),depth+1,true))
  }
  const tree = new ui.Box(style(true),nodes(2+below(5),0,false))
  // A filled button always keeps its rectangle, so this sheet shows the geometry.
  const filled = rules.map(r => buttons.has(r.token) && r.fill < 0 ? Object.assign(Object.create(Object.getPrototypeOf(r)),r,{fill:0}) : r)
  return [tree,toList(rules),toList(filled)]
}

function owners(tree) {
  const list = []
  const walk = (node,owner) => {
    if (node instanceof ui.Empty) return
    const mine = node instanceof ui.Action ? list.length : owner
    list.push(mine)
    const parts = node.children ? [...node.children].filter(part => !(part instanceof ui.Empty)) : []
    for (const part of parts) walk(part,mine)
    if (node instanceof ui.Action && !parts.length) list.push(mine)
  }
  walk(tree,-1)
  return list
}

function paint(items,places,owner) {
  const holds = (i,x,y) => { const r = places[i].rect; return x>=r.x && x<r.x+r.w && y>=r.y && y<r.y+r.h }
  const control = i => items[i].kind instanceof design.Control
  const marks = i => items[i].rule.fill >= 0 || items[i].kind instanceof design.Caption && items[i].kind.text.trim() !== ''
  const shown = new Set(), wanted = Array(W*H).fill(0)
  for (let i=items.length-1; i>=0; i--) {
    if (!control(i)) continue
    const free = []
    for (let y=0; y<H; y++) for (let x=0; x<W; x++) {
      if (!holds(i,x,y)) continue
      const under = items.some((item,j) => j > i && owner[j] !== i && holds(j,x,y) && (control(j) ? shown.has(j) : item.rule.fill >= 0))
      if (!under) free.push([x,y])
    }
    if (!free.some(([x,y]) => items.some((_,j) => owner[j] === i && marks(j) && holds(j,x,y)))) continue
    shown.add(i)
    for (const [x,y] of free) wanted[y*W+x] = items[i].kind.key
  }
  return wanted
}

const browser = await chromium.launch({executablePath:process.env.AIV_CHROMIUM})
try {
  const page = await browser.newPage({viewport:{width:100,height:100}})
  const css = readFileSync(fileURLToPath(new URL('../../../packages/ui/web/base.css',import.meta.url)),'utf8')
  await page.setContent('<!doctype html><style>'+css+'body{display:block!important}main{position:absolute!important;left:0;top:0;width:'+W+'px;height:'+H+'px}</style><main></main>')
  let refused = 0, pixels = 0, live = 0, dead = 0
  for (let n=0; n<Number(trees); n++) {
    const [tree,rules,filled] = random()
    const items = [...layout.project(tree,rules,W,H)]
    if (!items.length) { refused++; continue }
    const wanted = paint(items,[...layout.project(tree,filled,W,H)],owners(tree))
    const keys = new Set(wanted.filter(Boolean))
    const where = 'seed '+first+' tree '+n
    const [taps,stops] = await page.evaluate(([text,W,H]) => {
      const key = button => JSON.parse(button.dataset.id)[1]
      document.querySelector('main').innerHTML = text
      const taps = []
      for (let y=0; y<H; y++) for (let x=0; x<W; x++) {
        const button = document.elementFromPoint(x,y)?.closest('button')
        taps.push(button && !button.disabled ? key(button) : 0)
      }
      const stops = [...document.querySelectorAll('button')].filter(b => { b.focus(); return document.activeElement === b })
      return [taps,stops.map(key)]
    },[html(project(design,ui,tree,toList(items),{classes:{},commands:[],headings:{}})),W,H])
    for (let i=0; i<W*H; i++) {
      const hit = layout.hit(toList(items),i%W,Math.floor(i/W))
      assert.equal(hit instanceof design.Press ? hit.key : 0,wanted[i],where+' layout at '+i%W+','+Math.floor(i/W))
      assert.equal(taps[i],wanted[i],where+' browser at '+i%W+','+Math.floor(i/W))
      pixels++
    }
    assert.deepEqual(new Set(stops),keys,where+' tab order')
    live += keys.size
    dead += items.filter(item => item.kind instanceof design.Control).length-keys.size
  }
  console.log(trees+' random views, '+refused+' refused: '+pixels+' pixels, '+live+' live and '+dead+' retired controls agree')
} finally {
  await browser.close()
}
