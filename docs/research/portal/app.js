'use strict';
const one = (q, root=document) => root.querySelector(q);
const all = (q, root=document) => Array.from(root.querySelectorAll(q));
const lab = JSON.parse(one('#lab-data').textContent);
const escapeHTML = s => String(s).replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;').replaceAll('"','&quot;');
const get = id => document.getElementById(id);
const count = n => n.toLocaleString('en-US');
const row = (a,b,warn=false) => '<div class="row"><span>'+escapeHTML(a)+'</span><b class="'+(warn?'warn':'')+'">'+escapeHTML(b)+'</b></div>';

function showPilot(){
  const fault = get('pilot-fault').value;
  get('pilot-result').innerHTML = ['aiv','gleam'].map(lang=>{
    const differences = lab.pilot.mutations[lang+'.'+fault];
    const total = lab.pilot.submissions['publish.'+lang].traces.flat().length;
    const mismatches = channel => differences.filter(d=>d[2]===channel).length;
    const replies = mismatches('response'), writes = mismatches('writes');
    return '<p class="cap">'+(lang==='aiv'?'Aiv':'Gleam with contracts')+'</p>'+
      row('Incorrect replies', replies+' of '+total, replies>0)+
      row('Incorrect writes', writes+' of '+total, writes>0);
  }).join('');
}
get('pilot-fault').onchange=showPilot;
showPilot();

function showMeaning(){
  const choice=get('trigger').value;
  const versions={
    ask:['Open decision','Ana and Luis approve revision 7. Nobody presses “Publish”. Can readers see it yet?','Prepare the shared tests. Wait for a decision on the trigger.'],
    manual:['Still private','The second approval enables publication. No notification is recorded until an authorized editor requests publication.','With two votes and no request, expect zero publications and zero notifications.'],
    auto:['Publication starts','AI must identify which system identity may commit the change. Resolve any missing policy before enabling automation.','With automation authorized, repeating the second vote must leave one publication and a single pending notification.']
  };
  const [title,scenario,test]=versions[choice];
  get('meaning').innerHTML='<p><strong class="outcome">'+title+'</strong></p><p>'+scenario+'</p><p><b>AI task</b> · '+test+'</p>';
}
get('trigger').onchange=showMeaning;
showMeaning();

