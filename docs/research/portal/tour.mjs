// Static examples and probes work offline. The client only handles navigation and filtering.
import {escape as h} from './current.mjs';
import {cases, counted, directory, groups, labels, loadTour, main, projectFiles, surface} from '../tour/model.mjs';
import {guides} from './tour-guide.mjs';

const two = n => String(n).padStart(2, '0');
const form = n => n + (n === 1 ? ' form' : ' forms');
const hits = op => 1 + op.variants.filter(counted).length;
const rejected = op => op.variants.filter(v => v.error).length;
const text = s => `<code>${h(s)}</code>`;
const list = (items, render) => items.map(render).join('');

// Keep every source character, including indentation. Token color is purely presentational.
function highlight(s) {
  const pattern = /f?"(?:\\.|[^"\\])*"|~[pet]|\b(?:case|let|if|as|pub|type)\b|\b[A-Z]\w*|\b[a-z_]\w*(?=\(|!)|\b\d[\d_.]*|\|>|->|<>|==|!=|&&|\|\||[!@=#]/g;
  let html = '', start = 0;
  for (const match of s.matchAll(pattern)) {
    const t = match[0];
    const color = /^f?"/.test(t) ? 'string' : /^[A-Z0-9]/.test(t) ? 'value'
      : /^(case|let|if|as|pub|type)$|^[^a-z_]/.test(t) ? 'keyword' : 'call';
    html += h(s.slice(start,match.index)) + `<span class="lit-${color}">${h(t)}</span>`;
    start = match.index + t.length;
  }
  return html + h(s.slice(start));
}

function source(name, content) {
  return `<div class="program"><div class="file-line"><span>${h(name)}</span>
    <button type="button" class="clip" aria-label="Copy ${h(name)}"><svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" aria-hidden="true"><rect x="5" y="5" width="9" height="10" rx="1.5"/><path d="M3 11H2.5A1.5 1.5 0 0 1 1 9.5V2.6C1 1.7 1.7 1 2.5 1H9c1 0 1.5.5 1.5 1.5V3"/></svg><span>Copy</span></button></div>
    <pre tabindex="0"><code>${highlight(content.trimEnd())}</code></pre></div>`;
}

function lessonBlock(l, i, proof) {
  const files = l.manifest ? projectFiles(l) : {'main.aivl':l.source};
  const focus = l.focus || Object.keys(files)[0];
  const row = proof[l.id], out = row.stdout;
  const command = !l.manifest ? 'bin/aivk single < main.aivl' :
    out !== undefined ? 'bin/aivk run PROJECT'+(l.stdin?' < input.jsonl':'') :
    'bin/aivk check PROJECT\n'+(l.generate?'bin/aivk generate PROJECT':'bin/aivk inspect PROJECT --web')+
      (l.sql?'\nAIV_PRIVATE_TERMS=none bin/aivk deploy PROJECT --postgres tour --dry-run':'');
  const more = Object.entries(files).filter(([file])=>file!==focus);
  const expanded = l.openFiles || l.generate;
  const artifact = row.generated ? source('build/aiv_infra/'+l.generate,row.generated) :
    row.sql ? source('Deployment SQL · checked excerpts',row.sql.join('\n')) : '';
  const label = out !== undefined ? 'Output' : l.generate ? 'Generated' : 'Route checked';
  const outcome = out !== undefined ? out.slice(0,-1) : l.generate || l.route;
  return `<section class="lesson" id="tour-${l.id}" tabindex="-1">
    <div class="overline">${two(i+1)} &nbsp; / &nbsp; ${h(l.group)}</div>
    <h2><a href="#tour-${l.id}">${h(l.title)} <span aria-hidden="true">#</span></a></h2>
    <p>${h(l.intro)}</p>
    <div class="example">
      ${source(focus,files[focus])}
      ${list(more,([file,s])=>`<details class="project"${expanded?' open':''}><summary>${h(file)}</summary>${source(file,s)}</details>`)}
      ${l.stdin ? source('input.jsonl',l.stdin) : ''}
      ${artifact}
      <div class="outcome-line"><span>${label}</span>${text(outcome)}${row.routes?' · Service not started':''}</div>
    </div>
    ${l.lines ? `<dl class="term-list">${list(l.lines,([term,note])=>`<dt>${text(term)}</dt><dd>${h(note)}</dd>`)}</dl>` : ''}
    ${row.routes ? `<details class="routes"><summary>Inspect all ${row.routes.length} routes</summary>${text(row.routes.join('\n'))}</details>` : ''}
    ${l.id==='server-setup' ? '<a href="#tour-deployment">From deployment to a member’s first read →</a>' : ''}
    ${l.id==='policy-module' ? `<p>Replace only the policy file. The same caller now prints ${text(proof['policy-implementation/0'].stdout.trimEnd())}.</p>${source('src/policy.aivl',l.operations[0].variants[0].code)}` : ''}
    <div class="lesson-end"><details><summary>${out === undefined?'Check':'Run'} locally</summary>
      <p>${l.manifest ? 'Put the files at the paths shown under PROJECT.' : 'Save the program as main.aivl.'}${l.stdin?' Keep input.jsonl in the working directory.':''} From the checkout with a built Kit${out === undefined?'':' and OTP'}, use</p>${source('Shell',command)}</details>
      ${list(l.operations,op=>`<a href="#tour-op-${op.id}">${h(op.title)} <b>${form(hits(op))} ↗</b></a>`)}
    </div>
  </section>`;
}

