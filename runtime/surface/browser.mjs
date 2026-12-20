// Generic browser host for the edition 4 view ABI. No service or application rules.
import * as app from 'aiv/app'
import { Action, Box, Date as CivilDate, Empty, Field, Icon, Input, Meter, Patches, Picture, Select, Text } from 'aiv/ui'
import { List, CustomType, toList } from 'aiv/runtime'
import { localDay, renderer } from 'aiv/render'

const root = document.getElementById('surface')
const info = app.document()
const mount = renderer({ Action, Box, Date:CivilDate, Empty, Field, Icon, Meter, Picture, Select, Text }, info.locale)
const warning = document.getElementById('storage-error')
const encode = value => JSON.stringify(value, (_, v) => v instanceof List ? [...v] : v)

// Restore using only the record/list shape exported by the client, never names
// or constructor references from storage. This pilot requires a nonempty seed list.
function decode(example, raw) {
  if (example instanceof List) {
    if (!Array.isArray(raw) || raw.length > 1000) throw new RangeError('Bad list')
    return toList(raw.map(x => decode(example.head, x)))
  }
  if (example instanceof CustomType) {
    if (raw === null || typeof raw !== 'object' || Array.isArray(raw)) throw new TypeError('Bad record')
    const fields = Object.keys(example)
    if (Object.keys(raw).length !== fields.length) throw new TypeError('Bad shape')
    return new example.constructor(...fields.map(k=>decode(example[k],raw[k])))
  }
  if (typeof example !== typeof raw ||
      (typeof raw === 'number' && (!Number.isSafeInteger(raw) || Math.abs(raw)>2147483647)) ||
      (typeof raw === 'string' && raw.length>4096)) throw new TypeError('Bad field')
  return raw
}

const today = localDay()
const seed = app.start(today)
let model = seed
let writable = true
let saved = null
try {
  saved = localStorage.getItem(info.storage)
  if (saved !== null) {
    if (saved.length > 5000000) throw new RangeError('Oversized snapshot')
    const value = decode(app.snapshot(seed),JSON.parse(saved))
    model = app.resume(value,today)
    if (encode(app.snapshot(model)) !== encode(value)) throw new TypeError('Rejected snapshot')
  }
} catch {
  writable = false
  warning.hidden = false
}
let last = encode(app.snapshot(model))
// Detect an older copy before overwriting another tab's saved work. This is a
// best-effort guard. localStorage has no atomic compare-and-swap operation.
function stale() {
  writable = false
  warning.textContent = info.conflict
  warning.hidden = false
}
window.addEventListener('storage', event=>{
  if (writable && (event.key===info.storage || event.key===null) &&
      event.storageArea===localStorage && event.newValue!==saved) stale()
})
function persist() {
  const next = encode(app.snapshot(model))
  if (writable && next !== last) {
    try {
      if (localStorage.getItem(info.storage)!==saved) return stale()
      localStorage.setItem(info.storage,next)
      saved = last = next
      warning.hidden = true
    }
    catch { warning.hidden = false }
  }
}

function identity(element) {
  if (element.nodeType !== 1) return ''
  const data = element.dataset
  if (data.action) return JSON.stringify([data.action,data.id,data.value])
  if (element.classList.contains('row')) return 'row.' + element.querySelector('[data-id]')?.dataset.id
  return ''
}

// Patch generated, escaped markup. Keep unaffected form values, focus and row
// identities stable. Group headings are positional, actions and rows are keyed.
function patch(current, next) {
  if (current.nodeType===3) {
    if (current.data !== next.data) current.data=next.data
    return
  }
  if (current.matches('input,textarea')) return
  if (current.localName === 'select') {
    if (current.value !== next.value) current.value=next.value
    return
  }
  if (current.isEqualNode(next)) return
  for (const attr of Array.from(current.attributes)) {
    if (!next.hasAttribute(attr.name) && !(attr.name==='open' && current.localName==='dialog')) current.removeAttribute(attr.name)
  }
  for (const attr of next.attributes) {
    if (current.getAttribute(attr.name)!==attr.value) current.setAttribute(attr.name,attr.value)
  }
  const keyed = new Map()
  for (const el of current.children) {
    const key = identity(el)
    if (key) keyed.set(key,el)
  }
  let cursor = current.firstChild
  for (const wanted of Array.from(next.childNodes)) {
    const key = identity(wanted)
    let found = key ? keyed.get(key) : cursor
    if (!found || found.nodeName!==wanted.nodeName || identity(found)!==key) {
      current.insertBefore(wanted,cursor)
      continue
    }
    if (cursor!==found) current.insertBefore(found,cursor)
    patch(found,wanted)
    cursor = found.nextSibling
  }
  while (cursor) {
    const after = cursor.nextSibling
    cursor.remove()
    cursor=after
  }
}

