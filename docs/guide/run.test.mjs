import assert from 'node:assert/strict';
import test from 'node:test';
import {checkExamples, each, extract, programs, wrong} from './run.mjs';

function example(source, name = 'example') {
  const {blocks, problems} = extract(name, source);
  const items = programs(name, blocks, problems);
  assert.deepEqual(problems, []);
  assert.equal(items.length, 1);
  return items[0];
}

test('commands require the expected exit status even with matching or empty output', async () => {
  const silent = example('```run\nexit 1\n```');
  assert.match(await wrong(silent), /exited with 1, expected 0/);
  for (const command of ['false\ntrue', 'false | cat']) {
    assert.match(await wrong(example('```run\n' + command + '\n```')), /exited with 1, expected 0/);
  }
  await assert.rejects(wrong(example('```run\nkill -TERM $$\n```')), /stopped by SIGTERM/);
  const refused = text => example('```run\n' + text + '\n```\n\n```output\nT001 · expected\n```');
  assert.match(await wrong(refused('echo "T001 · expected"')), /exited with 0, expected 1/);
  assert.equal(await wrong(refused('echo "T001 · expected" >&2; exit 1')), null);
  const notice = example('```run exit=0\necho "E208 · notice"\n```\n\n```output\nE208 · notice\n```');
  assert.equal(await wrong(notice), null);
  const mixed = example('```run exit=1\necho expected; exit 1\n```\n\n```output\nexpected\n```');
  assert.equal(await wrong(mixed), null);
  assert.match(await wrong({...mixed, steps: [{...mixed.steps[0], command: 'echo expected'}]}), /expected 1/);
  assert.equal(extract('bad', '```run exit=wrong\nexit 1\n```').problems.length, 1);
  assert.equal(extract('bad', '```run\n\n```').problems.length, 1);
});

const keyFor = text => text;
const local = example('```run\necho ok\n```\n\n```output\nok\n```');
const repeated = example('```run\necho ok\n```\n\n```output\nok\n```', 'another');
const service = example('```run\ntrue\n```\n\n```live\ntrue\n```', 'service');
const otherKit = {...local, kit: 'native'};

test('a session runs once, counts only eligible commands and reuses successful local results', async () => {
  const calls = [];
  const check = async (program, live) => { calls.push([program.at, live]); };
  const list = [local, repeated, service, otherKit];
  const cold = await checkExamples(list, {keyFor, passed: new Set(), check});
  assert.deepEqual(cold.counts, {run: 2, cached: 0, shared: 1, deferred: 2});
  assert.deepEqual(calls, [['example', false], ['service', false]]);
  calls.length = 0;
  const warm = await checkExamples(list, {keyFor, passed: cold.now, check});
  assert.deepEqual(warm.counts, {run: 0, cached: 3, shared: 0, deferred: 2});
  assert.deepEqual(calls, []);
  const live = await checkExamples(list, {keyFor, passed: warm.now, check, live: true});
  assert.deepEqual(live.counts, {run: 3, cached: 2, shared: 0, deferred: 0});
  assert.deepEqual(calls, [['service', true], ['example', true]]);
  assert.deepEqual(live.now, warm.now);
  const firstLive = await checkExamples([service, otherKit], {keyFor, passed: new Set(), check, live: true});
  assert.equal(firstLive.now.size, 0);
});

test('different expectations are independent and every failed location is reported', async () => {
  const changed = example('```run\necho ok\n```\n\n```output\nother\n```', 'changed');
  const {counts, problems, now} = await checkExamples([local, repeated, changed], {
    keyFor, passed: new Set(), check: async program => program === local ? 'failed example' : null,
  });
  assert.equal(counts.run, 2);
  assert.deepEqual(problems, ['failed example\nAlso used at another']);
  assert.equal(now.size, 1);
});

test('only locations are ignored, including on pages with a module named at', async () => {
  const examples = ['first', 'second'].map(code => ({at: 'same place', modules: {at: code}}));
  const {counts} = await checkExamples(examples, {keyFor, passed: new Set(), check: async () => null});
  assert.equal(counts.run, 2);
});

test('a failed service reports its error and waits for the remaining sessions to finish', async () => {
  const finished = [];
  const check = async program => {
    if (program === service) throw Error('service failed');
    await new Promise(resolve => setImmediate(resolve));
    finished.push(program.at);
  };
  const result = await checkExamples([service, otherKit, local], {keyFor, passed: new Set(), live: true, check});
  assert.deepEqual(result.problems, ['service: service failed']);
  assert.deepEqual(finished, [otherKit.at, local.at]);
  assert.equal(result.now.size, 1);
});

test('a job limit serializes work without losing the rest of the queue', async () => {
  const seen = [];
  let active = 0;
  await each([0, 1, 2], async i => {
    assert.equal(++active, 1);
    await new Promise(resolve => setImmediate(resolve));
    seen.push(i);
    active--;
  }, 3, '1');
  assert.deepEqual(seen, [0, 1, 2]);
  for (const jobs of ['0', '17', 'x']) await assert.rejects(each([], () => {}, 3, jobs), /AIV_TEST_JOBS/);
});
