// Separate replay for two projects with different Kit requirements.
import {spawnSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {join, resolve} from 'node:path';
import {tmpdir} from 'node:os';
import {pathToFileURL} from 'node:url';
import assert from 'node:assert/strict';
import {directory,forms,main,withLF} from './model.mjs';

// The contract of each example, as its author would fill it. The replay compares it with the example.
const contracts = {
  privacy: 'aivk form modules/main exports=main imports=aiv/privacy',
  external: 'aivk form modules/main exports=main imports=aiv/console,aiv/external/decimal,aiv/external/gleam_string grants=External,Print',
};

export function adapterProjects(read) {
  function project(name) {
    const input = file => read('examples/'+name+'/'+file);
    return {manifest:input('aiv.toml'), forms:contracts[name], source:input(main)};
  }
  const external = project('external'), privacy = project('privacy');
  const hash = createHash('sha256').update(JSON.stringify({privacy,external}));
  for (const f of [directory+'adapters.mjs','packages/adapters/aiv_bridge.erl',
    'packages/core/privacy.gleam','tools/cli/src/privacy.rs','tools/cli/src/effects.rs'])
    hash.update(f+'\0'+read(f)+'\0');
  return {external,privacy,fingerprint:hash.digest('hex')};
}

function verify() {
  const record = process.argv[2]==='--record';
  assert(process.argv.length === (record ? 3 : 2),'Usage: node docs/research/tour/adapters.mjs [--record]');
  const read = file=>readFileSync(file,'utf8');
  const version = read('Cargo.toml').match(/\[workspace\.package\]\s+version\s*=\s*"([^"]+)"/)[1];
  const {privacy,external,fingerprint} = adapterProjects(read);
  const kit = resolve('bin/aivk');
  const cwd = mkdtempSync(join(tmpdir(),'aiv-tour-adapters-'));
  const env = {PATH:process.env.PATH,HOME:process.env.HOME,ERL_FLAGS:'+S 2:2',LANG:'en_US.UTF-8'};
  function run(args,ok=true) {
    const r = spawnSync(kit,args,{cwd,env,encoding:'utf8',timeout:45000});
    if (r.error) throw r.error;
    assert.equal(r.status===0,ok,r.stderr);
    return ok?r.stdout:r.stderr;
  }
  const save = (file,data)=>writeFileSync(join(cwd,file),withLF(data));
  const fill = (name,{forms})=>{
    run(forms.split(' ').slice(1));
    assert.equal(run(['form','modules/main']),run(['form','modules/main','--project',resolve('examples/'+name)]));
  };
  try {
    assert.equal(run(['--version']).trim(),'aivk '+version);
    mkdirSync(join(cwd,'src'));
    save('aiv.toml',privacy.manifest);
    save(main,privacy.source);
    fill('privacy',privacy);
    const policy = JSON.parse(run(['inspect','--json'])).privacy;
    assert.equal(policy.release,'owner');
    const api = JSON.parse(run(['context','main','--types','--json']));
    assert(Object.values(api.types).every(x=>x.opaque));
    const checks = {};
    for (const [vote,expected] of [['privacy.deny','ok'],['privacy.reply(email,viewer)','T001'],
      ['Principal("operator")','T001'],['email','P410']]) {
      // Without the right reply, only the header says what the two inputs are.
      save(main,privacy.source.replace('viewer email','viewer Principal email Email').replace('privacy.reply(viewer,email)',vote));
      const diagnostic = JSON.parse(run(['check','--json'],expected==='ok'));
      assert.equal(diagnostic.code || (diagnostic.ok?'ok':''),expected);
      checks[vote] = diagnostic;
    }
    // Only the throwaway copy skips the Hex metadata lookup. Do not install anything.
    save('aiv.toml',external.manifest);
    save(main,external.source);
    fill('external',external);
    assert(run(['form','modules/main']).includes('\nadvisories=strict\n'));
    run(['form','modules/main','advisories=skip']);
    const plan = JSON.parse(run(['prepare','--plan']));
    assert.deepEqual(plan.required,['decimal','gleam_stdlib']);
    const calls = JSON.parse(run(['context','main','--types','--json'])).available;
    const stdout = run(['run']);
    assert.equal(stdout,'STRASSE 0.3 cba\n');
    const snapshot = JSON.stringify({version,fingerprint,policy,types:api.types,checks,
      required:plan.required,calls,stdout},null,2)+'\n';
    const path = directory+'adapter-evidence.json';
    if (record) writeFileSync(path,snapshot);
    else if (snapshot!==read(path)) throw Error('Adapter evidence changed. Review before recording.');
    console.log('Adapter replay · 2 approved imports on BEAM · Hex advisories skipped in temporary copy · 5 privacy checks');
  } finally { rmSync(cwd,{recursive:true,force:true}) }
}
if (process.argv[1] && import.meta.url===pathToFileURL(process.argv[1]).href) verify();
