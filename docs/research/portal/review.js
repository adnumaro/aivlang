;(() => {
  const el = key => document.getElementById('review-' + key);
  const panel = document.getElementById('review');
  if (!panel) return;
  // The chapter provides the questions and evidence requirements.
  const table = panel.closest('article').querySelector('table');
  const questions = Array.from(table.querySelectorAll('tbody tr'), tr =>
    Array.from(tr.cells, c => c.textContent.trim()));
  const choices = [
    {example:'Reproducible problem', vague:'Problem has yet to be reproduced'},
    {limits:'Valid cases and boundaries tested', breaks:'Breaks a guarantee', excludes:'Rejects a valid case'},
    {clear:'Fix identified', opaque:'Insufficient diagnostic'},
    {derived:'Derived from the contract', resolved:'Product has already decided', ask:'Needs a product decision'},
    {lib:'Library, adapter or profile', kit:'Aiv Kit is sufficient', core:'Requires compiler analysis', redundant:'Equivalent solution already exists'},
    {improvement:'Measured improvement', necessary:'Measured and justified cost', expensive:'Unjustified cost'},
    {observed:'Independent verification', missing:'Missing evidence under failure', escalates:'Allows authority escalation'},
    {evolution:'Evolution plan in place', risk:'Compatibility untested'}
  ];
  if (questions.length !== choices.length) {
    panel.classList.remove('js');
    panel.hidden = true;
    return;
  }
  const drafts = {
    new:{name:'', rows:questions.map(() => ['', ''])},
    effects:{name:'Detect indirect writes in queries', rows:[
      ['example','A query can change data by calling remember. Reproduce in examples/rejected.'],
      ['limits','Aiv 0.1.0 allows reads and rejects the indirect write. Analysis currently restricts function values.'],
      ['clear','E201 shows main.main → main.remember → aiv/store.put. Extract the write and keep the query read-only.'],
      ['derived','The query contract allows at most Read.'],
      ['core','The private helper signature alone is insufficient. Aiv 0.1.0 analyzes effects along the call chain.'],
      ['','','Compare the cost per task with the same check in Gleam.'],
      ['observed','Verify the result of aivk check and the E201 path in CLI tests. Rejection precedes execution.'],
      ['evolution','Preserve pure, query and write cases when adding closures. Repeat delegation tests.']
    ]},
    folders:{name:'Require fixed folders in every application', rows:[
      ['example','Prevent an editorial module from writing membership data.'],
      ['','A variant with three roles and an opaque type still allowed the improper write.'],
      ['','Verify a diagnostic identifying both resource and module.'],
      ['derived','Physical layout grants no authority. The approved policy sets the boundary.'],
      ['','Compare this proposal with an Aiv Kit template and identical permissions.'],
      ['','The English example grew from 461 to 472 tokens. Lookups and valid deliveries remain unmeasured.'],
      ['missing','Check write targets at the adapter and test renames and aliases.'],
      ['risk','Test migrations between folder layouts.']
    ]}
  };
  let step = 0;
  const draft = () => drafts[el('example').value];
  const complete = ([value,note]) => Boolean(value && note.trim());
  const noteHint = el('note').placeholder;
  const steps = questions.map(([q],i) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.textContent = i + 1;
    b.title = q;
    b.onclick = () => show(i);
    el('steps').append(b);
    return b;
  });
  function assess() {
    const {name, rows} = draft();
    const [,limits,diagnosis,policy,layer,cost,check,life] = rows.map(r => r[0]);
    const missing = rows.flatMap((r,i) => complete(r) ? [] : [i+1]);
    const gaps = missing.length ? ' Complete questions ' + missing.join(', ') + '.' : '';
    if (limits === 'breaks' || check === 'escalates')
      return ['Reject this variant','A guarantee was broken or authority increased. Preserve the contract and test another solution.' + gaps];
    if (policy === 'ask')
      return ['Product decision pending','Present two observable outcomes and ask product engineering to resolve the difference before choosing an implementation.' + gaps];
    if (layer === 'redundant' || cost === 'expensive')
      return ['Reject the extension','The existing alternative is sufficient or the measured cost is unjustified.' + gaps];
    if (rows[0][0] === 'vague' || limits === 'excludes' || diagnosis === 'opaque' || check === 'missing' || life === 'risk')
      return ['Defer the proposal','Review ' + [0,1,2,6,7].filter(i => ['vague','excludes','opaque','missing','risk'].includes(rows[i][0])).map(i => 'question ' + (i+1)).join(' and ') + ' before continuing.' + gaps];
    if (!name.trim() || missing.length) {
      const current = el('example').value === 'effects' ? 'E201 already exists in the 0.1.0 core. The comparison for extending this rule is pending.' : 'Each answer needs a case or evidence.';
      return ['Assessment pending', current + (!name.trim()?' Enter the feature name.':'') + gaps];
    }
    return {
      lib:['Library, adapter or profile','The specialized alternative preserves the guarantee. Keep the check with the resource or profile.'],
      kit:['Aiv Kit','Tooling can solve the problem without changing semantics. Check that the representations remain equivalent.'],
      core:['Candidate for the core','The stated evidence calls for compiler analysis. Review the scope of the guarantee and compare simpler alternatives before deciding.']
    }[layer];
  }
  function update() {
    const rows = draft().rows;
    steps.forEach((b,i) => {
      const filled = complete(rows[i]);
      b.classList.toggle('review-complete',filled);
      b.setAttribute('aria-label',(i+1) + '. ' + questions[i][0] + (filled ? ' · Documented' : ' · Pending'));
      if (i===step) b.setAttribute('aria-current','step');
      else b.removeAttribute('aria-current');
    });
    el('progress').textContent = rows.filter(complete).length + ' of 8 with evidence';
    const [title,why] = assess();
    if (el('outcome').textContent !== title) el('outcome').textContent = title;
    if (el('reason').textContent !== why) el('reason').textContent = why;
    el('outcome').classList.toggle('review-alert', /^(Reject|Defer)/.test(title));
    el('text').hidden = true;
    el('message').textContent = '';
  }
  function show(n) {
    step = n;
    const {name,rows} = draft();
    el('name').value = name;
    el('question').textContent = (n+1) + '. ' + questions[n][0];
    el('hint').textContent = questions[n][1];
    const answer = el('answer');
    answer.replaceChildren(new Option('Undecided',''));
    for (const [value,text] of Object.entries(choices[n])) answer.add(new Option(text,value));
    answer.value = rows[n][0];
    el('note').placeholder = rows[n][2] || noteHint;
    el('note').value = rows[n][1];
    el('back').disabled = n === 0;
    el('next').disabled = n === questions.length-1;
    update();
  }
  el('example').onchange = () => show(0);
  el('name').oninput = e => { draft().name = e.target.value; update(); };
  el('back').onclick = () => show(step-1);
  el('next').onclick = () => show(step+1);
  el('answer').onchange = e => { draft().rows[step][0] = e.target.value; update(); };
  el('note').oninput = e => { draft().rows[step][1] = e.target.value; update(); };
  panel.addEventListener('keydown', e => {
    if (e.key === '/' && e.target.matches('input,textarea')) e.stopPropagation();
  });
  el('copy').onclick = async () => {
    const {name,rows} = draft();
    const [title,why] = assess();
    const text = ['Aiv · '+(name.trim() || 'Unnamed feature'),
      'Provisional guidance · '+title, why,
      ...rows.map(([value,note,pending],i)=>'\n'+(i+1)+'. '+questions[i][0]+'\n'+
        (choices[i][value] || 'Undecided')+' · '+(note.trim() || pending || 'Evidence pending.')),
      '\nThis assessment needs review. The selected answers alone cannot establish compliance.'].join('\n');
    try {
      await navigator.clipboard.writeText(text);
      el('message').textContent = 'Review copied.';
    } catch {
      const box = el('text');
      box.hidden = false;
      box.value = text;
      box.focus();
      box.select();
      el('message').textContent = 'Text selected. Press ⌘C or Ctrl+C to copy.';
    }
  };
  show(0);
})();
