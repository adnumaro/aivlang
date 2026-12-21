// The published book and tour embed this navigation so they need no CSS request.
export function siteHeader(page) {
  const prefix = page === 'pilot' ? '../' : ''
  const current = key => page === key ? ' aria-current="page"'
    : page === 'pilot' && key === 'research' ? ' aria-current="location"' : ''
  return `<header class="aiv-site-header">
  <nav class="aiv-site-nav" aria-label="Main">
    <a class="aiv-site-brand" href="${prefix}index.html" aria-label="Aiv home"${current('home')}>Aiv</a>
    <a href="${prefix}Aiv-tour.html#tour-syntax-review"${current('tour')}>Language tour</a>
    <a href="${prefix}Aiv.html"${current('book')}>Product book</a>
    <a href="${prefix}research.html"${current('research')}>Research</a>
    <a class="aiv-site-github" href="https://github.com/adnumaro/aivlang" aria-label="Aiv on GitHub">GitHub
      <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 19 19 5M6 5h13v13"/></svg>
    </a>
  </nav>
</header>`
}

export function siteStyles() {
  return `<style>
:root { --aiv-site-height: 77px }
/* The offline documents style all nav elements, including the book's sidebar. */
.aiv-site-header, .aiv-site-nav, .aiv-site-nav > a { all: revert; box-sizing: border-box }
.aiv-site-header {
  display: block; position: sticky; top: 0; z-index: 8; height: var(--aiv-site-height);
  border-bottom: 1px solid #d3dcd4; background: #fcfbf7;
  font: 560 15px/1.35 -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
}
.aiv-site-nav {
  display: flex; align-items: center; gap: clamp(24px, 3vw, 46px);
  width: min(90%, 1180px); height: 100%; margin-inline: auto;
}
.aiv-site-nav > a {
  display: inline-flex; align-items: center; gap: .42em; min-height: 44px;
  color: #35534b; font: inherit; white-space: nowrap; text-decoration: none; text-underline-offset: 4px;
}
.aiv-site-nav > .aiv-site-brand {
  color: #006554; font: italic bold 43px/1 Georgia, "Times New Roman", serif;
  letter-spacing: -.075em; margin-right: 1.6vw;
}
.aiv-site-nav > .aiv-site-github { margin-left: auto }
.aiv-site-nav > a[aria-current] { color: #006554; background: transparent; box-shadow: none }
.aiv-site-nav > a[aria-current]:not(.aiv-site-brand) {
  text-decoration: underline 2px; text-underline-offset: 7px;
}
.aiv-site-nav > a:hover { background: transparent; color: #006554 }
.aiv-site-nav > a:not(.aiv-site-brand):hover { text-decoration: underline }
.aiv-site-nav > a:focus-visible { outline: 3px solid #bf4a1f; outline-offset: 2px; border-radius: 2px }
@media (max-width: 760px) {
  :root { --aiv-site-height: 65px }
  .aiv-site-nav { width: calc(100% - 40px); gap: 20px }
  .aiv-site-nav > .aiv-site-brand { font-size: 37px; margin-right: auto }
  .aiv-site-nav > .aiv-site-github { margin-left: 0 }
}
@media (max-width: 565px) {
  .aiv-site-nav { gap: clamp(10px, 3vw, 17px); font-size: 14px }
  .aiv-site-nav > .aiv-site-github { display: none }
}
@media (max-width: 400px) {
  .aiv-site-nav { width: calc(100% - 30px); gap: 10px; font-size: 13px }
  .aiv-site-nav > .aiv-site-brand { font-size: 32px }
}
@media (max-width: 359px) {
  :root { --aiv-site-height: 87px }
  .aiv-site-nav { flex-wrap: wrap; justify-content: space-between; gap: 0 }
  .aiv-site-nav > .aiv-site-brand { flex-basis: 100%; min-height: 42px; justify-content: center }
}
@media print {
  :root { --aiv-site-height: 0px }
  .aiv-site-header { display: none }
}
</style>`
}
