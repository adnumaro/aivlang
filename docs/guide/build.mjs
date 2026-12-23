// Run every program of the documentation, then write one HTML file per page.
// Usage: node docs/guide/build.mjs [--check]. It needs just build and Erlang.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync} from 'node:fs';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {escape, renderCurrent} from '../research/portal/current.mjs';
import {figure} from '../../pages/render.mjs';
import {siteHeader, siteStyles} from '../../pages/shell.mjs';

const root = fileURLToPath(new URL('../../', import.meta.url));
const here = join(root, 'docs/guide');
const target = join(root, 'pages/build/aivlang/docs');
const kit = join(root, 'bin/aivk');
const checkOnly = process.argv[2] === '--check';
assert(process.argv.length === (checkOnly ? 3 : 2), 'Usage: node docs/guide/build.mjs [--check]');
const read = file => readFileSync(join(root, file), 'utf8');
const version = read('Cargo.toml').match(/\[workspace\.package\]\s+version\s*=\s*"([^"]+)"/)[1];
const slug = title => title.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');

const problems = [];
const pages = new Map();
const menu = JSON.parse(read('docs/guide/menu.json'));
for (const [tab, groups] of Object.entries(menu)) {
  for (const [group, items] of groups) for (const [id, title] of items) {
    assert(/^[a-z0-9-]+$/.test(id) && !pages.has(id), 'Bad or repeated page ' + id);
    const file = join(here, tab, id + '.md');
    pages.set(id, {id, title, tab, group: group || (tab === 'modules' ? 'Modules' : 'Pages'),
      source: existsSync(file) ? readFileSync(file, 'utf8').replaceAll('{{version}}', version) : null});
  }
}
for (const tab of Object.keys(menu)) for (const file of readdirSync(join(here, tab))) {
  if (pages.get(file.replace(/\.md$/, ''))?.tab !== tab) problems.push(`${tab}/${file} is not in menu.json`);
}
const written = [...pages.values()].filter(page => page.source);

// Take the fenced blocks out before the Markdown is rendered. An aiv block is a whole
// program and the output block after it is what the Kit prints.
const fence = /^```([a-z]*)\n([\s\S]*?)\n```$/gm;
for (const page of written) {
  const {id, title, source} = page;
  if (!source.startsWith(`# ${title}\n`)) problems.push(`${id} does not start with its title in menu.json`);
  page.blocks = [];
  page.text = source.replace(fence, (_, kind, code) => `@@${page.blocks.push({kind, code}) - 1}@@`);
  for (const [i, block] of page.blocks.entries()) {
    const at = `${id}, block ${i + 1}`;
    if (!['aiv', 'output', 'values', 'sh'].includes(block.kind)) problems.push(`${at} has the unknown kind "${block.kind}"`);
    if (block.kind === 'output' && !(page.blocks[i - 1]?.kind === 'aiv' && page.text.includes(`@@${i - 1}@@\n\n@@${i}@@`)))
      problems.push(`${at} does not follow a program`);
    if (block.kind === 'aiv' && page.blocks[i + 1]?.kind !== 'output') problems.push(`${at} does not show its output`);
  }
  // What we assume has pages of its own.
  const hedge = page.group !== 'Assumptions' && page.text.match(/\b(unproven|probably|we (?:expect|hope|assume)|not (?:been )?measured|should be faster)\b/i);
  if (hedge) problems.push(`${id} says "${hedge[0]}". Move that statement to Assumptions`);
}

function run(args, input) {
  return new Promise((resolve, reject) => {
    const env = {PATH: process.env.PATH, HOME: process.env.HOME, LANG: 'en_US.UTF-8', ERL_FLAGS: '+S 2:2'};
    const child = spawn(kit, args, {env, timeout: 45000});
    let out = '', err = '';
    child.stdout.on('data', data => out += data);
    child.stderr.on('data', data => err += data);
    child.on('error', reject);
    child.on('close', status => resolve({status, out, err}));
    child.stdin.on('error', () => {});
    child.stdin.end(input);
  });
}
assert.equal((await run(['--version'], '')).out.trim(), 'aivk ' + version, 'Run just build. The Kit has another version');

const programs = written.flatMap(({id, blocks}) => blocks.flatMap(({kind, code}, i) => {
  const at = `${id}, block ${i + 1}`;
  if (kind === 'values') {
    const rows = code.split('\n').map((line, n) => `  !(${line}) -> print("line ${n + 1} is not True")`);
    return [{at, source: ['main!Print =', ...rows, '  _ -> print("ok")', ''].join('\n'), expected: 'ok'}];
  }
  return kind === 'aiv' && blocks[i + 1]?.kind === 'output' ? [{at, source: code + '\n', expected: blocks[i + 1].code}] : [];
}));
const queue = [...programs];
await Promise.all(Array.from({length: 4}, async () => {
  for (let next; next = queue.shift();) {
    const {at, source, expected} = next;
    const {status, out, err} = await run(['single'], source);
    // A refusal starts with its code. The page shows its first lines, or the start of the first one.
    const refusal = /^[A-Z]+\d+ · /.test(expected);
    if (refusal ? status === 0 || !err.startsWith(expected) : status !== 0 || out !== expected + '\n')
      problems.push(`${at} printed something else\n${(out + err).trimEnd().replace(/^/gm, '    ')}`);
  }
}));

