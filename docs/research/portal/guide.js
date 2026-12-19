;(()=>{
  const data = JSON.parse(get('aiv-state').textContent);
  const tracker = data.project_status;
  const last = data.last_check;
  const target = get('state-text');
  target.textContent = JSON.stringify(data,null,2);
  get('copy-state').onclick = async function(){
    const content = [
      data.document,'Aiv '+data.source_version+' · '+data.revision,
      ...data.pending_review,...Object.keys(data.pending_files),
      'Goal · '+tracker.goal,'Delivered · '+tracker.delivered,
      'In progress · '+tracker.in_progress,'Next · '+tracker.next,
      'How to verify · '+tracker.exit_test,
      'Open question · '+tracker.open_question,
      'Limits',...tracker.limits.map(l=>'• '+l),
      'Last check · '+(last.date||'pending')+' · '+(last.revision||'')+
      ' · '+data.tests_passed_at_revision+' tests passed on that revision.',
      'Read Aiv.html · '+tracker.reading_order.map(k=>'#'+k).join(' → '),data.maintenance
    ].join('\n');
    try{await navigator.clipboard.writeText(content);this.textContent='Summary copied'}
    catch{
      get('machine').open=true;
      const selection=getSelection(), range=document.createRange();
      range.selectNodeContents(target);selection.removeAllRanges();selection.addRange(range);
      this.textContent='Status selected for copying';
    }
    setTimeout(()=>this.textContent='Copy agent briefing',2400);
  };
  const filter=get('locate');
  const sections=all('.files');
  filter.oninput=()=>{
    const terms=normal(filter.value.trim()).split(/\s+/);
    let n=0;
    for(const section of sections){
      const label=one('h2',section).textContent;
      let shown=0;
      for(const file of all('details',section)){
        const text=normal(file.dataset.path+' '+label);
        file.hidden=!terms.every(t=>text.includes(t));
        if(!file.hidden)shown++;
      }
      n+=shown;section.hidden=shown===0;
    }
    get('matches').textContent=n+(n===1?' file':' files');
  };
  filter.oninput();
  route();
})();
