// The standalone drawing and the interactive example share the same two characters.
function scene(art) {
  function part(name) {
    const start = '<!-- home:' + name + ' -->'
    const end = '<!-- /home:' + name + ' -->'
    const body = art.split(start)[1]
    if (!body?.includes(end)) throw Error('Missing home illustration part: ' + name)
    return body.split(end)[0].trim()
  }

  return `<svg id="scene" viewBox="460 140 422 263" fill="none" aria-hidden="true">
  <defs>
    ${part('chevron')}
    <clipPath id="sign"><use href="#aiv-sloth-chevron" transform="translate(596 99) scale(.42) translate(142 411)"/></clipPath>
    <path id="route" pathLength="1000" d="M510.86 240.54 H502 C456 240.54 460 313 533 321 C589 327 626 310 680 323 C726 334 741 362 802 348 C837 340 854 356 854 389 V397"/>
  </defs>
  <g transform="translate(596 99) scale(.42)">${part('sloth')}</g>
  <g stroke-linecap="round" stroke-width="3.6">
    <use href="#route" stroke="#1a1a1a"/>
    <use href="#route" clip-path="url(#sign)" stroke="#fff9ee"/>
    <path stroke="#1a1a1a" id="socket" d="M504 240.54 H514" stroke-width="9.5"/>
    <use id="signal" href="#route" stroke="#df5b58" stroke-dasharray="56 1040" stroke-width="5.6" opacity="0"/>
  </g>
  <g fill="#191919">
    <rect x="850" y="382" width="8" height="13" rx="3"/>
    <path d="M846 403 V396 Q846 390 852 390 H856 Q862 390 862 396 V403Z"/>
  </g>
  <g transform="translate(560 99) scale(.42)">${part('agent')}</g>
</svg>`
}

// Leave a complete, readable example when the animation is unavailable.
const terminal = `<section class="terminal" aria-label="Animated example of an Aiv Kit repair" aria-describedby="description">
  <p id="description" class="sr">An agent tries to greet Ada by name. The compiler reports that greting does not exist. The Kit proposes greeting. The agent accepts, the Kit applies the edit, and the program prints Hello, Ada!</p>
  <div class="promptRow">
    <b aria-hidden="true">&gt;</b><span id="prompt" aria-hidden="true">Greet Ada by name.</span>
    <button hidden type="button" id="restart" title="Replay" aria-label="Replay">
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M3 11a9 9 0 1 1 2.5 7M3 4v7h7"/></svg>
    </button>
    <button hidden type="button" id="toggle" aria-label="Pause" title="Pause">
      <svg id="pause" viewBox="0 0 24 24" fill="currentColor"><path d="M6 4h4v16H6zM14 4h4v16h-4z"/></svg>
      <svg id="play" viewBox="0 0 24 24" fill="currentColor"><path d="M6 3l14 9-14 9z"/></svg>
    </button>
  </div>
  <div class="editor" aria-hidden="true">
    <div class="codeline" id="lineA">main<span class="effect">!Print</span> = greeting(<span class="lit">"Ada"</span>)</div>
    <div class="codeline" id="lineB">greeting name<span class="effect">!Print</span> = print(<span class="lit">f"Hello, $name!"</span>)</div>
  </div>
  <div class="log" aria-hidden="true">
    <div id="logA" class="status"><span>Agent</span><strong>aivk run hello</strong></div>
    <div id="logB" class="status"><span>Output</span><strong class="good">✓ Hello, Ada!</strong></div>
  </div>
  <div class="progress" hidden>
    <div class="track"><div id="progress"></div></div>
    <input id="seek" aria-label="Animation time" type="range" min="0" max="16500" step="10" value="0">
  </div>
</section>`

const research = `<section id="research" aria-labelledby="research-title">
  <div class="wrap">
    <div class="research-copy">
      <h2 id="research-title">Research</h2>
      <p>We publish the methods, results and limits of each study.</p>
      <a class="all" href="research.html">All research <span aria-hidden="true">→</span></a>
    </div>
    <ul class="reports">
      <li><a href="design-research/index.html"><time datetime="2026-12-28">28 Dec 2026</time><h3>From a design to an application</h3><span aria-hidden="true">→</span></a></li>
      <li><a href="security-research/index.html"><time datetime="2026-12-27">27 Dec 2026</time><h3>Protecting stored personal data</h3><span aria-hidden="true">→</span></a></li>
      <li><a href="ui-research/index.html"><time datetime="2026-12-26">26 Dec 2026</time><h3>Pages as values</h3><span aria-hidden="true">→</span></a></li>
    </ul>
  </div>
</section>`

