import { siteHeader, siteStyles } from './shell.mjs'

// Review the highlights in home() whenever this version or its changelog entry changes.
export const homeRelease = {
  version: '0.3.0',
  status: 'Stable release',
  notesDigest: '74a71f9ce6fd66b6e9f93e68deb61998c0a217daddf94382ac1817b6d29a09bd'
}

const escape = s => s.replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;').replaceAll('"','&quot;')
const day = date => new Intl.DateTimeFormat('en-GB', { day: 'numeric', month: 'short', year: 'numeric', timeZone: 'UTC' }).format(new Date(date))
const edition = version => 'v-' + version.replaceAll('.', '-')
const icon = (path, size = 18) => `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${path}</svg>`
const arrow = icon('<path d="M4 12h16m-7-7 7 7-7 7"/>')
const out = icon('<path d="M5 19 19 5M6 5h13v13"/>',15)
const book = icon('<path d="M12 6Q8 3 2 5v14q6-2 10 1 4-3 10-1V5q-6-2-10 1v14"/>')
const search = icon('<circle cx="10" cy="10" r="7"/><path d="m15 15 6 6"/>',20)
const info = icon('<circle cx="12" cy="12" r="9"/><path d="M12 16v-5m0-3v-.1"/>')
const chevron = icon('<path d="m6 9 6 6 6-6"/>')
const link = icon('<path d="m10 14 4-4m-5 0-3 3a4 4 0 1 0 5 6l3-3M10 8l3-3a4 4 0 1 1 6 5l-3 3"/>',16)

// Each stroke interpolates between two profiles of the folded sheet.
function figure() {
  function sheet(a, b, count, color) {
    return Array.from({length: count}, (_, i) => {
      const t = i / (count - 1)
      const p = a.map((v, j) => Math.round(10 * (v + (b[j] - v) * t)) / 10)
      return `<path d="M${p.slice(0,2).join(' ')}C${p.slice(2).join(' ')}" stroke="${color}" />`
    }).join('')
  }
  return `<svg aria-hidden="true" class="figure" viewBox="0 0 540 358" fill="none">
    <defs>
      <pattern id="dots" width="16" height="16" patternUnits="userSpaceOnUse"><circle cx="1" cy="1" r=".95" fill="#69988b" opacity=".39"/></pattern>
      <radialGradient id="fade"><stop offset=".58" stop-color="white"/><stop offset="1" stop-color="white" stop-opacity="0"/></radialGradient>
      <mask id="grid"><ellipse cx="273" cy="179" rx="340" ry="242" fill="url(#fade)"/></mask>
    </defs>
    <path d="M0 0h540v358H0z" fill="url(#dots)" mask="url(#grid)"/>
    <g stroke="#86a498" stroke-width=".85"><path stroke-dasharray="3 5" d="M81 276V65h386M300 37v275M43 276h445M449 94v206"/>
    <path d="M75 65h12m-6-6v12m362 205h12m-6-6v12M294 65h12m-6-6v12"/></g>
    <g stroke-width="1.35">
    ${sheet([43,240,147,260,189,34,272,46,367,60,302,281,493,227],
      [127,295,250,283,248,168,325,152,404,135,407,209,498,109],48,'#00705a')}
    ${sheet([127,295,250,283,248,168,325,152,404,135,407,209,498,109],
      [43,240,124,159,224,274,297,282,416,295,422,146,498,109],30,'#004b42')}
    </g>
    <g stroke="#bc542a" stroke-width="1.7">
      <path d="M43 240C147 260 189 34 272 46C367 60 302 281 493 227"/>
      <g fill="#c85325" stroke="#fcfbf7" stroke-width="2.4"><circle cx="43" cy="240" r="6"/><circle cx="272" cy="46" r="6"/><circle cx="493" cy="227" r="6"/></g>
    </g></svg>`
}

function study({id, title, version, topic, method, result, limit, source}) {
  const page = source.startsWith('tour-') ? 'Aiv-tour.html' : 'Aiv.html'
  return `<details class="study" id="study-${id}" data-topic="${topic}">
  <summary><span class="summary-title">${escape(title)}</span><span class="topic">${topic}</span>${chevron}
    <span class="outcome">${escape(result)}</span></summary>
  <div class="expanded">
    <dl><dt>Method</dt><dd>${escape(method)}</dd><dt>Limits</dt><dd>${escape(limit)}</dd></dl>
    <div class="actions">
      <a href="${page}#${source}">View evidence ${out}</a>
      <a href="Aiv.html#changelog-${edition(version).slice(2)}">${version} changelog ${out}</a>
      <a href="#study-${id}">${link} Permalink</a>
    </div>
  </div>
</details>`
}

