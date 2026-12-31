// Run every program of the documentation, then write one HTML file per page.
// Usage: node docs/guide/build.mjs [--check | --live | --publish | --to DIRECTORY]. It needs just build and Erlang.
// --live runs the examples that need a service, with Docker, and records that they passed.
// --to writes the pages to an empty directory. The build of the site uses it.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync} from 'node:fs';
import {extname, join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {escape, renderCurrent} from './markdown.mjs';
import {refusePrivate, refusePrivateOutput} from '../../pages/terms.mjs';
import {siteHeader, siteStyles} from '../../pages/shell.mjs';
import {aivk, checkExamples, declaration, each, extract, kits, library, needsLive, programs, refused, signature, source, commanded} from './run.mjs';

const root = fileURLToPath(new URL('../../', import.meta.url));
const here = join(root, 'docs/guide');
const [mode, stage, ...rest] = process.argv.slice(2);
const checkOnly = mode === '--check', live = mode === '--live', publish = mode === '--publish';
assert(!rest.length && (mode === '--to' ? stage : !stage && (!mode || checkOnly || live || publish)), 'Usage: node docs/guide/build.mjs [--check | --live | --publish | --to DIRECTORY]');
if (publish) {
  const sources = ['docs/guide', 'pages/shell.mjs', 'pages/versions.json', 'Cargo.toml', 'CHANGELOG.md',
    'docs/research/principles.md', 'docs/research/product.md'];
  assert(refusePrivate(root, sources), 'Publication requires a search. AIV_PRIVATE_TERMS cannot be none.');
}
// The Pages package has its own theme and manifest. Neither an author preview
// nor a separate Docs publication may replace a part of that package.
const target = stage ?? join(root, 'pages/build', publish ? 'docs' : 'guide');
const read = file => readFileSync(join(root, file), 'utf8');
const version = read('Cargo.toml').match(/\[workspace\.package\]\s+version\s*=\s*"([^"]+)"/)[1];
const slug = title => title.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');