// Give each link its own drawing so the columns can stack on narrow screens.
const types = `<rect x="41" y="6" width="79" height="73" rx="16"/>
    <text x="80" y="53" font-size="39">f</text>`
const effects = `<path d="M39 42 C72 42 68 11 112 11 M39 42 C72 42 68 71 112 71"/>
    <g fill="currentColor" stroke="none"><circle cx="113" cy="11" r="10.7"/><circle cx="113" cy="71" r="10.7"/></g>`
const modules = `<rect x="11" y="21" width="60" height="58" rx="13"/>
    <rect x="93" y="21" width="60" height="58" rx="13"/>
    <text x="41" y="59" font-size="25">M</text><text x="123" y="59" font-size="25">M</text>`
const patterns = `<g stroke-width="5">
      <path d="M38 52 H77 M38 96 H77 M38 140 H77"/>
      <rect x="77" y="36" width="48" height="33" rx="9"/>
      <rect x="77" y="80" width="48" height="33" rx="9"/>
      <rect x="77" y="124" width="48" height="33" rx="9"/>
      <path stroke="#e85453" stroke-linecap="square" d="M92 54 l5 5 13 -13 M92 98 l5 5 13 -13 M92 142 l5 5 13 -13"/>
    </g>
    <path stroke="#e85453" stroke-width="4.5" d="M22 26 l12 11 M11 45 l14 5 M41 14 l6 13"/>`
const security = `<path d="M54 93 V83 A25.5 25.5 0 0 1 105 83 V93"/>
    <rect x="35" y="92" width="90" height="65" rx="12"/>
    <path stroke="none" fill="currentColor" d="M76 127 A10 10 0 1 1 84 127 L85 140 H75Z"/>
    <path stroke="#e85453" stroke-width="4.5" d="M61 29 l7 12 M82 21 v16 M104 29 l-7 12"/>`
const contracts = `<path d="M29 59 Q29 50 38 50 H103 L130 77 V148 Q130 157 121 157 H38 Q29 157 29 148Z"/>
    <path d="M103 50 V77 H130 Z" fill="#ef625c" stroke-width="4.5"/>
    <path d="M47 70 H86 M47 86 H99 M47 101 H82 M47 136 Q59 106 60 127 Q57 141 71 128 Q71 136 84 133" stroke-width="4"/>
    <circle cx="106" cy="131" r="14" stroke="none" fill="#e85453"/>
    <path stroke="#e85453" stroke-width="4.5" d="M113 17 l-4 14 M133 26 l-10 11 M145 44 l-12 5"/>`

function topic(page, title, description, art, more = false) {
  return `<a href="docs/${page}.html">
  <svg aria-hidden="true" viewBox="0 0 160 ${more ? 161 : 83}" stroke="currentColor" fill="none" stroke-width="${more ? 6 : 4.3}" stroke-linecap="round" stroke-linejoin="round">
    ${art}
  </svg>
  <h3>${title}${more ? ' <span aria-hidden="true">→</span>' : ''}</h3>
  <p>${description}</p>
</a>`
}

export function home(version, art) {
  return `<section class="hero wrap" aria-labelledby="headline">
  <div class="copy">
    <a class="release-id" href="docs/changelog.html">${version}</a>
    <h1 id="headline">A language for<br><em>coding agents.</em></h1>
    <p>Aiv is an experimental language for coding agents. Its compiler checks what each function can do before it runs.</p>
    <div class="actions">
      <a href="docs/introduction.html">Read the docs <span aria-hidden="true">→</span></a>
      <a href="docs/introduction.html#installation">Build from source ↗</a>
    </div>
  </div>
  <div class="demo">
    ${scene(art)}
    ${terminal}
  </div>
</section>
<section class="checks" aria-labelledby="what">
  <h2 id="what">What Aiv checks</h2>
  <div class="topics wrap">
    ${topic('functions', 'Types', 'Arguments must<br> match parameter types.', types)}
    ${topic('effects', 'Effects', 'Functions declare<br> effects like printing.', effects)}
    ${topic('modules-and-permissions', 'Module boundaries', 'Modules need permission<br> to call each other.', modules)}
  </div>
</section>
<section class="beyond" aria-labelledby="more">
  <h2 id="more">Beyond the basics</h2>
  <div class="topics wrap">
    ${topic('pattern-matching', 'Patterns', 'Each match must<br> cover every case.', patterns, true)}
    ${topic('access-and-roles', 'Security', 'Roles control who<br> can read each field.', security, true)}
    ${topic('contracts', 'Contracts', 'External calls require<br> a signed contract.', contracts, true)}
  </div>
</section>
${research}`
}
