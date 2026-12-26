;(() => {
  const root = document.getElementById('tour');
  const get = selector => root.querySelector(selector);
  const items = selector => Array.from(root.querySelectorAll(selector));
  const lessons = items('.lesson'), links = items('.rail-list a'), rows = items('.operation');
  const inventory = get('#tour-inventory'), reading = get('#tour-lessons');
  const menu = get('.open-index'), finder = get('#tour-index input'), query = get('.filters input');
  const [topic, kind, family] = items('.filters select');
  const expand = get('.match-line button');
  const mobile = matchMedia('(max-width: 800px)');
  const standalone = root.tagName === 'MAIN';
  let diagnostics = false;

  function openMenu(open) {
    menu.setAttribute('aria-expanded',String(open));
    root.classList.toggle('index-open',open);
    if (open) finder.focus();
  }
  menu.onclick = () => openMenu(!root.classList.contains('index-open'));
  root.addEventListener('keydown',e=>{
    if (e.key === 'Escape' && root.classList.contains('index-open')) {
      openMenu(false);
      menu.focus();
    }
  });
  root.addEventListener('focusout',e=>{
    if (e.relatedTarget && !e.relatedTarget.closest('#tour-index,.open-index')) openMenu(false);
  });
  mobile.addEventListener('change',()=>openMenu(false));
  const words = s => s.trim().toLowerCase().split(/\s+/);
  const jump = get('#tour-index select');
  jump.onchange = () => {
    if (!jump.value) return;
    get('.rail-list a[href="#tour-'+jump.value+'"]').click();
    jump.value = '';
  };
  const apiQuery = get('.api-search input'), names = items('.catalogue > div');
  apiQuery.oninput = () => {
    const terms = words(apiQuery.value);
    let found = 0;
    for (const row of names) {
      row.hidden = !terms.every(w=>row.textContent.toLowerCase().includes(w));
      if (!row.hidden) found++;
    }
    items('.catalogue').forEach(g=>g.hidden=!g.querySelector('div:not([hidden])'));
    get('.api-search span').textContent = found+' of '+names.length+' entries';
  };
  apiQuery.oninput();
  const lessonText = lessons.map((l,i)=>(links[i].textContent+' '+l.textContent).toLowerCase());
  finder.oninput = () => {
    const terms = words(finder.value);
    links.forEach((link,i)=>link.hidden = !terms.every(w=>lessonText[i].includes(w)));
    items('.rail-list > div').forEach(group=>group.hidden = !group.querySelector('a:not([hidden])'));
    get('.rail-list p').hidden = links.some(a=>!a.hidden);
  };
  finder.onkeydown = e=>{
    if (e.key==='Enter') links.find(a=>!a.hidden)?.click();
  };

  function updateExpand() {
    expand.textContent = rows.some(r=>!r.hidden && !r.querySelector('details').open) ? 'Expand details' : 'Collapse details';
  }
  const searchable = rows.map(r=>r.textContent.toLowerCase());
  function filter() {
    const terms = words(query.value);
    let shown = 0, errors = 0;
    rows.forEach((r,i)=>{
      const {forms,part,kinds} = r.dataset;
      const match = !kind.value || forms===kind.value || (kind.value==='many' && +forms>1) ||
        (kind.value==='rejected' && +r.dataset.errors>0) || kinds.split(' ').includes(kind.value);
      r.hidden = (diagnostics && !+r.dataset.errors) || !match || (family.value && family.value!==r.dataset.surface) ||
        (topic.value && part!==topic.value) || !terms.every(w=>searchable[i].includes(w));
      if (!r.hidden) {
        shown++;
        errors += +r.dataset.errors;
      }
    });
    get('.match-line span').textContent = shown ? shown+' of '+rows.length+' operations · '+errors+' rejections in these rows' : 'No matches. Try another spelling or reset the filters.';
    expand.hidden = !shown;
    updateExpand();
  }
  function reset() {
    query.value = topic.value = kind.value = family.value = '';
    filter();
  }
  get('.filters button').onclick = reset;
  for (const control of [query,topic,kind,family]) control.oninput = filter;
  expand.onclick = ()=>{
    const open = expand.textContent==='Expand details';
    rows.forEach(r=>{if (!r.hidden) r.querySelector('details').open=open});
    updateExpand();
  };
  inventory.addEventListener('toggle',updateExpand,true);

  let pending = false;
  function showView(view) {
    items('[data-view]').forEach(a=>a.dataset.view===view ? a.setAttribute('aria-current','page') : a.removeAttribute('aria-current'));
  }
  function follow() {
    pending = false;
    if (root.hidden || reading.hidden) return;
    const top = get('.tour-bar').getBoundingClientRect().bottom + 56;
    let active = 0;
    for (let i=1;i<lessons.length && lessons[i].getBoundingClientRect().top<=top;i++) active=i;
    const link = links[active];
    showView(['tour-reference','tour-api'].includes(lessons[active].id)?'reference':'lessons');
    if (link.hasAttribute('aria-current')) return;
    links.forEach(a=>a.removeAttribute('aria-current'));
    link.setAttribute('aria-current','location');
    const rail = get('.rail-list'), box = rail.getBoundingClientRect(), pos = link.getBoundingClientRect();
    if (pos.top<box.top || pos.bottom>box.bottom)
      rail.scrollTop+=pos.top-box.top-rail.clientHeight*.35;
  }
  function schedule() {
    if (!pending) {pending=true;requestAnimationFrame(follow)}
  }
  window.addEventListener('scroll',schedule,{passive:true});
  window.addEventListener('resize',schedule);

  root.tourRoute = target => {
    openMenu(false);
    diagnostics = target.id==='tour-rejected';
    const many = target.id==='tour-multiple';
    const inTable = inventory.contains(target);
    const view = diagnostics ? 'rejected' : inTable ? 'inventory' : 'lessons';
    showView(view);
    reading.hidden = inTable;
    inventory.hidden = !inTable;
    inventory.classList.toggle('show-errors',diagnostics);
    menu.hidden = inTable;
    if (inTable) {
      get('#tour-inventory h1').textContent = diagnostics ? 'Rejected spellings' : 'Syntax inventory';
      rows.forEach(r=>r.querySelector('details').open=diagnostics || r===target);
      reset();
      if (many) {kind.value='many'; filter()}
    } else {
      finder.value='';
      finder.oninput();
      schedule();
    }
    const label = target===inventory || diagnostics || many ? get('#tour-inventory h1').textContent :
      target.matches('.lesson,.operation') ? target.querySelector('h2,.op-title').textContent.replace(/ #$/,'') : '';
    if (standalone) document.title = (label ? label+' · ' : '') + 'Aiv language tour';
  };

  for (const b of items('.clip')) {
    const title = b.getAttribute('aria-label');
    b.onclick = async () => {
      const code = b.closest('.program').querySelector('code');
      let message = 'Copied';
      try {await navigator.clipboard.writeText(code.textContent+'\n')}
      catch {
        const selection = getSelection(), range = document.createRange();
        range.selectNodeContents(code);
        selection.removeAllRanges();
        selection.addRange(range);
        if (!document.execCommand('copy')) message = 'Selected';
      }
      b.querySelector('span').textContent = message;
      b.setAttribute('aria-label',message);
      setTimeout(()=>{b.querySelector('span').textContent='Copy';b.setAttribute('aria-label',title)},1800);
    };
  }
  if (standalone) {
    function route() {
      const target = document.getElementById(location.hash.slice(1)) || root;
      root.tourRoute(target);
      if (target!==root) target.focus({preventScroll:true});
      if (target===root || target===inventory || diagnostics || target.id==='tour-multiple') scrollTo(0,0);
      else target.scrollIntoView({block:'start'});
    }
    window.addEventListener('hashchange',route);
    root.addEventListener('click',e=>{
      const a=e.target.closest('a[href^="#"]');
      if (a && a.hash===location.hash && !e.ctrlKey && !e.metaKey && !e.shiftKey && !e.altKey) {
        e.preventDefault();route();
      }
    });
    route();
  }
})();
