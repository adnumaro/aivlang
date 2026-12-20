// Platform primitives only. The same renderer runs at packaging and in the browser.
// Node classes and authored controls are emitted from the checked Aiv application.
export function escape(text) {
  return String(text).replaceAll('&', '&amp;').replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;').replaceAll('"', '&quot;').replaceAll("'", '&#39;')
}

export function localDay() {
  const d = new Date()
  return Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()) / 86400000
}

export function renderer(ui, locale) {
  const long = new Intl.DateTimeFormat(locale, {weekday:'long', month:'long', day:'numeric', timeZone:'UTC'})
  const short = new Intl.DateTimeFormat(locale, {day:'numeric', month:'short', timeZone:'UTC'})
  const iso = day => new Date(Number(day) * 86400000).toISOString().slice(0, 10)
  const items = children => Array.from(children, render).join('')
  const e = escape
  const containers = new Map([
    ['main','main'], ['sidebar','aside'], ['nav','nav'], ['hero','header'],
    ['section','h2'], ['dialog','dialog'], ['actions','footer']
  ])
  const toggles = new Set(['nav-item','tab','favorite'])
  function render(node) {
    if (node instanceof ui.Empty) return ''
    const name = e(node.name)
    const style = e(node.style)
    const kind = style.split(' ')[0]
    if (node instanceof ui.Box) {
      const tag = containers.get(kind) || 'div'
      const body = items(node.children)
      if (tag === 'dialog') {
        return `<dialog class="${style}" aria-labelledby="modal-heading"><form>${body}</form></dialog>`
      }
      const attr = kind === 'toast' ? ' role="status"' : ''
      return `<${tag} class="${style}"${attr}>${body}</${tag}>`
    }
    if (node instanceof ui.Text) {
      const tag = kind === 'heading' ? 'h1' : 'span'
      const attr = kind === 'error' ? ' role="alert"' : kind === 'completion' ? ' aria-live="polite"' : ''
      return `<${tag} class="${style}"${attr}>${e(node.value)}</${tag}>`
    }
    if (node instanceof ui.Icon) {
      return `<svg class="icon i-${name}" aria-hidden="true"><use href="#i-${name}"/></svg>`
    }
    if (node instanceof ui.Picture) {
      return `<svg class="picture" aria-hidden="true" viewBox="0 0 1000 200" preserveAspectRatio="none"><use href="#art-${name}"/></svg>`
    }
    if (node instanceof ui.Action) {
      const mode = style.split(' ').includes('submit') ? 'submit' : 'button'
      const checked = kind === 'check' ? ` role="checkbox" aria-checked="${node.pressed}"` :
        toggles.has(kind) ? ` aria-pressed="${node.pressed}"` : ''
      const hint = ['flag','favorite'].includes(kind) ? ` title="${e(node.label)}"` : ''
      return `<button type="${mode}" class="${style}" data-action="${name}" data-id="${node.key}" data-value="${e(node.value)}" aria-label="${e(node.label)}"${checked}${hint}>${items(node.children)}</button>`
    }
    if (node instanceof ui.Date) {
      const value = node.label || (kind === 'long' ? long : short).format(node.day * 86400000)
      return `<time class="${style}" datetime="${iso(node.day)}">${e(value)}</time>`
    }
    if (node instanceof ui.Meter) {
      return `<progress aria-hidden="true" max="${node.total || 1}" value="${node.completed}"></progress>`
    }
    if (node instanceof ui.Field) {
      const attrs = `name="${name}" placeholder="${e(node.hint)}"`
      const control = kind === 'multiline' ? `<textarea ${attrs} maxlength="2000" rows="3">${e(node.value)}</textarea>` :
        kind === 'date' ? `<input type="date" name="${name}" required min="0001-01-01" max="9999-12-31" value="${iso(node.value)}">` :
        `<input ${attrs} type="text" required maxlength="160" autocomplete="off" value="${e(node.value)}">`
      return `<label class="field ${style}"><span>${e(node.label)}</span>${control}</label>`
    }
    if (node instanceof ui.Select) {
      const options = Array.from(node.options, o => `<option value="${e(o.value)}"${o.value===node.value?' selected':''}>${e(o.label)}</option>`).join('')
      return `<label class="field ${style}"><span>${e(node.label)}</span><select name="${name}">${options}</select></label>`
    }
    throw new TypeError('Unknown Aiv view element')
  }
  return render
}