// Aiv can return a short list of action replacements when the structure stays
// stable. Reject ambiguous identities before touching any live element.
const controls = new Map()
function indexControls() {
  controls.clear()
  for (const el of root.querySelectorAll('button[data-action]')) {
    const key = identity(el)
    controls.set(key,controls.has(key) ? null : el)
  }
}

function patchActions(plan) {
  if (!(plan instanceof Patches)) return false
  const changes = new Map()
  const fragment = document.createElement('template')
  for (const node of plan.steps) {
    if (!(node instanceof Action)) return false
    fragment.innerHTML = mount(node)
    const next = fragment.content.firstElementChild
    const current = controls.get(identity(next))
    if (!current || !root.contains(current) || changes.has(current)) return false
    changes.set(current,next)
  }
  for (const [current,next] of changes) patch(current,next)
  root.dataset.update = 'patch:' + changes.size
  return true
}

let returnTo, timeout
function paint() {
  const active = document.activeElement
  const template = document.createElement('template')
  template.innerHTML = mount(app.view(model))
  const oldDialog = root.querySelector('dialog')
  if (oldDialog && !template.content.querySelector('dialog')) oldDialog.close()
  patch(root.firstElementChild,template.content.firstElementChild)
  indexControls()
  root.dataset.update = 'redraw'
  const modal = root.querySelector('dialog')
  if (modal) {
    const caption = modal.querySelector('.subheading')
    if (caption) caption.id='modal-heading'
    if (!modal.open) {
      returnTo=active
      modal.addEventListener('cancel',e=>{ e.preventDefault(); modal.querySelector('.close')?.click() })
      modal.addEventListener('click',e=>{ if (e.target===modal) modal.querySelector('.close')?.click() })
      modal.showModal()
      modal.querySelector('input')?.focus()
    }
    if (modal.querySelector('[role=alert]')) modal.querySelector('input')?.focus()
  } else if (oldDialog) {
    const target = returnTo?.isConnected ? returnTo : root.querySelector('main .primary')
    target?.focus({preventScroll:true})
  } else if (active && active.isConnected && active !== document.body && document.activeElement!==active) {
    active.focus({preventScroll:true})
  } else if (active && !active.isConnected) {
    root.querySelector('.tab[aria-pressed=true]')?.focus({preventScroll:true})
  }
  clearTimeout(timeout)
  const toast = root.querySelector('.toast')
  if (toast && !toast.querySelector('.undo')) timeout = setTimeout(()=>toast.querySelector('.close')?.click(),3000)
}
function dispatch(name,key,value,fields=[]) {
  model = app.receive(model,name,key,value,toList(fields))
  if (!patchActions(app.plan(model,name,key))) paint()
  persist()
}
function invoke(control,fields) {
  const {action,id,value} = control.dataset
  dispatch(action, Number(id), value, fields)
}
root.addEventListener('click',event=>{
  const button = event.target.closest('button[data-action]')
  if (button && button.type!=='submit') invoke(button,[])
})
root.addEventListener('change',event=>{
  const select = event.target
  if (select.matches('select') && !select.form) dispatch(select.name,0,select.value)
})
root.addEventListener('submit',event=>{
  event.preventDefault()
  const form = event.target
  const fields = Array.from(form.elements).filter(el=>el.name).map(el=>{
    const text=el.value.trim()
    const n=el.type==='date'?el.valueAsNumber/86400000:Number(text)
    return new Input(el.name,text,Number.isSafeInteger(n)?n:0)
  })
  invoke(event.submitter || form.querySelector('[type=submit]'),fields)
})
// The shipped HTML already represents today's seed if storage is empty.
// A different civil day or a local snapshot needs a fresh projection.
if (saved === null && Number(root.dataset.day) === today) {
  indexControls()
  root.dataset.update = 'attach'
} else {
  paint()
}
