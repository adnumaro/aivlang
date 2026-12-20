// Standalone packager for the experimental local surface ABI. Use only a
// reviewed local client. Packaging evaluates that client's pure view in Node.
import { readFileSync, writeFileSync, readdirSync, lstatSync, renameSync, mkdtempSync, rmSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'
import { escape, localDay, renderer } from './render.mjs'

const project = process.argv[2]
if (!project || process.argv.length !== 3) throw Error('Usage: node runtime/surface/pack.mjs PROJECT')
const build = resolve(project,'build')
const js = join(build,'js')
const asset = path => readFileSync(new URL(path, import.meta.url),'utf8')
if (lstatSync(build).isSymbolicLink() || lstatSync(js).isSymbolicLink()) throw Error('Expected real build directories')
const imports = {}
function add(name, source) {
  imports['aiv/'+name] = 'data:text/javascript;base64,'+Buffer.from(source).toString('base64')
}
for (const item of readdirSync(js,{withFileTypes:true})) {
  if (!item.isFile()) throw Error('This pilot supports flat client projects only')
  if (!item.name.endsWith('.mjs')) continue
  const name = item.name.slice(0,-4)
  if (name==='render') throw Error('Reserved surface adapter name')
  // Preserve the compiler's code, substituting only its flat ES module paths.
  const source = readFileSync(join(js,item.name),'utf8')
  add(name, source.replace(/^((?:import [^;\n]+|\}) from )"\.\/([a-z0-9_]+)\.mjs";$/gm,'$1"aiv/$2";'))
}
add('render',asset('render.mjs'))
const app = await import(pathToFileURL(join(js,'app.mjs')))
const ui = await import(pathToFileURL(join(js,'ui.mjs')))
const {locale,title,storage_warning,no_script} = app.document()
const body = renderer(ui,locale)(app.view(app.start(localDay())))
const license = readFileSync(join(js,'LICENCE'),'utf8')
const doc = `<!doctype html>
<html lang="${escape(locale)}"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="light">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline' data:; style-src 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'">
<title>${escape(title)}</title>
<link rel="icon" href="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 32 32'%3E%3Cpath fill='%23267457' d='M1 1q14 0 14 14Q1 15 1 1m16 30Q13 4 31 2q2 24-14 29M0 16q15 0 15 15Q0 31 0 16'/%3E%3C/svg%3E">
<style>${asset('theme.css')}</style>
<script type="importmap">${JSON.stringify({imports})}</script>
</head><body>
${asset('art.svg')}
<div id="surface">${body}</div>
<div role="alert" id="storage-error" hidden>${escape(storage_warning)}</div>
<noscript>${escape(no_script)}</noscript>
<script type="module">${asset('browser.mjs')}</script>
<template id="attribution">${escape(license)}</template>
</body></html>`
const stage = mkdtempSync(join(build,'surface-'))
try {
  writeFileSync(join(stage,'index.html'),doc)
  renameSync(join(stage,'index.html'),join(build,'index.html'))
} finally {
  rmSync(stage, {recursive:true,force:true})
}
console.log('Generated standalone HTML · '+join(build,'index.html'))
