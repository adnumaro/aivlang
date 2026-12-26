// Documentation capture only. Run the entire Aiv program with the local Kit and OTP.
import {spawnSync} from 'node:child_process';
import {mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {dirname, join, resolve} from 'node:path';
import {tmpdir} from 'node:os';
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

function run(args, cwd, input) {
  const r = spawnSync(kit,args,{cwd,env,input,encoding:'utf8',timeout:45000});
  if (r.error) throw r.error;
  assert(!r.signal && r.status !== null, String(r.signal));
  return r;
}
assert.equal(run(['--version']).stdout.trim(), 'aivk ' + version);
function captureReference() {
  const cwd = mkdtempSync(join(tmpdir(), 'aiv-api-'));
  const reference = JSON.parse(read(directory+'reference.json'));
  const lesson = lessons.find(l=>l.id==='explicit-parameters');
  const output = (args, input) => {
    const r = run(args,cwd,input);
    assert.equal(r.status,0,r.stderr);
    return r.stdout.trimEnd();
  };
  try {
    mkdirSync(join(cwd,'src'));
    writeFileSync(join(cwd,'aiv.toml'),withLF(reference.manifest));
    writeFileSync(join(cwd,main),withLF(lesson.source));
    for (const line of reference.forms.trim().split('\n')) output(line.split(' ').slice(1));
    const api = JSON.parse(output(['context','main','--types','--json']));
    const signature = output(['describe','main.board','--signature']);
    const discovery = output(['discover','main.board','--args','town','--to','Int']);
    const fill = output(['fill','main.board'],withLF(reference.replacement));
    assert.equal(read(join(cwd,main)),withLF(lesson.source));
    assert.equal(signature,'main.board(town String,gate String)->String');
    assert.equal(JSON.parse(fill).ok,true);
    const decision = output(['decide',resolve('examples/decisions/visibility.toml'),'--invariants',
      resolve('examples/decisions/invariants.toml'),'--brief']);
    const summary = JSON.parse(decision);
    assert(summary.ok && summary.cases===12 && summary.allowed===5 && summary.protected_cases===9);
    return {api,signature,discovery,fill,decision};
  } finally { rmSync(cwd,{recursive:true,force:true}) }
}
const reference = captureReference();
const results = {};
const problems = [];
let executed = 0, rejected = 0;
// ONLY=basics,types checks some groups while they are edited. It records nothing.
const only = process.env.ONLY?.split(',');
assert(!only || !record, 'ONLY cannot record');
for (const {id,lesson,v,files} of cases(lessons)) {
  if (only && !only.includes(lesson.key)) continue;
  const cwd = mkdtempSync(join(tmpdir(), 'aiv-tour-'));
  const manifest = files['aiv.toml'] || consolePolicy;
  const input = lesson.manifest ? undefined : withLF(files[main]);
  const check = () => {
    if (lesson.manifest) writeFileSync(join(cwd,'aiv.toml'), manifest);
    // The form says what is wrong with a value before a check does.
    for (const line of (files[forms] || '').split('\n').filter(Boolean)) {
      const r = spawnSync('sh',['-c',line],{cwd,env:{...env,PATH:resolve('bin')+':'+env.PATH},encoding:'utf8',timeout:45000});
      if (r.error) throw r.error;
      if (r.status !== 0) {
        const [code,...message] = r.stderr.trim().split(' · ');
        assert(/^[A-Z]\d{3}$/.test(code), r.stderr);
        return {ok:false,code,message:message.join(' · ')};
      }
    }
    const r = lesson.manifest ? run(['check','--json'],cwd) : run(['single','--check','--json'],cwd,input);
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
    const report = check();
    if (report.code !== v?.error) {
      problems.push([id,v?.code,v?.error || 'accept',report]);
      continue;
    }
    if (!report.ok) {
      rejected++;
      results[id] = {diagnostic:report};
    } else if (lesson.output !== undefined) {
      const r = lesson.manifest ? run(['run'],cwd,lesson.stdin && withLF(lesson.stdin)) : run(['single'],cwd,input);
      assert.equal(r.status,0,r.stderr);
      assert.equal(r.stderr,'');
      assert.equal(r.stdout,(v?.output ?? lesson.output) + '\n');
      results[id] = {stdout:r.stdout};
      executed++;
    } else if (lesson.generate) {
      const r = run(['generate'],cwd);
      assert.equal(r.status,0,r.stderr);
      const outputs = JSON.parse(r.stdout).infrastructure.outputs;
      assert(outputs.includes(lesson.generate));
      results[id] = {checked:true, outputs, generated:read(join(cwd,'build','aiv_infra',lesson.generate))};
    } else {
      const r = run(['inspect','--web'],cwd);
      assert.equal(r.status,0,r.stderr);
      const spec = JSON.parse(r.stdout);
      const routes = Object.entries(spec.paths).flatMap(([path,methods]) =>
        Object.keys(methods).map(method => method.toUpperCase()+' '+path));
      for (const {method,path} of spec['x-aiv-ui']?.routes || []) routes.push(method+' '+path);
      assert(routes.includes(lesson.route), lesson.route);
      results[id] = {checked:true, routes};
      if (!v && lesson.sql) {
        const sql = run(['deploy','.','--postgres','tour','--dry-run'],cwd);
        assert.equal(sql.status,0,sql.stderr);
        for (const fragment of lesson.sql) assert(sql.stdout.includes(fragment),fragment);
        results[id].sql = lesson.sql;
      }
    }
  } catch (e) {
    problems.push([id,v?.code,e.message]);
  } finally {
    rmSync(cwd,{recursive:true,force:true});
  }
}
if (problems.length) {
  for (const problem of problems) console.error(JSON.stringify(problem));
  throw Error(problems.length + ' unexpected results. No snapshot written.');
}
if (only) process.exit(0);
const snapshot = JSON.stringify({version, fingerprint, reference, results},null,2) + '\n';
const path = directory+'evidence.json';
if (record) writeFileSync(path,snapshot);
else if (read(path) !== snapshot) throw Error('Tour evidence changed. Review before recording.');
console.log('Aiv ' + version, Object.keys(results).length, 'cases ·', executed, 'runs ·', rejected, 'rejections');
