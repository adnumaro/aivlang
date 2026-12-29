// Adapt only the public copies. Keep the offline documents and their digests intact.
import { strict as assert } from 'node:assert'
import { siteHeader, siteIcon, siteStyles } from './shell.mjs'

// Exact wrapper markup is intentional. A changed template should stop the build
// instead of applying a partial skin or editing embedded sources and examples.
function replaceOnce(html, marker, replacement) {
  const index = html.indexOf(marker)
  assert(index >= 0 && html.indexOf(marker, index + marker.length) < 0,
    'Check the document template for ' + marker)
  return html.slice(0, index) + replacement + html.slice(index + marker.length)
}

// Chapter order can revisit a topic. Group only the sidebar, retaining each
// topic's original links in reading order and leaving the historical menu alone.
function groupTopics(html) {
  const nav = '<nav aria-label="Table of contents" id="map">'
  const start = html.indexOf(nav)
  const end = html.indexOf('<details id="legacy">', start)
  assert(start >= 0 && end > start + nav.length, 'Check the book contents menu')
  const menu = html.slice(start + nav.length, end)
  const topics = new Map()
  let length = 0
  for (const [section, title, links] of menu.matchAll(/<section><h2>([^<]+)<\/h2>(.*?)<\/section>/gs)) {
    topics.set(title, (topics.get(title) || '') + links)
    length += section.length
  }
  assert.equal(length, menu.length, 'Check the chapter section template')
  const grouped = Array.from(topics, ([title, links]) => '<section><h2>' + title + '</h2>' + links + '</section>').join('')
  return html.slice(0, start + nav.length) + grouped + html.slice(end)
}

export function decorate(page, html) {
  assert(['book', 'tour', 'pilot', 'paper', 'docs'].includes(page), 'Unknown interior page')
  const report = page === 'pilot' || page === 'paper'
  if (!report) html = replaceOnce(html, '<link rel="icon" href="data:,">', siteIcon(page))
  if (page === 'docs') return html
  const styles = base + (page === 'pilot' ? pilot : page === 'paper' ? paper : tour) + (page === 'book' ? book : '')
  // These two addresses held the documentation before it had pages of its own. A link with an anchor stays here.
  const extra = report ? siteIcon(page) : "<script>if (!location.hash) location.replace('docs/introduction.html')</script>"
  html = replaceOnce(html, '</head>', extra + '\n' + siteStyles() + '<style>' + styles + '</style>\n</head>')
  const header = siteHeader(page === 'paper' ? 'pilot' : page)
  if (page === 'paper') {
    const nav = '<nav class="bar" aria-label="Site and report">\n<div><a class="brand" href="../index.html" aria-label="Aiv home">Aiv</a><a href="../index.html#research">Research archive</a></div>'
    return replaceOnce(html, nav, header + '\n<nav class="bar" aria-label="Report sections">')
  }
  if (page === 'pilot') {
    const nav = '<nav aria-label="Site and report">\n<div class="site-links"><a class="brand" href="../index.html" aria-label="Aiv home">Aiv</a><a href="../index.html#research">Research archive</a></div>'
    return replaceOnce(html, nav, header + '\n<nav class="report-nav" aria-label="Report sections">')
  }
  // The full book also contains a complete copy of the tour.
  html = replaceOnce(html, '      <a class="tour-brand" href="#tour"><em>Aiv</em><span>Language tour</span></a>\n', '')
  if (page === 'tour') return replaceOnce(html, '<body>', '<body>\n' + header + '\n')
  html = groupTopics(html)
  html = replaceOnce(html, '<aside id="rail">', header + '\n<aside id="rail">')
  html = replaceOnce(html, '<a class="brand" href="#current">Aiv<span>Product<br>guide</span></a>',
    '<a class="book-name" href="#current">Product book</a>')
  return replaceOnce(html, '<span>Offline guide</span>', '<a href="#changelog">Changelog</a>')
}

