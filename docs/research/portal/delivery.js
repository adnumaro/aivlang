;(function () {
  const data = JSON.parse(get('bench-data').textContent);
  const runs = data['agents/results'], db = data['durable/results'].candidates;
  const mode = get('cost-mode'), set = get('cost-set'), point = get('crash-point');
  const display = get('cost-display'), caption = get('cost-caption');
  const labels = {aiv:'Aiv', gleam:'Gleam', rust:'Rust', go:'Go', cpp:'C++', elixir:'Elixir'};
  const node = (tag, text, cls) => {
    const n = document.createElement(tag);
    if (text) n.textContent = text;
    if (cls) n.className = cls;
    return n;
  };
  function render() {
    const metric = mode.value, timing = ['path','interleaved'].includes(metric);
    const restart = metric === 'recovery';
    get('cost-crash').hidden = !restart;
    get('cost-base').hidden = !timing;
    const legend = node('div', '', 'bench-legend');
    display.replaceChildren(legend);
    if (restart) {
      const row = db.aiv.recovery[point.value];
      const saved = row.committed_at_restart;
      legend.append(node('b', saved ? 'Receipt recovered' : 'Transaction rolled back'),
                    node('span','Both implementations'));
      display.append(node('p', saved
        ? 'The process exited after commit. The first retry found the stored response. Neither retry reduced stock again.'
        : 'No balance or receipt was visible on restart. The first retry reserved nine items and the second replayed it.'));
      caption.textContent = 'After two retries · ' + row.receipts_after_two_retries +
        ' receipt · 91 items · revision 1. This view replays recorded process exits on a local database.';
      return;
    }
    const rows = [], batch = metric + '_2000';
    let note;
    if (metric === 'reserve') {
      for (const lang of ['aiv','gleam']) {
        for (const suffix of ['', '_body']) {
          rows.push([labels[lang]+(suffix ? ' body' : ' file'),db[lang+suffix].tokens.visible]);
        }
      }
      note = 'One complete file per language and one shared expression run twice. Fixed policies and host cost are excluded.';
    } else if (timing && set.value === 'original') {
      for (const [lang, label] of Object.entries(labels)) {
        rows.push([label,data['runs/dev4/speed'].timings[lang][batch].median_ns/1e6]);
      }
      note = 'Original accepted programs on the dev.4 toolchain. Each median uses 33 warm samples. The original implementations used different data structures.';
    } else {
      for (const lang of ['aiv','gleam']) {
        const pair = [];
        for (const variant of ['dict','flow']) {
          const values = [1,2,3].map(i => {
            const id = [lang, variant, i].join('-');
            return timing ? runs.timings[id][batch].median_ns/1e6 : runs.evidence.trial[id][metric];
          });
          const value = values.sort((a,b)=>a-b)[1];
          rows.push([labels[lang]+' '+variant, value]);
          pair.push(value);
        }
        const delta = 100 * (pair[1]/pair[0] - 1);
        note = (note || '') + labels[lang]+' '+(delta>0?'+':'')+delta.toFixed(1)+'%. ';
      }
      note += timing ? 'Change in time with flow. Median across three submissions, each with 33 measured runs. No startup or transport.'
        : 'Change with flow. Three separate submissions per condition. Counts exclude tool traffic, reasoning, caches and billing.';
    }
    legend.append(node('b', timing ? 'Milliseconds per batch' : 'Tokens · o200k_base'),
                  node('span', timing ? 'Lower is faster' : 'Lower is shorter'));
    const max = Math.max(...rows.map(r=>r[1]));
    for (const [label, value] of rows) {
      const line = node('div', '', 'bench-line');
      if (label.endsWith(' flow') || label.endsWith(' body')) line.dataset.main = '';
      line.style.setProperty('--length', value/max*100+'%');
      const bar = node('i');
      bar.setAttribute('aria-hidden','true');
      line.append(node('span',label),bar,node('strong',value.toLocaleString('en-US',
        {minimumFractionDigits:timing?3:0,maximumFractionDigits:timing?3:0})));
      display.append(line);
    }
    caption.textContent = note;
  }
  mode.onchange = set.onchange = point.onchange = render;
  render();
})();