function alternative(v, record) {
  const d = record.diagnostic;
  const at = d?.file ? [d.file,d.line,d.column].filter(Boolean).join(':') : 'Project';
  return `<div class="probe ${d ? 'denied' : 'allowed'}">
      <div><span class="tag">${d ? '' : 'Accepted · '}${labels[v.kind]}</span>${text(v.code)}</div>
      <div>${v.note ? `<p>${h(v.note)}</p>` : ''}
      ${d ? `<p class="location"><strong>${h(d.code)}</strong> · ${h(at)}</p><p class="message">${h(d.message)}</p>
        ${d.hint ? `<p>${h(d.hint)}</p>` : ''}
        <small>Project checks &nbsp; 4 · ${h(record.project4)} &nbsp; 3 · ${h(record.project3)}</small>`
        : v.kind === 'different' && record.stdout !== undefined ? `<small>Output</small> ${text(record.stdout.slice(0,-1))}` : ''}
      </div>
    </div>`;
}

function operationRow(op,l,proof) {
  const total = hits(op), errors = rejected(op);
  const variants = op.variants.map((v,i)=>({...v, record: proof[op.id+'/'+i]}));
  return `<section class="operation" id="tour-op-${op.id}" tabindex="-1" data-part="${l.key}" data-surface="${surface(op)}" data-forms="${total}" data-errors="${errors}" data-kinds="${variants.map(v=>v.kind).join(' ')}">
    <div class="op-grid">
      <div><small>${surface(op)}</small><a href="#tour-op-${op.id}" class="op-title">${h(op.title)}</a>
      <a class="to-lesson" href="#tour-${l.id}">${h(l.title)} ↗</a></div>
      <div class="quantity"><b>${total}</b><span> accepted</span></div>
      <div class="canonical"><span>Canonical</span>${text(op.canonical)}</div>
      <div class="others">${total === 1 ? '<small>No other equivalent spelling counted</small>' :
        list(variants.filter(counted),v=>`<div>${text(v.code)}<small>${labels[v.kind]}${v.note ? ' · '+h(v.note) : ''}</small></div>`)}</div>
    </div>
    <details class="comparison"><summary>${errors} rejected · ${variants.length} alternative${variants.length===1?'':'s'} tested</summary>
      <p><b>${h(op.file || (l.manifest ? main : 'main.aivl'))}</b> · ${h(op.note)}</p>
      ${list(variants.filter(v=>!counted(v)),v=>alternative(v,v.record))}
    </details>
  </section>`;
}

