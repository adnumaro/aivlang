'use strict'

// The version notes were on the home page first, and then on research.html.
function forwardOldLink() {
  if (/^#(?:method|page-\d+(?:\?.*)?|v-[\d-]+(?:dev-\d+)?|study-[a-z0-9-]+)$/.test(location.hash)) {
    location.replace('version-notes.html' + location.hash)
  } else if (document.body.dataset.page === 'home' && /^#(?:research|branching-stories)$/.test(location.hash)) {
    location.replace('research.html' + location.hash)
  }
}

function archive() {
  const size = 13
  const byId = id => document.getElementById(id)
  const form = document.querySelector('form[role="search"]')
  const filters = ['query', 'date', 'version', 'topic'].map(byId)
  const [query, date, version, topic] = filters
  const clear = byId('clear')
  const controls = [...document.querySelectorAll('.pagination')]
  const groups = [...document.querySelectorAll('.version')]
  const lower = text => text.toLowerCase().normalize('NFD').replace(/[\u0300-\u036f]/g, '')
  const quantity = (n, term) => n + ' ' + term + (n === 1 ? '' : 's')
  const rows = [...document.querySelectorAll('.study')].map(el => {
    const group = el.closest('.version')
    const { date, version } = group.dataset
    const text = lower([date, version, el.dataset.topic, el.textContent, el.id.replaceAll('-', ' ')].join(' '))
    return { el, date, version, group, text }
  })
  let current = 1

  function draw(page) {
    const words = lower(query.value.trim()).split(/\s+/)
    const matches = rows.filter(row =>
      (!date.value || date.value === row.date) &&
      (!version.value || version.value === row.version) &&
      (!topic.value || topic.value === row.el.dataset.topic) &&
      words.every(word => row.text.includes(word)))
    const pages = Math.ceil(matches.length / size)
    current = Math.max(1, Math.min(page, pages))
    const start = (current - 1) * size
    const shown = new Set(matches.slice(start, start + size))
    const visibleGroups = new Set([...shown].map(row => row.group))
    for (const row of rows) row.el.hidden = !shown.has(row)
    for (const group of groups) group.hidden = !visibleGroups.has(group)
    const versions = new Set(matches.map(row => row.version)).size
    byId('count').textContent = quantity(matches.length, 'note') + ' · ' + quantity(versions, 'version')
    byId('range').textContent = pages ? '. Page ' + current + ' of ' + pages + '.' : ''
    byId('empty').hidden = matches.length > 0
    clear.hidden = !filters.some(input => input.value)
    for (const bar of controls) {
      bar.hidden = pages < 2
      bar.querySelector('.previous').disabled = current === 1
      bar.querySelector('.next').disabled = current >= pages
      const select = bar.querySelector('select')
      if (select.length !== pages) {
        select.replaceChildren(...Array.from({ length: pages }, (_, i) => new Option(i + 1, i + 1)))
        bar.querySelector('.pages').textContent = pages
      }
      select.value = String(current)
    }
  }

  // Keep the search in the fragment so it stays in the browser, including on file URLs.
  function remember(action) {
    const params = new URLSearchParams()
    for (const input of filters) if (input.value) params.set(input.id, input.value)
    const hash = '#page-' + current + (params.size ? '?' + params : '')
    history[action](null, '', hash)
  }

  function go(page) {
    draw(page)
    remember('pushState')
    byId('results').focus({ preventScroll: true })
    byId('results').scrollIntoView()
  }

  function route() {
    const [id, search] = location.hash.slice(1).split('?')
    const target = byId(id)
    const page = /^page-(\d+)$/.exec(id)
    if (page) {
      const params = new URLSearchParams(search)
      for (const input of filters) input.value = params.get(input.id) || ''
      draw(Number(page[1]))
      if (current > 1) byId('results').scrollIntoView()
      return
    }
    const index = rows.findIndex(row => row.el === target || (target?.matches('.stamp h3') && row.group === target.closest('.version')))
    if (index >= 0) {
      form.reset()
      draw(Math.floor(index / size) + 1)
      if (target.matches('.study')) target.open = true
      target.scrollIntoView()
      return
    }
    if (!id || id === 'notes') {
      form.reset()
      draw(1)
    }
  }

  for (const bar of controls) {
    bar.querySelector('.previous').addEventListener('click', () => go(current - 1))
    bar.querySelector('.next').addEventListener('click', () => go(current + 1))
    bar.querySelector('select').addEventListener('change', event => go(Number(event.target.value)))
  }
  form.addEventListener('submit', event => event.preventDefault())
  form.addEventListener('input', () => {
    draw(1)
    remember('replaceState')
  })
  clear.addEventListener('click', () => {
    form.reset()
    draw(1)
    remember('replaceState')
    query.focus()
  })
  form.hidden = false
  draw(1)
  route()
  window.addEventListener('hashchange', route)
}

if (document.body.dataset.page === 'notes') {
  archive()
} else {
  forwardOldLink()
  window.addEventListener('hashchange', forwardOldLink)
}
