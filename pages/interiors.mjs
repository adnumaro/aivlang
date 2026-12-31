// Add the shared navigation and palette to the public copies of the research reports.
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

export function decorate(page, html) {
  if (page === 'docs') return replaceOnce(html, '<link rel="icon" href="data:,">', siteIcon(page))
  assert(page === 'pilot' || page === 'paper', 'Unknown interior page')
  const styles = base + (page === 'pilot' ? pilot : paper)
  html = replaceOnce(html, '</head>', siteIcon(page) + '\n' + siteStyles() + '<style>' + styles + '</style>\n</head>')
  const header = siteHeader('pilot')
  if (page === 'paper') {
    const nav = '<nav class="bar" aria-label="Site and report">\n<div><a class="brand" href="../index.html" aria-label="Aiv home">Aiv</a><a href="../index.html#research">Research archive</a></div>'
    return replaceOnce(html, nav, header + '\n<nav class="bar" aria-label="Report sections">')
  }
  const nav = '<nav aria-label="Site and report">\n<div class="site-links"><a class="brand" href="../index.html" aria-label="Aiv home">Aiv</a><a href="../index.html#research">Research archive</a></div>'
  return replaceOnce(html, nav, header + '\n<nav class="report-nav" aria-label="Report sections">')
}

const base = `
@media screen {
  :root {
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
