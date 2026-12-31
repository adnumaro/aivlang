// Read the research index directly from its Markdown sources.
import {lstatSync, readFileSync, realpathSync} from 'node:fs';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';

const root = realpathSync(fileURLToPath(new URL('../../', import.meta.url)));
const docs = 'docs/research';
const mode = process.argv[2];
if (!(mode === '--read' ? [4,5].includes(process.argv.length)
    : process.argv.length === 3 && ['--check', '--brief', '--list'].includes(mode))) {
  throw Error('Usage: index.mjs [--check | --brief | --list | --read CHAPTER [HEADING]]');
}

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
  console.log(intro + '\n\nUse just chapters to select a research topic. Run just guide to build the documentation.');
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
if (mode === '--check') {
  for (const chapter of chapters) {
    const text = chapterText(chapter);
    // Frozen studies keep the links of their snapshot. Active notes refer to
    // earlier evidence by its tag instead of a retired local edition.
    if (!chapter.file.startsWith(docs + '/') || /^> \*\*Frozen at /m.test(text)) continue;
    if (/\]\((?:\.\/)?(?:portal\/|tour\/|tour\.md|Aiv(?:-tour)?\.(?:html|sha256))/.test(text)) {
      throw Error(chapter.file + ' links to a retired edition. Link to Docs or a tagged source.');
    }
  }
  console.log('OK · ' + chapters.length + ' research entries · ' + version);
}
