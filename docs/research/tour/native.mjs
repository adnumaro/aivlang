// The native transition target has its own manifest edition and compiler.
import {spawnSync} from 'node:child_process';
import {mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {join, resolve} from 'node:path';
import {tmpdir} from 'node:os';
import assert from 'node:assert/strict';
import {directory, withLF} from './model.mjs';
import {transition} from './native-model.mjs';

const read = file=>readFileSync(file,'utf8');
const {input, fingerprint} = transition(read);
const record = process.argv[2] === '--record';
assert(process.argv.length === (record ? 3 : 2),'Usage: node docs/research/tour/native.mjs [--record]');
const compiler = resolve('bin/aivc'), kit = resolve('bin/aivk');
const cwd = mkdtempSync(join(tmpdir(),'aiv-tour-native-'));
const env = {PATH:process.env.PATH,HOME:process.env.HOME,LANG:'en_US.UTF-8'};
function run(command,args, input, status=0) {
  const result = spawnSync(command,args,{cwd,env,input,encoding:'utf8',timeout:45000});
  if (result.error) throw result.error;
  assert.equal(result.status,status,result.stderr);
  return result;
}
try {
  const version = read('Cargo.toml').match(/\[workspace\.package\]\s+version\s*=\s*"([^"]+)"/)[1];
  assert.equal(run(kit,['--version']).stdout.trim(),'aivk '+version);
  assert.equal(run(compiler,['--version']).stdout.trim(),'aivc '+version);
  mkdirSync(join(cwd,'src'));
  for (const file of ['aiv.toml','src/main.aivl','src/stock.aivl'])
    writeFileSync(join(cwd,file),withLF(input.files[file]));
  run(kit,['check','--json']);
  const check = JSON.parse(run(compiler,['check',input.operation]).stdout);
  assert.deepEqual(check,{ok:true,operation:input.operation,target:'checked-i64'});
  const binary = join(cwd,'step');
  run(compiler,['build',input.operation,'--output',binary]);
  const result = run(binary,[],withLF(input.rows));
  assert.equal(result.stdout,withLF(input.output));
  const overflow = run(binary,[],withLF(input.overflow),3);
  assert.equal(overflow.stdout,'');
  assert.match(overflow.stderr,/^N004/);
  writeFileSync(join(cwd,'aiv.toml'),withLF(input.files['aiv.toml'].replace('edition = 2','edition = 4')));
  const rejection = JSON.parse(run(compiler,['check',input.operation],undefined,1).stderr);
  assert.equal(rejection.code,'R010');
  const snapshot = JSON.stringify({version, fingerprint, check, stdout:result.stdout,
    overflow:overflow.stderr.trimEnd(), edition4:rejection.code},null,2)+'\n';
  const path = directory+'native-evidence.json';
  if (record) writeFileSync(path,snapshot);
  else if (snapshot!==read(path)) throw Error('Native evidence changed. Review before recording.');
  console.log('Native transition · 4 rows · N004 overflow · R010 in edition 4');
} finally { rmSync(cwd,{recursive:true,force:true}) }
