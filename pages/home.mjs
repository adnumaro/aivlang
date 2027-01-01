// The standalone drawing and the interactive example share the same two characters.
function scene(art) {
  function part(name) {
    const start = '<!-- home:' + name + ' -->'
    const end = '<!-- /home:' + name + ' -->'
    const body = art.split(start)[1]
    if (!body?.includes(end)) throw Error('Missing home illustration part: ' + name)
    return body.split(end)[0].trim()
  }

  return `<svg id="scene" viewBox="460 140 422 263" overflow="visible" fill="none" aria-hidden="true">
  <defs>
    ${part('chevron')}
    <clipPath id="sign"><use href="#aiv-sloth-chevron" transform="translate(596 99) scale(.42) translate(142 411)"/></clipPath>
    <!-- In the perch's coordinates the terminal starts just below y=716. -->
    <clipPath id="terminal-overlap"><rect x="100" y="716" width="220" height="40"/></clipPath>
    <path id="route" pathLength="1000" d="M510.86 240.54 H502 C456 240.54 460 313 533 321 C589 327 626 310 680 323 C726 334 741 362 802 348 C837 340 854 356 854 389 V397"/>
  </defs>
  <g transform="translate(596 99) scale(.42)">
    <use href="#aiv-sloth-perch" clip-path="url(#terminal-overlap)" stroke="white" stroke-width="10"/>
    ${part('sloth')}
  </g>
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
    <div class="codeline" id="lineB">greeting<span class="effect">!Print</span> name = print(<span class="lit">f"Hello, $name!"</span>)</div>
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

// Keep the same drawing scale, ink and red details on both backgrounds.
const types = `<rect x="16" y="26" width="48" height="48" rx="9"/>
    <path d="M27 56 37 38 47 56Z"/>
    <rect x="50" y="55" width="48" height="48" rx="9" fill="var(--ink)"/>
    <circle cx="74" cy="79" r="11" fill="var(--accent)" stroke="none"/>`

const effects = `<path d="M66 97H24q-10 0-10-10V40q0-10 10-10h64q10 0 10 10v22"/>
    <path d="M14 49H98 M29 63l9 9-9 9 M46 81h9"/>
    <path d="M26 40h1m8 0h1"/>
    <path fill="var(--accent)" stroke="var(--accent)" stroke-width="3" d="M87 58 65 84h15l-5 20 27-32H84Z"/>`

const modules = `<path d="M56 54v11 M28 75v-4q0-6 6-6h44q6 0 6 6v4"/>
    <rect x="38" y="26" width="36" height="28" rx="7"/>
    <rect x="11" y="75" width="34" height="27" rx="7"/>
    <rect x="67" y="75" width="34" height="27" rx="7"/>
    <path d="M50 40h12 M22 88.5h12 M78 88.5h12" stroke="var(--accent)"/>`

const patterns = `<path d="M17 65h38 M30 65V46q0-10 10-10h15 M30 65v19q0 10 10 10h15"/>
    <rect x="55" y="25" width="36" height="22" rx="6"/>
    <rect x="55" y="54" width="36" height="22" rx="6"/>
    <rect x="55" y="83" width="36" height="22" rx="6"/>
    <path stroke="var(--accent)" d="M66 36l5 4 9-9 M66 65l5 4 9-9 M66 94l5 4 9-9"/>`

const security = `<path d="M35 55v-9a21 21 0 0 1 42 0v9"/>
    <rect x="20" y="55" width="72" height="48" rx="10"/>
    <path fill="var(--accent)" stroke="none" d="M52 81a8 8 0 1 1 8 0l1 11H51Z"/>`

const contracts = `<path d="M23 33q0-8 8-8h37l21 21v49q0 8-8 8H31q-8 0-8-8Z"/>
    <path d="M68 25v21h21" fill="var(--accent)"/>
    <path d="M36 43h17 M36 55h37 M36 67h24 M35 88q10-21 11-9 0 11 8 3 2 6 7 3"/>
    <circle cx="74" cy="84" r="9" fill="var(--accent)" stroke="none"/>`

function topic(page, title, description, art) {
  return `<a href="docs/${page}.html">
  <svg aria-hidden="true" viewBox="0 0 112 112" stroke="currentColor" fill="none" stroke-width="4.6" stroke-linecap="round" stroke-linejoin="round">
    <path class="rays" stroke="var(--accent)" stroke-width="3.6" d="M56 4v10 M41 9l5 8 M71 9l-5 8"/>
    ${art}
  </svg>
  <h3>${title}<span aria-hidden="true">&nbsp;→</span></h3>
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
    ${topic('pattern-matching', 'Patterns', 'Each match must<br> cover every case.', patterns)}
    ${topic('access-and-roles', 'Security', 'Roles control who<br> can read each field.', security)}
    ${topic('contracts', 'Contracts', 'External calls require<br> a signed contract.', contracts)}
  </div>
</section>
${research}`
}
