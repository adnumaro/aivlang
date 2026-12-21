'use strict'

const byId = id => document.getElementById(id)
const form = document.querySelector('form')
const query = byId('query')
const dateSelect = byId('date')
const versionSelect = byId('version')
const topicSelect = byId('topic')
const clearButton = byId('clear')
const pilot = byId('branching-stories')
const lower = text => text.toLowerCase().normalize('NFD').replace(/[\u0300-\u036f]/g, '')
function record(el) {
  return { el, text: lower(el.textContent + ' ' + el.id.replaceAll('-', ' ')) }
}
const featured = pilot && record(pilot)
const groups = Array.from(document.querySelectorAll('.version'), el => ({
  el, rows: Array.from(el.querySelectorAll('.study'), record)
}))
const quantities = (n, term) => n + ' ' + term + (n === 1 ? '' : 's')

function filter() {
  const words = lower(query.value.trim()).split(/\s+/)
  let versions = 0
  let records = 0
  function match(row, group) {
    const { date, version } = group.dataset
    const text = row.text + ' ' + date + ' ' + version
    row.el.hidden = (dateSelect.value && date !== dateSelect.value) ||
      (versionSelect.value && version !== versionSelect.value) ||
      (topicSelect.value && row.el.dataset.topic !== topicSelect.value) ||
      !words.every(word => text.includes(word))
    return !row.el.hidden
  }
  for (const { el, rows } of groups) {
    const n = rows.filter(row => match(row, el)).length
    el.hidden = !n
    if (n) versions++
    records += n
  }
  if (featured && match(featured, pilot)) {
    if (!groups.some(group => !group.el.hidden && group.el.dataset.version === pilot.dataset.version)) versions++
    records++
  }
  byId('count').textContent = quantities(records, 'record') + ' · ' + quantities(versions, 'version')
  byId('empty').hidden = records !== 0
  clearButton.hidden = ![query, dateSelect, versionSelect, topicSelect].some(input => input.value)
}
function clearFilters() {
  form.reset()
  filter()
}
function reveal() {
  const target = byId(location.hash.slice(1))
  if (!target || !target.matches('.study, .stamp h3, #branching-stories')) return
  if (target.closest('[hidden]')) clearFilters()
  if (target.matches('.study')) target.open = true
  target.scrollIntoView({ block: 'start' })
}
form.hidden = false
form.addEventListener('submit', event => event.preventDefault())
form.addEventListener('input', filter)
clearButton.addEventListener('click', () => {
  clearFilters()
  query.focus()
})
window.addEventListener('hashchange', reveal)
window.addEventListener('pageshow', filter)
filter()
reveal()
