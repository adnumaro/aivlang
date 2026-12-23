// Browser instrumentation for the real DOM adapter. Aiv supplies the trace,
// independent final model, expected action payloads and verdict.
import * as app from 'aiv/app'
import * as ui from 'aiv/ui'
import * as design from 'aiv/design'
import {thin} from 'aiv/layout'
import settings from 'aiv/settings'
import {html,project} from './project.mjs'

export default function observe(root) {
  const report = document.createElement('output')
  report.textContent = 'incomplete'
  document.body.append(report)
  const buttons = new Map()
  const key = e => JSON.stringify([e.name,e.key])
  let step = 0
  let finished = false
  return rows => {
    if (finished) return
    const actual = new Map(rows.flatMap(({event},i) => event ? [[key(event),root.children[i]]] : []))
    if (step === 0) {
      for (const [k,node] of actual) buttons.set(k,node)
      buttons.get(key(app.focus())).focus()
    }
    const template = document.createElement('template')
    template.innerHTML = html(project(design,ui,app.reference(step),thin(app.items(step),1),settings))
    const same = root.children.length === template.content.children.length &&
      Array.from(root.children).every((node,i) => node.isEqualNode(template.content.children[i]))
    const retained = buttons.size === actual.size &&
      Array.from(buttons).every(([k,node]) => node === actual.get(k))
    const focused = document.activeElement === actual.get(key(app.focus()))
    const result = app.verdict(step,same,retained,focused)
    report.textContent = result + ' · step ' + step
    if (result !== 'advance') { finished = true; return }
    const button = actual.get(key(app.request(step)))
    step++
    queueMicrotask(() => button.click())
  }
}
