// Ask the Kit whether a publication holds a private term. The search has one
// implementation, tools/cli/src/terms.rs. Never repeat it here.
import {spawnSync} from 'node:child_process';
import {mkdirSync, mkdtempSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {dirname, join} from 'node:path';
import {fileURLToPath} from 'node:url';

// Always this checkout's Kit. A variable could name a program that approves everything.
const kit = fileURLToPath(new URL('../../../bin/aivk', import.meta.url));

/** Stop unless the Kit finds no private term in `paths`, which are relative to `cwd`. */
export function refusePrivate(cwd, paths) {
  const {error, status} = spawnSync(kit, ['check-private', '--', ...paths], {cwd, stdio: ['ignore', 'ignore', 'inherit']});
  if (!error && status === 0) return;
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
  refusePrivate(stage, ['.']);
}