function highlight(code) {
  const token = /f?"(?:\\.|[^"\\])*"|\b(?:case|let|if|as)\b|\b[A-Z]\w*|^[a-z]\w*|\b[a-z]\w*(?=\()|\b\d\w*(?:\.\d+)?|\|>|->|<>|==|!=|&&|\|\||[<>]=?\.?|[!=]/gm;
  let html = '', start = 0;
  for (const {0: text, index} of code.matchAll(token)) {
    const kind = /^f?"/.test(text) ? 'string' : /^[A-Z\d]/.test(text) ? 'value' : /^(case|let|if|as)$|^\W/.test(text) ? 'keyword' : 'call';
    html += escape(code.slice(start, index)) + `<span class="${kind}">${escape(text)}</span>`;
    start = index + text.length;
  }
  return html + escape(code.slice(start));
}
const pre = html => `<pre tabindex="0"><code>${html}</code></pre>`;
function example(blocks, i) {
  const {kind, code} = blocks[i], next = blocks[i + 1];
  if (kind === 'output') return '';
  if (kind === 'aiv') {
    const label = /^[A-Z]+\d+ · /.test(next?.code) ? 'Refused' : 'Output';
    return `<div class="example">${pre(highlight(code))}<div class="result ${label.toLowerCase()}"><span>${label}</span>${pre(escape(next?.code ?? ''))}</div></div>`;
  }
  return `<div class="example">${pre(kind === 'values' ? highlight(code) : escape(code))}${kind === 'values' ? '<div class="result"><span>All true</span></div>' : ''}</div>`;
}

// The beliefs are ordinary sections in the source. The first one is the starting point of the others.
function beliefs(html) {
  return html.replace(/(<h2 id="what-aiv-believes">[\s\S]*?)(<h3[\s\S]*?)(?=<h2)/, (_, intro, rest) => {
    const [first, ...others] = rest.split(/(?=<h3)/).map(text => `<section>${text}</section>`);
    return `${intro}<div class="premise">${first}${figure()}</div><div class="beliefs">${others.join('')}</div>`;
  });
}
for (const page of written) {
  const {body} = renderCurrent(page.text, href => {
    if (/^https:\/\//.test(href) || href === '../research.html') return href;
    const [, id, anchor] = href.match(/^([a-z0-9-]*)(?:\.md)?(?:#(.+))?$/) ?? [];
    page.links = [...page.links ?? [], [id || page.id, anchor, href]];
    return (id && id !== page.id ? id + '.html' : '') + (anchor ? '#' + anchor : '');
  }, 'x');
  page.body = beliefs(body.replaceAll('id="x-', 'id="').replaceAll('href="#x-', 'href="#'))
    .replace(/<p[^>]*>@@(\d+)@@<\/p>/g, (_, i) => example(page.blocks, +i));
  page.anchors = new Set(Array.from(page.body.matchAll(/ id="([^"]+)"/g), match => match[1]));
  page.sections = [];
  for (const [, marks, title] of page.text.matchAll(/^(##|###) (.+)$/gm)) {
    const section = {title: title.replaceAll('`', ''), href: `${page.id}.html#${slug(title)}`, children: []};
    if (marks === '##') page.sections.push(section);
    else if (page.tab === 'modules') page.sections.at(-1).children.push(section);
  }
}
for (const {id, links = []} of written) for (const [to, anchor, href] of links) {
  const page = pages.get(to);
  if (!page?.source || anchor && !page.anchors.has(anchor)) problems.push(`${id} links to ${href}, which does not exist`);
}
if (problems.length) {
  console.error(problems.join('\n'));
  process.exit(1);
}

const chevron = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg>';
function entry({title, href, children}, current, open) {
  if (!href) return `<li class="todo"><span title="Not written yet">${escape(title)}</span></li>`;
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
      return entry({title, href: item.source && id + '.html', children: item.sections ?? []}, id === page.id, id === page.id);
    }).join('') + '</ul></section>').join('') + '</div>').join('');
  return `<aside id="menu"><div class="name"><p><a href="introduction.html">Documentation</a><span>v${version}</span></p>
<button type="button" id="open" aria-expanded="false" aria-controls="lists">Menu</button></div>
<div id="lists"><div class="tabs">${tabs}</div>
<label class="filter" hidden><span class="sr">Filter the menu</span><input type="search" placeholder="Filter pages and sections" autocomplete="off"></label>
<nav aria-label="Documentation">${lists}</nav><p id="none" hidden>Nothing in the menu has that name.</p></div></aside>`;
}
// shortcut: this rewrites the header of the other pages, until the whole site links here.
const header = siteHeader('pilot').replace(' aria-current="location"', '')
  .replace(/<a href="[^"]*Aiv-tour[\s\S]*?Product book<\/a>/, '<a href="introduction.html" aria-current="page">Docs</a>');
assert(header.includes('>Docs</a>'), 'The header of the site has changed');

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
${header}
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
  rmSync(target, {recursive: true, force: true});
  mkdirSync(target, {recursive: true});
  for (const [name, text] of html) writeFileSync(join(target, name), text);
  for (const name of ['guide.css', 'guide.js']) writeFileSync(join(target, name), readFileSync(join(here, name)));
}
console.log(`OK · ${written.length} of ${pages.size} pages written · ${programs.length} programs run with aivk ${version}`);
