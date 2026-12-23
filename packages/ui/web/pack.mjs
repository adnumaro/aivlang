import {readFileSync, writeFileSync} from 'node:fs'
import {createHash} from 'node:crypto'
import {resolve,join} from 'node:path'
import {fileURLToPath,pathToFileURL} from 'node:url'
import {build,transform} from 'esbuild'
import {escape,project,html,rgb} from './project.mjs'

const [directory,profile,dest,adapter] = process.argv.slice(2)
if (!dest || process.argv.length > 6) throw Error('Usage: node pack.mjs PROJECT PROFILE OUTPUT.html [ADAPTER.mjs]')
const read = f => readFileSync(f,'utf8')
const local = f => fileURLToPath(new URL(f,import.meta.url))
const js = resolve(directory,'build/js')
const app = await import(pathToFileURL(join(js,'app.mjs')))
const design = await import(pathToFileURL(join(js,'design.mjs')))
const ui = await import(pathToFileURL(join(js,'ui.mjs')))
const {paper,thin} = await import(pathToFileURL(join(js,'layout.mjs')))
const config = JSON.parse(read(profile))
const {title,lang,viewport:v,initial=0,scene,commands=[],headings={}} = config
const bare = adapter === '--bare'
const classes = Object.create(null)
const sources = ['Aiv bundled and minified this runtime.\n'+read(join(js,'LICENCE'))]
const notice = name => sources.push(name+'\n'+read(local('node_modules/'+name+'/LICENSE')))
const settings = {minify:true,charset:'utf8',target:'es2022',legalComments:'inline'}
for (const n of ['min','max','wide','portrait','low','high']) {
  if (!Number.isSafeInteger(v[n]) || v[n]<1 || v[n]>65535) throw Error('Invalid viewport.'+n)
}
if (v.min > v.wide || v.wide > v.max || v.low > v.high) throw Error('Unordered viewport bounds')
if (scene && (!scene.target || !scene.parts)) throw Error('A scene needs target and parts tokens')
let css = read(local('base.css'))
function utility(name) {
  const list = new Set()
  for (const [token,names] of Object.entries(config[name])) {
    for (const value of names) {
      if (!/^[\w.\[\]%-]+$/.test(value)) throw Error('Expected a single utility class')
      list.add(value)
    }
    classes[token] = [...(classes[token] || []),...names]
  }
  return [...list]
}
if (!bare && config.tailwind) {
  const {compile} = await import('tailwindcss')
  const compiler = await compile('@tailwind utilities;')
  const requested = utility('tailwind')
  const utilities = compiler.build(requested)
  for (const name of requested) if (!utilities.includes('.'+name.replace(/[^\w-]/g,c=>'\\'+c)+' ')) throw Error('Unknown Tailwind utility '+name)
  css += utilities
  notice('tailwindcss')
}
if (!bare && config.bootstrap) {
  const utilities = read(local('node_modules/bootstrap/dist/css/bootstrap-utilities.min.css'))
  for (const name of utility('bootstrap')) if (!utilities.includes('.'+name+'{')) throw Error('Unknown Bootstrap utility '+name)
  css += utilities.replace(/\/\*# sourceMappingURL=.*?\*\//g,'')
  notice('bootstrap')
}
for (const token of Object.keys(classes)) classes[token] = classes[token].join(' ')
const enabled = !bare && scene
if (enabled && !adapter) notice('three')
const aliases = {'aiv/app':join(js,'app.mjs'),'aiv/design':join(js,'design.mjs'),'aiv/ui':join(js,'ui.mjs'),'aiv/layout':join(js,'layout.mjs')}
if (enabled) aliases['aiv/enhancement'] = adapter ? resolve(adapter) : local('discs.mjs')
const data = {classes,initial,viewport:v,scene:enabled,commands,headings}
const result = await build({...settings, entryPoints:[local('browser.mjs')],platform:'browser',format:'iife',
  define:{AIV_AUDIT:JSON.stringify(process.env.AIV_UI_AUDIT === '1')},
  write:false,bundle:true,alias:aliases,plugins:[{name:'aiv-profile',setup(api) {
    api.onResolve({filter:/^aiv\/settings$/},()=>({path:'settings',namespace:'profile'}))
    if (!enabled) api.onResolve({filter:/^aiv\/enhancement$/},()=>({path:'off',namespace:'profile'}))
    api.onLoad({filter:/.*/,namespace:'profile'},args=>args.path === 'off'
      ? {contents:'export default () => () => {}'} : {contents:JSON.stringify(data),loader:'json'})
  }}]})
const script = result.outputFiles[0].text.trim()
const notices = sources.join('\n\n')
if (notices.includes('*/')) throw Error('Unexpected license terminator')
const code = script+'\n/*!\n'+notices+'\n*/'
const model = app.start(initial)
const rows = project(design,ui,app.view(model,v.max),thin(app.draw(model,v.max,v.high),1),data)
for (const [w,h] of [[v.min,v.portrait],[v.wide,v.low]]) {
  project(design,ui,app.view(model,w),thin(app.draw(model,w,h),1),data)
}
css += 'body{background:'+rgb(rows[0].rule.fill < 0 ? paper() : rows[0].rule.fill)+'}main{width:'+v.max+'px;height:'+v.high+'px}'
css = (await transform(css,{...settings,loader:'css'})).code.trim()
if (/<\/script/i.test(code) || /<\/style/i.test(css)) throw Error('Unexpected raw text terminator')
const sri = createHash('sha256').update(code).digest('base64')
const page = '<!doctype html><html lang="'+escape(lang)+'"><head><meta charset="utf-8">'+
  '<meta name="viewport" content="width=device-width, initial-scale=1">'+
  '<meta http-equiv="Content-Security-Policy" content="default-src \'none\'; script-src \'sha256-'+sri+'\'; style-src \'unsafe-inline\'; img-src data:; base-uri \'none\'; form-action \'none\'">'+
  '<title>'+escape(title)+'</title><style>'+css+'</style></head><body><main>'+html(rows)+'</main><script>'+code+'</script></body></html>'
writeFileSync(dest,page)
console.log(dest+' · '+Buffer.byteLength(page)+' B · '+rows.length+' items')
