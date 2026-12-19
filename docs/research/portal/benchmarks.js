;(function () {
  const data = JSON.parse(get('bench-data').textContent);
  const graph = data['workflow/results'].results;
  const labels = {aiv:'Aiv', gleam:'Gleam', rust:'Rust', go:'Go', cpp:'C++', elixir:'Elixir', 'gleam+aiv':'Gleam + check'};
  const measure = get('bench-measure'), task = get('bench-task'), size = get('bench-size');
  const controls = {path:'One long path', interleaved:'Many projects', indexed:'Shared dictionary', swap:'Compiler swaps'};
  const functions = {ledger:'Inventory', fee:'Delivery fee'};
  const tokenKeys = {workflow:'Publishing app', indexed:'Shared dictionary', ...functions, change:'Shipment change'};
  const middle = rows => [...rows].sort((a,b)=>a-b)[1];
  const options = (el, values, active) => {
    el.replaceChildren(...Object.entries(values).map(([v, name])=>new Option(name,v)));
    if (active) el.value = active;
  };
  function update() {
    const m = measure.value, t = task.value, n = size.value;
    const run = ['application','throughput'].includes(m) && get('bench-run').value;
    get('bench-version').hidden = !['application','throughput'].includes(m);
    const prefix = run ? 'runs/' + run + '/' : 'workflow/';
    const basic = run ? data[prefix+'results'] : data.results;
    const indexed = data[prefix+'indexed'], times = data[prefix+'speed'].timings;
    const dict = t === 'indexed';
    const rows = [];
    let title, preference, caption, precision = 0;
    const add = (name, value, aiv) => rows.push({name, value, aiv});
    const langs = dict ? ['aiv','gleam'] : Object.keys(basic.timings);
    const medianRun = (l, fn) => middle([1,2,3].map(i=>fn(l+i)));
    if (m === 'application') {
      title = 'Milliseconds per batch'; precision = 4;
      const batch = (t === 'interleaved' ? t : 'path')+'_'+n;
      const ms = l => times[l][batch].median_ns/1e6;
      if (t === 'swap') {
        add('Aiv → Aiv', ms('aiv'), true);
        add('Aiv → Gleam', ms('aiv_on_gleam'));
        add('Gleam → Aiv', ms('gleam_on_aiv'), true);
        add('Gleam → Gleam', ms('gleam'));
        caption = 'Source → compiler. Only the public declaration changes. The longer path comes from repeated scans of growing history.';
      } else {
        for (const l of langs) add(labels[l], dict ? medianRun(l, k=>indexed.timings[k][batch].median_ns/1e6) : ms(l), l==='aiv');
        caption = dict ? 'Long path with the same dictionary library. Median of three fresh submissions per language. The first six-language comparison had no such library for Aiv or Gleam.' :
          'Each point is the median of 33 measured runs of one accepted implementation. Input construction and external I/O are excluded. Compare compiler swaps before attributing a difference to a language.';
      }
    } else if (m === 'throughput') {
      title = 'Million calls per second'; preference = 'Higher is faster'; precision = 2;
      for (const l of langs) add(labels[l], basic.timings[l].samples[t+'_'+n].million_per_second, l==='aiv');
      caption = 'Median of nine samples. Workers repeat preloaded inputs without shared state. The caller, data representation and checksum contribute to runtime.';
    } else if (m === 'tokens') {
      title = 'Source tokens'; preference = 'Fewer is shorter';
      for (const l of langs) {
        const a = basic.evidence.agents[l], tokens = a.tokens;
        const value = dict ? medianRun(l,k=>indexed.evidence.trial[k].total_submitted) :
          t === 'workflow' ? graph[l].total_submitted : tokens[t]+(t === 'fee' && a.fee_attempts>1 ? tokens.first_fee : 0);
        add(labels[l], value, l==='aiv');
      }
      caption = (dict ? 'Median of three submissions for each language. ' : 'The first trial includes all repair submissions. ') +
        'Counts cover complete files in o200k_base. Shared prompts, signature cards, tools, hidden reasoning and billing are excluded.';
    } else {
      title = 'Rejected before execution'; preference = 'Out of seven defects';
      for (const [l, record] of Object.entries(data.mutations.results)) {
        add(labels[l], Object.values(record).filter(v=>v.startsWith('compile')).length, l==='aiv');
      }
      caption = 'Seven deliberate faults in a separate credit operation. Gleam + check applies the Aiv purity contract to the same Gleam code. Every configuration missed a threshold error on the primary input.';
    }
    const display = get('bench-display');
    const legend = document.createElement('div');
    legend.className = 'bench-legend';
    legend.innerHTML = '<b>'+title+'</b><span>'+(preference || 'Lower is faster')+'</span>';
    display.replaceChildren(legend);
    const high = m === 'throughput' || m === 'defects';
    const max = m === 'defects' ? 7 : Math.max(...rows.map(r=>r.value));
    const format = new Intl.NumberFormat('en-US', {minimumFractionDigits:precision, maximumFractionDigits:precision});
    for (const row of rows.sort((a,b)=>high ? b.value-a.value : a.value-b.value)) {
      const line = document.createElement('div');
      line.className = 'bench-line';
      if (row.aiv) line.dataset.main = '';
      line.style.setProperty('--length', (row.value/max*100)+'%');
      line.innerHTML = '<span>'+escapeHTML(row.name)+'</span><i aria-hidden="true"></i><strong>'+format.format(row.value)+'</strong>';
      display.append(line);
    }
    get('bench-caption').textContent = caption;
  }
  measure.onchange = () => {
    const m = measure.value;
    get('bench-which').hidden = m === 'defects';
    get('bench-unit').hidden = !['throughput','application'].includes(m);
    options(task, m === 'application' ? controls : m === 'throughput' ? functions : m === 'tokens' ? tokenKeys : {});
    get('bench-unit-label').textContent = m === 'application' ? 'Events' : 'Workers';
    if (m === 'application') options(size, {100:'100',500:'500',2000:'2,000'}, '2000');
    else options(size, {1:'1',4:'4',8:'8'}, '1');
    update();
  };
  get('bench-run').onchange = size.onchange = task.onchange = update;
  measure.onchange();
})();
