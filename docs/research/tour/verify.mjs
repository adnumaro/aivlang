// Documentation capture only. Run the entire Aiv program with the local Kit and OTP.
import {execFile} from 'node:child_process';
import {mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {dirname, join, resolve} from 'node:path';
import {availableParallelism, tmpdir} from 'node:os';
import assert from 'node:assert/strict';
import {cases, directory, forms, loadTour, main, withLF} from './model.mjs';

const read = file => readFileSync(file, 'utf8');
const {lessons, fingerprint} = loadTour(read);
const version = read('Cargo.toml').match(/\[workspace\.package\]\s+version\s*=\s*"([^"]+)"/)[1];
const kit = resolve('bin/aivk');
const env = {PATH:process.env.PATH, HOME:process.env.HOME, ERL_FLAGS:'+S 2:2', AIV_PRIVATE_TERMS:'none', LANG:'en_US.UTF-8'};
const record = process.argv[2] === '--record';
assert(process.argv.length === (record ? 3 : 2), 'Usage: node docs/research/tour/verify.mjs [--record]');
const consolePolicy = 'entry="main"\n[modules.main]\nexports=["main"]\nimports=["aiv/console"]\ngrants=["Print"]\ncalls=[]\n';

// Each child has its own working directory. Limit simultaneous OTP VMs even on many-core hosts.
const jobs = Number(process.env.AIV_TOUR_JOBS ?? Math.min(4, availableParallelism()));
assert(Number.isInteger(jobs) && jobs >= 1 && jobs <= 16, 'AIV_TOUR_JOBS must be between 1 and 16');
// ONLY=basics,types checks some groups while they are edited. It records nothing.
const only = process.env.ONLY?.split(',');
assert(!only || !record, 'ONLY cannot record');
for (const name of only ?? []) assert(lessons.some(l => l.key === name), 'Unknown tour group: ' + name);

