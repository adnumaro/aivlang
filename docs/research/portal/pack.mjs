// Build this standalone edition with Node and Git. No network or installed modules.
// A build also needs bin/aivk, which refuses a book that holds a private term.
import {isUtf8} from 'node:buffer';
import {execFileSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {existsSync, lstatSync, readFileSync, realpathSync, writeFileSync} from 'node:fs';
import {join, posix} from 'node:path';
import {fileURLToPath} from 'node:url';
import {Script} from 'node:vm';
import {escape, renderCurrent, snippet} from './current.mjs';
import {renderTour} from './tour.mjs';
import {marker, refusePrivate, refusePrivateOutput} from './terms.mjs';

const root = realpathSync(fileURLToPath(new URL('../../../', import.meta.url)));
const docs = 'docs/research', portal = docs + '/portal';
const output = join(root, docs, 'Aiv.html'), checksum = join(root, docs, 'Aiv.sha256');
const tourOutput = join(root, docs, 'Aiv-tour.html'), tourChecksum = join(root, docs, 'Aiv-tour.sha256');
const sha = data => createHash('sha256').update(data).digest('hex');
const json = data => JSON.stringify(data).replaceAll('<', '\\u003c');
const mode = process.argv[2] ?? '--build';
if (!(mode === '--read' ? [4,5].includes(process.argv.length)
    : process.argv.length <= 3 && ['--build', '--check', '--brief', '--list'].includes(mode))) {
  throw Error('Usage: pack.mjs [--check | --brief | --list | --read CHAPTER [HEADING]]');
}

// One chapter registry feeds navigation, offline extraction and agent prompts.
const chapters = [
  ['Start here', 'current', 'Aiv today'],
  ['Start here', 'handoff', 'Agent handoff'],
  ['Start here', 'status', 'Delivery status'],
  ['Start here', 'roadmap', 'Roadmap'],
  ['Start here', 'release', 'Release readiness'],
  ['Design', 'workspace', 'Workspace and packages'],
  ['Start here', 'changelog', 'Changelog', 'CHANGELOG.md'],
  ['Design', 'principles', 'Admission criteria'],
  ['Design', 'diagrams', 'Architecture'],
  ['Design', 'decisions', 'Design decisions', docs + '/choices.md'],
  ['Design', 'ideas', 'Ideas to explore'],
  ['Design', 'use-cases', 'Use cases'],
  ['Design', 'specification', 'Publication requirements'],
  ['Design', 'advice', 'Product decisions'],
  ['Build', 'setup', 'Get started', 'README.md'],
  ['Build', 'starter', 'Start a web application'],
  ['Build', 'linux', 'Linux distribution'],
  ['Build', 'arm64', 'Freestanding Linux ARM64'],
  ['Build', 'external', 'Gleam and Elixir packages'],
  ['Build', 'tour', 'Language tour'],
  ['Build', 'language', 'Language reference', docs + '/reference.md'],
  ['Build', 'operations', 'Typed operations'],
  ['Build', 'impact', 'Review a change'],
  ['Build', 'protocol', 'Single-use handles'],
  ['Run', 'access', 'Identity and access'],
  ['Run', 'issuer', 'Online issuer'],
  ['Run', 'publication', 'Publication races'],
  ['Run', 'web', 'Typed HTTP services'],
  ['Run', 'record-operations', 'Typed record operations', docs + '/records.md'],
  ['Run', 'collection', 'List accessible records'],
  ['Run', 'owned', 'Create private records'],
  ['Run', 'related', 'Related collections'],
  ['Run', 'collaboration', 'Collaborative editing'],
  ['Run', 'documents', 'Independent documents'],
  ['Run', 'indexes', 'Authenticated document pages'],
  ['Run', 'repartition', 'Split and roll back'],
  ['Run', 'shards', 'PostgreSQL placement'],
  ['Run', 'rebalance', 'Online project moves'],
  ['Run', 'bundle', 'Deploy a single executable'],
  ['Run', 'transport', 'HTTPS and PostgreSQL TLS'],
  ['Run', 'terms', 'Private terms'],
  ['Run', 'outbound', 'Outbound calls and unknown outcomes'],
  ['Run', 'contracts', 'Contracts that somebody else approves'],
  ['Run', 'storage', 'Storage and audit'],
  ['Run', 'dispatch', 'Delivery and recovery'],
  ['Run', 'followers', 'Follower inboxes'],
  ['Run', 'observability', 'Observability'],
  ['Evidence', 'independent', 'Independent acceptance'],
  ['Evidence', 'evidence', 'Application trials'],
  ['Evidence', 'authors', 'Cold author trials', 'bench/cold/README.md'],
  ['Evidence', 'escapes', 'What passing tests missed'],
  ['Evidence', 'innovation', 'Research and controls'],
  ['Evidence', 'beam', 'BEAM compatibility', 'bench/beam/README.md'],
  ['Evidence', 'measurements', 'Earlier baselines'],
  ['Evidence', 'records', 'Verification history', docs + '/changelog.md'],
].map(([group, id, label, file = docs + '/' + id + '.md']) => ({group, id, label, file}));
const byFile = new Map(chapters.map(c => [c.file,c]));
const byId = new Map(chapters.map(c => [c.id,c]));
if (byFile.size !== chapters.length || byId.size !== chapters.length) throw Error('Repeated live chapter');
const version = readFileSync(join(root, 'Cargo.toml'), 'utf8').match(/\[workspace\.package\]\s+version\s*=\s*"([\w.-]+)"/)?.[1];
if (!version) throw Error('Missing workspace version in Cargo.toml');

function chapterText(chapter) {
  const name = join(root,chapter.file);
  if (!lstatSync(name).isFile() || realpathSync(name) !== name) throw Error('Expected regular file for ' + chapter.id);
  return readFileSync(name,'utf8');
}
const markdown = chapterText(byId.get('current'));
const intro = markdown.split(/^\x60\x60\x60diagram\b/m, 1)[0].trimEnd();
const unreleased = /^## Unreleased$/m.test(chapterText(byId.get('changelog')));
if (unreleased !== intro.includes('**Unreleased work')) throw Error('Sync unreleased changes in the briefing and changelog.');
if (!intro.includes('**' + version + ' ·')) throw Error('Update the version in current.md');
function selectSection(body, section) {
  const search = '## ' + section.toLowerCase();
  const candidates = body.split(/(?=^## )/m).filter(part => part.toLowerCase().startsWith(search));
  // dev.1 is an exact release, even when dev.10 through dev.19 exist too.
  const exact = candidates.filter(part => part.split('\n', 1)[0].toLowerCase() === search);
  const matches = exact.length ? exact : candidates;
  return matches.length === 1 ? matches[0].trimEnd() + '\n' : null;
}
if (mode === '--brief') {
  console.log(intro + '\n\nUse just chapters to select one chapter or just docs to rebuild the offline book.');
  process.exit(0);
}
if (mode === '--list') {
  for (const {id,group,label} of chapters) console.log(id.padEnd(14) + group + ' · ' + label);
  process.exit(0);
}
if (mode === '--read') {
  const chapter = byId.get(process.argv[3]);
  if (!chapter) {
    console.error('Unknown chapter. Choose one from just chapters.');
    process.exit(2);
  }
  const body = chapterText(chapter);
  const section = process.argv[4];
  if (!section) process.stdout.write(body);
  else {
    const result = selectSection(body, section);
    if (!result) {
      console.error('Use a unique heading prefix. Available headings\n' + [...body.matchAll(/^## (.+)$/gm)].map(m=>m[1]).join('\n'));
      process.exit(2);
    }
    process.stdout.write(result);
  }
  process.exit(0);
}
const groups = [
  ['project', 'Project files', ''],
  ['cli', 'Kit integration tests', 'tools/cli/tests/'],
  ['tools', 'Developer tools', 'tools/'],
  ['backends', 'Compiler backends', 'backends/'],
  ['packages', 'Official packages', 'packages/'],
  ['runtime', 'Runtime', 'runtime/'],
  ['packaging', 'Distribution', 'packaging/'],
  ['examples', 'Applications', 'examples/'],
  ['tests', 'Tests', 'tests/'],
  ['compiler', 'Compiler and fixtures', 'compiler/'],
  ['bench', 'Experiments and evidence', 'bench/'],
  ['portal', 'Guide tools', portal + '/'],
  ['lab', 'Archived lab', docs + '/lab/'],
  ['gleam', 'Archived prototype', docs + '/precursor/'],
  ['chapters', 'Documentation', 'docs/'],
];

function permitted(path) {
  if (path === '.github/workflows/linux.yml' || path === 'packaging/kit.sh') return true;
  if (path === 'tools/web-standards/review.jq') return true;
  if (!path.includes('/')) return [
    '.gitignore', 'AGENTS.md', 'Cargo.toml', 'Cargo.lock', 'build.rs', 'README.md', 'CONTRIBUTING.md',
    'CODE_OF_CONDUCT.md', 'SECURITY.md', 'CHANGELOG.md', 'LICENSE', 'NOTICE', 'justfile',
  ].includes(path);
  if (/^packaging\/linux\/(?:Dockerfile(?:\.dockerignore)?|[a-z-]+\.sh)$/.test(path)) return true;
  if (!/^(tools|tests|examples|runtime|bench|docs|compiler|backends|packages)\//.test(path)) return false;
  if ([output,checksum,tourOutput,tourChecksum].includes(join(root,path))) return false;
  if (path.endsWith('.html') && !path.startsWith(portal + '/')) return false;
  if (/(^|\/)(?:\.(?!gitignore$)|_build\/|deps\/|vendor\/|node_modules\/|target\/|dist\/|logs?\/|tmp\/|cache\/|output\/)/i.test(path)) return false;
  if (path.includes('/build/') && !path.startsWith('compiler/core/src/build/')) return false;
  // Compiler snapshots use words such as "private" for language features.
  if (/^compiler\/core\/src\/.*\/snapshots\/aiv_core__[a-z0-9_]+\.snap$/.test(path)) return true;
  if (/(^|[/. _-])(local|private|secrets?|credentials?|passwords?|api[_-]?keys?|access[_-]?tokens?|id_rsa|pem|p12|pfx|key|env|backup)([/. _-]|$)/i.test(path)) {
    return false;
  }
  return /(?:^|\/)(?:justfile|LICENCE|\.gitignore)$|\.(?:aivl|args|cpp|css|csv|erl|escript|ex|exs|form|gleam|go|hrl|html|js|json|jsonl|lock|md|mjs|mts|prediction|proto|rs|seal|sh|sha256|shape|snap|sql|patch|toml|txt)$/.test(path);
}

function inventory() {
  const paths = execFileSync('git', ['ls-files', '-z', '--cached', '--others', '--exclude-standard'], {
    cwd: root, encoding: 'utf8', maxBuffer: 16 * 1024 * 1024,
  }).split('\0');
  return [...new Set(paths.filter(permitted))].sort().filter(path => {
    const absolute = join(root, path);
    return lstatSync(absolute, {throwIfNoEntry: false})?.isFile() && realpathSync(absolute) === absolute;
  });
}

function contents(paths) {
  const files = new Map();
  for (const path of paths) {
    const bytes = readFileSync(join(root, path));
    if (bytes.includes(0) || !isUtf8(bytes)) continue;
    const text = bytes.toString();
    const check = path === 'compiler/hexpm/src/tests.rs' ? text.replaceAll('access-token-abc', '')
      : path === 'tools/cli/tests/advice.rs' ? text.replaceAll("password=" + "'argon2id'", '') : text;
    if (/-----BEGIN [A-Z ]*PRIVATE KEY-----|\b(?:AKIA[A-Z0-9]{16}|gh[pousr]_[A-Za-z0-9]{30,})\b/i.test(check)
        || /\b(?:password|secret|api[_-]?key|access[_-]?token)["']?\s*[:=]\s*["'][^\s"']{6,}["']/i.test(check)
        || /:\/\/(?!user:password@127\.0\.0\.1:port\/)[^:\s/@]+:[^$\s/@]+@[a-z0-9]/i.test(check)) {
      throw Error(`Possible credential in ${path}. Review before packaging.`);
    }
    files.set(path, text);
  }
  return files;
}

const sources = inventory();
// First, because a later error can print a path or a line of a source.
const searched = mode === '--build' && refusePrivate(root, sources);
const files = contents(sources);
function read(path) {
  if (!files.has(path)) throw Error(`Required guide input missing or excluded: ${path}`);
  return files.get(path);
}
const asset = name => read(`${portal}/${name}`);
const tour = renderTour(read,version);
const data = path => JSON.parse(read(path + '.json'));
// Preserve existing permalinks, including short hashed anchors for long core fixture names.
function sourceId(path) {
  path = path.replace(/^compiler\/core\//, 'core/compiler/').replace(/^compiler\//, 'core/').replace(/^backends\/beam\//, 'core/erlang-generation/').replace(/^tools\/cli\/(src|tests)\//, '$1/');
  if (path.startsWith('core/')) return 'core-' + sha(path).slice(0, 20);
  return 'source-' + path.replace(/[^\w]+/g, '-').replace(/^-/, '');
}
const paths = [...files.keys()].filter(path => path !== portal + '/history.html');
const folders = new Set(paths.map(path => posix.dirname(path)));
const sourceIds = new Set(paths.map(sourceId));
if (sourceIds.size !== paths.length) throw Error('Duplicate source anchors');

// A frozen chapter and the changelog can still cite a withdrawn file. Keep their references
// on the last release that shipped those files, outside current navigation.
const withdrawn = new Set([
  'docs/research/ui.md', 'docs/research/savia.md', 'docs/research/ssr.md', 'packages/ui/src/ui.aivl',
  'tools/cli/tests/grant_upgrade.rs', 'tools/cli/tests/fixtures/document_frames.escript'
]);
function link(href, origin) {
  if (/^https?:\/\//.test(href) || href.startsWith('#')) return href;
  const [file, fragment] = href.split('#');
  const path = file.startsWith('/') ? file.slice(1) : posix.join(posix.dirname(origin), file);
  if (withdrawn.has(path) && (origin === 'CHANGELOG.md' || /^# .+\n\n> \*\*Frozen at /.test(read(origin))))
    return 'https://github.com/adnumaro/aivlang/blob/f49f97c0d90e9cd02fc9ee21b28b78e095b9d0a9/' + path + (fragment ? '#' + fragment : '');
  if (path === docs + '/Aiv.html') return '#' + (fragment || 'current');
  if (path === docs + '/Aiv-tour.html') return '#' + (fragment || 'tour');
  const chapter = byFile.get(path);
  if (chapter) return '#' + chapter.id + (fragment ? '-' + fragment : '');
  // The documentation has pages of its own. The archive holds only their Markdown.
  const page = path.match(/^docs\/guide\/(?:pages|modules)\/([a-z0-9-]+)\.md$/)?.[1];
  if (page && files.has(path)) return `https://aiv-lang.github.io/aiv/docs/${page}.html` + (fragment ? '#' + fragment : '');
  if (path.endsWith('/') || folders.has(path)) {
    const folder = path.endsWith('/') ? path : path + '/';
    const [group] = groups.find(([, , prefix]) => prefix === folder) ?? [];
    if (group) return '#group-' + group;
    const entry = ['README.md', 'aiv.toml', 'Cargo.toml', 'protocol.txt'].find(name => files.has(folder + name));
    if (entry) return '#' + sourceId(folder + entry);
  }
  if (!files.has(path) || !sourceIds.has(sourceId(path))) throw Error(`Unresolved link in ${origin}: ${href}`);
  return '#' + sourceId(path);
}

function chapterPage({id, file, group, label}, index) {
  if (id === 'tour') return tour.book;
  // Keep the GitHub markup in the source listing and expand the examples in the offline chapter.
  const source = read(file);
  const markdown = file === 'README.md'
    ? source
      .replace(/^<p align="center"><img src="pages\/aiv-integrated\.svg" [^>]+><\/p>$/m, '')
      .replace(/^<details>\n<summary>[^<]+<\/summary>\n([\s\S]*?)^<\/details>$/gm, '$1')
    : source;
  const {contents, body} = renderCurrent(markdown, href => link(href, file), id);
  // A frozen chapter names its own version under the title.
  const current = /^# .+\n\n> \*\*Frozen at /.test(read(file)) ? '' : ` <i>/</i> Aiv ${version}`;
  const next = chapters[index+1] ?? {id:'archive',label:'Source and evidence'};
  const previous = chapters[index-1] ?? {id:'archive',label:'Source and evidence'};
  const briefing = id === 'handoff' ? '<details class="entry"><summary>Copy the current briefing</summary>' + snippet(intro, 'Agent briefing') + '</details>' : '';
  return `<article id="${id}" data-live data-label="${label}" tabindex="-1">
<header class="trail"><span>${group}${current}</span>${contents}</header>
${body}${briefing}
<div class="original"><a href="#${sourceId(file)}">Embedded Markdown source</a><button type="button" class="js print">Print chapter</button></div>
<footer><a href="#${previous.id}"><small>Previous</small>← ${previous.label}</a><a href="#${next.id}"><small>Next</small>${next.label} →</a></footer>
</article>`;
}

function sourceChapter() {
  const sections = new Map(groups.map(([key]) => [key, []]));
  for (const path of paths) {
    const [key] = groups.find(([, , prefix]) => prefix && path.startsWith(prefix)) ?? groups[0];
    const label = byFile.get(path)?.label ?? (['chapters', 'lab', 'gleam'].includes(key)
      ? 'Background material · Check its date' : 'Source and evidence');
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
  return asset('history.html')
    .replace(/(id="|href="#)([a-z_-]+)(")/g, (original, start, id, end) =>
      byId.has(id) && id !== 'current' ? start + 'legacy-' + id + end : original)
    .replaceAll('{{retired}}', retired)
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
  let menu = '', previousGroup;
  for (const {id, group, label} of chapters) {
    if (group !== previousGroup) {
      menu += (previousGroup ? '</section>' : '') + `<section><h2>${group}</h2>`;
      previousGroup = group;
    }
    menu += `<a href="#${id}">${label}${id === 'current' ? '<i>' + version + '</i>' : ''}</a>`;
  }
  const old = [...archive.matchAll(/<article id="([^"]+)" data-label="([^"]+)" data-group="([^"]+)"/g)];
  menu += `<a href="#archive">Source and evidence</a></section><details id="legacy"><summary>Through dev.11 · ${old.length} chapters</summary>`;
  previousGroup = null;
  for (const [, id, title, group] of old) {
    if (group !== previousGroup) {
      menu += `<h2 class="archive-title">${group}</h2>`;
      previousGroup = group;
    }
    menu += `<a href="#${id}">${title}</a>\n`;
  }
  return menu + '</details>';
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
const releases = [...read('CHANGELOG.md').matchAll(/^## ([0-9][\w.-]*)$/gm)].map(m=>m[1]);
if (releases[0] !== version || new Set(releases).size !== releases.length)
  throw Error('Sync changelog with Cargo.toml before publication.');
// The first version identifies the current build. A preview or an older
// guide link elsewhere in the chapter cannot stand in for the final release.
// The chapters under Build and Run stay at the version that their first lines name.
for (const id of ['roadmap', 'status', 'setup']) {
  const declared = read(byId.get(id).file).match(/\b\d+\.\d+\.\d+(?:-[\w-]+(?:\.[\w-]+)*)?\b/)?.[0];
  if (declared !== version) throw Error('Review the version in ' + id);
}
for (const release of [...releases, ...data(docs + '/releases').entries.map(entry => entry.version)]) {
  if (!releases.includes(release) || !selectSection(read('CHANGELOG.md'), release)?.startsWith('## ' + release + '\n'))
    throw Error('Expected one changelog chapter for ' + release);
}
const page = {
  version,
  terms: '{{terms}}',
  summary: json({document: 'Aiv product guide', source_version: version, unreleased, start: '#current', briefing: intro, chapters, files: paths.length, archived_through: '0.2.0-dev.11'}),
  menu: navigation(archive),
  body: [...chapters.map(chapterPage), archive, sourceChapter()].join('\n'),
  css: ['style', 'diagrams', 'review', 'guide', 'benchmarks','tour'].map(name => asset(name + '.css')).join('\n'),
  src: ['app', 'diagrams', 'review', 'tour', 'guide', 'benchmarks', 'delivery', 'trials'].map(name => asset(name + '.js')).join('\n'),
  benchdata: json(Object.fromEntries(trials.map(name => [name, data('bench/' + name)]))),
  lab: json({
    pilot: lab('pilot/results'), protocols: lab('protocols'), acceptance: lab('acceptance'),
    sizes: lab('context').results.map(r => [r.auxiliary_modules, r.authorized_functions, r.context_json, r.context_latency.median_ms]),
  }),
};
const unmarked = asset('base.html').replace(/\{\{(\w+)\}\}/g, (_, key) => {
  if (!Object.hasOwn(page, key)) throw Error(`Unknown template field: ${key}`);
  return page[key];
});
// The digest covers the marker. A check accepts either book and says which one it is.
const edition = searched => {
  const html = unmarked.replace('{{terms}}', marker(searched));
  return {searched, html, digest: `${sha(html)}  Aiv.html\n`};
};
const matches = (file, content) => existsSync(file) && readFileSync(file, 'utf8') === content;
const {html, digest, ...book} = mode === '--check'
  ? [true, false].map(edition).find(({digest}) => matches(checksum, digest)) ?? edition(true) : edition(searched);
// Parse without executing the bundled client. Check the same entry points
// used by a reader opening an old bookmark or selecting a single chapter.
new Script(page.src, {filename: 'Aiv.html'});
new Script(tour.js, {filename: 'Aiv-tour.html'});
const liveMenu = page.menu.split('<details id="legacy">')[0];
for (const {id} of chapters) {
  if (!liveMenu.includes('href="#' + id + '"') || !page.body.includes('<article id="' + id + '" data-live '))
    throw Error('Chapter missing from live navigation: ' + id);
}
if (!selectSection(read(byId.get('roadmap').file), '0.2') || !archive.includes('id="legacy-roadmap"'))
  throw Error('Missing current or historical roadmap');
function checkLinks(html) {
  const ids = new Set();
  for (const [, id] of html.matchAll(/<[^<>]+?\sid="([^"]+)"/g)) {
    if (ids.has(id)) throw Error(`Duplicate HTML id: ${id}`);
    ids.add(id);
  }
  for (const [, anchor] of html.matchAll(/<a [^<>]*?href="#([^"]+)"/g)) {
    if (!ids.has(anchor)) throw Error(`Unresolved internal link: #${anchor}`);
  }
}
checkLinks(html);
checkLinks(tour.html);

const tourDigest = `${sha(tour.html)}  Aiv-tour.html\n`;
if (mode === '--check') {
  if (!matches(checksum, digest) || (existsSync(output) && !matches(output, html))
      || !matches(tourChecksum,tourDigest) || (existsSync(tourOutput) && !matches(tourOutput,tour.html))) {
    throw Error('Guide differs from the checkout. Run node docs/research/portal/pack.mjs and review the changes.');
  }
} else {
  refusePrivateOutput([['Aiv.html', html], ['Aiv-tour.html', tour.html]]);
  if (!matches(output, html)) writeFileSync(output, html);
  if (!matches(checksum, digest)) writeFileSync(checksum, digest);
  if (!matches(tourOutput, tour.html)) writeFileSync(tourOutput, tour.html);
  if (!matches(tourChecksum, tourDigest)) writeFileSync(tourChecksum, tourDigest);
}
if (!book.searched) console.log('NOT SEARCHED for private terms · do not publish this book');
console.log(`Tour · ${tour.stats}\n${tourDigest.trim()}`);
console.log(`Aiv ${version} · ${chapters.length} live chapters · ${releases.length} versions · ${paths.length} files · ${mode === '--check' ? 'verified' : 'built'}\n${digest.trim()}`);
