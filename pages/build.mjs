// Package only the reviewed site, documentation and research pages.
import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { lstatSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, posix } from 'node:path'
import { fileURLToPath } from 'node:url'
import { strict as assert } from 'node:assert'
import { play } from '../docs/guide/run.mjs'
import { homeRelease, render, sourceBase } from './render.mjs'
import { decorate } from './interiors.mjs'
import { refusePrivate, refusePrivateOutput } from './terms.mjs'

const root = dirname(fileURLToPath(import.meta.url))
const args = new Set(process.argv.slice(2))
for (const flag of args) assert(['--check', '--preview'].includes(flag), 'Usage: node pages/build.mjs [--preview] [--check]')
const preview = args.has('--preview')
// Also with --check, which is the last look at a site before somebody copies it.
const searched = refusePrivate(join(root, '..'), ['docs/guide', ...readdirSync(root).filter(name => name !== 'build').map(name => 'pages/' + name)])
assert(searched, 'The site is public. It needs a search, so AIV_PRIVATE_TERMS cannot be none. Ask the operator for the list.')
const target = join(root, 'build', preview ? 'preview/aivlang' : 'aivlang')
const pilot = 'branching-stories'
const pilotFiles = ['index.html', 'meter.csv', 'prompt.txt']
// Research reports, in the order of the Research page. Only their references and what follows them may lead to other sites.
const papers = ['design-research', 'security-research', 'ui-research']
const promptDigest = '0c4814a4aaab720cf1fc986940e1b3447ceaebc476a416d15a0de53a7e5602d7'
const digest = data => createHash('sha256').update(data).digest('hex')
const stat = path => lstatSync(path, { throwIfNoEntry: false })
function read(path) {
  assert(stat(path)?.isFile() && realpathSync(path) === path, 'Missing or unsafe regular file: ' + path)
  const data = readFileSync(path)
  assert(data.length && !data.includes(0), 'Empty or binary input: ' + path)
  return new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(data)
}
const json = name => JSON.parse(read(join(root, name + '.json')))