const samples = {
  documented:['Retry after losing the reply', 'PUB-02 · PUB-03', 'The chapter was already published when the reply was lost. The same request recovered the original receipt. Only one notification was recorded.'],
  no_request:['Nobody presses “Publish”','PUB-01 · Manual trigger', 'The chapter remains private. The approvals enable the action. The editor has yet to request it.'],
  no_votes:['No approvals yet','PUB-01','The editor needs approval from two different people.'],
  one_vote:['Only one person approves','PUB-01','One more person must approve this revision.'],
  same_person:['Ana approves twice','PUB-01','Only one person counts. Adding up both rows would give the wrong answer.'],
  stale_vote:['One approval is stale','PUB-01','The earlier approval does not apply to revision 7.'],
  three_people:['Three different people approve','PUB-01','The minimum of two is met. Requiring exactly two would block this valid publication.'],
  concurrent_edit:['The chapter changes at commit time','PUB-01','The requested revision is no longer current. The editor must review the new version.'],
  revocation:['The editor loses permission','PUB-01 · Authorization','The operation stopped when it checked current permissions. No notification was created.'],
  replay:['The same request repeats','PUB-02','Both replies indicate success because they refer to the same confirmed publication.'],
  other_request:['Another request for revision 7','PUB-02','The first request committed. The second has a different identity and receives a conflict. This model processes them in order.'],
  follower_changes:['Followers change','PUB-03','Luz remains eligible. Sol unsubscribed and Mar subscribed later. The experiment checks recipient selection.']
};
const labels = {Published:'Published',Pending:'Checking publication',Denied:'Denied',Conflict:'Conflict'};
const defectLabels = {
  count_rows:'Two votes by one person count twice', mix_revisions:'An old approval counts',
  exactly_two:'A third person causes rejection', ignore_edit:'A stale revision is published',
  skip_authorization:'A revocation is ignored', omit_notice:'The pending notification is missing',
  silence_means_denial:'Silence is treated as denial', repeat_write:'The retry repeats the write',
  duplicate_other_request:'Different requests publish twice', fake_success:'A change is reported but never recorded',
  wrong_receipt:'The receipt is for another revision', include_new_followers:'A later subscriber is included',
  ignore_unsubscribes:'An unsubscribe is ignored'
};
function showScenario() {
  const name = get('scenario-picker').value, info = samples[name], r=lab.acceptance.reference[name];
  const sequence = r.responses.map(t=>labels[t]).join(' → ') || 'Still private';
  let s = '<p class="cap">'+escapeHTML(info[1])+'</p><strong class="outcome">'+escapeHTML(sequence)+'</strong><p>'+escapeHTML(info[2])+'</p>';
  s += '<div class="facts"><div>Publications<b>'+r.commits+'</b></div><div>Recorded notices<b>'+r.notice_jobs+'</b></div><div>Receipt request ID<b>'+(r.receipt_for?escapeHTML(r.receipt_for[0]):'—')+'</b></div></div>';
  if (r.recipients) s += row('Model recipients',r.recipients.join(', '));
  if (r.after_drop) s += row('Before the retry',r.after_drop[0]+' change and '+r.after_drop[1]+' notice');
  get('evidence').innerHTML = s;
}
function showFaults(){
  const mode=get('checks').value, faults=Object.entries(lab.acceptance.detected);
  const known=faults.filter(([,v])=>mode==='all'||v[mode]).length;
  let s=row('Defects detected',known+' of '+faults.length);
  s+='<div class="segments" aria-hidden="true">'+faults.map(([,v])=>'<i class="'+(mode==='all'||v[mode]?'found':'')+'"></i>').join('')+'</div>';
  if(known===faults.length){
    s+='<p>All mutations in this set were detected. Other defects may be missing from the set.</p>';
  } else {
    s+='<strong>Undetected defects</strong><ul>'+faults.filter(([,v])=>!v[mode]).map(([k])=>'<li>'+escapeHTML(defectLabels[k])+'</li>').join('')+'</ul>';
  }
  get('faults').innerHTML=s;
}
function inspectProtocol() {
  const index=Number(get('case').value), r=lab.protocols[index], ok=r.result==='accepted';
  const reasons={'obligation':'Missing exit condition','permission':'Missing authorization','support':'Incompatible provider','identity':'Wrong identity','order':'Incorrect order of use'};
  let s=row('Permissions alone',r.actions_permitted?'Path accepted':'Path rejected');
  s+=row('Permissions and protocol',ok?'Path accepted':reasons[r.result]||r.result,!ok);
  s+=ok?'<p>'+r.detail+' program point and state pairs visited.</p>':'<pre><code>'+escapeHTML(r.detail.join('\n'))+'</code></pre>';
  if(index===13)s+='<p class="warn"><strong>Model limit.</strong> The loop can hold the image forever without reaching an invalid exit.</p>';
  get('observation').innerHTML=s;
}
function choose(n){
  const pair=lab.sizes.filter(d=>d[0]===n), max=Math.max(...pair.map(d=>d[2]));
  all('#modules button').forEach(b=>b.setAttribute('aria-pressed',+b.value===n));
  get('costs').innerHTML=pair.map(d=>row(d[1]===1?'One function allowed':'All functions allowed',count(d[2])+' tokens · '+d[3].toFixed(1)+' ms')+
    '<div class="bar"><i style="width:'+100*d[2]/max+'%"></i></div>').join('');
}
Object.entries(samples).forEach(([key,fields])=>get('scenario-picker').add(new Option(fields[0],key)));
lab.protocols.forEach((v,i)=>get('case').add(new Option(v.name,String(i))));
get('case').value='2';
get('case').onchange=inspectProtocol;
get('scenario-picker').onchange=showScenario;
get('checks').onchange=showFaults;
all('#modules button').forEach(b=>b.onclick=()=>choose(+b.value));
inspectProtocol();showScenario();showFaults();choose(1024);