function feature(id) {
  return `<article id="${id}" class="feature">
  <svg width="112" height="98" viewBox="0 0 112 98" fill="none" stroke="#146858" stroke-width="2" aria-hidden="true">
    <path d="M11 49H24Q34 49 34 39V26Q34 16 44 16H100 M24 49H60Q70 49 70 60V72Q70 82 80 82H100 M60 49H100 M24 49Q34 49 34 59V72Q34 82 44 82H51"/>
    <g fill="#f3faf5"><circle cx="11" cy="49" r="5"/><circle cx="51" cy="16" r="5"/><circle cx="100" cy="16" r="5"/><circle cx="51" cy="49" r="5"/><circle cx="51" cy="82" r="5"/><circle cx="100" cy="82" r="5"/></g>
    <circle cx="100" cy="49" r="6" fill="#b44922" stroke="none"/>
  </svg>
  <div>
    <div class="meta"><strong>Study</strong><time datetime="2026-12-20">20 Dec 2026</time><span>0.3.0-dev.2</span><span>Edition 4</span></div>
    <h3><a href="./branching-stories/index.html">Branching Stories · Authoring pilot ${arrow}</a></h3>
    <p>36 isolated builds across six stacks used the same English brief for sheets, branching flows and private media. 14 builds stopped on their own and handed off their work, and 22 reached the input limit. Authoring costs were recorded.</p>
    <p class="interim"><strong>Interim update · <time datetime="2026-12-21">21 Dec 2026</time></strong> Functional review is paused. Product quality remains open.</p>
  </div>
</article>`
}

const papers = `<article id="design-research" class="feature">
  <svg width="112" height="98" viewBox="0 0 112 98" fill="none" stroke="#146858" stroke-width="2" aria-hidden="true">
    <g fill="#f3faf5"><rect x="5" y="20" width="42" height="58" rx="4"/><rect x="65" y="20" width="42" height="58" rx="4"/></g>
    <path d="M5 32H47M65 32H107M12 41H34M72 41H94M12 49H40M72 49H100"/>
    <path d="M27 65H85" stroke="#b44922" stroke-dasharray="4 4"/>
    <circle cx="22" cy="65" r="5" fill="#b44922" stroke="none"/><circle cx="90" cy="65" r="5" fill="#b44922" stroke="none"/>
  </svg>
  <div>
    <div class="meta"><strong>Research report</strong><time datetime="2026-12-28">28 Dec 2026</time></div>
    <h3><a href="./design-research/index.html">From a design to an application · Design ${arrow}</a></h3>
    <p>How can a design that a design tool or a design agent makes become an Aiv application without the scripts of the design? Two models studied it separately, with counts and prototypes. Of 212 interactive places in four designs, 83% need only a link, a request to the server or the browser, and 54 of 54 screenshots showed no difference after the same presses.</p>
    <p class="interim"><strong>Limits</strong> The investigators were AI models, no design from a real tool was used, and no outside expert has reviewed the work.</p>
  </div>
</article>
<article id="security-research" class="feature">
  <svg width="112" height="98" viewBox="0 0 112 98" fill="none" stroke="#146858" stroke-width="2" aria-hidden="true">
    <rect x="6" y="14" width="46" height="70" rx="6" fill="#f3faf5"/>
    <path d="M14 30H34M14 49H34M14 68H34"/>
    <path d="M52 26H100M52 34H66Q74 34 78 40L82 45Q85 49 91 49H100"/>
    <path d="M52 68H76M82 60V76" stroke="#b44922"/>
    <g fill="#f3faf5"><circle cx="100" cy="26" r="5"/><circle cx="100" cy="49" r="5"/></g>
    <circle cx="100" cy="68" r="6" fill="#b44922" stroke="none"/>
  </svg>
  <div>
    <div class="meta"><strong>Research report</strong><time datetime="2026-12-27">27 Dec 2026</time></div>
    <h3><a href="./security-research/index.html">Keeping stored personal data from its readers · Data security ${arrow}</a></h3>
    <p>How can a service search, order and page through personal data while a stolen copy, an administrator, an intruder, a quantum computer and a deceived agent each learn as little as possible? Five independent investigations, 140 ideas and an evaluation with simulations and measurements. Every technique in which the database compares encrypted values gave something away.</p>
    <p class="interim"><strong>Limits</strong> The investigators and the evaluators were AI models, and no cryptographer or other outside expert has reviewed the work.</p>
  </div>
</article>
<article id="ui-research" class="feature">
  <svg width="112" height="98" viewBox="0 0 112 98" fill="none" stroke="#146858" stroke-width="2" aria-hidden="true">
    <path d="M56 24V41M20 58V41H92V58M56 41V58"/>
    <g fill="#f3faf5"><rect x="42" y="8" width="28" height="16" rx="4"/><rect x="6" y="58" width="28" height="16" rx="4"/><rect x="42" y="58" width="28" height="16" rx="4"/></g>
    <rect x="78" y="58" width="28" height="16" rx="4" fill="#b44922" stroke="none"/>
  </svg>
  <div>
    <div class="meta"><strong>Research report</strong><time datetime="2026-12-26">26 Dec 2026</time></div>
    <h3><a href="./ui-research/index.html">Pages as values · The user interface ${arrow}</a></h3>
    <p>How should the user interface of a language work when AI models write all the code? One proposal from a catalogue of 132 systems, two independent audits of it and a study with four prototypes. Views written as ordinary typed values gave the guarantees that were expected from a new markup syntax, and a search visited all 226 states of a small page in 1.27 seconds.</p>
    <p class="interim"><strong>Limits</strong> The investigators were AI models, the measurements come from small prototypes, and no outside expert has reviewed the work.</p>
  </div>
</article>`