const versions = json('versions')
const order = Object.keys(versions)
const changelog = read(join(root, '..', 'CHANGELOG.md'))
assert.deepEqual(order, Array.from(changelog.matchAll(/^## (\d[\w.-]*)$/gm), m => m[1]),
  'List every release in versions.json in changelog order.')
assert.equal(order[0], homeRelease.version, 'Review the home page for ' + order[0])
const notes = changelog.split(/^## /m).find(section => section.startsWith(order[0] + '\n'))
assert.equal(digest(notes.trim()), homeRelease.notesDigest, 'Review the revised changelog against the home page')
for (const [i, version] of order.entries()) {
  const date = versions[version]
  assert(/^\d{4}-\d\d-\d\d$/.test(date) && new Date(date).toISOString().slice(0, 10) === date, 'Invalid date for ' + version)
  if (i) assert(date <= versions[order[i - 1]], 'Check date order for ' + version)
}
const topics = ['Authoring', 'Interfaces', 'Language', 'Runtime', 'Storage', 'Verification']
const entries = ['current', 'services', 'experiments', 'history'].flatMap(json)
const ids = new Set()
for (const entry of entries) {
  const { id, version, topic, source } = entry
  assert.deepEqual(Object.keys(entry).sort(), ['id','limit','method','result','source','title','topic','version'])
  assert(Object.values(entry).every(value => typeof value === 'string' && value.trim() && value.trim() === value), 'Expected nonempty text for ' + id)
  assert(/^[a-z][a-z0-9-]+$/.test(id) && !ids.has(id), 'Invalid or duplicate ID: ' + id)
  ids.add(id)
  assert(order.includes(version) && topics.includes(topic), 'Unknown version or topic: ' + id)
  const [tag, ...parts] = source.split('/')
  assert(tag.startsWith('v') && order.includes(tag.slice(1)), 'Unknown evidence release: ' + id)
  assert(/^(?:docs\/research|bench)\/(?:[\w-]+\/)*[\w-]+\.(?:md|json|html)(?:#[\w-]+)?$/.test(parts.join('/')),
    'Use a tagged evidence file and optional anchor: ' + id)
}

const site = new Map()
if (!preview) {
  for (const file of pilotFiles) {
    const name = pilot + '/' + file
    const text = read(join(root, name))
    if (file === 'prompt.txt') assert.equal(digest(text), promptDigest, 'Review the public pilot brief')
    site.set(name, file === 'index.html' ? decorate('pilot', text) : text)
  }
  for (const href of ['../index.html', '../research.html', 'meter.csv', 'prompt.txt']) {
    assert(site.get(pilot + '/index.html').includes('href="' + href + '"'), 'Missing pilot link: ' + href)
  }
}
for (const paper of papers) site.set(paper + '/index.html', decorate('paper', read(join(root, paper, 'index.html'))))
// The documentation runs its own examples. It writes to a directory of its own, so --check changes no page.
const guide = join(root, '..', 'docs', 'guide')
const stage = realpathSync(mkdtempSync(join(tmpdir(), 'aiv-guide-')))
process.on('exit', () => rmSync(stage, { recursive: true, force: true }))
const { status } = spawnSync(process.execPath, [join(guide, 'build.mjs'), '--to', stage], { stdio: ['ignore', 'ignore', 'inherit'] })
assert.equal(status, 0, 'The documentation did not pass. Run just guide.')
const chapters = Object.values(JSON.parse(read(join(guide, 'menu.json')))).flat().flatMap(([, items]) => items.map(([id]) => id + '.html'))
for (const name of chapters) site.set('docs/' + name, decorate('docs', read(join(stage, name))))
site.set('docs/guide.css', read(join(stage, 'guide.css')) + '\n' + read(join(root, 'guide-theme.css')))
site.set('docs/guide.js', read(join(stage, 'guide.js')))

// Replay the home animation in a disposable project. The guide runner supplies
// BASE and ID from the actual proposal, so only the Kit edits the program.
const steps = [
  { path: 'hello/aiv.toml', code: 'entry = "main"' },
  { at: 'form', command: 'aivk form modules/main exports=main imports=aiv/console grants=Print --project hello', exit: 0 },
  { path: 'hello/src/main.aivl', code: 'main!Print = greting("Ada")\ngreeting!Print name = print(f"Hello, $name!")' },
  { at: 'check', command: 'aivk check hello', exit: 1 },
  { at: 'proposal', command: 'aivk repair hello', exit: 1 },
  { at: 'apply', command: 'aivk repair hello --base BASE --apply ID', exit: 0 },
  { at: 'run', command: 'aivk run hello', exit: 0 }
]
const answers = {}
const problem = await play({ steps }, ({ at, out }) => { answers[at] = out })
assert.equal(problem, null, problem)
assert(answers.check.startsWith('T001 · greting does not exist.'), 'Review the diagnostic in the home animation.')
const [diagnostic] = JSON.parse(answers.proposal).diagnostics
const [repair] = diagnostic.actions
assert.equal(diagnostic.code, 'T001')
assert.equal(repair.action, 'repair')
assert.deepEqual(repair.edits, [{ file: 'src/main.aivl', from: 'greting', start: 13, to: 'greeting' }])
assert.deepEqual(repair.remaining, [])
assert.equal(JSON.parse(answers.apply).applied, repair.id)
assert.equal(answers.run, 'Hello, Ada!')

site.set('.nojekyll', '')
for (const name of ['site.css', 'archive.js', 'home.css', 'home.js', 'aiv-droid.svg', 'aiv-sloth.svg', 'aiv-hero.svg']) {
  site.set(name, read(join(root, name)))
}
// The footer is always light. Keep the README's dark-mode rules out of its copy.
const wordmark = read(join(root, 'aiv-integrated.svg'))
site.set('aiv-wordmark.svg', wordmark.replace(/\s*<style>[\s\S]*?<\/style>/, ''))
for (const [name, page] of [['index.html', 'home'], ['research.html', 'research'], ['version-notes.html', 'notes']]) {
  site.set(name, render(page, { versions, topics, entries, pilot: !preview, art: site.get('aiv-hero.svg') }))
}
site.set('SHA256SUMS', [...site.keys()].sort().map(file => digest(site.get(file)) + '  ' + file + '\n').join(''))

function screen(name, html) {
  const text = html.replaceAll('&quot;', '"').replaceAll('&#39;', "'").replaceAll('&amp;', '&')
  for (const [label, pattern] of [
    ['private key', /-----BEGIN [A-Z ]*PRIVATE KEY-----/i],
    ['access token', /\b(?:A(?:KIA|SIA)[A-Z0-9]{16}|gh[pousr]_[A-Za-z0-9]{30,}|github_pat_\w{40,}|sk-[A-Za-z0-9_-]{35,}|xox[baprs]-[A-Za-z0-9-]{15,})\b/i],
    ['credential', /\b(?:password|secret|api[_-]?key|access[_-]?token)["']?\s*[:=]\s*["'][^\s"']{6,}["']/i],
    ['URL with credentials', /:\/\/[^:\s/@]+:[^$\s/@]+@[a-z0-9]/i],
    ['local path', /(?:file:\/\/\/|\/(?:Users|home)\/[\w.-]+\/|[a-z]:\\Users\\)/i]
  ]) assert(!pattern.test(text), 'Possible ' + label + ' in ' + name + '. Review before publication.')
}

const repository = 'https://github.com/aiv-lang/aiv'
const targets = new Map()
for (const [file, text] of site) {
  screen(file, text)
  if (!file.endsWith('.html')) continue
  const head = text.slice(0, text.indexOf('</head>'))
  const icon = posix.relative(posix.dirname(file), 'aiv-droid.svg')
  assert.deepEqual(Array.from(head.matchAll(/<link rel="icon"[^>]* href="([^"]+)"/g), m => m[1]), [icon],
    'Expected one droid favicon in ' + file)
  const ids = Array.from(text.matchAll(/\sid="([^"]+)"/g), m => m[1])
  targets.set(file, new Set(ids))
  assert.equal(ids.length, targets.get(file).size, 'Duplicate anchor in ' + file)
}
for (const id of ids) assert(targets.get('version-notes.html').has('study-' + id), 'Missing version note: ' + id)
for (const name of ['index.html', 'research.html']) {
  assert(![...targets.get(name)].some(id => /^(?:study-|v-\d)/.test(id)), 'Keep the version notes on version-notes.html, not on ' + name)
}
for (const id of [...papers, ...(preview ? [] : [pilot])]) assert(targets.get('research.html').has(id), 'Missing research page: ' + id)
let links = 0
for (const file of targets.keys()) {
  const paper = papers.includes(posix.dirname(file))
  const references = paper && site.get(file).indexOf('<section id="references"')
  assert(!paper || references > 0, 'Missing references in ' + file)
  for (const { 1: type, 3: url, index } of site.get(file).matchAll(/\s(href|src)=(["'])(.*?)\2/gi)) {
    if (url === 'data:,') continue
    if (/^https?:\/\//i.test(url)) {
      assert(type === 'href' && new URL(url).hostname, 'Unexpected external asset in ' + file)
      if (['index.html', 'research.html', 'version-notes.html'].includes(file) || file.startsWith(pilot + '/')) {
        const evidence = file === 'version-notes.html' && url.startsWith(sourceBase)
        assert(evidence || url === repository, 'Unexpected external link in ' + file)
      }
      // Two reports name the address from before the repository moved. It leads to the current one.
      if (paper && ![repository, 'https://github.com/adnumaro/aivlang'].includes(url)) {
        assert(index > references, 'Unexpected external link in ' + file + ': ' + url)
      }
      continue
    }
    assert(!/^(?:\/|\w+:)|[?\\]/.test(url), 'Non-relative link in ' + file)
    const [path, anchor] = url.split('#')
    const destination = path ? posix.join(posix.dirname(file), path) : file
    assert(site.has(destination), 'Missing file linked from ' + file + ': ' + destination)
    if (anchor) assert(targets.get(destination)?.has(decodeURIComponent(anchor)), 'Missing anchor from ' + file + ': ' + url)
    links++
  }
}

refusePrivateOutput(site)

// Never follow a symlink, sweep a directory into the site, or clean an unknown file.
function verifyDirectory(path, prefix = '', complete = false) {
  const expected = new Set([...site.keys()].filter(file => file.startsWith(prefix)).map(file => file.slice(prefix.length).split('/')[0]))
  const actual = readdirSync(path)
  for (const item of actual) {
    const name = prefix + item
    const absolute = join(path, item)
    assert(expected.has(item), 'Unexpected output path: ' + name)
    if (site.has(name)) {
      const current = stat(absolute)
      assert(current.isFile() && current.nlink === 1, 'Unsafe output: ' + name)
      if (complete) assert.equal(digest(readFileSync(absolute)), digest(site.get(name)), 'Output differs: ' + name)
    } else {
      assert(stat(absolute).isDirectory(), 'Unsafe directory: ' + name)
      verifyDirectory(absolute, name + '/', complete)
    }
  }
  if (complete) assert.deepEqual(actual.sort(), [...expected].sort(), 'Incomplete output at ' + path)
}
for (const dir of [join(root,'build'), ...(preview ? [dirname(target)] : []), target]) {
  if (!stat(dir) && !args.has('--check')) mkdirSync(dir)
  assert(stat(dir)?.isDirectory(), 'Missing or unsafe output directory: ' + dir)
}
if (!args.has('--check')) {
  verifyDirectory(target)
  for (const [name, text] of site) {
    const destination = join(target, name)
    mkdirSync(dirname(destination), { recursive: true })
    const temp = destination + '.tmp'
    writeFileSync(temp, text, { flag: 'wx' })
    renameSync(temp, destination)
  }
}
verifyDirectory(target, '', true)
console.log((preview ? 'PREVIEW WITHOUT PILOT' : 'Pages') + ' · ' + target)
console.log(entries.length + ' version notes · ' + (papers.length + Number(!preview)) + ' research pages · ' + order.length + ' versions · ' + links + ' local links · ' + site.size + ' verified files')
console.log('SHA256SUMS  ' + digest(site.get('SHA256SUMS')))
