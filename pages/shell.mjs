import { readFileSync } from 'node:fs'

// Keep the navigation self-contained in the book, tour and standalone guide.
const brand = readFileSync(new URL('./aiv-integrated.svg', import.meta.url), 'utf8').trim()
const root = page => ['pilot', 'paper', 'docs'].includes(page) ? '../' : ''

export function siteIcon(page) {
  return `<link rel="icon" type="image/svg+xml" sizes="any" href="${root(page)}aiv-droid.svg">`
}

export function siteHeader(page) {
  const prefix = root(page)
  const current = key => page === key ? ' aria-current="page"'
    : page === 'pilot' && key === 'research' ? ' aria-current="location"' : ''
  return `<header class="aiv-site-header">
  <nav class="aiv-site-nav" aria-label="Main">
    <a class="aiv-site-brand" href="${prefix}index.html" aria-label="Aiv home">${brand}</a>
    <a href="${prefix}index.html"${current('home')}>Home</a>
    <a href="${page === 'docs' ? '' : prefix + 'docs/'}introduction.html"${current('docs')}>Docs</a>
    <a href="${prefix}research.html"${current('research')}>Research</a>
    <a class="aiv-site-github" href="https://github.com/adnumaro/aivlang" aria-label="Aiv on GitHub">GitHub
      <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 19 19 5M6 5h13v13"/></svg>
    </a>
  </nav>
</header>`
}

export function siteStyles() {
  return `<style>
:root {
  --aiv-site-height: 77px;
  --aiv-ink: #1a1a1a;
  --aiv-text: #473c3a;
  --aiv-muted: #675854;
  --aiv-link: #933a3a;
  --aiv-accent: #bc5859;
  --aiv-soft: #f8e6e0;
  --aiv-paper: #fdf9f7;
  --aiv-line: #e9d8d2;
  --aiv-result: #322826;
}
/* The offline documents style all nav elements, including the book's sidebar. */
.aiv-site-header, .aiv-site-nav, .aiv-site-nav > a { all: revert; box-sizing: border-box }
.aiv-site-header {
  display: block; position: sticky; top: 0; z-index: 8; height: var(--aiv-site-height);
  border-bottom: 1px solid var(--aiv-line); background: var(--aiv-paper);
  font: 560 15px/1.35 -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
}
.aiv-site-nav {
  display: flex; align-items: center; gap: clamp(24px, 3vw, 46px);
  width: min(90%, 1180px); height: 100%; margin-inline: auto;
}
.aiv-site-nav > a {
  display: inline-flex; align-items: center; gap: .42em; min-height: 44px;
  color: var(--aiv-text); font: inherit; white-space: nowrap; text-decoration: none; text-underline-offset: 4px;
}
.aiv-site-nav > .aiv-site-brand { margin-right: 1.6vw }
.aiv-site-brand > svg { display: block; width: 96px; height: auto }
.aiv-site-nav > .aiv-site-github { margin-left: auto }
.aiv-site-nav > a[aria-current] {
  color: var(--aiv-link); background: transparent; box-shadow: none;
  text-decoration: underline 2px; text-underline-offset: 7px;
}
.aiv-site-nav > a:hover { background: transparent; color: var(--aiv-link) }
.aiv-site-nav > a:not(.aiv-site-brand):hover { text-decoration: underline }
.aiv-site-nav > a:focus-visible { outline: 3px solid var(--aiv-accent); outline-offset: 2px; border-radius: 2px }
@media (max-width: 760px) {
  :root { --aiv-site-height: 65px }
  .aiv-site-nav { width: calc(100% - 40px); gap: 20px }
  .aiv-site-nav > .aiv-site-brand { margin-right: auto }
  .aiv-site-brand > svg { width: 80px }
  .aiv-site-nav > .aiv-site-github { margin-left: 0 }
}
@media (max-width: 460px) {
  .aiv-site-nav { width: calc(100% - 30px); gap: 14px; font-size: 14px }
}
@media (max-width: 400px) {
  .aiv-site-nav > .aiv-site-github { display: none }
}
@media print {
  :root { --aiv-site-height: 0px }
  .aiv-site-header { display: none }
}
</style>`
}