const options = (values, format = s => s) => values.map(value => `<option value="${value}">${format(value)}</option>`).join('')
function section(version, date, entries) {
  return `<section class="version" aria-labelledby="${edition(version)}" data-version="${version}" data-date="${date}">
    <div class="stamp"><h3 id="${edition(version)}"><a href="#${edition(version)}">${version}</a></h3>
    <time datetime="${date}">${day(date)}</time></div>
    <div class="studies">${entries.map(study).join('\n')}</div>
  </section>`
}

function home(version, date, pilot, example) {
  if (version !== homeRelease.version) throw Error('Review the home page summary for ' + version)
  return `<section class="hero wrap" aria-labelledby="headline">
  <div>
    <p class="label">${version}</p>
    <h1 id="headline">A language for<br><em>coding agents.</em></h1>
    <p class="description">Aiv is an experimental programming language. It tests whether an agent can turn a requirement into a verified change with less work.</p>
    <div class="buttons">
      <a class="primary" href="docs/introduction.html">${book} Read the documentation</a>
      <a class="secondary" href="docs/introduction.html#installation">Install Aiv ${arrow}</a>
    </div>
  </div>
  ${figure()}
</section>

<section class="latest" aria-labelledby="example-title">
  <div class="wrap sample">
    <div>
      <h2 id="example-title">A function says what it does</h2>
      <p>Printing is an effect, and a function names its effects after a <code>!</code>. In the first program <code>main</code> and <code>greeting</code> both say <code>Print</code>, and it runs.</p>
      <p>The second program is the same without those two words. Aiv refuses it before it runs, and the message shows the way from <code>main</code> to the call that prints.</p>
      <p>The same check follows every call. An agent cannot hide a write to the database inside a helper, and nobody has to read all the code to find it.</p>
      <a href="docs/effects.html">How effects work ${arrow}</a>
    </div>
    ${example}
  </div>
</section>

<section class="wrap start" aria-labelledby="start-title">
  <div class="intro">
    <h2 id="start-title">Documentation</h2>
    <a href="docs/introduction.html">Start with the introduction ${arrow}</a>
  </div>
  <div class="release">
    <div>
      <h3><a href="docs/basic-types.html">The language</a></h3>
      <p>Types, functions, chains, decisions and effects, one idea at a time, with programs that you can run.</p>
    </div>
    <div>
      <h3><a href="docs/introduction-to-the-kit.html">The Kit</a></h3>
      <p>The command that checks, runs and repairs a program. It also teaches the language to the agent that writes it.</p>
    </div>
    <div>
      <h3><a href="docs/first-web-service.html">Services on PostgreSQL</a></h3>
      <p>From a rule in Aiv to a web service that encrypts its records and knows who may read each field.</p>
    </div>
    <div>
      <h3><a href="docs/kernel.html">Modules</a></h3>
      <p>Everything that a program can call, with its types and its effects.</p>
    </div>
    <div>
      <h3><a href="docs/trust-and-known-limits.html">Known limits</a></h3>
      <p>What Aiv does not check for you. Nobody has audited its security.</p>
    </div>
    <div>
      <h3><a href="docs/what-counts-as-an-assumption.html">Assumptions</a></h3>
      <p>What we think and have not shown yet, kept apart from the guides.</p>
    </div>
  </div>
</section>

<section class="latest" aria-labelledby="latest-title">
  <div class="wrap">
    <div class="intro">
      <h2 id="latest-title">What’s new in Aiv</h2>
      <div class="links">
        <a href="docs/changelog.html">Changelog ${arrow}</a>
        <a href="version-notes.html">Version notes ${arrow}</a>
      </div>
    </div>
    <div class="release">
      <div class="release-id">
        <h3>${version}</h3>
        <span>${escape(homeRelease.status)}</span>
        <time datetime="${date}">${day(date)}</time>
      </div>
      <div>
        <h3>Security by default and pages written in Aiv</h3>
        <p>This is the first stable version since 0.2.0. A service keeps its records encrypted, and with its people in the database, what is about a person is encrypted with a key of their own. An operator can erase somebody by destroying that key. The contracts say who may read each field, and <code>aivk walk</code> looks for people who learn one in another way. Pages and forms are written in Aiv and hold no script of the program. <code>aivk check</code> judges what a person who hears a page gets from it. AI agents wrote it.</p>
      </div>
      <div>
        <h3>Limits</h3>
        <p>Aiv has had no security audit, and nobody outside the project has reviewed this version. Use it only with data that you can afford to lose.</p>
        <p>A program cannot yet find records by a field or page through a large list, remove a record, or add a field that the records of before need. The version after this one may not open what this one stores.</p>
        <p><a href="docs/trust-and-known-limits.html">All known limits ${arrow}</a></p>
      </div>
    </div>
  </div>
</section>
<section class="wrap home-research" id="research" aria-labelledby="featured-title">
  <div class="intro">
    <h2 id="featured-title">Research</h2>
    <a href="research.html">About the research ${arrow}</a>
  </div>
  ${pilot ? feature('featured-study') : ''}
</section>`
}

