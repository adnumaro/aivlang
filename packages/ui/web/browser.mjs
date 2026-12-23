import * as app from 'aiv/app'
import * as design from 'aiv/design'
import * as ui from 'aiv/ui'
import {paper} from 'aiv/layout'
import {project, rgb, html} from './project.mjs'
import enhance from 'aiv/enhancement'
import settings from 'aiv/settings'

const root = document.querySelector('main')
const {viewport:v,scene,initial} = settings
const updateEffect = enhance(root,scene)
let model = app.start(initial)
let events = new Map()
let old = new Map(Array.from(root.children, el => [el.dataset.id,el]))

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
  const items = app.draw(model,width,height)
  const rows = project(design,ui,app.view(model,width),items,settings)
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
root.addEventListener('click', e => {
  const press = events.get(e.target.closest('button'))
  if (!press) return
  model = app.receive(model,press.name,press.key,press.value)
  draw()
})
window.addEventListener('resize',draw)
draw()
