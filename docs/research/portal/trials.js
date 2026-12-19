;(function () {
  const data = JSON.parse(get('bench-data').textContent);
  const runs = data['onboarding/results'].evidence.reports;
  const labels = {bare:'Signature',guided:'Aiv guide',gleam:'Gleam guide',rules:'Rules',outline:'Outline'};
  function bars(plot, title, note, values, names, active, format) {
    const legend = document.createElement('div');
    legend.className = 'bench-legend';
    const name = document.createElement('b'), hint = document.createElement('span');
    name.textContent = title;
    hint.textContent = note;
    legend.append(name, hint);
    plot.replaceChildren(legend);
    const max = Math.max(1, ...Object.values(values));
    for (const [key, value] of Object.entries(values)) {
      const row = document.createElement('div'), label = document.createElement('span');
      const bar = document.createElement('i'), num = document.createElement('strong');
      label.textContent = names[key];
      num.textContent = format(value);
      bar.style.setProperty('--length', (value / max * 100) + '%');
      row.className = 'bench-line';
      if (key === active) row.dataset.main = '';
      row.append(label, bar, num);
      plot.append(row);
    }
  }
  const task = get('lesson-task'), metric = get('lesson-metric'), author = get('lesson-arm');
  function lesson() {
    const arms = Object.keys(labels).filter(a => runs[task.value + '/' + a]);
    const old = author.value;
    author.replaceChildren(...arms.map(a => new Option(labels[a], a)));
    author.value = arms.includes(old) ? old : (arms.includes('rules') ? 'rules' : 'guided');
    const scores = {};
    for (const arm of arms) {
      const record = runs[task.value + '/' + arm];
      scores[arm] = metric.value === 'attempts' ? record.attempts.length : record[metric.value];
    }
    bars(get('lesson-plot'), metric.selectedOptions[0].text, 'Lower is better', scores, labels, author.value, count);
    const key = task.value + '/' + author.value, run = runs[key];
    const read = path => document.querySelector('[data-path="bench/onboarding/submissions/' + key + '/' + path + '"] code').textContent;
    const retry = run.attempts.length > 1;
    get('lesson-caption').textContent = labels[author.value] + ' · ' + (retry ? 'One repair' : 'First draft') +
      ' · ' + (run.passed ? '3,000 outputs matched.' : 'Failed.') + ' Prompt ' + run.prompt +
      ' + code ' + run.submitted + ' + feedback ' + run.feedback + ' = ' + run.visible + ' visible tokens. Discovery file excluded.';
    get('lesson-answer').textContent = read(retry ? 'repair.txt' : 'first.txt');
    get('lesson-prompt').textContent = read('task.md');
    get('lesson-failure').hidden = !retry;
    get('lesson-retry').textContent = retry ? read('first.txt') + '\n' + read('feedback.txt') : '';
  }
  const arch = {rules_i64:'Aiv native',compact:'Compact',rules_beam:'Aiv rules',aiv:'Aiv plain',rust:'Rust',cpp:'C++',go:'Go',gleam:'Gleam',elixir:'Elixir'};
  const mode = get('target-metric'), workers = get('target-count');
  function speed() {
    const stats = data[get('target-run').value].summary;
    const build = mode.value === 'build', scale = mode.value === 'scale', values = {};
    get('target-workers').hidden = build;
    for (const id of Object.keys(arch)) {
      const series = stats.throughput[id];
      if (!series) continue;
      values[id] = build ? stats.build[id].median_ns / 1e6 : scale ? series['1'].median_ns / series[workers.value].median_ns : series[workers.value].million_per_second;
    }
    bars(get('target-plot'),mode.selectedOptions[0].text, build ? 'Lower is better' : 'Higher is better',
      values,arch,'rules_i64', v => v.toLocaleString('en-US',{maximumFractionDigits:2}) + (scale ? '×' : ''));
    get('target-caption').textContent = build ?
      'Median of seven fresh builds with warm toolchain caches. Native totals include both source generation and Clang.' :
      'Aiv rules and Aiv plain run on BEAM. Native and compact use checked 64-bit arithmetic. Median of nine batches of 8,388,608 calls on preloaded independent inputs. This excludes storage and I/O.';
  }
  for(const field of [author, task, metric]) field.addEventListener('change', lesson);
  for(const field of [mode, workers, get('target-run')]) field.addEventListener('change', speed);
  const serviceMetric = get('service-metric'), level = get('service-level');
  function service() {
    const key = serviceMetric.value, rates = ['worker','rate'].includes(key);
    const recovery = data['runs/dev6/recovery'], paired = data['runs/dev6/paired'];
    const median = samples => samples.slice().sort((a,b) => a-b)[Math.floor(samples.length / 2)];
    const names = {aiv:'Aiv',gleam:'Gleam',python:'Python',1:'1 client',8:'8 clients',
      before_commit:'Before commit',after_commit:'After commit'};
    const values = {};
    let caption;
    get('service-percentile').hidden = !['commit','replay'].includes(key);
    if (key === 'worker') {
      for (const [id, arm] of Object.entries(paired.workers)) values[id] = arm.decisions_per_second;
      caption = 'One request in flight. Includes JSON and local pipes, excludes storage. Each worker passed all 287 frames. The source policy check uses the same Gleam binary.';
    } else if (key === 'reopen') {
      for (const [point, samples] of Object.entries(recovery.sigkill_recovery_ns)) values[point] = median(samples) / 1e6;
      caption = 'Median of three process kills at each point. Includes inspection and reopen. Only a committed request can return a saved receipt.';
    } else {
      for (const clients of [1,8]) {
        const samples = recovery.profiles.filter(r => r.clients === clients);
        values[clients] = median(samples.map(r => rates ? r.calls_per_second : r[key][level.value + '_ns'] / 1e6));
      }
      caption = 'Aiv with one SQLite database. Median of three runs per client count. Each client submits 128 writes and 128 exact retries. Percentiles are computed within each run.';
    }
    bars(get('service-plot'), serviceMetric.selectedOptions[0].text, rates ? 'Higher is better' : 'Lower is better',
      values, names, 'aiv', v => v.toLocaleString('en-US',{maximumFractionDigits:3}));
    get('service-caption').textContent = caption;
  }
  for (const field of [serviceMetric, level]) field.addEventListener('change', service);
  service();
  const choice=get('witness-choice');
  function witness(){
    const report=data['native_validation/witness'][choice.value];
    const view=get('witness-view');
    const label=document.createElement('p');
    label.textContent=(report.different ? 'Difference found' : 'No difference found in this sample') +
       ' · ' + count(report.checked) + (report.checked===1 ? ' input checked' : ' inputs checked');
    view.replaceChildren(label);
    if (!report.different) return;
    const context=document.createElement('p');
    const [free,held,sent,revision,previous,action,qty,expected]=report.input;
    context.textContent='Starting inventory · '+free+' free, '+held+' held, '+sent+' sent, revision '+revision+', previous '+previous+'. Request · action '+action+', quantity '+qty+', expected revision '+expected+'.';
    const table=document.createElement('table');
    const head=table.createTHead().insertRow();
    for (const title of ['Field','Original','Proposed']){
      const th=document.createElement('th');
      th.textContent=title;
      head.append(th);
    }
    const body=table.createTBody();
    ['free','held','sent','revision','previous','status'].forEach((key,i)=>{
      const tr=body.insertRow(), changed=report.changed.includes(key);
      for (const word of [key, report.before[i], report.after[i]]) {
        const cell=tr.insertCell();
        const text=document.createElement(changed?'strong':'span');
        text.textContent=String(word);
        cell.append(text);
      }
    });
    const wrap=document.createElement('div');
    wrap.className='table';
    wrap.append(table);
    view.append(context,wrap);
  }
  choice.addEventListener('change',witness);
  witness();
  lesson();
  speed();
})();