function pagination(label) {
  return `<nav class="pagination" aria-label="${label}" hidden>
    <button type="button" class="previous" aria-label="Previous page"><span aria-hidden="true">←</span> Previous</button>
    <label>Page <select aria-label="Go to page"></select> of <span class="pages"></span></label>
    <button type="button" class="next" aria-label="Next page">Next <span aria-hidden="true">→</span></button>
  </nav>`
}

function research({ pilot }) {
  return `<section class="archive" id="research" aria-labelledby="research-title">
<div class="wrap">
  <div class="intro"><h1 id="research-title">Research</h1></div>
  <div class="about">
    <p>A research report tells one piece of research that was done before a part of Aiv was built. It states the problem, what other languages and systems do about it, the research questions, the method and the models that investigated, the findings with their evidence, the design that follows with the alternatives that were rejected, the threats to validity, the open questions and the references.</p>
    ${pilot ? '<p>Branching Stories is a study of another kind. It measures what authoring cost in six stacks. It is an interim report, and it does not name its models.</p>' : ''}
    <p>The questions that each version answered are in the <a href="version-notes.html">version notes</a>.</p>
  </div>
  ${papers}
  ${pilot ? feature('branching-stories') : ''}
</div>
</section>`
}

function notes({ versions, topics, entries }) {
  // A version has a section only when it has a note.
  const order = Object.keys(versions).filter(version => entries.some(item => item.version === version))
  const dates = [...new Set(order.map(version => versions[version]))]
  return `<section class="archive" id="notes" aria-labelledby="notes-title">
<div class="wrap">
  <div class="intro">
    <h1 id="notes-title">Version notes</h1>
    <a href="#method">${info} How to read the results</a>
  </div>
  <form role="search" aria-label="Filter version notes" hidden autocomplete="off">
    <label class="search">${search}<span class="sr">Search version notes</span><input id="query" type="search" placeholder="Search version notes…" maxlength="120"></label>
    <label><span class="sr">Date</span><select id="date"><option value="">All dates</option>${options(dates,day)}</select></label>
    <label><span class="sr">Version</span><select id="version"><option value="">All versions</option>${options(order)}</select></label>
    <label><span class="sr">Topic</span><select id="topic"><option value="">All topics</option>${options(topics)}</select></label>
  </form>
  <div class="results-bar" id="results" tabindex="-1">
    <div class="status">
      <span role="status"><span id="count">${entries.length} notes · ${order.length} versions</span><span class="sr" id="range"></span></span>
      <button hidden id="clear" type="button">Clear filters</button>
    </div>
    ${pagination('Pages of notes')}
  </div>
  <p id="empty" hidden>No matching notes. Try a different term or clear the filters.</p>
  ${order.map(v => section(v, versions[v], entries.filter(item => item.version === v))).join('\n')}
  ${pagination('Pages of notes at end of results')}
</div>
</section>
<section id="method" class="wrap">
  <h2>How to read the results</h2>
  <div>
    <h3>Dates and scope</h3>
    <p>Dates identify version snapshots. A trial may have run on another day. Each note answers a question about the product with a trial with an author, a comparison with a measured difference, or a probe of what the compiler and the Kit catch and miss. A version without one has no section. A single run can support several notes. Counts across releases can overlap.</p>
    <h3>Words in the notes</h3>
    <p>An author is the AI agent that writes or changes a program in a trial. The Kit is <code>aivk</code>, the command-line tool of Aiv. A lesson is the text that teaches an author one part of the language. An edition was a numbered version of the syntax, and Aiv now has a single syntax. A code such as P007 or T001 identifies one diagnostic of the compiler or the Kit.</p>
    <h3>What was measured</h3>
    <p>Open a note for its method, limits and original evidence. A replay checks a saved answer, including any failed attempts. It adds no new author submission. Source tokens, repair effort and full session costs measure different things. A general cost advantage remains unproven.</p>
    <h3>Reproducing a result</h3>
    <p>Follow the changelog of the version and use the matching compiler, inputs and test conditions. Commands through 0.2.0-dev.11 are historical. The book and tour here come from version ${Object.keys(versions)[0]}. Tagged release assets may differ.</p>
    <div class="actions">
      <a href="Aiv.html#principles">Design principles ${out}</a>
      <a href="Aiv.html#evidence">Evidence ${out}</a>
      <a href="Aiv.html#changelog">Version history ${out}</a>
    </div>
  </div>
</section>
`
}

