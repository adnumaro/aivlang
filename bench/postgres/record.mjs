// Convert the six order-balanced runs to an inspectable series. No credentials or log text.
import { readFileSync } from 'node:fs';
import { strict as assert } from 'node:assert';
import { join } from 'node:path';

const [directory, variant] = process.argv.slice(2);
assert.ok(['separate', 'combined'].includes(variant));
const arms = ['dev12', 'aes', 'chacha'];
const order = ['012','120','201','210','021','102'].map(s => [...s].map(i => arms[i]));
const operations = ['commit','replay','read'];
const rounds = order.map((sequence, i) => sequence.map(arm => {
  const log = readFileSync(join(directory, (i+1) + '-' + arm + '.log'), 'utf8');
  assert.match(log, /^test result: ok\. 1 passed; 0 failed/m);
  const cells = log.split('\n').filter(line => line.startsWith('{')).map(line => JSON.parse(line));
  assert.equal(cells.length, 6);
  for (const [j, cell] of cells.entries()) {
    assert.equal(cell.clients, j < 3 ? 1 : 8);
    assert.equal(cell.operation, operations[j % 3]);
    assert.equal(cell.requests, 512);
    assert.equal(cell.cipher, {aes:'aes-256-gcm', chacha:'chacha20-poly1305'}[arm]);
    for (const k of ['rps', 'p50_us', 'p95_us', 'p99_us']) assert.ok(Number.isInteger(cell[k]) && cell[k] > 0);
    assert.ok(cell.p50_us <= cell.p95_us && cell.p95_us <= cell.p99_us);
  }
  return {arm, cells};
}));
function median(series) {
  const sorted = series.slice().sort((x,y) => x-y);
  return (sorted[2] + sorted[3]) / 2;
}
const summary = rounds[0][0].cells.map(({clients,operation}, j) => {
  const row = {clients, operation};
  for (const arm of arms) {
    const cells = rounds.map(sequence => sequence.find(r => r.arm === arm).cells[j]);
    const rps = median(cells.map(c => c.rps));
    row[arm] = {
      rps,
      p95_us: median(cells.map(c => c.p95_us)),
      change_pct: arm === 'dev12' ? 0 : Number((100 * (rps / row.dev12.rps - 1)).toFixed(1)),
    };
  }
  return row;
});
console.log(JSON.stringify({reference:'5f25510', variant, summary, rounds}, null, 2));