// The changelog of the project, from the first version of this series. Its links lead to the files of this version.
function changelog() {
  const series = version.match(/^\d+\.\d+/)[0], dates = JSON.parse(read('pages/versions.json'));
  const files = `https://github.com/adnumaro/aivlang/blob/v${version}/`;
  const entries = read('CHANGELOG.md').split(/^(?=## )/m).filter(entry => entry.startsWith(`## ${series}.`));
  assert(entries.length, 'CHANGELOG.md has no entry for ' + series);
  return `# Changelog for Aiv ${series}\n\nWhat changed in each version of Aiv ${series}, starting with the latest. ` +
    `Earlier versions are in the [complete changelog](${files}CHANGELOG.md). ` +
    'What we asked and measured for a version is in the [version notes](../version-notes.html).\n\n' +
    entries.join('').replace(/^## (\S+)$/gm, (line, name) => dates[name] ? `${line} (${dates[name]})` : line)
      // Preserve the release history without sending readers back to retired guides.
      .replace(/\[([^\]]+)\]\(docs\/research\/(?:README|tour)\.md(?:#[^)]*)?\)/g, '$1')
      .replace(/\]\((?!https?:)/g, '](' + files);
}

const problems = [];
const pages = new Map();
const menu = JSON.parse(read('docs/guide/menu.json'));
for (const [tab, groups] of Object.entries(menu)) {
  for (const [group, items] of groups) for (const [id, title] of items) {
    assert(/^[a-z0-9-]+$/.test(id) && !pages.has(id), 'Bad or repeated page ' + id);
    const file = join(here, tab, id + '.md');
    pages.set(id, {id, title, tab, group: group || (tab === 'modules' ? 'Modules' : 'Pages'),
      source: id === 'changelog' ? changelog() : readFileSync(file, 'utf8').replaceAll('{{version}}', version)});
  }
}
for (const tab of Object.keys(menu)) for (const file of readdirSync(join(here, tab))) {
  if (pages.get(file.replace(/\.md$/, ''))?.tab !== tab) problems.push(`${tab}/${file} is not in menu.json`);
}
const origins = ['principles', 'product'].map(name => read(`docs/research/${name}.md`)).join('\n').replaceAll('**', '');
const written = [...pages.values()];

async function kitOutput(args) {
  const {status, out, err} = await aivk(args);
  assert(status === 0 && out.trim(), `aivk ${args.join(' ')} failed. ${err}`);
  return out;
}
assert.equal((await kitOutput(['--version'])).trim(), 'aivk ' + version, 'Run just build. The Kit has another version');

// The page of a module explains each function under its name. The Kit supplies the rest,
// so the page cannot miss a function, invent one or show an old signature.
const kit = await library();
function describe(page) {
  if (!kit.has(page.title)) return problems.push(`${page.id}: the Kit has no module ${page.title}`);
  const {types, functions} = kit.get(page.title);
  const known = {Types: types, Functions: functions};
  const summary = [], seen = {Types: new Set(), Functions: new Set()};
  const parts = page.text.split(/^(?=## )/m).map(part => {
    const kind = part.match(/^## (Types|Functions)\n/)?.[1];
    if (!kind) return part;
    const rows = [`| ${kind} | Description |`, '|---|---|'];
    const text = part.replace(/^### (\S+)\n\n([\s\S]*?)(?=\n\n|\n*$(?![\s\S]))/gm, (_, name, first) => {
      const item = known[kind].get(name);
      if (!item) return problems.push(`${page.id} describes ${name}, which the Kit does not have`), '';
      seen[kind].add(name);
      const title = kind === 'Types' ? name + ' type' : name;
      rows.push(`| [\`${name}\`](#${slug(title)}) | ${first.replaceAll('\n', ' ').match(/^.*?\.(?=\s|$)/)?.[0] ?? first} |`);
      const code = kind === 'Types' ? declaration(name, item) : signature(name, item);
      const effects = item.effects?.map(effect => '`' + effect.replace(/<.+>/, '<NAME>') + '`').join(', ');
      return `### ${title}\n\n@@${page.blocks.push({kind: 'signature', code}) - 1}@@\n\n${first}${effects ? `\n\nEffect: ${effects}.` : ''}`;
    });
    summary.push(rows.join('\n'));
    return text;
  });
  for (const kind of ['Types', 'Functions']) for (const name of known[kind].keys())
    if (!seen[kind].has(name)) problems.push(`${page.id} does not describe ${name}`);
  const first = parts.findIndex(part => /^## (Types|Functions)\n/.test(part));
  if (first > 0) parts.splice(first, 0, '## Overview\n\n' + summary.join('\n\n') + '\n\n');
  page.text = parts.join('');
}

// Commands and diagnostics describe themselves. A page only puts them in groups, with lines such as
// `@commands new check` and `@diagnostics T`, and has to name every one of them.
const listing = command => kitOutput([...command, '--help']);
const commands = [...(await listing([])).split('Options:')[0].matchAll(/^  ([a-z][a-z-]*) /gm)].map(match => match[1]).filter(name => name !== 'help');
const sources = path => readdirSync(join(root, path), {recursive: true}).filter(file => extname(file) === '.rs').map(file => path + '/' + file);
const codes = new Map([...new Set(['tools/cli/src', 'compiler/transition/src', 'compiler/core/src', 'compiler/frontend/src'].flatMap(sources)
  .flatMap(file => Array.from(read(file).matchAll(/"([A-Z]{1,4}\d{2,3})"/g), match => match[1])))].sort().map(code => [code, null]));
await each(codes.keys(), async code => {
  const {status, out, err} = await aivk(['teach', '--error', code]);
  if (status === 1 && err.startsWith('C001 · Unknown diagnostic.')) return codes.delete(code);
  const explanation = out.split('\n').slice(1).join('\n').trim();
  assert(status === 0 && explanation, `aivk teach --error ${code} failed. ${err}`);
  codes.set(code, explanation);
});
// A page about a service names the checks of the repository that exercise it. They have to exist.
const recipes = new Set(Array.from(read('justfile').matchAll(/^([a-z][a-z0-9-]*)(?: [^:]*)?:/gm), match => match[1]));
function checks(page) {
  page.text = page.text.replace(/^@kit (\w+)\n\n?/m, (_, name) => {
    if (!kits[name]) problems.push(`${page.id} needs the unknown Kit ${name}`);
    for (const program of page.programs) program.kit = name;
    return '';
  });
  let names;
  page.text = page.text.replace(/^@checks (.+)$/m, (_, line) => (names = line.split(', '), `@@${page.blocks.push({kind: 'checks', code: line}) - 1}@@`));
  if (!names && ['Services on PostgreSQL', 'Experimental targets'].includes(page.group)) problems.push(`${page.id} names no check`);
  for (const name of names ?? []) if (name.startsWith('just ') ? !recipes.has(name.slice(5)) : !existsSync(join(root, name))) problems.push(`${page.id} names the check ${name}, which does not exist`);
}
async function group(page) {
  const found = {commands: new Set(), diagnostics: new Set()};
  const plain = code => `@@${page.blocks.push({kind: 'plain', code}) - 1}@@`;
  const lines = await Promise.all(page.text.split('\n').map(async line => {
    const [, kind, names] = line.match(/^@(commands|diagnostics) (.+)$/) ?? [];
    if (!kind) return line;
    const chosen = kind === 'commands' ? names.split(' ') : [...codes.keys()].filter(code => names.split(' ').some(start => code.startsWith(start) && /^\d/.test(code.slice(start.length))));
    for (const name of chosen) found[kind].has(name) ? problems.push(`${page.id} lists ${name} twice`) : found[kind].add(name);
    return (await Promise.all(chosen.map(async name => {
      if (kind === 'diagnostics') return `### ${name}\n\n${plain(codes.get(name))}`;
      const [about, usage] = (await listing([name])).trim().split(/\n\n(?=Usage: )/);
      return `### ${name}\n\n${plain(about)}\n\n@@${page.blocks.push({kind: 'signature', code: usage ?? ''}) - 1}@@`;
    }))).join('\n\n');
  }));
  page.text = lines.join('\n');
  for (const [kind, all] of [['commands', commands], ['diagnostics', [...codes.keys()]]]) if (found[kind].size) {
    const missing = all.filter(name => !found[kind].has(name)), extra = [...found[kind]].filter(name => !all.includes(name));
    if (missing.length || extra.length) problems.push(`${page.id} ${missing.length ? 'does not list ' + missing.join(' ') : 'lists unknown ' + extra.join(' ')}`);
  }
}

for (const page of written) {
  const {id, title, source} = page;
  if (!source.startsWith(`# ${title}\n`)) problems.push(`${id} does not start with its title in menu.json`);
  const {text, blocks, problems: found} = extract(id, source);
  Object.assign(page, {text, blocks});
  problems.push(...found);
  page.programs = programs(id, blocks, problems);
  if (title.startsWith('aiv/')) describe(page);
  await group(page);
  checks(page);
  // A quote repeats the project's own words. A note starts with a bold title instead.
  for (const [, quote] of page.text.matchAll(/^> (?!\*\*)(.+)$/gm))
    if (!origins.includes(quote.replaceAll('**', ''))) problems.push(`${id} quotes "${quote.slice(0, 40)}...", which is not in the principles`);
  // What we assume has pages of its own. The changelog keeps the words of its time.
  const hedge = page.group !== 'Assumptions' && id !== 'changelog' && page.text.match(/\b(unproven|probably|we (?:expect|hope|assume)|not (?:been )?measured|should be faster)\b/i);
  if (hedge) problems.push(`${id} says "${hedge[0]}". Move that statement to Assumptions`);
}

// A build skips the examples that passed before with this Kit and this runner. --check runs them all.
const list = written.flatMap(page => page.programs);
const digest = (...parts) => parts.reduce((hash, part) => hash.update(part), createHash('sha256')).digest('hex');
const same = digest(readFileSync(join(root, 'bin/aivk')), read('docs/guide/run.mjs'));
const memory = join(root, 'pages/build/guide-passed.json');
const passed = new Set(!checkOnly && existsSync(memory) ? JSON.parse(readFileSync(memory, 'utf8')) : []);
// The examples with a live service ran with this version, or somebody has to run them again.
const services = list.filter(needsLive);
const stamp = item => digest(version, JSON.stringify(item.kit ? item : item.steps));
const recorded = JSON.parse(read('docs/guide/live.json'));
for (const item of services) if (!recorded.includes(stamp(item)) && !live) problems.push(`${item.at} has examples with a service or another Kit that did not run with this version. Use just guide-live`);
const {counts, now, problems: failures} = await checkExamples(list, {live, passed, keyFor: text => digest(same, text)});
problems.push(...failures);
mkdirSync(join(root, 'pages/build'), {recursive: true});
writeFileSync(memory, JSON.stringify([...now]));

function highlight(code) {
  const token = /f?"(?:\\.|[^"\\])*"|\b(?:case|if|as)\b|\b[A-Z]\w*|^[a-z]\w*|\b[a-z]\w*(?=\()|\b\d\w*(?:\.\d+)?|\|>|->|<>|==|!=|&&|\|\||[<>]=?\.?|[!=]/gm;
  let html = '', start = 0;
  for (const {0: text, index} of code.matchAll(token)) {
    const kind = /^f?"/.test(text) ? 'string' : /^[A-Z\d]/.test(text) ? 'value' : /^(case|if|as)$|^\W/.test(text) ? 'keyword' : 'call';
    html += escape(code.slice(start, index)) + `<span class="${kind}">${escape(text)}</span>`;
    start = index + text.length;
  }
  return html + escape(code.slice(start));
}
const pre = html => `<pre tabindex="0"><code>${html}</code></pre>`;
// A message quotes a line of the program and puts a ^ below it. Both stay together on a narrow screen.
const quote = html => html.replace(/^ *\|.*\n *\| *\^.*$/gm, '<span class="quote">$&</span>');
const caption = text => `<div class="file">${escape(text)}</div>`;
function example(blocks, i) {
  const {kind, name, code} = blocks[i];
  const result = (label, text) => `<div class="result ${label === 'Refused' ? 'refused' : ''}"><span>${label}</span>${text === undefined ? '' : pre(quote(escape(text)))}</div>`;
  if (kind === 'checks') return `<p class="checks">Checks in the repository for this page: ${code.split(', ').map(name => `<code>${escape(name)}</code>`).join(', ')}</p>`;
  if (kind === 'plain') return `<p>${escape(code)}</p>`;
  if (kind === 'signature') return `<div class="signature">${pre(highlight(code))}</div>`;
  if (['output', 'input', 'built'].includes(kind)) return '';
  if (kind === 'toml' && !name) return `<div class="example">${caption('aiv.toml')}${pre(escape(code))}</div>`;
  if (name) return `<div class="example">${caption(kind === 'aiv' ? source(name) : name)}${pre(kind === 'aiv' ? highlight(code) : escape(code))}</div>`;
  if (commanded(kind)) return `<div class="example">${pre(escape(code))}${blocks[i + 1]?.kind === 'output' ? result('Output', blocks[i + 1].code) : ''}</div>`;
  if (kind === 'values') return `<div class="example">${pre(highlight(code))}${result('All true')}</div>`;
  if (kind === 'types') return `<div class="example types"><pre tabindex="0"><code>${code.split('\n').map(line => line.split(/ {2,}/))
    .map(([value, type]) => `<span>${highlight(value)}</span><i>${escape(type)}</i>`).join('\n')}</code></pre></div>`;
  if (kind === 'sh' || kind === 'forms') return `<div class="example">${pre(escape(code))}</div>`;
  const input = blocks[i + 1]?.kind === 'input' ? blocks[i + 1].code : undefined;
  const next = i + (input === undefined ? 1 : 2), output = blocks[next]?.code ?? '';
  const built = blocks[next + 1]?.kind === 'built' ? result('The file after aivk build', blocks[next + 1].code) : '';
  const label = refused(output) ? 'Refused' : output.startsWith('OK · ') ? 'aivk check' : 'Output';
  return `<div class="example">${pre(highlight(code))}${input === undefined ? '' : result('Input', input)}${result(label, output)}${built}</div>`;
}

for (const page of written) {
  const {body} = renderCurrent(page.text, href => {
    if (/^https:\/\//.test(href) || href === '../version-notes.html') return href;
    const [found, id, anchor] = href.match(/^([a-z0-9-]*)(?:\.md)?(?:#(.+))?$/) ?? [];
    if (!found) problems.push(`${page.id} links to ${href}, which is no page. Use PAGE.md or an https address`);
    page.links = [...page.links ?? [], [id || page.id, anchor, href]];
    return (id && id !== page.id ? id + '.html' : '') + (anchor ? '#' + anchor : '');
  }, 'x');
  // A type and a function can share a name. The link of the type says which one it is.
  page.body = body.replace(/(<h3 id="x-[a-z-]+-type">\S+) type/g, '$1').replaceAll('id="x-', 'id="').replaceAll('href="#x-', 'href="#')
    .replaceAll('<blockquote><p><strong>', '<blockquote class="note"><p><strong>')
    .replace(/<p[^>]*>@@(\d+)@@<\/p>/g, (_, i) => example(page.blocks, +i));
  page.anchors = new Set(Array.from(page.body.matchAll(/ id="([^"]+)"/g), match => match[1]));
  page.sections = [];
  for (const [, marks, title] of page.text.matchAll(/^(##|###) (.+)$/gm)) {
    const section = {title: title.replaceAll('`', '').replace(/^(\S+) type$/, '$1'), href: `${page.id}.html#${slug(title)}`, children: []};
    if (marks === '##') page.sections.push(section);
    else if (page.tab === 'modules') page.sections.at(-1).children.push(section);
  }
}
for (const {id, links = []} of written) for (const [to, anchor, href] of links) {
  const page = pages.get(to);
  if (!page || anchor && !page.anchors.has(anchor)) problems.push(`${id} links to ${href}, which does not exist`);
}
if (problems.length) {
  console.error(problems.join('\n'));
  process.exit(1);
}

const chevron = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg>';
function entry({title, href, children}, current, open) {
  const mark = current ? ' aria-current="page"' : '';
  if (!children.length) return `<li><a href="${href}"${mark}>${escape(title)}</a></li>`;
  return `<li><div><a href="${href}"${mark}>${escape(title)}</a><button type="button" aria-expanded="${open}" aria-label="Sections of ${escape(title)}">${chevron}</button></div>` +
    `<ul${open ? '' : ' hidden'}>${children.map(child => entry(child)).join('')}</ul></li>`;
}
function sidebar(page) {
  const first = {pages: 'introduction.html', modules: 'kernel.html'};
  const tabs = Object.keys(menu).map(tab =>
    `<a href="${first[tab]}" data-tab="${tab}"${tab === page.tab ? ' aria-current="true"' : ''}>${tab}</a>`).join('');
  const lists = Object.entries(menu).map(([tab, groups]) => `<div class="list" id="tab-${tab}"${tab === page.tab ? '' : ' hidden'}>` +
    groups.map(([group, items]) => `<section>${group ? `<h2>${group}</h2>` : ''}<ul>` + items.map(([id, title]) => {
      const item = pages.get(id);
      return entry({title, href: id + '.html', children: item.sections}, id === page.id, id === page.id);
    }).join('') + '</ul></section>').join('') + '</div>').join('');
  return `<aside id="menu"><div class="name"><p><a href="introduction.html">Documentation</a><span>v${version}</span></p>
<button type="button" id="menu-open" aria-expanded="false" aria-controls="menu-lists">Menu</button></div>
<div id="menu-lists"><div class="tabs">${tabs}</div>
<label class="filter" hidden><span class="sr">Filter the menu</span><input type="search" placeholder="Filter pages and sections" autocomplete="off"></label>
<nav aria-label="Documentation">${lists}</nav><p id="menu-none" hidden>Nothing in the menu has that name.</p></div></aside>`;
}

const html = new Map(written.map((page, i) => {
  const near = [written[i - 1], written[i + 1]].map(other => other?.tab === page.tab ? other : null);
  const [before, after] = near.map((other, n) => other
    ? `<a href="${other.id}.html"><small>${n ? 'Next' : 'Previous'}</small>${escape(other.title)}</a>` : '<span></span>');
  return [page.id + '.html', `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${escape(page.title)} · Aiv</title>
<link rel="icon" href="data:,">
${siteStyles()}
<link rel="stylesheet" href="guide.css">
<script defer src="guide.js"></script>
</head>
<body>
<a class="skip" href="#main">Skip to content</a>
${siteHeader('docs')}
<div class="frame">
${sidebar(page)}
<main id="main" class="${page.tab}">
<p class="trail">${escape(page.group)}</p>
${page.body}
<nav class="near" aria-label="Previous and next page">${before}${after}</nav>
</main>
</div>
</body></html>
`];
}));
if (!checkOnly) {
  for (const name of ['guide.css', 'guide.js']) html.set(name, readFileSync(join(here, name)));
  if (publish) assert(refusePrivateOutput(html), 'Publication requires a search of the generated documentation.');
  if (!stage) rmSync(target, {recursive: true, force: true});
  mkdirSync(target, {recursive: true});
  for (const [name, text] of html) writeFileSync(join(target, name), text);
}
if (live) writeFileSync(join(here, 'live.json'), JSON.stringify(services.map(stamp), null, 2) + '\n');
console.log(`OK · ${pages.size} pages · ${counts.run} examples run with aivk ${version} · ${counts.cached} cached · ${counts.shared} repeated · ${counts.deferred} require --live`);