export function render(page, data) {
  const version = Object.keys(data.versions)[0]
  const { title, description, body } = {
    home: {
      title: 'Aiv · A language for coding agents',
      description: 'Explore Aiv, an experimental language for coding agents. Read the documentation, the latest changes and the research behind them.',
      body: () => home(version, data.versions[version], data.pilot, data.example)
    },
    research: {
      title: 'Research · Aiv',
      description: 'Read the research behind Aiv, with the method, the results and the limits of each study.',
      body: () => research(data)
    },
    notes: {
      title: 'Version notes · Aiv',
      description: 'Search the version notes of Aiv by date, version and topic. Each one answers a question about the product, with its method and limits.',
      body: () => notes(data)
    }
  }[page]
  return `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <meta name="description" content="${description}">
  <title>${title}</title>
  <link rel="icon" href="data:,">
  <link rel="stylesheet" href="site.css">
  ${siteStyles()}
  <script defer src="archive.js"></script>
</head>
<body id="top" data-page="${page}">
<a class="skip" href="#main">Skip to content</a>
${siteHeader(page)}
<main id="main">
${body()}
</main>
<footer><div class="wrap">
  <a href="index.html" class="brand" aria-label="Aiv home">Aiv</a>
  <a href="version-notes.html">Version notes</a>
  <a href="docs/trust-and-known-limits.html">Known limits</a>
  <a href="https://github.com/adnumaro/aivlang">Licence: Apache 2.0</a>
  <a href="Aiv.html#current">Product book</a>
  <a href="SHA256SUMS" download>SHA-256 checksums</a>
  <a href="#top">Back to top ↑</a>
</div></footer>
</body></html>\n`
}
