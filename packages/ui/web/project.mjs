// The generated Aiv model owns the layout. No selector is evaluated from a token.
export const escape = text => String(text).replace(/[&"<>]/g, c => ({
  '&':'&amp;', '"':'&quot;', '<':'&lt;', '>':'&gt;'
})[c])
export const rgb = n => n < 0 ? 'transparent' : '#' + n.toString(16).padStart(6,'0')
const px = n => n + 'px'
// Ownership is structural. A caption overlapping a control can still be
// independent content. The layout emits a label for empty actions.
function* ownership(ui, node, nested = false) {
  if (node instanceof ui.Empty) return
  const control = node instanceof ui.Action
  yield nested
  if (control || node instanceof ui.Box) {
    let child = false
    for (const part of node.children) {
      if (!(part instanceof ui.Empty)) child = true
      yield* ownership(ui,part,nested || control)
    }
    if (control && !child) yield true
  }
}

export function project(design, ui, tree, items, {classes,commands,headings}) {
  const rows = []
  const owners = ownership(ui,tree)
  for (const {kind,rect,rule} of items) {
    const owner = owners.next()
    if (owner.done) throw Error('Aiv UI projection has an unexpected layer')
    const {x,y,w,h} = rect
    const {token,fill,radius,align,size,weight,ink} = rule
    const control = kind instanceof design.Control
    // The shared layout decides what shows. Keep the key of a control with
    // nothing open, but never offer it. One open in part takes the pointer
    // only through the open parts. Its paint and focus ring stay whole.
    const open = control ? [...kind.open] : []
    const enabled = open.length > 0
    const whole = open.every(p => p.w === w && p.h === h)
    const parts = whole ? '' : open.map(p =>
      '<i style="left:'+px(p.x-x)+';top:'+px(p.y-y)+';width:'+px(p.w)+';height:'+px(p.h)+'"></i>').join('')
    const caption = kind instanceof design.Caption
    const tag = control ? 'button' : 'span'
    const id = control ? JSON.stringify([kind.name,kind.key]) : String(rows.length)
    const css = ['left:'+px(x),'top:'+px(y),'width:'+px(w),'height:'+px(h),
      (control ? '--aiv-fill:' : 'background:')+rgb(fill),
      (control ? '--aiv-radius:' : 'border-radius:')+px(Math.min(radius,Math.floor(w/2),Math.floor(h/2)))]
    if (caption) css.push('color:'+rgb(ink),'font-size:'+px(size),'font-weight:'+weight,
      'text-align:'+(align instanceof design.End ? 'right' : align instanceof design.Center ? 'center' : 'left'),
      // More padding than width would make the box wider than its rectangle.
      'padding-inline:'+px(Math.min(rule.pad,Math.floor(w/2))),'line-height:'+px(h))
    const attrs = {'data-id':id,'data-token':token,style:css.join(';')}
    if (Object.hasOwn(classes,token)) attrs.class = classes[token]
    if (control) {
      Object.assign(attrs, {type:'button','aria-label':kind.label})
      if (!enabled) Object.assign(attrs,{disabled:'',inert:''})
      if (parts) attrs['data-parts'] = ''
      if (!commands.includes(kind.name)) attrs['aria-pressed'] = String(kind.pressed)
    } else if (!caption || owner.value) attrs['aria-hidden'] = 'true'
    else if (Object.hasOwn(headings,token)) Object.assign(attrs,{role:'heading','aria-level':String(headings[token])})
    rows.push({id,tag,attrs,text:caption ? kind.text : '',parts,event:enabled ? kind : null,rule,rect})
  }
  if (!rows.length || !owners.next().done) throw Error('Aiv UI rejected the tree or styles, or the view is empty')
  return rows
}

export function html(rows) {
  return rows.map(({tag,attrs,text,parts}) => '<' + tag + Object.entries(attrs)
    .map(([k,v]) => ' '+k+'="'+escape(v)+'"').join('') + '>' + escape(text) + parts + '</'+tag+'>').join('')
}
