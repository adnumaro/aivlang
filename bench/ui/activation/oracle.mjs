// Who owns a point? Boxes, fills and order only. This computes its own boxes
// from the tree and the rules and shares no code with the layout.
export default function oracle(design,ui) {
  const channel = v => { v /= 255; return v <= .04045 ? v/12.92 : ((v+.055)/1.055)**2.4 }
  const bright = c => .2126*channel(c>>16)+.7152*channel(c>>8&255)+.0722*channel(c&255)+.05
  const contrast = (a,b) => { const x = bright(a), y = bright(b); return Math.max(x,y)/Math.min(x,y) }
  const PAPER = 0xffffff
  // Enough for the texts of the checks. The layout has the whole list.
  const blank = text => !/[^\s\u0001\u00a0\u200b-\u200f\u2060-\u206f\u2800\u3164\ufeff\u{e0000}-\u{e0fff}]/u.test(text)
  const kids = node => node.children ? [...node.children].filter(kid => !(kid instanceof ui.Empty)) : []
  const token = node => node.token ?? node.style
  const cut = (a,b) => { const x = Math.max(a.x,b.x), y = Math.max(a.y,b.y)
    return {x,y,w:Math.max(0,Math.min(a.x+a.w,b.x+b.w)-x),h:Math.max(0,Math.min(a.y+a.h,b.y+b.h)-y)} }
  const meet = (a,b) => a.w > 0 && b.w > 0 && a.h > 0 && b.h > 0 && a.x < b.x+b.w && b.x < a.x+a.w && a.y < b.y+b.h && b.y < a.y+a.h

  function boxes(tree,rules,W,H) {
    const sheet = new Map([...rules].map(rule => [rule.token,rule])), list = []
    const add = (rect,rule,owner,text,label,key) => list.push({i:list.length,rect,rule,fill:rule.fill,owner:label === null ? owner : list.length,text,label,key})-1
    const place = (node,rect,owner,clip) => {
      const rule = sheet.get(token(node)), action = node instanceof ui.Action
      const i = add(clip ? cut(rect,clip) : rect,rule,owner,node instanceof ui.Text ? node.value : null,action ? node.label : null,action ? node.key : null)
      if (action && !kids(node).length) add(rect,rule,i,node.label,null,null)
      arrange(kids(node),rule,rect,action ? i : owner,action ? rect : clip)
    }
    const arrange = (nodes,rule,rect,owner,clip) => {
      const p = rule.pad, box = {x:rect.x+p,y:rect.y+p,w:Math.max(0,rect.w-2*p),h:Math.max(0,rect.h-2*p)}
      const across = rule.axis instanceof design.Across, own = node => sheet.get(token(node)), length = node => across ? own(node).width : own(node).height
      if (rule.axis instanceof design.Layer) {
        for (const node of nodes) { const r = own(node); place(node,{x:box.x+r.dx,y:box.y+r.dy,w:r.width || box.w,h:r.height || box.h},owner,clip) }
        return
      }
      let space = Math.max(0,(across ? box.w : box.h)+rule.gap-nodes.reduce((sum,node) => sum+rule.gap+length(node),0))
      let slots = nodes.filter(node => !length(node)).length, at = across ? box.x : box.y
      for (const node of nodes) {
        let size = length(node)
        if (!size) { size = Math.trunc(space/slots); space -= size; slots-- }
        place(node,across ? {x:at,y:box.y,w:size,h:own(node).height || box.h} : {x:box.x,y:at,w:own(node).width || box.w,h:size},owner,clip)
        at += size+rule.gap
      }
    }
    place(tree,{x:0,y:0,w:W,h:H},-1,null)
    return list
  }

  return function rule(tree,rules,W,H) {
    const list = boxes(tree,rules,W,H), controls = list.filter(q => q.label !== null)
    const own = c => list.filter(q => q.owner === c.i && q !== c)
    const holds = ({rect:r},x,y) => x >= r.x && x < r.x+r.w && y >= r.y && y < r.y+r.h
    // A round corner is not solid, except the square that the circle holds.
    const solid = (q,x,y) => {
      if (q.fill < 0) return false
      const {x:a,y:b,w,h} = q.rect, r = Math.min(q.rule.radius,Math.floor(Math.min(w,h)/2)), k = Math.floor(r*3/10)+1
      const corner = (x < a+r || x >= a+w-r) && (y < b+r || y >= b+h-r)
      return !corner || x >= a+k && x < a+w-k && y >= b+k && y < b+h-k
    }
    const written = q => { if (q.text === null || blank(q.text)) return false
      const s = q.rule.size, w = q.rect.w-2*q.rule.pad, h = q.rect.h-2*q.rule.pad
      return s >= 5 && 5*w >= 3*s && h >= s }
    const memo = new Map()
    // From the last thing drawn down to the first solid fill. Null is the paper.
    const stack = (x,y) => {
      const id = x+','+y
      if (!memo.has(id)) {
        const s = []
        let i = list.length-1
        for (; i >= 0; i--) if (holds(list[i],x,y)) { s.push(list[i]); if (solid(list[i],x,y)) break }
        if (i < 0) s.push(null)
        memo.set(id,s)
      }
      return memo.get(id)
    }
    const inside = r => r.w > 0 && r.h > 0 && r.x >= 0 && r.y >= 0 && r.x+r.w <= W && r.y+r.h <= H
    const every = (r,test) => { for (let y=r.y; y<r.y+r.h; y++) for (let x=r.x; x<r.x+r.w; x++) if (!test(stack(x,y),x,y)) return false; return true }
    const reads = (q,s) => s.slice(s.indexOf(q)+1).every(o => o && o.fill < 0 || contrast(q.rule.ink,o ? o.fill : PAPER) >= 3)
    const sign = (c,q) => {
      if (q.fill < 0 && !written(q)) return 'empty'
      if (!inside(q.rect)) return 'outside'
      if (list.some(o => o.i > q.i && o.fill >= 0 && (q.fill < 0 || o.owner !== c.i) && meet(o.rect,q.rect))) return 'covered'
      return q.fill >= 0 || every(q.rect,s => reads(q,s)) ? '' : 'faint'
    }
    const why = new Map(controls.map(c => {
      if (c.fill >= 0) return [c,'']
      const found = own(c).map(q => sign(c,q))
      return [c,found.includes('') ? '' : found.filter(x => x !== 'empty').pop() ?? 'empty']
    }))
    const stands = q => why.get(q) === ''
    // A label that rule 2 retires is not drawn over another control.
    const drawn = q => q.fill >= 0 || written(q) && !(q.owner >= 0 && !stands(list[q.owner]) && controls.some(c => stands(c) && meet(c.rect,q.rect)))
    // A control is present where its box is. One that rule 2 retires is present
    // where a filled child of it is drawn.
    const claims = s => new Set(s.filter(q => q && (q.label !== null ? stands(q) : q.owner >= 0 && q.fill >= 0)).map(q => list[q.owner]))
    const over = (s,c) => s.some(q => q && q.i > c.i && q.owner !== c.i && drawn(q))
    const alone = (c,q) => every(q.rect,s => { const f = claims(s); return f.size === 1 && f.has(c) && !over(s,c) && !s.some(o => o && o.owner !== c.i && o.fill < 0 && drawn(o)) })
    const shares = new Set(controls.filter(c => stands(c) && c.fill < 0 && !own(c).some(q => sign(c,q) === '' && alone(c,q))))
    const known = new Map()
    const owner = (x,y) => {
      if (x < 0 || y < 0 || x >= W || y >= H) return null
      const id = y*W+x
      if (!known.has(id)) known.set(id,look(x,y))
      return known.get(id)
    }
    const look = (x,y) => {
      const s = stack(x,y), found = claims(s)
      if (found.size !== 1) return null
      const [c] = found, last = s[s.length-1]
      return over(s,c) || (!stands(c) || shares.has(c)) && !(last && last.owner === c.i) ? null : c
    }
    // Between two owners there is a strip that nobody owns. A point that has a
    // point of another control within reach belongs to nobody.
    const at = (x,y,reach = 1) => {
      const c = owner(x,y)
      if (c) for (let j=y-reach; j<=y+reach; j++) for (let i=x-reach; i<=x+reach; i++) if ((owner(i,j) ?? c) !== c) return null
      return c
    }
    const some = (c,test) => { const r = cut(c.rect,{x:0,y:0,w:W,h:H}); return !every(r,(s,x,y) => !test(x,y)) }
    // Every control without a point, and why. The result decides, not the cause.
    const reason = c => {
      if (some(c,(x,y) => at(x,y) === c)) return ''
      if (some(c,(x,y) => owner(x,y) === c)) return 'beside'
      if (c.fill < 0) return shares.has(c) ? 'shared' : why.get(c)
      if (!some(c,() => true)) return 'outside'
      return some(c,(x,y) => !list.some(q => q.i > c.i && q.owner !== c.i && q.fill >= 0 && holds(q,x,y))) ? 'shared' : 'covered'
    }
    // Each pair that meets at a point with nothing opaque between or over them.
    const pairs = () => {
      const found = new Set()
      for (let y=0; y<H; y++) for (let x=0; x<W; x++) {
        const both = [...claims(stack(x,y))].sort((a,b) => b.i-a.i)
        for (const [k,upper] of both.entries()) if (stands(upper) && !stack(x,y).some(q => q && q.i > upper.i && q.owner !== upper.i && q.fill >= 0)) for (const lower of both.slice(k+1)) found.add(upper.key+' '+lower.key)
      }
      return found
    }
    return {at,controls,pairs,reason}
  }
}
