// Build this standalone edition with Node and Git. No network, installed modules or compiler required.
import {isUtf8} from 'node:buffer';
import {execFileSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {existsSync, lstatSync, readFileSync, realpathSync, writeFileSync} from 'node:fs';
import {join, posix} from 'node:path';
import {fileURLToPath} from 'node:url';
import {escape, renderCurrent, snippet} from './current.mjs';

const root = realpathSync(fileURLToPath(new URL('../../../', import.meta.url)));
const docs = 'docs/research', portal = docs + '/portal';
const output = join(root, docs, 'Aiv.html'), checksum = join(root, docs, 'Aiv.sha256');
const sha = data => createHash('sha256').update(data).digest('hex');
const json = data => JSON.stringify(data).replaceAll('<', '\\u003c');
const mode = process.argv[2] ?? '--build';
if (process.argv.length > 3 || !['--build', '--check', '--brief'].includes(mode)) {
  throw Error('Usage: node docs/research/portal/pack.mjs [--check | --brief]');
}

const groups = [
  ['project', 'Project files', ''],
  ['src', 'Compiler and tools', 'src/'],
  ['runtime', 'Runtime', 'runtime/'],
  ['examples', 'Applications', 'examples/'],
  ['tests', 'Tests', 'tests/'],
  ['core', 'Core libraries and fixtures', 'core/'],
  ['bench', 'Experiments and evidence', 'bench/'],
  ['portal', 'Guide tools', portal + '/'],
  ['lab', 'Archived lab', docs + '/lab/'],
  ['gleam', 'Archived prototype', docs + '/precursor/'],
  ['chapters', 'Documentation', 'docs/'],
];

function permitted(path) {
  if (!path.includes('/')) return ['.gitignore', 'AGENTS.md', 'Cargo.toml', 'Cargo.lock', 'README.md', 'justfile'].includes(path);
  if (!/^(src|tests|examples|runtime|bench|docs|core)\//.test(path)) return false;
  if (path === docs + '/Aiv.html' || path === docs + '/Aiv.sha256') return false;
  if (path.endsWith('.html') && !path.startsWith(portal + '/')) return false;
  if (/(^|\/)(?:\.(?!gitignore$)|_build\/|deps\/|vendor\/|node_modules\/|target\/|dist\/|logs?\/|tmp\/|cache\/|output\/)/i.test(path)) return false;
  if (path.includes('/build/') && !path.startsWith('core/compiler/src/build/')) return false;
  // Compiler snapshots use words such as "private" for language features.
  if (/^core\/compiler\/src\/.*\/snapshots\/aiv_core__[a-z0-9_]+\.snap$/.test(path)) return true;
  if (/(^|[/. _-])(local|private|secrets?|credentials?|passwords?|api[_-]?keys?|access[_-]?tokens?|id_rsa|pem|p12|pfx|key|env|backup)([/. _-]|$)/i.test(path)) {
    // This checked-in shell fragment locates the runtime libraries.
    return path === 'runtime/postgres/env';
  }
  return /(?:^|\/)(?:justfile|LICENCE|\.gitignore)$|\.(?:aivl|args|cpp|css|csv|erl|escript|ex|exs|gleam|go|hrl|html|js|json|jsonl|lock|md|mjs|mts|prediction|proto|rs|sh|sha256|snap|sql|patch|toml|txt)$/.test(path);
}

function inventory() {
  const paths = execFileSync('git', ['ls-files', '-z', '--cached', '--others', '--exclude-standard'], {
    cwd: root, encoding: 'utf8', maxBuffer: 16 * 1024 * 1024,
  }).split('\0');
  const files = new Map();
  for (const path of [...new Set(paths.filter(permitted))].sort()) {
    const absolute = join(root, path);
    if (!lstatSync(absolute, {throwIfNoEntry: false})?.isFile() || realpathSync(absolute) !== absolute) continue;
    const bytes = readFileSync(absolute);
    if (bytes.includes(0) || !isUtf8(bytes)) continue;
    const text = bytes.toString();
    const check = path === 'core/hexpm/src/tests.rs' ? text.replaceAll('access-token-abc', '') : text;
    if (/-----BEGIN [A-Z ]*PRIVATE KEY-----|\b(?:AKIA[A-Z0-9]{16}|gh[pousr]_[A-Za-z0-9]{30,})\b/i.test(check)
        || /\b(?:password|secret|api[_-]?key|access[_-]?token)["']?\s*[:=]\s*["'][^\s"']{6,}["']/i.test(check)
        || /:\/\/(?!user:password@127\.0\.0\.1:port\/)[^:\s/@]+:[^$\s/@]+@[a-z0-9]/i.test(check)) {
      throw Error(`Possible credential in ${path}. Review before packaging.`);
    }
    files.set(path, text);
  }
  return files;
}

const files = inventory();
function read(path) {
  if (!files.has(path)) throw Error(`Required guide input missing or excluded: ${path}`);
  return files.get(path);
}
const asset = name => read(`${portal}/${name}`);
const data = path => JSON.parse(read(path + '.json'));
const version = read('Cargo.toml').match(/\[workspace\.package\]\s+version\s*=\s*"([\w.-]+)"/)?.[1];
if (!version) throw Error('Missing workspace version in Cargo.toml');
const markdown = read(docs + '/current.md');

// Preserve existing permalinks, including short hashed anchors for long core fixture names.
function sourceId(path) {
  if (path.startsWith('core/')) return 'core-' + sha(path).slice(0, 20);
  return 'source-' + path.replace(/[^\w]+/g, '-').replace(/^-/, '');
}
const paths = [...files.keys()].filter(path => path !== portal + '/history.html');
const sourceIds = new Set(paths.map(sourceId));
if (sourceIds.size !== paths.length) throw Error('Duplicate source anchors');

function link(href) {
  if (/^https?:\/\//.test(href) || href.startsWith('#')) return href;
  const [file, fragment] = href.split('#');
  const path = files.has(file) || file.startsWith('/') ? file.replace(/^\//, '') : posix.join(docs, file);
  if (path === docs + '/Aiv.html') return '#' + (fragment || 'current');
  if (path === docs + '/current.md') return fragment ? '#current-' + fragment : '#current';
  if (path.endsWith('/')) {
    const [group] = groups.find(([, , prefix]) => prefix === path) ?? [];
    if (group) return '#group-' + group;
    const entry = ['README.md', 'aiv.toml', 'Cargo.toml', 'protocol.txt'].find(name => files.has(path + name));
    if (entry) return '#' + sourceId(path + entry);
  }
  if (!files.has(path) || !sourceIds.has(sourceId(path))) throw Error(`Unresolved link in current.md: ${href}`);
  return '#' + sourceId(path);
}

function currentChapter() {
  const {contents, body} = renderCurrent(markdown, link);
  return `<article id="current" data-label="Aiv today" tabindex="-1">
<header class="trail"><span>Current edition <i>/</i> Aiv ${version}</span>${contents}</header>
${body}
<div class="original"><a href="#${sourceId(docs + '/current.md')}">Embedded Markdown source</a><button type="button" class="js print">Print chapter</button></div>
<footer><a href="#archive"><small>Inspect</small>Source and evidence →</a><a href="#handoff"><small>Historical archive</small>Through dev.11 →</a></footer>
</article>`;
}

function sourceChapter() {
  const sections = new Map(groups.map(([key]) => [key, []]));
  for (const path of paths) {
    const [key] = groups.find(([, , prefix]) => prefix && path.startsWith(prefix)) ?? groups[0];
    const label = ['chapters', 'lab', 'gleam', 'bench'].includes(key) && path !== docs + '/current.md'
      ? 'Current copy · Earlier results and commands are retired' : 'Source and evidence';
    sections.get(key).push(`<details data-path="${escape(path)}" id="${sourceId(path)}" data-label="${label}"><summary>${escape(path)}</summary>${snippet(read(path), label)}</details>`);
  }
  const body = groups.filter(([key]) => sections.get(key).length).map(([key, title]) =>
    `<section class="files" id="group-${key}"><h2>${title} <small>${sections.get(key).length}</small></h2>\n${sections.get(key).join('\n')}\n</section>`);
  return `<article id="archive" data-label="Source and evidence" tabindex="-1">
<header class="trail"><span>Current edition <i>/</i> Aiv ${version}</span><a href="#current">Aiv today</a></header>
<h1>Source and evidence</h1>
<p class="intro">Open any text file from this edition offline. Search the guide to find a phrase inside a file. Use the filter below to narrow the list by path.</p>
<p>Links from the historical archive open the <strong>current copy</strong> of each available file. Earlier results and commands are retired. See <a href="#current">Aiv today</a> for current instructions.</p>
<div class="archivebar js"><label for="locate">Filter ${paths.length} files by path</label><input id="locate" placeholder="Try effects.rs, compiler, tests or .aivl…" type="search"><span id="matches" role="status"></span></div>
${body.join('\n')}
</article>`;
}

function history() {
  const releases = new Map(data(docs + '/releases').entries.map(entry => [entry.id, entry]));
  const retired = `<div class="retired"><span><strong>Historical archive through dev.11</strong> · Results and commands are retired.</span><a href="#current">Aiv today →</a></div>`;
  return asset('history.html').replaceAll('{{retired}}', retired)
    .replace(/\{\{(tests|changes)-(\d+)\}\}/g, (_, field, id) => {
      const entry = releases.get(Number(id));
      if (field === 'tests') return '<ol>' + entry.tests.map(test => `<li>${escape(test)}</li>`).join('') + '</ol>';
      const list = Object.entries(entry.changes).map(([path, change]) =>
        `<li><a href="#${sourceId(path)}">${escape(path)}</a> · ${escape(change)}</li>`);
      return `<ul class="change-list">${list.join('')}</ul>`;
    })
    .replace(/<a href="#((?:source|core)-[^"]+)">([\s\S]*?)<\/a>/g, (_, id, text) =>
      sourceIds.has(id) ? `<a href="#${id}" title="Open the current copy">${text}</a>`
        : `<span class="omitted" title="Historical file outside this edition">${text}</span>`);
}

function navigation(archive) {
  let menu = `<section><h2>Current edition</h2><a href="#current">Aiv today<i>${version}</i></a><a href="#archive">Source and evidence</a>`;
  let previousGroup;
  for (const [, id, title, group] of archive.matchAll(/<article id="([^"]+)" data-label="([^"]+)" data-group="([^"]+)"/g)) {
    if (group !== previousGroup) {
      menu += `</section><section><h2 class="archive-title">Archive · ${group.replace('Research archive', 'Research')}</h2>`;
      previousGroup = group;
    }
    const play = id === 'scenario' ? '<i class="play" aria-hidden="true">▷</i>' : '';
    menu += `<a href="#${id}">${title}${play}</a>\n`;
  }
  return menu + '</section>';
}

// These are the historical inputs consumed by the interactive exhibits.
const trials = [
  'results', 'mutations', 'workflow/results', 'workflow/speed', 'workflow/indexed',
  'agents/results', 'durable/results', 'runs/dev4/speed', 'onboarding/results', 'native/results',
  'native_validation/witness', 'rooms/results', 'rooms/boundary', 'luna/results', 'topics/results',
  'inputs/results', 'layout/results',
  ...['dev6', 'dev7'].flatMap(run => ['paired', 'recovery', 'native', 'speed', 'indexed', 'results']
    .map(name => `runs/${run}/${name}`)),
];
const lab = name => data(`${docs}/lab/${name}`);
const archive = history();
const page = {
  version,
  summary: json({document: 'Aiv product guide', source_version: version, start: '#current', files: paths.length, archived_through: '0.2.0-dev.11'}),
  menu: navigation(archive),
  body: [currentChapter(), archive, sourceChapter()].join('\n'),
  css: ['style', 'diagrams', 'review', 'guide', 'benchmarks'].map(name => asset(name + '.css')).join('\n'),
  src: ['app', 'diagrams', 'review', 'guide', 'benchmarks', 'delivery', 'trials'].map(name => asset(name + '.js')).join('\n'),
  benchdata: json(Object.fromEntries(trials.map(name => [name, data('bench/' + name)]))),
  lab: json({
    pilot: lab('pilot/results'), protocols: lab('protocols'), acceptance: lab('acceptance'),
    sizes: lab('context').results.map(r => [r.auxiliary_modules, r.authorized_functions, r.context_json, r.context_latency.median_ms]),
  }),
};
const html = asset('base.html').replace(/\{\{(\w+)\}\}/g, (_, key) => {
  if (!Object.hasOwn(page, key)) throw Error(`Unknown template field: ${key}`);
  return page[key];
});
const ids = new Set();
for (const [, id] of html.matchAll(/<[^<>]+?\sid="([^"]+)"/g)) {
  if (ids.has(id)) throw Error(`Duplicate HTML id: ${id}`);
  ids.add(id);
}
for (const [, anchor] of html.matchAll(/<a [^<>]*?href="#([^"]+)"/g)) {
  if (!ids.has(anchor)) throw Error(`Unresolved internal link: #${anchor}`);
}

const digest = `${sha(html)}  Aiv.html\n`;
const matches = (file, content) => existsSync(file) && readFileSync(file, 'utf8') === content;
if (mode === '--check') {
  if (!matches(checksum, digest) || (existsSync(output) && !matches(output, html))) {
    throw Error('Guide differs from the checkout. Run node docs/research/portal/pack.mjs and review the changes.');
  }
} else if (mode === '--brief') {
  if (!existsSync(output)) writeFileSync(output, html);
  const intro = markdown.split(/^```diagram\b/m, 1)[0].trimEnd();
  console.log(intro + '\n\nRead docs/research/current.md for the complete current guide.');
} else {
  if (!matches(output, html)) writeFileSync(output, html);
  if (!matches(checksum, digest)) writeFileSync(checksum, digest);
}
if (mode !== '--brief') {
  console.log(`Aiv ${version} · ${paths.length} files · ${mode === '--check' ? 'verified' : 'built'}\n${digest.trim()}`);
}