const base = `
@media screen {
  /* The embedded tour sets its own palette, even inside the book. */
  :root, #tour {
    --ink: var(--aiv-ink);
    --green: var(--aiv-link);
    --sea: var(--aiv-link);
    --rust: var(--aiv-link);
    --line: var(--aiv-line);
    --muted: var(--aiv-muted);
    --mint: var(--aiv-soft);
    --paper: var(--aiv-paper);
  }
  :root {
    --sans: -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
    --mono: ui-monospace, "SFMono-Regular", Menlo, Consolas, monospace;
    --edge: max(5%, (100% - 1180px) / 2);
    scroll-padding-top: calc(var(--aiv-site-height) + 18px);
  }
  body { font-family: var(--sans); background: var(--paper); color: var(--ink) }
  :focus-visible { outline: 3px solid var(--aiv-accent); outline-offset: 3px }
  .skip:focus { z-index: 10 }
  th, td { border-color: var(--line) }
  thead th { background: var(--mint); color: var(--ink) }
  .scroll tbody tr:nth-child(even):not(.pick, :hover) { background: var(--paper) }
  @media (max-width: 760px) { :root { --edge: 20px } }
  @media (max-width: 386px) { :root { --edge: 16px } }
}
`

const book = `
@media screen {
  :root {
    --side: clamp(226px, 22vw, 280px);
    --gap: clamp(34px, 5vw, 64px);
    --d: var(--ink);
    --soft: var(--mint);
    --warm: var(--rust);
  }
  #rail {
    top: var(--aiv-site-height);
    left: var(--edge);
    background: var(--paper);
    color: var(--ink);
    border-right: 1px solid var(--line);
    padding-right: 20px;
  }
  .brandline { padding: 27px 0 17px }
  .book-name { color: var(--ink); text-decoration: none; font: 28px/1.1 Georgia, serif; letter-spacing: -.042em }
  .book-name:hover { color: var(--green) }
  .searchbar { padding: 0 0 12px }
  #find { background: white; border-color: var(--muted); color: var(--muted); font-size: 14px; padding: 10px 12px; line-height: 1.3 }
  #find:hover { background: var(--mint); border-color: var(--green) }
  #find kbd { color: var(--muted) }
  #map { padding: 0 6px 20px 0; scrollbar-color: var(--muted) transparent }
  #map h2 { font-size: 11px; color: var(--muted); margin: 24px 9px 8px; letter-spacing: .085em }
  #map section:first-child h2 { margin-top: 12px }
  #map a { color: var(--aiv-text); font-size: 14px; line-height: 1.38; padding: 8px 9px; margin: 0 }
  #map a:hover, #map a[aria-current] { color: var(--green); background: var(--mint) }
  #map a[aria-current] { box-shadow: inset 3px 0 var(--green) }
  #map i, #legacy summary { color: var(--green) }
  #map .archive-title { color: var(--rust) }
  #legacy { border-color: var(--line) }
  .footnote { color: var(--muted); border-color: var(--line); padding: 16px 0; font: 12px/1.5 var(--mono); letter-spacing: 0; text-transform: none }
  #main { margin-left: calc(var(--edge) + var(--side)); padding: 36px var(--edge) 64px var(--gap) }
  #main article:not(#tour) { margin-inline: 0 }
  #main article:not(#tour) h1 { letter-spacing: -.045em }
  .trail>span { color: var(--green); font-size: 11px }
  .edition::before, .dot { background: var(--aiv-accent) }
  blockquote { border-color: var(--aiv-accent); color: var(--aiv-text) }
  .handover, .journey, .lab, .milestones a:nth-child(2) { background: var(--mint); border-color: var(--line) }
  .routes a:hover, .milestones a:hover, #copy-state:hover { background: var(--green); border-color: var(--green); color: white }
  .revision, .journey span, .homeinfo, .note, .lab .small { color: var(--muted) }
  th { background: var(--mint); color: var(--ink) }
  tr:hover td, code { background: var(--mint) }
  pre, .snippet, .codehead { color: var(--paper) }
  .retired { top: var(--aiv-site-height) }
  @media (max-width: 800px) {
    html.ready { --book-top: calc(var(--aiv-site-height) + 53px); scroll-padding-top: calc(var(--book-top) + 14px) }
    #rail { left: 0; top: auto; padding: 0 var(--edge); border: 0; border-bottom: 1px solid var(--line) }
    .ready #rail { top: var(--aiv-site-height); max-height: calc(100dvh - var(--aiv-site-height)) }
    .brandline { height: 52px; padding: 0; gap: 12px; flex: none }
    .book-name { font-size: 22px; margin-right: auto }
    .ready #menu, .ready #findSmall { color: var(--green) }
    #menu { border-color: var(--muted); font-weight: 560; line-height: 1.4 }
    #findSmall { padding: 8px }
    #map a { font-size: 16px; padding-block: 10px }
    .retired { top: var(--book-top) }
    #main { margin: 0; padding: 24px var(--edge) 48px }
    .trail>span { font-size: 10px; max-width: none }
    .contents>div { max-height: min(60dvh, 400px) }
  }
}
`

