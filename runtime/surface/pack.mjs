// Build the initial view from an approved pure Aiv client, then bundle its
// local browser host. The generated JavaScript modules remain inspectable.
import { createHash } from 'node:crypto'
import { lstatSync, mkdtempSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync, mkdirSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { build, transform, version } from 'esbuild'
import { escape, localDay, renderer } from './render.mjs'

const project = process.argv[2]
if (!project || process.argv.length !== 3) throw Error('Usage: node runtime/surface/pack.mjs PROJECT')
const out = resolve(project,'build')
const js = join(out,'js')
const host = name => fileURLToPath(new URL(name,import.meta.url))
const read = file => readFileSync(file,'utf8')
const stat = path => lstatSync(path,{throwIfNoEntry:false})
const digest = text => createHash('sha256').update(text)
const sri = text => 'sha256-' + digest(text).digest('base64')
const size = text => Buffer.byteLength(text)

for (const path of [out,js]) {
  if (!stat(path)?.isDirectory()) throw Error('Expected real build directories')
}
if (version !== JSON.parse(read(host('package.json'))).devDependencies.esbuild) {
  throw Error('Use the pinned bundler. Run just savia-tools.')
}
const app = await import(pathToFileURL(join(js,'app.mjs')))
const ui = await import(pathToFileURL(join(js,'ui.mjs')))
const {locale,title,storage_warning,no_script} = app.document()
const day = localDay()
const body = renderer(ui,locale)(app.view(app.start(day)))
const art = read(host('art.svg')).trim().replace(/>\s+</g,'><')
const license = 'Aiv bundled and minified the following runtime for browser distribution.\n' + read(join(js,'LICENCE'))
const settings = {minify:true, charset:'utf8', target:'es2022', legalComments:'inline'}
const result = await build({
  ...settings, entryPoints:[host('browser.mjs')], bundle:true, write:false,
  format:'iife', platform:'browser', treeShaking:true,
  alias:{
    'aiv/runtime':join(js,'aiv-runtime.mjs'),
    'aiv/app':join(js,'app.mjs'),
    'aiv/ui':join(js,'ui.mjs'),
    'aiv/render':host('render.mjs'),
  },
})
const script = result.outputFiles[0].text.trim()
const css = (await transform(read(host('theme.css')),{...settings,loader:'css'})).code.trim()
if (/<\/script/i.test(script + license) || license.includes('*/') || /<\/style/i.test(css)) {
  throw Error('Unexpected raw text terminator in inline asset')
}
const file = (text,ext) => 'aiv.' + digest(text).digest('hex').slice(0,16) + '.' + ext
const standaloneJS = script + '\n/*!\n' + license + '\n*/'
const siteJS = '/*! Aiv browser runtime · see LICENSES.txt */\n' + script
const jsFile = file(siteJS,'js')
const cssFile = file(css,'css')

function page(inline) {
  const sources = inline
    ? `script-src '${sri(standaloneJS)}'; style-src '${sri(css)}'`
    : "script-src 'self'; style-src 'self'"
  const csp = `default-src 'none'; ${sources}; img-src data:; base-uri 'none'; form-action 'none'`
  const style = inline ? `<style>${css}</style>` :
    `<link rel="stylesheet" href="${cssFile}" integrity="${sri(css)}">`
  const code = inline ? `<script>${standaloneJS}</script>` :
    `<script defer src="${jsFile}" integrity="${sri(siteJS)}"></script>`
  return [
    `<!doctype html><html lang="${escape(locale)}"><head><meta charset="utf-8">`,
    '<meta name="viewport" content="width=device-width, initial-scale=1">',
    '<meta name="color-scheme" content="light">',
    `<meta http-equiv="Content-Security-Policy" content="${csp}">`,
    `<title>${escape(title)}</title>`,
    `<link rel="icon" href="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 32 32'%3E%3Cpath fill='%23267457' d='M1 1q14 0 14 14Q1 15 1 1m16 30Q13 4 31 2q2 24-14 29M0 16q15 0 15 15Q0 31 0 16'/%3E%3C/svg%3E">`,
    style,'</head><body>',art,
    `<div id="surface" data-day="${day}">${body}</div>`,
    `<div role="alert" id="storage-error" hidden>${escape(storage_warning)}</div>`,
    `<noscript>${escape(no_script)}</noscript>`,
    code,'</body></html>'
  ].join('')
}

const single = page(true)
const site = {'index.html':page(false),[jsFile]:siteJS,[cssFile]:css,'LICENSES.txt':license}
const dest = join(out,'site')
const inventory = join(out,'.surface')
const fingerprint = files => JSON.stringify(Object.keys(files).sort().map(k=>[k,sri(files[k])]))
const prior = stat(dest)
const record = stat(inventory)
if (record && !record.isFile()) throw Error('Invalid build/.surface record')
if (prior) {
  if (!prior.isDirectory() || !record) throw Error('Unmanaged build/site directory')
  const existing = Object.create(null)
  for (const entry of readdirSync(dest,{withFileTypes:true})) {
    if (!entry.isFile()) throw Error('Unexpected entry in build/site')
    existing[entry.name] = read(join(dest,entry.name))
  }
  if (read(inventory) !== fingerprint(existing)) throw Error('Preserve manual changes outside build/site before regenerating')
}

// Install a complete site at once so stale bundles disappear on rebuild.
const stage = mkdtempSync(join(out,'surface-'))
const old = join(stage,'previous')
const next = join(stage,'next')
try {
  mkdirSync(next)
  for (const [name,text] of Object.entries(site)) writeFileSync(join(next,name),text)
  writeFileSync(join(stage,'index.html'),single)
  writeFileSync(join(stage,'inventory'),fingerprint(site))
  if (prior) renameSync(dest,old)
  try {
    renameSync(next,dest)
  } catch (error) {
    if (prior) renameSync(old,dest)
    throw error
  }
  renameSync(join(stage,'inventory'),inventory)
  renameSync(join(stage,'index.html'),join(out,'index.html'))
} finally {
  if (!stat(old) || stat(dest)) rmSync(stage,{recursive:true,force:true})
}
console.log(`Aiv · standalone ${size(single)} B · web HTML ${size(site['index.html'])} B · JS ${size(siteJS)} B · CSS ${size(css)} B`)