function run(args, cwd, input, program = kit, environment = env) {
  return new Promise((resolve, reject) => {
    const child = execFile(program, args, {cwd, env:environment, encoding:'utf8', timeout:45000},
      (error, stdout, stderr) => {
        if (error && (error.signal || error.killed || !Number.isInteger(error.code))) return reject(error);
        resolve({status:error?.code ?? 0, stdout, stderr});
      });
    child.stdin.on('error', error => { if (error.code !== 'EPIPE') reject(error); });
    child.stdin.end(input);
  });
}
assert.equal((await run(['--version'])).stdout.trim(), 'aivk ' + version);
async function captureReference() {
  const cwd = mkdtempSync(join(tmpdir(), 'aiv-api-'));
  const reference = JSON.parse(read(directory+'reference.json'));
  const lesson = lessons.find(l=>l.id==='explicit-parameters');
  const output = async (args, input) => {
    const r = await run(args,cwd,input);
    assert.equal(r.status,0,r.stderr);
    return r.stdout.trimEnd();
  };
  try {
    mkdirSync(join(cwd,'src'));
    writeFileSync(join(cwd,'aiv.toml'),withLF(reference.manifest));
    writeFileSync(join(cwd,main),withLF(lesson.source));
    for (const line of reference.forms.trim().split('\n')) await output(line.split(' ').slice(1));
    const api = JSON.parse(await output(['context','main','--types','--json']));
    const signature = await output(['describe','main.board','--signature']);
    const discovery = await output(['discover','main.board','--args','town','--to','Int']);
    const fill = await output(['fill','main.board'],withLF(reference.replacement));
    assert.equal(read(join(cwd,main)),withLF(lesson.source));
    assert.equal(signature,'main.board(town String,gate String)->String');
    assert.equal(JSON.parse(fill).ok,true);
    const decision = await output(['decide',resolve('examples/decisions/visibility.toml'),'--invariants',
      resolve('examples/decisions/invariants.toml'),'--brief']);
    const summary = JSON.parse(decision);
    assert(summary.ok && summary.cases===12 && summary.allowed===5 && summary.protected_cases===9);
    return {api,signature,discovery,fill,decision};
  } finally { rmSync(cwd,{recursive:true,force:true}) }
}
const reference = await captureReference();
const selected = [...cases(lessons)].filter(({lesson}) => !only || only.includes(lesson.key));
// Reserve keys in source order so the snapshot is independent of completion order.
const results = Object.fromEntries(selected.map(({id}) => [id, null]));
const problems = new Map();
let executed = 0, rejected = 0;
async function verify({id,lesson,v,files}) {
  const cwd = mkdtempSync(join(tmpdir(), 'aiv-tour-'));
  const manifest = files['aiv.toml'] || consolePolicy;
  const input = lesson.manifest ? undefined : withLF(files[main]);
  const check = async () => {
    if (lesson.manifest) writeFileSync(join(cwd,'aiv.toml'), manifest);
    // The form says what is wrong with a value before a check does.
    for (const line of (files[forms] || '').split('\n').filter(Boolean)) {
      const r = await run(['-c',line],cwd,undefined,'sh',{...env,PATH:resolve('bin')+':'+env.PATH});
      if (r.status !== 0) {
        const [code,...message] = r.stderr.trim().split(' · ');
        assert(/^[A-Z]\d{3}$/.test(code), r.stderr);
        return {ok:false,code,message:message.join(' · ')};
      }
    }
    const r = lesson.manifest ? await run(['check','--json'],cwd) : await run(['single','--check','--json'],cwd,input);
    const report = JSON.parse(r.status === 0 ? r.stdout : r.stderr);
    assert.equal(report.ok,r.status === 0, id);
    if (!report.ok) assert(report.code && report.message, id);
    return report;
  };
  try {
    mkdirSync(join(cwd,'src'));
    if (lesson.generate) mkdirSync(join(cwd,'infra'));
    for (const [name,text] of Object.entries(files)) {
      mkdirSync(dirname(join(cwd,name)),{recursive:true});
      writeFileSync(join(cwd,name),withLF(text));
    }
    const report = await check();
    if (report.code !== v?.error) {
      problems.set(id,[id,v?.code,v?.error || 'accept',report]);
      return;
    }
    if (!report.ok) {
      rejected++;
      results[id] = {diagnostic:report};
    } else if (lesson.output !== undefined) {
      const r = lesson.manifest ? await run(['run'],cwd,lesson.stdin && withLF(lesson.stdin)) : await run(['single'],cwd,input);
      assert.equal(r.status,0,r.stderr);
      assert.equal(r.stderr,'');
      assert.equal(r.stdout,(v?.output ?? lesson.output) + '\n');
      results[id] = {stdout:r.stdout};
      executed++;
    } else if (lesson.generate) {
      const r = await run(['generate'],cwd);
      assert.equal(r.status,0,r.stderr);
      const outputs = JSON.parse(r.stdout).infrastructure.outputs;
      assert(outputs.includes(lesson.generate));
      results[id] = {checked:true, outputs, generated:read(join(cwd,'build','aiv_infra',lesson.generate))};
    } else {
      const r = await run(['inspect','--web'],cwd);
      assert.equal(r.status,0,r.stderr);
      const spec = JSON.parse(r.stdout);
      const routes = Object.entries(spec.paths).flatMap(([path,methods]) =>
        Object.keys(methods).map(method => method.toUpperCase()+' '+path));
      assert(routes.includes(lesson.route), lesson.route);
      results[id] = {checked:true, routes};
      if (!v && lesson.sql) {
        const sql = await run(['deploy','.','--postgres','tour','--dry-run'],cwd);
        assert.equal(sql.status,0,sql.stderr);
        for (const fragment of lesson.sql) assert(sql.stdout.includes(fragment),fragment);
        results[id].sql = lesson.sql;
      }
    }
  } catch (e) {
    problems.set(id,[id,v?.code,e.message]);
  } finally {
    rmSync(cwd,{recursive:true,force:true});
  }
}
const pending = selected.values();
await Promise.all(Array.from({length:jobs}, async () => {
  for (const item of pending) await verify(item);
}));
if (problems.size) {
  for (const {id} of selected) if (problems.has(id)) console.error(JSON.stringify(problems.get(id)));
  throw Error(problems.size + ' unexpected results. No snapshot written.');
}
if (only) process.exit(0);
const snapshot = JSON.stringify({version, fingerprint, reference, results},null,2) + '\n';
const path = directory+'evidence.json';
if (record) writeFileSync(path,snapshot);
else if (read(path) !== snapshot) throw Error('Tour evidence changed. Review before recording.');
console.log('Aiv ' + version, Object.keys(results).length, 'cases ·', executed, 'runs ·', rejected, 'rejections');