function showMoment(){
  const n=Number(get('moment').value),visible=get('withLedger').checked;
  const times=[0,8,12,500,840,851,900], stages=['Request sent','Service validates the votes','Transaction commits','Reply lost','Client checks again','Receipt recovered','Notification still queued'];
  get('stepBack').disabled=n===0;get('stepNext').disabled=n===times.length-1;
  get('time').textContent='Step '+(n+1)+' of 7 · '+times[n]+' ms';
  get('moment').setAttribute('aria-valuetext',get('time').textContent);
  const known=n>=2&&visible;
  const headline=(!visible&&(n===2||n===6))?'No signal is visible at this step':stages[n];
  const ui=n<3?'Waiting for a reply':n<5?'Checking publication':'Published';
  const notice=!known?'Unverified':n<6?'Recorded · dispatch unverified':'Q8 is still pending';
  let s='<strong class="outcome">'+headline+'</strong>'+row('Editor sees',ui);
  s+=row('PUB-01 · Approvals',n===0?'Unchecked':(known?'Two valid at commit':'Two at initial validation'));
  s+=row('PUB-02 · Verified publications',known?'One · receipt R2':'Unverified',!known);
  s+=row('PUB-03 · Notification',notice,!known);
  if(n>=3&&n<5)s+='<p>The editor does not know the outcome. Retrieving the same request avoids starting a second publication.</p>';
  if(n>=5&&!visible)s+='<p>The service reported success. Without protected evidence, the evaluator cannot verify the number of writes or the existence of the notification.</p>';
  get('incident').innerHTML=s;
}
get('moment').oninput=get('withLedger').onchange=showMoment;
get('stepBack').onclick=()=>{get('moment').stepDown();showMoment()};
get('stepNext').onclick=()=>{get('moment').stepUp();showMoment()};
showMoment();

const chapters=all('main article'), nav=all('#map a'), mobile=matchMedia('(max-width: 800px)');
function toggleMenu(open) {
  get('rail').classList.toggle('open',open); get('menu').setAttribute('aria-expanded',open);
  if(open) revealCurrent();
}
function revealCurrent(){
  const el=one('#map [aria-current]'), sidebar=get('map');
  if(!el)return;
  const r=el.getBoundingClientRect(),box=sidebar.getBoundingClientRect();
  if (r.bottom>box.bottom||r.top<box.top)sidebar.scrollTop+=r.top-box.top-sidebar.clientHeight*.42;
}
get('menu').onclick=()=>toggleMenu(!get('rail').classList.contains('open'));
get('shade').onclick=()=>toggleMenu(false);
function closePopups(){
  toggleMenu(false);
  all('details.contents[open]').forEach(d=>d.open=false);
}
function route(){
  let hash=location.hash.substring(1);
  try{hash=decodeURIComponent(hash)}catch{}
  let target=get(hash), chapter=target?.closest('article');
  if(!chapter)target=chapter=get('current');
  if (chapter.id==='archive' && target!==chapter) {
    get('locate').value='';
    get('locate').dispatchEvent(new Event('input'));
    if(target.matches('details'))target.open=true;
  }
  chapters.forEach(el=>{el.hidden=el!==chapter});
  chapter.tourRoute?.(target);
  get('legacy').open = chapter.hasAttribute('data-archived');
  nav.forEach(a=>a.hash==='#'+chapter.id?a.setAttribute('aria-current','page'):a.removeAttribute('aria-current'));
  document.title=chapter.dataset.label+' · Aiv';
  closePopups();
  if(!mobile.matches)revealCurrent();
  (chapter.tourRoute && target.hasAttribute('tabindex') ? target : chapter).focus({preventScroll:true});
  if(target===chapter)scrollTo(0,0);
  else target.scrollIntoView({block:'start'});
}
window.addEventListener('hashchange',route);
document.addEventListener('click',e=>{
  if(!e.target.closest('details.contents'))all('details.contents[open]').forEach(d=>d.open=false);
  const a=e.target.closest('a[href^="#"]');
  if(!a||e.ctrlKey||e.metaKey||e.shiftKey||e.altKey)return;
  if(a.hash==='#main'){e.preventDefault();get('main').focus();return}
  if(get('lookup').open)get('lookup').close();
  closePopups();
  if(a.hash===location.hash){e.preventDefault();route();}
});
all('.print').forEach(b=>b.onclick=()=>window.print());
all('.copy').forEach(b=>b.onclick=async()=>{
  const code=one('code',b.closest('.snippet'));
  try{await navigator.clipboard.writeText(code.textContent);b.textContent='Copied'}
  catch{
    const selection=getSelection(), range=document.createRange();
    range.selectNodeContents(code);selection.removeAllRanges();selection.addRange(range);
    b.textContent=document.execCommand('copy')?'Copied':'Text selected';
  }
  setTimeout(()=>b.textContent='Copy',2000);
});

