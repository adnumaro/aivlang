import { siteHeader, siteStyles } from './shell.mjs'

// Review the highlights in home() whenever this version or its changelog entry changes.
export const homeRelease = {
  version: '0.3.0-dev.51',
  status: 'Development build',
  notesDigest: 'f1924b1f11e36097905f0724b8d9d242cc01e437ae6cbf5fde457f8cef9caa12'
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

const uiResearch = `<article id="ui-research" class="feature">
  <svg width="112" height="98" viewBox="0 0 112 98" fill="none" stroke="#146858" stroke-width="2" aria-hidden="true">
    <g fill="#f3faf5"><rect x="5" y="20" width="42" height="58" rx="4"/><rect x="65" y="20" width="42" height="58" rx="4"/></g>
    <path d="M5 32H47M65 32H107M12 41H34M72 41H94M12 49H40M72 49H100"/>
    <path d="M27 65H85" stroke="#b44922" stroke-dasharray="4 4"/>
    <circle cx="22" cy="65" r="5" fill="#b44922" stroke="none"/><circle cx="90" cy="65" r="5" fill="#b44922" stroke="none"/>
  </svg>
  <div>
    <div class="meta"><strong>Research</strong><time datetime="2026-12-29">29 Dec 2026</time><span>0.3.0</span></div>
    <h3><a href="./ui-research/index.html">From a design to an application ${arrow}</a></h3>
    <p>How the UI of Aiv was researched: two audits, 59 ideas and two design studies by different models with the same brief. Agents rebuilt two designs in Aiv, and all 54 screenshots matched. The author refused one complete proposal on the way.</p>
    <p class="interim"><strong>Open</strong> A command that compares a design with a page, the parts of a form field and a style library are planned for 0.3.1.</p>
  </div>
</article>`

const dataSecurity = `<article id="data-security" class="feature">
  <svg width="112" height="98" viewBox="0 0 112 98" fill="none" stroke="#146858" stroke-width="2" aria-hidden="true">
    <rect x="6" y="14" width="46" height="70" rx="6" fill="#f3faf5"/>
    <path d="M14 30H34M14 49H34M14 68H34"/>
    <path d="M52 26H100M52 34H66Q74 34 78 40L82 45Q85 49 91 49H100"/>
    <path d="M52 68H76M82 60V76" stroke="#b44922"/>
    <g fill="#f3faf5"><circle cx="100" cy="26" r="5"/><circle cx="100" cy="49" r="5"/></g>
    <circle cx="100" cy="68" r="6" fill="#b44922" stroke="none"/>
  </svg>
  <div>
    <div class="meta"><strong>Paper</strong><time datetime="2026-12-29">29 Dec 2026</time><span>0.3.0</span></div>
    <h3><a href="./data-security/index.html">Who learns what · Data security ${arrow}</a></h3>
    <p>An AI agent writes the program, and nobody reviews its code. How can the data of the people who use it stay protected? Five independent reports, 140 ideas, experiments, and four attacks by a second model before a version went out.</p>
    <p class="interim"><strong>Limits</strong> Nobody outside the project has checked it, and no cryptographer has read the format.</p>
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
      <p>In this program <code>main</code> calls a function that prints, but the first line of <code>main</code> does not say so. Aiv refuses the program before it runs, and the message shows where the problem is.</p>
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
        <h3>A number that tells nobody of a hidden change</h3>
        <p>Whoever reads a record gets a number with it and sends it back with a change. That number now counts what its reader could see, in JSON, in lists, on pages, in forms and in receipts. So somebody who reads one field of a record no longer notices how often the rest changes, and a hidden change is no reason to refuse another one. Where a form asks for approvals, editors have the number of the owner. Somebody whose token was removed gets the pages of a visitor, also if the browser still has the cookie. A namespace with its people in the database that an earlier version deployed does not open any more, and no command brings its records over. AI agents wrote it.</p>
      </div>
      <div>
        <h3>Limits</h3>
        <p>Where several people change lists inside a record, or documents, the number counts every version and is the same for everybody, so whoever reads a part sees how often the rest changes. Where a form asks for approvals, editors see from their number that something has changed which they do not read. How long an answer takes still says whether a record is there whose key somebody has, and roughly how long a hidden text in it is. In a service with several kinds of record a button with <code>html.disabled</code> is not in the page if its operation refuses now, so it cannot show as out of use there. A rule that reads a number from <code>html.data</code> needs Chrome 133, Firefox 155 or Safari 27.3, and an older browser leaves the rule out. Nobody has written a whole design again with the new words. No command erases a person yet, and once one does, an older copy of a row of <code>keys</code> undoes it unnoticed. Nobody checks whether an answer to <code>about.whom</code> is true. A rule that demands a field which can go refuses every later change of that record. After a leak the numbers of people stay, so whoever had the root key and a copy knows whose they are. Whoever writes the tables can give somebody back an earlier name, or put back a session that has ended until its time is over, and nobody notices either. Without the table <code>keys</code> nobody opens a record, not even with the key of the operator, so every backup of the database has to hold it. An old key of the operator and the row of <code>keys</code> from before open later copies too, until <code>aivk migrate --leaked</code>. After a leak the key behind <code>actor</code> and <code>author</code> stays, so whoever had it still finds out who is behind one. The time in the history of roles comes from the clock of the computer of the service. Nobody has measured <code>aivk migrate --leaked</code> with this format, and nobody outside the project has looked at the format. <code>aivk walk</code> finds only what its values show, so its silence proves nothing. It does not see how long an answer takes, how long it is, or whether a record exists, and it does not look into outside services, publications, documents and lists inside a record. The service does not stop a program that tells somebody a field, and <code>aivk serve</code> starts a program from its sources without looking. A change is about one record, so a stock and an order cannot change together. A list has the order of creation and no search, nothing can be removed, and an operation gets at most 100 records. After a change of who sees a kind or of its names, <code>aivk grants</code> holds the service while it reads all its records. Publications, queues, lists inside a record, documents and several databases need a service with one kind of record. Nobody has opened a menu or a dialog in Firefox or Safari, and Safari before 26.2 and Firefox before 144 open a dialog without blocking the page behind it. Both parts of a private key lie in one file, and whoever reads it can approve. To sign and to check an approval, Erlang/OTP needs OpenSSL 3.5 or newer. PostgreSQL as it is installed agrees to a classical key exchange, and the Kit only says so unless the setting insists. A case does not see the view that chooses a page, nor who gets a form. No independent author has written a case. A site that the contract lists for images learns whatever the program writes into the address of an image. A link that somebody presses takes its address along, with whatever the program wrote into it. No trial has shown yet whether a model writes its next view with named parts after it has read what a build says. The Kit still stops with an internal error at an empty first argument, as in <code>Heading( , title)</code>. In a program of 8,000 equations, one check of a missing bracket with twelve possible places, one of them right, took 7.4 seconds, and 2.0 seconds without the mistake, on a computer with other work. A build writes the correction, so the next check takes the shorter time again. The style of a page is free CSS, and nothing checks contrast or whether a part shows. What <code>aivk judge</code> works out was compared with Chromium only, and not with Firefox, Safari or a screen reader. <code>aivk walk</code> makes up the records that it walks with, so its <code>OK</code> does not prove that a site is right. Nobody has run the pages of a service over a real network or under load. Every build compiles all modules of a program again, because the Kit does not keep the compiled modules of an earlier build, and each <code>aivk run</code> builds the program. Compiling now needs more memory: 227 MB instead of 73 for a project of 300 modules on a computer with 10 cores. A service with <code>owned</code> and lists inside a record keeps its people in the file of the operator. A change of its key makes the service refuse every request while it runs, for about two minutes with a million small records in one run and longer with more versions, and a role that somebody made with a leaked key stays after it. Somebody who can change the tables and has an old copy of a row can put back a token or a role that was removed, and a new key ends that only for the copies made before it. If somebody changes a table or a function while a service runs, so that a statement returns other types, up to four requests can fail, one on each of its connections to the database. Nobody has tried a service behind a connection pooler. A type annotation that its equation needs still costs one more inference of that equation on every check. In Erlang, the rows of a decision with a condition such as <code>x &gt; 1</code> are still one inside another, and 4,900 of them take 3.0 seconds to build. The type checker still reads every decision as one <code>case</code> inside another for each row, so the time of <code>aivk check</code> grows faster than the number of rows, and the Kit refuses a decision with about 5,000 rows or more. When it builds for Linux ARM64, the Kit refuses a decision with 510 or more rows such as <code>x == 1</code>. The limits in the notes of 0.3.0-dev.31 to 0.3.0-dev.49 still hold, except those about Aiv UI and those that the notes of this version name as repaired. Among them: each fault that the audit of 0.3.0-dev.31 found was corrected by the agent that found it, and nobody else reviewed the corrections. Nobody outside the project has audited Aiv.</p>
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
    <p>A research page tells one process of research, development and innovation in the manner of a paper. It states the models, the prompts or requirements and the decisions of the author, the references, the method, the results and what failed. A process gets its page once its decisions are finished, accepted and part of a version of Aiv.</p>
    ${pilot ? '<p>Branching Stories is older than this rule. It is an interim report, and it does not name its models.</p>' : ''}
    <p>The questions that each version answered are in the <a href="version-notes.html">version notes</a>.</p>
  </div>
  ${uiResearch}
  ${dataSecurity}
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
    <p>Follow the changelog of the version and use the matching compiler, inputs and test conditions. Commands through 0.2.0-dev.11 are historical. The book and tour here come from the ${Object.keys(versions)[0]} development snapshot. Tagged release assets may differ.</p>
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
  <a href="Aiv.html#current">Product book</a>
  <a href="Aiv-tour.html#tour-hello">Language tour</a>
  <a href="Aiv.html#archive">Source archive</a>
  <a href="SHA256SUMS" download>SHA-256 checksums</a>
  <a href="#top">Back to top ↑</a>
</div></footer>
</body></html>\n`
}
