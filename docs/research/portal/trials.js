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
  const lunaMetric = get('luna-mode');
  function showLuna() {
    const source = data['luna/results'].trials;
    const mode = lunaMetric.value;
    const descriptions = {
      base:'The first version had to pass every base case before receiving any feedback.',
      repaired:'Each initial failure received one opportunity to submit a complete replacement.',
      changed:'Only correct base programs could advance. A correct change had to pass all change cases, including the earlier behavior.',
      cost:'All saved briefs, submissions and feedback divided by successful deliveries. Aiv A has no denominator. These are counts of text, without billing.',
      attempt:'Median of three first drafts, including code that failed to build. A small draft alone earns no credit.'
    };
    const names = {aiv:'Aiv A',guided:'Aiv B',current:'Aiv C',go:'Go',python:'Python'};
    const counts = {};
    for (const key of Object.keys(names)) {
      const group = [1,2,3].map(i => source[key + i]);
      const successes = group.filter(r => (r.retry || r.change)?.passed).length;
      if (mode === 'base') counts[key] = group.filter(r => r.draft.passed).length;
      if (mode === 'repaired') counts[key] = group.filter(r => (r.repair || r.draft).passed).length;
      if (mode === 'changed') counts[key] = successes;
      if (mode === 'attempt') counts[key] = group.map(r => r.draft.source).sort((a,b) => a-b)[1];
      if (mode === 'cost' && successes) {
        counts[key] = group.reduce((sum,r) => sum + (r.retry || r.change || r.repair || r.draft).cumulative, 0) / successes;
      }
    }
    const tokens = ['cost','attempt'].includes(mode);
    bars(get('luna-plot'),tokens ? 'Recorded text tokens' : 'Passing sessions',
         tokens ? 'o200k_base' : 'All cases required',counts,names,'current',
         value => tokens ? Math.round(value).toLocaleString('en-US') : value + ' / 3');
    get('luna-note').textContent = descriptions[mode];
  }
  lunaMetric.addEventListener('change',showLuna);
  showLuna();
{
    const {selectors,delivery} = data['topics/results'];
    const buttons = new Map(), selected = new Set();
    function showLesson() {
      const flags = [...selected];
      for (const [name, button] of buttons) button.setAttribute('aria-pressed', String(selected.has(name)));
      get('topic-command').textContent = flags.length ? 'aivk teach ' + flags.join(' ') : 'Select a topic';
      const conflict = selected.has('--branch') && (selected.has('--conditions=guard') || selected.has('--loops=tail'));
      if (conflict) {
        get('topic-output').textContent = '--branch selects case only. Omit it for Boolean guards or a guarded tail call.';
        get('topic-count').textContent = 'Incompatible selection';
        return;
      }
      get('topic-output').textContent = flags.map(k => selectors.samples[k].text).join('');
      const total = flags.reduce((n,k) => n + selectors.samples[k].tokens,0);
      get('topic-count').textContent = total + ' tokens · sum of fragments · o200k_base';
    }
    for (const name of Object.keys(selectors.samples)) {
      const button = document.createElement('button');
      button.type = 'button';
      button.textContent = name;
      button.addEventListener('click', () => {
        if (selected.has(name)) selected.delete(name);
        else selected.add(name);
        showLesson();
      });
      buttons.set(name,button);
      get('topic-flags').append(button);
    }
    function demoLesson() {
      selected.clear();
      for (const key of ['--conditions=guard','--conditions=case','--loops=tail']) selected.add(key);
      showLesson();
    }
    get('topic-clear').addEventListener('click', () => { selected.clear(); showLesson(); });
    get('topic-demo').addEventListener('click',demoLesson);
    demoLesson();
    const task = get('change-task'), measure = get('change-metric');
    function showEdit() {
      const trial = data[task.value + '/results'];
      const layout = task.value === 'layout';
      const names = layout ? {braced:'Braces',layout:'Indentation'} : {explicit:'Inline types',inferred:'Contract types'};
      const key = measure.value;
      const score = ['passed', 'predicted'].includes(key);
      const values = {};
      for (const [style, group] of Object.entries(trial.groups)) {
        const total = group.trials.reduce((n, edit) => n + edit.visible, 0);
        values[style] = key === 'per' ? total / group.passed : score ? group[key] : group.median[key];
      }
      bars(get('change-plot'), measure.selectedOptions[0].textContent,
           score ? 'First attempt' : 'o200k_base', values, names, layout ? 'layout' : 'inferred',
           n => score ? n + ' / 3' : n.toLocaleString('en-US'));
      const note = layout ? 'All six edits preserved the requested style and passed.'
        : 'Three edits called a missing helper. The manifest adds ' + trial.contract_delta + ' tokens outside the brief. Swapping only the headers preserved every outcome.';
      get('change-note').textContent = trial.cases.toLocaleString('en-US') + ' cases per executing edit. ' + note
        + ' Visible counts include the brief, prediction and answer. No tool or reasoning tokens.';
    }
    task.addEventListener('change', showEdit);
    measure.addEventListener('change', showEdit);
    showEdit();
    const metric = get('topic-mode');
    function showTransfer() {
      const names = {compact:'Low · fragments',batch:'Low · batch',typed:'Low · fields',deep:'Xhigh · fields',astra:'Astra · fields',lookup:'Low · explicit',clear:'Xhigh · explicit',pro:'Astra · explicit'};
      const values = Object.fromEntries(Object.keys(names).map(k => [k,delivery[k][metric.value]]));
      const cost = metric.value === 'total';
      bars(get('topic-plot'), cost ? 'Recorded tokens in three sessions' : 'Passing sessions',
           cost ? 'o200k_base' : 'All observations required',values,names,'astra',
           n => cost ? n.toLocaleString('en-US') : n + ' / 3');
    }
    metric.addEventListener('change',showTransfer);
    showTransfer();
  }
  const cost = get('infra-cost');
  function sourceCost() {
    const key = cost.value, answers = data['rooms/results'];
    const names = {old:'Before', next:'Generated', aivroom:'Aiv example', tinyroom:'Aiv card', pyroom:'Python'};
    const counts = {}, drafts = ['draft','lesson'].includes(key);
    const notes = {
      app:'One backend. Includes all six contracts and the unchanged application rules.',
      host:'Includes inline SQL. Omits the declarations that replace handwritten code.',
      adapt:'Includes the declarations. Omits unchanged application rules and project policies.',
      total:'Adds setup, shared service runtime, generator and Kit integration files once. Excludes emitted files and unrelated compiler modules.',
      lesson:'Separate seven-request trial. Counts each supplied file once. Excludes tool scaffolding, internal reasoning and billing.',
      draft:'One unedited submission per arm. The compiler provides a reusable host to both Aiv authors.'
    };
    if (drafts) {
      for (const [arm, row] of Object.entries(answers)) counts[arm] = key === 'draft' ? row.tokens.draft : row.visible;
    } else {
      for (const [arm, v] of Object.entries(data['rooms/boundary'])) {
        const adapt = v.host + v.contracts, app = adapt + v.rules + v.policy;
        counts[arm] = {app, host:v.host, adapt, total:app + v.setup + v.runtime + v.generator + v.integration}[key];
      }
    }
    bars(get('infra-plot'),'Source tokens','Lower is smaller',counts,names,drafts ? 'tinyroom' : 'next',
      v => v.toLocaleString('en-US'));
    get('infra-caption').textContent = notes[key];
  }
  cost.addEventListener('change',sourceCost);
  sourceCost();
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
    const file = path => document.querySelector('[data-path="bench/onboarding/submissions/' + key + '/' + path + '"] code');
    const gone = 'These files are no longer in the repository. The tag v0.3.0-dev.7 has them, under bench/onboarding/submissions/' + key + '.';
    const read = path => file(path) ? file(path).textContent : gone;
    const retry = run.attempts.length > 1;
    get('lesson-caption').textContent = labels[author.value] + ' · ' + (retry ? 'One repair' : 'First draft') +
      ' · ' + (run.passed ? '3,000 outputs matched.' : 'Failed.') + ' Prompt ' + run.prompt +
      ' + code ' + run.submitted + ' + feedback ' + run.feedback + ' = ' + run.visible + ' visible tokens. Discovery file excluded.';
    get('lesson-answer').textContent = read(retry ? 'repair.txt' : 'first.txt');
    get('lesson-prompt').textContent = read('task.md');
    get('lesson-failure').hidden = !retry;
    get('lesson-retry').textContent = !retry ? '' : file('first.txt') ? read('first.txt') + '\n' + read('feedback.txt') : gone;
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
    const run = 'runs/' + get('service-run').value;
    const recovery = data[run+'/recovery'], paired = data[run+'/paired'];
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
  for (const field of [serviceMetric, level, get('service-run')]) field.addEventListener('change', service);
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