const tour = `
@media screen {
  /* The tour already reserves its tabs and column titles in scroll-margin.
     Add the primary header and the two one-pixel rules above a targeted row. */
  html:has(#tour[data-live]:not([hidden])), html:has(main#tour) { scroll-padding-top: calc(var(--aiv-site-height) + 2px) }
  #tour {
    --bar: 52px; --gutter: var(--edge); --tour-top: calc(var(--aiv-site-height) + var(--bar) + 1px);
    --dim: var(--muted); --soft: var(--mint); --deep: var(--ink);
  }
  #tour :is(input, select) { border-color: var(--muted) }
  #tour :is(a, button, summary, input, select, pre):focus-visible { outline-color: var(--aiv-accent) }
  #tour .rail-list { scrollbar-color: var(--muted) transparent }
  #tour .rail-list a, #tour .lesson>p, #tour .intro-line { color: var(--aiv-text) }
  #tour .rail-list a span { color: var(--muted) }
  #tour .overline::before { background: var(--aiv-accent) }
  #tour .file-line, #tour .clip, #tour .project summary, #tour .program pre { color: var(--paper) }
  #tour .project { background: var(--aiv-result) }
  #tour .outcome-line { border-color: var(--line); color: var(--aiv-result) }
  #tour .operation:target { background: var(--mint) }
  #tour .allowed .tag { color: #006554 }
  #tour .tour-bar { top: var(--aiv-site-height) }
  #tour .tour-skip:focus { position: fixed }
  #tour-index { top: var(--tour-top); height: calc(100dvh - var(--tour-top)) }
  #tour .columns { top: var(--tour-top) }
  #tour.index-open #tour-index { top: var(--tour-top); height: auto }
  #tour .lesson h2 { letter-spacing: -.042em }
  @media (max-width: 800px) {
    #tour { --bar: 46px }
    #tour .tour-bar>div { display: flex; justify-content: space-between; gap: 8px }
    #tour .tour-tabs { gap: clamp(12px, 3vw, 24px) }
    #tour .open-index { flex: none; white-space: nowrap }
    #tour .back-book { display: none }
    #tour-index select { flex: none }
  }
  @media (max-width: 386px) {
    #tour .tour-tabs { gap: 9px }
    #tour .tour-tabs a, #tour .open-index { font-size: 13px }
  }
}
`

// A research report brings its own style. Only its bar and its footer follow the width of the site.
const paper = `
@media screen {
  .bar, footer { width: calc(100% - 2 * var(--edge)) }
  .found { border-color: var(--aiv-accent) }
}
`

const pilot = `
@media screen {
  /* Preserve the two colours that distinguish the measured outcomes. */
  .bar-head, .track { --sea: #006756 }
  .matrix td { --mint: #e2f1e9 }
  .download:hover { background: var(--ink) }
  .breakdown div { border-color: var(--aiv-accent) }
  tbody tr:hover { background: var(--mint) }
  main, .report-nav, footer { width: calc(100% - 2 * var(--edge)) }
  .report-nav { padding: 0; min-height: 53px }
  .report-nav .links { gap: .15rem clamp(10px, 2.4vw, 36px) }
  .report-nav a { color: var(--muted); font-size: 15px; font-weight: 560; letter-spacing: -.015em }
  .report-nav a:hover { color: var(--green) }
  .eyebrow { font: 600 12px/1.45 var(--mono); letter-spacing: .085em }
  @media (max-width: 560px) {
    .report-nav { min-height: 47px }
    .report-nav a { font-size: 14px }
  }
  @media (max-width: 359px) {
    .report-nav a { font-size: 13px }
  }
}
`
