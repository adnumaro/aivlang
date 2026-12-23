import * as app from 'aiv/app'
import * as design from 'aiv/design'
import * as ui from 'aiv/ui'
import {owner, paper, thin} from 'aiv/layout'
import {project, rgb, html} from './project.mjs'
import enhance from 'aiv/enhancement'
import settings from 'aiv/settings'

const root = document.querySelector('main')
const {viewport:v,scene,initial} = settings
const updateEffect = enhance(root,scene)
let model = app.start(initial)
let events = new Map()
let old = new Map(Array.from(root.children, el => [el.dataset.id,el]))
let drawn, wide, point

// Does the layout name the same control as the browser, in the pixel under the
// pointer? A browser paints a pixel by its middle, so ask for the middle half.
// It rounds to device pixels, or to CSS pixels under an emulated scale. Ask the
// device pixel and every CSS pixel that it touches.
// A box thinner than a pixel still paints a whole one. On a scaled canvas ask for
// the pixels around too.
function agrees(press) {
  const box = root.getBoundingClientRect(), scale = box.width/wide, ratio = devicePixelRatio
  const half = root.style.zoom*Math.min(1,ratio) < 1 ? 1 : .25
  const span = (at,start) => {
    // A position on the grid can come back a little below it.
    const slip = 1/1024, device = Math.floor(at*ratio+slip)
    const first = Math.floor(device/ratio+slip), last = Math.ceil((device+1)/ratio-slip)-1
    const from = Math.floor((Math.min((device+.5-half)/ratio,first+.5-half)-start)/scale)
    return [from,Math.ceil((Math.max((device+.5+half)/ratio,last+.5+half)-start)/scale)-from]
  }
  const [x,w] = span(point.clientX,box.left), [y,h] = span(point.clientY,box.top)
  const found = owner(drawn,new design.Rect(x,y,w,h))
  return found instanceof design.Press && found.name === press.name && found.key === press.key
}

// Reuse the server output, then retain control identity across position changes.
// The app supplies only the next tree. The adapter derives DOM writes.
function reconcile(rows) {
  const active = document.activeElement
  const next = new Map()
  events = new Map()
  let cursor = root.firstElementChild
  for (const row of rows) {
    const {id,tag,attrs,text,parts,event} = row
    let element = old.get(id)
    if (!element || element.localName !== tag) element = document.createElement(tag)
    if (event) events.set(element,event)
    next.set(id,element)
    for (const key of element.getAttributeNames()) {
      if (!Object.hasOwn(attrs,key)) element.removeAttribute(key)
    }
    for (const [key,value] of Object.entries(attrs)) {
      if (element.getAttribute(key) !== value) element.setAttribute(key,value)
    }
    if (tag !== 'button') {
      if (element.textContent !== text) element.textContent = text
    } else if (element.innerHTML !== parts) element.innerHTML = parts
    if (element !== cursor) root.insertBefore(element,cursor)
    cursor = element.nextElementSibling
  }
  for (const [id,el] of old) if (next.get(id) !== el) el.remove()
  if (events.has(active) && document.activeElement !== active) active.focus({preventScroll:true})
  old = next
}

function draw() {
  const width = Math.max(v.min,Math.min(v.max,document.documentElement.clientWidth))
  const height = width < v.wide ? v.portrait : Math.max(v.low,Math.min(v.high,window.innerHeight))
  // Nobody owns the strip between two controls.
  drawn = thin(app.draw(model,width,height),1)
  wide = width
  const rows = project(design,ui,app.view(model,width),drawn,settings)
  root.style.width = width + 'px'
  root.style.height = height + 'px'
  root.style.zoom = Math.min(1,document.documentElement.clientWidth / width)
  document.body.style.backgroundColor = rgb(rows[0].rule.fill < 0 ? paper() : rows[0].rule.fill)
  reconcile(rows)
  if (AIV_AUDIT) {
    // Compare the platform projection with a fresh HTML render before any
    // optional enhancement. Ignore the previous adapter's nested canvas.
    const fresh = document.createElement('template')
    fresh.innerHTML = html(rows)
    const matches = root.children.length === fresh.content.children.length &&
      Array.from(root.children).every((el,i) => {
        const other = fresh.content.children[i]
        return el.cloneNode(false).isEqualNode(other.cloneNode(false)) && el.textContent === other.textContent &&
          (el.localName !== 'button' || el.innerHTML === other.innerHTML)
      })
    if (!matches) throw Error('Incremental and full DOM projections differ')
    console.info('Aiv UI matched the full projection',rows.length)
  }
  updateEffect(rows,old)
}
// A click has whole coordinates, cut for a mouse and rounded for a finger. The
// click of a finger can also move to a small control nearby. The pointer stays.
window.addEventListener('pointerup', e => { if (e.isPrimary) point = e },true)
root.addEventListener('click', e => {
  const near = e.target.closest('button'), key = e.detail === 0
  // A key has no point. Its two judges are the focus and the open parts.
  const button = near && (key ? near : point && document.elementFromPoint(point.clientX,point.clientY)?.closest('button'))
  const press = events.get(button)
  const agreed = press && (key || agrees(press))
  point = null
  if (!agreed) return
  if (button !== near) button.focus({preventScroll:true})
  model = app.receive(model,press.name,press.key,press.value)
  draw()
})
window.addEventListener('resize',draw)
draw()