export function renderTour(read,version) {
  const {lessons, fingerprint} = loadTour(read);
  const ev = JSON.parse(read(directory+'evidence.json'));
  const all = [...cases(lessons)];
  const ops = lessons.flatMap(l=>l.operations), proof = ev.results;
  if (ev.version !== version || ev.edition !== 4 || ev.fingerprint !== fingerprint ||
      all.length !== Object.keys(proof).length || all.some(({id,lesson,v})=>{
        const row = proof[id];
        if (!row) return true;
        if (v?.error) return row.diagnostic?.code !== v.error || (row.project3 === 'ok' && row.project4 !== 'ok') !== (v.kind === 'historical');
        if (lesson.generate) return !row.checked || !row.outputs?.includes(lesson.generate) || !row.generated;
        if (!v && lesson.sql && JSON.stringify(lesson.sql)!==JSON.stringify(row.sql)) return true;
        return lesson.output === undefined ? !row.checked || !row.routes.includes(lesson.route) : row.stdout !== (v?.output ?? lesson.output)+'\n';
      })) throw Error('Stale tour evidence. Review the inputs and replay docs/research/tour/verify.mjs --record.');
  const multiple = ops.filter(o=>hits(o)>1).length;
  const explicit = ops.filter(o=>o.variants.some(v=>v.kind==='equivalent')).length;
  const frequencies = {};
  for (const op of ops) frequencies[hits(op)] = (frequencies[hits(op)] || 0) + 1;
  const count = kind => all.filter(c=>c.v?.kind===kind).length;
  const bad = count('rejected') + count('historical');
  const ran = Object.values(proof).filter(r=>r.stdout!==undefined).length;
  const generated = Object.values(proof).filter(r=>r.generated).length;
  const surfaces = ['Aiv source','Manifest','Infrastructure'].map(name=>{
    const subset = ops.filter(o=>surface(o)===name);
    return {name,total:subset.length,multiple:subset.filter(o=>hits(o)>1).length};
  });
  const extras = guides({read,h,text,source,lessons,ev});
  const jump = list(Object.entries(groups),([k,g])=>`<option value="${lessons.find(l=>l.key===k).id}">${h(g)}</option>`) +
    `<optgroup label="Field guides">${list(extras,g=>`<option value="${g.id}">${h(g.title)}</option>`)}</optgroup>`;
  const shortcuts = [['linear-chain','Pipes'],['syntax-review','Parentheses'],['explicit-parameters','Typed functions'],
    ['api','Library'],['policy-module','Modules'],['server-setup','aiv.toml'],['postgres-ledger','PostgreSQL'],
    ['deployment','Access & HTTPS'],['ui-projection','Frontend'],['native','Native']];
  const start = `<nav class="quick-start" aria-label="Selected topics">${list(shortcuts,([id,name])=>`<a href="#tour-${id}">${h(name)} ↗</a>`)}</nav>`;
  const rail = list(Object.entries(groups), ([key,group])=>`<div><h3>${h(group)}</h3>${list(lessons.filter(l=>l.key===key),l=>`<a href="#tour-${l.id}"><span>${two(lessons.indexOf(l)+1)}</span>${h(l.title)}</a>`)}</div>`);
  const page = (bookMode) => `<a class="tour-skip" href="#tour-hello">Skip to first lesson</a>
    <header class="tour-bar"><div>
      <a class="tour-brand" href="#tour"><em>Aiv</em><span>Language tour</span></a>
      <div class="tour-tabs" role="navigation" aria-label="Tour views">
        <a href="#tour" data-view="lessons">Lessons</a>
        <a href="#tour-reference" data-view="reference">Types<span> &amp; APIs</span></a>
        <a href="#tour-inventory" data-view="inventory" aria-label="Syntax inventory">Syntax<span> inventory</span></a>
        <a href="#tour-rejected" data-view="rejected">Diagnostics</a>
      </div>
      ${bookMode ? '<a class="back-book" href="#language">← Guide</a>' : `<span class="tour-version">Edition 4 <b>·</b> ${h(version)}</span>`}
      <button type="button" class="open-index" aria-controls="tour-index" aria-expanded="false">Index ☰</button>
    </div></header>
    <div id="tour-lessons">
      <div id="tour-index" role="navigation" aria-label="Lesson index">
        <label><span>Find a lesson</span><input type="search" placeholder="Find a lesson…" autocomplete="off"></label>
        <select aria-label="Jump to topic"><option value="">Jump to topic…</option>${jump}</select>
        <div class="rail-list">${rail}<div><h3>Field guides</h3>${list(extras,g=>`<a href="#tour-${g.id}"><span>↳</span>${h(g.title)}</a>`)}</div><p hidden>No lessons found.</p></div>
        <div class="rail-end">${lessons.length} lessons · ${extras.length} guides<span>${h(version)}</span></div>
      </div>
      <div class="reading">
        <h1 class="sr">Aiv language tour</h1>
        ${list(lessons,(l,i)=>lessonBlock(l,i,proof)+(i===0?start:''))}
        ${list(extras,g=>`<section class="lesson field-guide" id="tour-${g.id}" tabindex="-1">
          <div class="overline">Field guide</div>
          <h2><a href="#tour-${g.id}">${h(g.title)} <span aria-hidden="true">#</span></a></h2>
          ${g.body}</section>`)}
        <a class="finish" href="#tour-inventory">Compare all ${ops.length} operations →</a>
      </div>
    </div>
    <div id="tour-inventory" tabindex="-1">
      <div id="tour-rejected" tabindex="-1"></div><div id="tour-multiple" tabindex="-1"></div>
      <div class="overline">Edition 4 &nbsp; / &nbsp; ${h(version)}</div>
      <h1>Syntax inventory</h1>
      <p class="intro-line"><a href="#tour-multiple">${multiple} of ${ops.length} operations</a> have multiple accepted forms in this sample.
        ${explicit} have an equivalent spelling beyond sugar. The other ${multiple-explicit} have only sugar or its expansion as an alternative.</p>
      <div class="surface-counts">${list(surfaces,s=>`<span>${s.name} <strong>${s.multiple} / ${s.total}</strong></span>`)}<a href="#tour-syntax-review">Review parentheses ↗</a></div>
      <details class="scope"><summary>How the counts work</summary>
        <p>One row covers one operation in one fixed example. Count the recommended spelling once, then add ${count('equivalent')} equivalent spellings and ${count('sugar')} cases of sugar or its expansion across all rows. Sugar is a shorthand for a longer form. This gives ${ops.reduce((sum,o)=>sum+hits(o),0)} counted spellings. A canonical spelling is the teaching choice when the Kit permits several. Literal forms count as written.</p>
        <p>Exclude ${count('spacing')} spacing changes, ${count('grouping')} redundant groups and ${count('different')} programs with different meaning. Equivalent means the same operation in the stated context. Running a sample alone cannot prove equivalence for every input.</p>
        <p>${lessons.length} base programs plus ${all.length-lessons.length} single replacements give ${all.length} edition 4 checks. ${ran} ran on BEAM, ${all.length-ran-bad-generated} passed service inspection, ${generated} generated infrastructure and ${bad} failed. Of the failures, ${count('historical')} passed in edition 3 under the corresponding project policy. These historical forms include retired aliases and layout rules.</p>
        <p>Replace the exact canonical fragment once in the linked lesson. Diagnostics show the first Kit error and separate project results. Single input has extra restrictions. Use the canonical column for the repair, even when a lower-level message suggests another language’s syntax.</p>
        <p>The breakdown shows rows with multiple forms over all rows for that file family. Manifest means aiv.toml. Infrastructure means files under infra/. Source covers program modules. The ${extras.length} field guides, arbitrary rewrites, combinations, other profiles and live service behavior are outside the counts. Replay with <code>just tour-check</code>.</p>
      </details>
      <div class="filters">
        <input aria-label="Search operations, spellings or diagnostics" type="search" placeholder="Search code, title or error…" autocomplete="off">
        <select aria-label="Topic"><option value="">All topics</option>${list(Object.entries(groups),([k,g])=>`<option value="${k}">${h(g)}</option>`)}</select>
        <select aria-label="Spelling filter">
          <option value="">All operations</option><option value="many">Multiple forms (${multiple})</option>
          <optgroup label="Counted spellings">${list(Object.entries(frequencies),([n,f])=>`<option value="${n}">${form(+n)} (${f})</option>`)}</optgroup>
          <optgroup label="Has an alternative">${list(Object.entries(labels),([k,g])=>`<option value="${k}">${h(g)}</option>`)}</optgroup>
        </select>
        <select aria-label="File family"><option value="">All files</option>${list(surfaces,s=>`<option value="${s.name}">${s.name} (${s.total})</option>`)}</select>
        <button type="button">Reset</button>
      </div>
      <div class="match-line"><span role="status"></span><button type="button">Expand details</button></div>
      <div class="op-grid columns"><span>Operation / lesson</span><span>Forms</span><span>Canonical</span><span>Other accepted forms</span></div>
      ${list(lessons,l=>list(l.operations,op=>operationRow(op,l,proof)))}
    </div>
    <div class="tour-end">Aiv ${h(version)} · Edition 4 · Offline reference ${bookMode ? '<a href="#source-docs-research-tour-md">Method and sources</a>' : ''} <a href="#tour">Back to lessons ↑</a></div>`;
  const css = read('docs/research/portal/tour.css'), js = read('docs/research/portal/tour.js');
  const book = `<article id="tour" data-live data-label="Language tour" tabindex="-1">${page(true)}</article>`;
  const html = `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Aiv · Language tour</title><link rel="icon" href="data:,">
<style>body{margin:0}${css}</style></head>
<body><main id="tour" tabindex="-1">${page(false)}</main><script>${js}</script></body></html>
`;
  return {book,html,css,js,stats:`${lessons.length} lessons · ${ops.length} operations · ${multiple} with multiple forms · ${ran} runs · ${bad} rejections`};
}