const normal=s=>s.toLowerCase().normalize('NFD').replace(/[\u0300-\u036f]/g,'');
const index=[];
chapters.forEach(article=>{
  if (article.id==='tour') {
    index.push({live:true,id:article.id,title:article.dataset.label,label:'Build',full:'Syntax inventory and diagnostics',first:true});
    for (const node of all('.lesson,.operation',article)) {
      index.push({live:true,id:node.id,title:one('h2,.op-title',node).textContent,label:article.dataset.label,full:node.textContent,first:false});
    }
    return;
  }
  let section;
  for(const node of article.children){
    if(node.matches('.files')){
      for (const file of all('details[data-path]',node)) {
        index.push({id:file.id,title:file.dataset.path,label:file.dataset.label,full:one('code',file).textContent,first:false});
      }
    }else if(node.matches('h1,h2')){
      const title=node.textContent.replace(/§$/,'').trim();
      const label=(article.hasAttribute('data-archived')?'Retired · ':'')+article.dataset.label;
      section={live:article.hasAttribute('data-live'),id:node.id||article.id,title,label,full:'',first:node.tagName==='H1'};
      index.push(section);
    }else if(section&&!node.matches('footer,.original,.routes')){
      section.full+=' '+node.textContent.replace(/\s+/g,' ').trim();
    }
  }
});
// Reuse normalized text across keystrokes, especially for the larger evidence files.
for(const entry of index)entry.text=normal(entry.full);
const q=get('q'), modal=get('lookup');
function search(){
  const term=normal(q.value.trim()), words=term.split(/\s+/);
  const results=index.map(s=>{
    if(!term)return {...s,score:s.first&&s.live?1:0};
    const title=normal(s.title), text=s.text, group=normal(s.label);
    if(!words.every(w=>title.includes(w)||text.includes(w)||(s.first&&group.includes(w))))return {...s,score:0};
    const pos=text.indexOf(words[0]);
    const score=(s.live?25:0)+(s.first&&group.includes(term)?12:0)+(title.includes(term)?8:0)+(text.includes(term)?4:0)+1;
    return {...s,score,pos};
  }).filter(s=>s.score).sort((a,b)=>b.score-a.score);
  get('hits').replaceChildren();
  get('nresults').textContent=term?results.length+(results.length===1?' result':' results'):'Browse chapters';
  for(const s of results.slice(0,100)){
    const a=document.createElement('a');a.href='#'+s.id;
    const start=Math.max(0,(s.pos||0)-40), slice=s.full.slice(start,start+150).trim();
    a.innerHTML='<small>'+escapeHTML(s.label)+'</small><b>'+escapeHTML(s.title)+'</b>'+
      (term?'<span>'+(start?'…':'')+escapeHTML(slice)+(s.full.length>start+150?'…':'')+'</span>':'');
    get('hits').append(a);
  }
  if(results.length>100)get('nresults').textContent+=' · Showing the first 100. Refine your search to narrow the list.';
  get('hits').scrollTop=0;
}
function openSearch(){
  closePopups();q.value='';search();modal.showModal();q.focus();
}
get('find').onclick=get('findSmall').onclick=openSearch;
q.oninput=search;
modal.addEventListener('keydown',e=>{
  const hits=all('#hits a'),i=hits.indexOf(document.activeElement);
  if(e.key==='Enter'&&e.target===q){e.preventDefault();hits[0]?.click()}
  if(e.key==='ArrowDown'){e.preventDefault();hits[Math.min(i+1,hits.length-1)]?.focus()}
  if(e.key==='ArrowUp'){e.preventDefault();(i<1?q:hits[i-1]).focus()}
});
document.addEventListener('keydown',e=>{
  if((e.key.toLowerCase()==='k'&&(e.metaKey||e.ctrlKey))||(e.key==='/'&&!modal.open&&!e.target.matches('input,textarea,select'))){
    e.preventDefault();if(!modal.open)openSearch();
  }
  if(e.key==='Escape')closePopups();
});
document.documentElement.classList.add('ready');
