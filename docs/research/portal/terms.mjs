// Ask the Kit whether a publication holds a private term. The search has one
// implementation, tools/cli/src/terms.rs. Never repeat it here.
import {spawnSync} from 'node:child_process';
import {mkdirSync, mkdtempSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {dirname, join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';

// Always this checkout's Kit. A variable could name a program that approves everything.
const kit = fileURLToPath(new URL('../../../bin/aivk', import.meta.url));

// The Kit starts in another directory, so a relative path is resolved here, once.
const list = process.env.AIV_PRIVATE_TERMS;
const env = {...process.env, ...(list && list !== 'none' && {AIV_PRIVATE_TERMS: resolve(list)})};

/** Stop if the Kit refuses `paths`, which are relative to `cwd`. Say whether it searched them. */
export function refusePrivate(cwd, paths) {
  const {error, status, stdout} = spawnSync(kit, ['check-private', '--', ...paths],
    {cwd, env, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit']});
  // With the word none the Kit answers without a search. Only its count of files is a search.
  if (!error && status === 0) return /^OK · \d+ file/.test(stdout);
  console.error(error ? 'Run just build first. The Kit searches a publication for private terms.' : 'Nothing was written.');
  process.exit(1);
}

/** The same for the text of each output, by its name, before it is written. */
export function refusePrivateOutput(files) {
  const stage = mkdtempSync(join(tmpdir(), 'aiv-publication-'));
  process.on('exit', () => rmSync(stage, {recursive: true, force: true}));
  for (const [name, text] of files) {
    mkdirSync(dirname(join(stage, name)), {recursive: true});
    writeFileSync(join(stage, name), text);
  }
  return refusePrivate(stage, ['.']);
}

/** What a built page says about itself. */
export const marker = searched => `<meta name="aiv-private-terms" content="${searched ? 'searched' : 'not searched'}">`;
