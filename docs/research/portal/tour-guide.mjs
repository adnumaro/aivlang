import {directory,forms,labels,main} from '../tour/model.mjs';
import {transition} from '../tour/native-model.mjs';
import {adapterProjects} from '../tour/adapters.mjs';
import {deployment} from './tour-deploy.mjs';

export function guides({read, h, text, source, lessons, ev}) {
  const ref = JSON.parse(read(directory+'reference.json'));
  const {privacy,external,fingerprint:adapterHash} = adapterProjects(read);
  const adapters = JSON.parse(read(directory+'adapter-evidence.json'));
  if (adapters.version!==ev.version || adapters.fingerprint!==adapterHash)
    throw Error('Review adapter inputs and replay docs/research/tour/adapters.mjs --record.');
  const {api,signature,discovery,fill,decision} = ev.reference;
  const {input, fingerprint} = transition(read);
  const native = JSON.parse(read(directory+'native-evidence.json'));
  if (native.version!==ev.version || native.fingerprint!==fingerprint ||
      native.stdout!==input.output+'\n' || !native.overflow.startsWith('N004'))
    throw Error('Review the transition inputs and replay docs/research/tour/native.mjs --record.');
  const link = (id,name) => `<a href="#tour-${id}">${h(name)} ↗</a>`;
  const definition = ([name,note,id]) => `<dt>${text(name)}</dt><dd>${h(note)} ${link(id,'Example')}</dd>`;
  const demo = lessons.find(l=>l.id==='explicit-parameters');
  const catalogue = (title,rows) => `<div class="catalogue"><h3>${title}</h3>
    ${rows.map(([name,shape,limits])=>`<div><div>${text(name)}${limits?`<small>${h(limits)}</small>`:''}</div>${text(shape)}</div>`).join('')}</div>`;
  const calls = Object.entries(api.available).map(([name,x])=>[name,x.signature,x.effects.join(' · ')]);
  const types = Object.entries(api.types).map(([name,x])=>[
    name+(x.parameters?'('+x.parameters.join(', ')+')':''),
    x.opaque?'Opaque':x.constructors.join('\n') || 'No constructors listed'
  ]);
  const proposals = [
    ['print-nullary','print(ready())','A declaration without parameters or effects is a value. Its name is enough.'],
    ['print-expression','"Hello, " <> "Aiv!" |> print','One call keeps its parentheses. A pipe on its own needs at least two calls.'],
    ['print-variable','print s','A call always has parentheses, also with one variable.'],
    ['terminal-print','s = print("Aiv")','To print the value of a last binding, end it with a pipe.'],
    ['print-call','print(board("Lima","B2"))','Two calls in a row are one pipe. The inputs stand before the marker.'],
    ['print-constructor','print(owner(Held("Ada")))','A constructor before a call is a stage of the pipe too.'],
    ['both-strings','board town String gate String = town <> " at " <> gate','The joins already say that both inputs are Strings.']
  ];
  const comparison = proposals.map(([id,code,note])=>{
    const op = lessons.flatMap(l=>l.operations).find(o=>o.id===id);
    const i = op.variants.findIndex(v=>v.code===code);
    const {diagnostic} = ev.results[id+'/'+i];
    return `<div class="syntax-pair"><div><span class="tag">Canonical</span>${text(op.canonical)}</div>
      <div><span class="tag">${diagnostic ? 'Rejected · '+h(diagnostic.code) : h(labels[op.variants[i].kind])}</span>${text(code)}</div>
      <p>${h(note)} ${link('op-'+id,'Inspect')}</p></div>`;
  }).join('');
  const command = (cmd,output) => `<div class="example">${source('Shell',cmd)}
    <div class="outcome-line"><span>Kit</span>${text(output)}</div></div>`;
  const decisionPath = 'examples/decisions/';
  return [
    {id:'reference',title:'Types at a glance',body:`
      <p>A header names its inputs. A type follows its name after a space, and only where the equation needs it. The Kit infers the rest from the body.</p>
      ${source(main,demo.source)}
      <p>${text(signature)} is the inferred signature. See ${link('explicit-parameters','when a type says nothing new')}, ${link('typed-pair','when inference needs help')} and ${link('contract-inputs','types from the manifest')}.</p>
      <h3>Built-in types</h3><dl class="term-list">${ref.prelude.map(definition).join('')}</dl>
      <h3>Constructed types and signatures</h3><dl class="term-list">${ref.shapes.map(definition).join('')}</dl>
      <p>For a choice at runtime, ${link('select-policy','match a policy value')}. To change the rule behind a stable call, ${link('policy-module','replace a policy module')}.</p>`},
    {id:'api',title:'Imported types and calls',body:`
      <p>These are the names the Kit lists for the ${link('tooling','example manifest')}. In source, drop the package prefix. For instance, ${text('aiv/text.trim')} becomes ${text('text.trim')}. For separate profiles see ${link('privacy','opaque privacy types')} and ${link('adapters','external calls')}.</p>
      <p>A signature alone cannot guarantee a call. ${text('json.value')} requires a concrete String, Int, Bool or JSON value. A presenter can restrict ${link('ui-projection','UI nodes')}. The list leaves out ${link('trace-values','trace')}, which takes any value and gives it back.</p>
      <div class="api-search"><input type="search" aria-label="Filter types and calls" autocomplete="off" placeholder="Find a name, type, constructor or effect…"><span role="status"></span></div>
      ${catalogue('Imported types · '+types.length,types)}
      ${catalogue('Available calls · '+calls.length,calls)}`},
    {id:'syntax-review',title:'When can parentheses go?',body:`
      <p>One call keeps its parentheses. Two or more calls in a row are ${link('linear-chain','one pipe')} without them. Pass several inputs ${link('chain-arguments','before the pipe')}. print and trace are calls like any other. The Kit accepts six of these seven other spellings, and aivk build leaves the canonical one in the file. It refuses the one that ends with a name, because its author has to say what the result is.</p>
      ${comparison}`},
    {id:'deployment',title:'Activate a PostgreSQL service',body:deployment({h,source,text})},
    {id:'privacy',title:'Keep a reply opaque',body:`
      <p>Only the host can supply an authenticated viewer and a protected address. In the privacy example the owner can request their own email.</p>
      ${source(main,privacy.source)}${source('aiv.toml',privacy.manifest)}${source(forms,privacy.forms)}
      <p>${Object.keys(adapters.types).map(t=>text(t.replace('aiv/',''))).join(', ')} are opaque. The application cannot unwrap the address or manufacture an identity. The host checks a proposed release again before replying.</p>
      ${command('bin/aivk inspect PROJECT --json',JSON.stringify(adapters.policy,null,2))}
      <p>The result above is the privacy section of the report. The four bodies below replace the one after the equals sign. Without the right reply the header must name both types, as in ${text('main viewer Principal email Email')}. The checks used no real identities or stored mail.</p>
      ${Object.entries(adapters.checks).map(([v,d])=>`<details class="routes"><summary>${text(v)} · ${h(d.code||'Accepted')}</summary>${text(d.message||'Always deny the request. This changes the policy.')}</details>`).join('')}`},
    {id:'adapters',title:'Call Gleam and Elixir packages',body:`
      <p>Declare the External effect and grant it to the module. Each call returns a Result. The display function handles both the text and the failure case.</p>
      ${source(main,external.source)}${source('aiv.toml',external.manifest)}${source(forms,external.forms)}
      <dl class="term-list">${Object.entries(adapters.calls).filter(([id])=>id.startsWith('aiv/external/')).map(([id,f])=>`<dt>${text(id.slice('aiv/external/'.length))}</dt><dd>${text(f.signature)}</dd>`).join('')}</dl>
      <p>The Kit links the reviewed ${h(adapters.required.join(' and '))} adapters. This permission covers those named calls. The built-in ${link('postgres-ledger','PostgreSQL adapter')} has its own service contract.</p>
      ${source('Shell · checkout example','bin/aivk prepare examples/external --plan\nbin/aivk run examples/external')}
      <p>The public example uses strict Hex advisory checks and may need network access. The plan installs nothing. The replay used already prepared packages and skipped only the advisory lookup in a disposable copy. It makes no claim about current release advisories.</p>
      <div class="outcome-line"><span>Offline output</span>${text(adapters.stdout.trimEnd())}</div>
      <p>Repeat the offline checks with ${text('just tour-adapters-check')}. This guide and the privacy checks are separate from the syntax counts.</p>`},
    {id:'native',title:'Compile a native transition',body:`
      <p>Three targets are easy to confuse. ${link('ui-projection','Server-rendered UI')} produces HTML. A ${link('native-reads','native read plan')} describes database queries. This standalone compiler builds an integer transition. The release includes no independent native app or mobile renderer.</p>
      <h3>Standalone compiler</h3>
      <p>Here the input columns are free, held, revision, action and qty. Action 1 holds units and action 2 releases them. Each line starts from its own balances.</p>
      ${source('src/stock.aivl',input.files['src/stock.aivl'])}
      ${source('aiv.toml',input.files['aiv.toml'])}
      ${source(forms,input.files[forms])}
      ${source('contracts/transitions/stock.aivl',input.files['contracts/transitions/stock.aivl'])}
      ${source(main,input.files[main])}
      <p>The Kit checks the project entry. The separate ${text('aivc')} compiler checks ${text(input.operation)} as ${text(native.check.target)}.</p>
      <div class="example">${source('rows.txt',input.rows)}<div class="outcome-line"><span>Output</span>${text(native.stdout.trimEnd())}</div></div>
      <p>Read each result as free, held, revision and status. Status 0 commits the move. Status 10 rejects a nonpositive quantity, 11 an unknown action and 12 a short balance.</p>
      <div class="example">${source('Overflow input',input.overflow)}<div class="outcome-line"><span>Exit 3</span>${text(native.overflow)}</div></div>
      <p>Run ${text('just tour-native-check')} with a local C++ toolchain, or save the files in an empty directory and put the checkout’s bin directory on PATH.</p>
      ${source('Shell','aivk check --json\naivc check stock.step\naivc build stock.step --output ./step\n./step < rows.txt')}
      <p>These results have their own replay and are outside the syntax inventory.</p>`},
    {id:'tooling',title:'Ask the Kit about a function',body:`
      <p>Save the first and the last file in PROJECT and run the command of contracts.sh there. This deliberately broad form supplies the context for the ${link('api','type and call list')}. For an application, select only the imports and effects it uses.</p>
      ${source('aiv.toml',ref.manifest)}${source(forms,ref.forms)}${source(main,demo.source)}
      ${source('Shell','bin/aivk context main PROJECT --types --json')}
      <h3>Inspect the inferred result</h3>
      ${command('bin/aivk describe main.board PROJECT --signature',signature)}
      <h3>Find calls from town to Int</h3>
      ${command('bin/aivk discover main.board PROJECT --args town --to Int',discovery)}
      <h3>Check a replacement body without writing it</h3>
      ${command(`printf '%s\\n' '${ref.replacement}' | bin/aivk fill main.board PROJECT`,fill)}`},
    {id:'decisions',title:'Check a finite decision',body:`
      <p>List every role and Boolean input. A paused request must be denied. An unpaused editor must be allowed. The Kit checks all twelve input combinations against separate invariants.</p>
      ${source(decisionPath+'visibility.toml',read(decisionPath+'visibility.toml'))}
      ${source(decisionPath+'invariants.toml',read(decisionPath+'invariants.toml'))}
      ${command('bin/aivk decide examples/decisions/visibility.toml --invariants examples/decisions/invariants.toml --brief',decision)}
      <p>Five cases allow visibility. Nine cases are covered by explicit invariants. A preview leaves the application unchanged. For field visibility on a service, see ${link('postgres-reads','read policies')}.</p>`}
  ];
}
