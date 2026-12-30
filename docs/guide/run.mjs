// Take the fenced blocks out of a page and run its programs with the Kit.
import {spawn} from 'node:child_process';
import {mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {dirname, join} from 'node:path';
import {fileURLToPath} from 'node:url';

const home = fileURLToPath(new URL('../../', import.meta.url));
const kit = join(home, 'bin/aivk');
/** A page with `@kit NAME` needs one of these besides, so its examples run only with --live. */
export const kits = {javascript: join(home, 'bin/javascript/aivk'), native: join(home, 'bin/native/aivk'), packages: kit, chromium: kit};
const kinds = ['aiv', 'output', 'built', 'values', 'types', 'sh', 'toml', 'forms', 'input', 'run', 'live', 'site', 'json', 'text', 'css'];
/** Commands that run in order in the folder of the page. */
export const commanded = kind => ['run', 'live', 'site'].includes(kind);
const file = ({kind, name}) => kind === 'aiv' ? name : name?.includes('.') && ['toml', 'json', 'text'].includes(kind);
export const refused = output => /^[A-Z]+\d+ · /.test(output);

/** The page with @@N@@ in place of block N, the blocks, and what is wrong with them. */
export function extract(id, source) {
  const blocks = [], problems = [];
  const text = source.replace(/^```([a-z]*)(?: (\S+))?\n(?:([\s\S]*?)\n)??```$/gm,
    (_, kind, name, code = '') => `@@${blocks.push({kind, name, code}) - 1}@@`);
  for (const [i, {kind, name}] of blocks.entries()) {
    const at = `${id}, block ${i + 1}`, before = blocks[i - 1], after = blocks[i + 1];
    const joined = text.includes(`@@${i - 1}@@\n\n@@${i}@@`);
    if (commanded(kind) && name && /^exit=[01]$/.test(name)) {
      blocks[i].exit = Number(name.slice(-1));
      delete blocks[i].name;
    } else if (!kinds.includes(kind) || name && !file(blocks[i]) || ['json', 'text'].includes(kind) && !name) problems.push(`${at} has the unknown kind "${kind}"`);
    if (commanded(kind) && !blocks[i].code.trim()) problems.push(`${at} has no command`);
    if (kind === 'output' && !(joined && (before.kind === 'input' || commanded(before.kind) || before.kind === 'aiv' && !before.name))
      || kind === 'input' && !(joined && before.kind === 'aiv')) problems.push(`${at} does not follow a program`);
    if (kind === 'built' && !(joined && before.kind === 'output' && !refused(before.code)
      && ['aiv', 'input'].includes(blocks[i - 2]?.kind))) problems.push(`${at} does not follow a program that runs`);
    if (kind === 'aiv' && !name && !['output', 'input'].includes(after?.kind)
      || kind === 'input' && after?.kind !== 'output') problems.push(`${at} does not show its output`);
  }
  return {text, blocks, problems};
}

const plain = 'entry = "main"';
/** Every program of a page. A toml block or a forms block starts a project, or the two together. `aiv NAME` adds a
 * module to it, `css` is its stylesheet static/site.css and `aiv` is its entry. */
export function programs(id, blocks, problems = []) {
  const list = [], commands = blocks.some(({kind}) => commanded(kind));
  let manifest, forms, css, modules = {}, entry = 'main', idle, session;
  const step = item => {
    if (!session) list.push(session = {at: id, steps: []});
    session.steps.push(item);
  };
  for (const [i, {kind, name, code}] of blocks.entries()) {
    const at = `${id}, block ${i + 1}`;
    if (commanded(kind)) {
      // A command without an output block prints nothing.
      const output = blocks[i + 1]?.kind === 'output' ? blocks[i + 1] : null;
      step({at, command: code, live: kind === 'live', ...kind === 'site' && {site: true}, output, expected: output?.code ?? '',
        ...blocks[i].exit !== undefined && {exit: blocks[i].exit}}), idle = null;
    }
    else if (file(blocks[i]) && kind !== 'aiv') step({path: name, code});
    else if (kind === 'toml') {
      if (commands) session = null, step({path: 'shop/aiv.toml', code});
      if (idle) problems.push(`${idle} starts a project that never runs`);
      manifest = code, forms = '', css = undefined, modules = {}, entry = code.match(/^entry = "(.+)"$/m)?.[1], idle = at;
    } else if (kind === 'forms') {
      if (blocks[i - 1]?.kind !== 'toml' || blocks[i - 1].name) {
        if (idle) problems.push(`${idle} starts a project that never runs`);
        if (commands) session = null, step({path: 'shop/aiv.toml', code: plain});
        manifest = plain, css = undefined, modules = {}, entry = 'main', idle = at;
      }
      forms = code;
      if (commands) step({at, forms});
    } else if (kind === 'css') {
      css = code;
      if (commands) step({path: 'shop/static/site.css', code});
    } else if (kind === 'aiv' && name) {
      modules[name] = code;
      if (commands) step({path: `shop/${source(name)}`, code});
    }
    else if (kind === 'aiv') {
      const input = blocks[i + 1]?.kind === 'input' ? blocks[i + 1].code : undefined;
      const next = i + (input === undefined ? 1 : 2), output = blocks[next];
      const built = blocks[next + 1]?.kind === 'built' ? blocks[next + 1].code : undefined;
      list.push({at, output, manifest, forms, css, input, modules: {...modules, [entry]: code}, expected: output?.code, built});
      idle = null;
    } else if (kind === 'types') list.push({at, types: code.split('\n').map(line => line.split(/ {2,}/))});
    else if (kind === 'values') {
      const rows = code.split('\n').map((line, n) => `  !(${line}) -> print("line ${n + 1} is not True")`);
      list.push({at, manifest, forms, css, modules: {...modules, main: ['main!Print =', ...rows, '  _ -> print("ok")'].join('\n')}, expected: 'ok'});
      idle = null;
    }
  }
  if (idle) problems.push(`${idle} starts a project that never runs`);
  return list;
}

export const aivk = (args, input) => start(kit, args, input);
function start(program, args, input = '', cwd, PATH = process.env.PATH) {
  return new Promise((resolve, reject) => {
    const env = {PATH, HOME: process.env.HOME, LANG: 'en_US.UTF-8', ERL_FLAGS: '+S 2:2', AIV: home};
    if (process.env.AIV_CHROMIUM) env.AIV_CHROMIUM = process.env.AIV_CHROMIUM;
    const child = spawn(program, args, {env, cwd, timeout: 45000});
    let out = '', err = '';
    child.stdout.on('data', data => out += data);
    child.stderr.on('data', data => err += data);
    child.on('error', reject);
    child.on('close', (status, signal) => signal ? reject(Error(`${program} stopped by ${signal}`)) : resolve({status, out, err}));
    child.stdin.on('error', () => {});
    child.stdin.end(input);
  });
}

/** The file of `aiv NAME`: a module, or the types beside a form. */
export const source = name => `${name.startsWith('contracts/') ? '' : 'src/'}${name}.aivl`;
/** Fill the forms of a project with the commands of a page. Its answer matters only if one of them fails. */
const fill = (project, forms, used = kit) => start('sh', ['-ec', `aivk() { '${used}' "$@"; }\n${forms}`], '', project);
/** Write a project, and say what the Kit answers if it refuses a form. */
async function write(project, {manifest, forms, css, modules}) {
  writeFileSync(join(project, 'aiv.toml'), manifest + '\n');
  if (css) mkdirSync(join(project, 'static')), writeFileSync(join(project, 'static/site.css'), css + '\n');
  for (const [name, code] of Object.entries(modules)) {
    const file = join(project, source(name));
    mkdirSync(dirname(file), {recursive: true});
    writeFileSync(file, code + '\n');
  }
  if (!forms) return null;
  const filled = await fill(project, forms);
  return filled.status ? filled : null;
}

export async function execute({manifest, forms, css, modules, input}, command = ['run']) {
  if (!manifest) return aivk(['single'], modules.main + '\n');
  const project = mkdtempSync(join(tmpdir(), 'aiv-guide-'));
  try {
    const refused = await write(project, {manifest, forms, css, modules});
    if (refused) return refused;
    return await aivk([...command, project], input === undefined ? '' : input + '\n');
  } finally {
    rmSync(project, {recursive: true, force: true});
  }
}

/** Start the site of the page, or its service on a disposable PostgreSQL. It answers with its address and a curl file for
 * each person. */
async function serve(place) {
  const {PATH, HOME} = process.env;
  const child = spawn(kit, ['dev', 'shop'], {cwd: place, env: {PATH, HOME, LANG: 'en_US.UTF-8'}});
  let out = '', err = '';
  child.stderr.on('data', data => err += data);
  const ended = new Promise(resolve => child.on('close', resolve));
  const ready = await new Promise((resolve, reject) => {
    const limit = setTimeout(() => reject(Error('aivk dev gave no answer in 60 seconds. ' + err)), 60000);
    child.stdout.on('data', data => (out += data).includes('\n') && (clearTimeout(limit), resolve(JSON.parse(out.split('\n')[0]))));
    ended.then(() => (clearTimeout(limit), reject(Error('aivk dev ended. ' + err))));
  }).catch(async error => { child.kill('SIGINT'); await ended; throw error; });
  const names = Object.entries(ready).filter(([, value]) => typeof value === 'string');
  return {names: names.map(([name, value]) => `${name}='${value}'\n`).join(''), stop: () => (child.kill('SIGINT'), ended)};
}

/** Run the commands of a page in order, in one directory. The project of the page is in `shop`.
 * A live command needs a service with Docker, and runs only when `live` is set. A site needs none. */
export async function play({steps, kit: other = 'packages'}, check, live = false) {
  const place = mkdtempSync(join(tmpdir(), 'aiv-guide-')), last = {};
  let service;
  // BASE, ID, REVISION, DIGEST, KEY and PUBLIC stand for the value in the answer before, as the reader would copy it.
  const copied = text => text.replace(/\b(?:BASE|ID|REVISION|DIGEST|KEY|PUBLIC)\b/g, name => last[name] ?? name);
  try {
    for (const {path, code, command, forms, ...rest} of steps) {
      if (rest.live && !live) continue;
      if (forms) {
        const {status, out, err} = await fill(join(place, 'shop'), forms, kits[other]);
        if (status) return `${rest.at} fills no form\n${(out + err).replace(/^/gm, '    ')}`;
        continue;
      }
      if (path) {
        await service?.stop();
        service = null;
        mkdirSync(dirname(join(place, path)), {recursive: true});
        writeFileSync(join(place, path), (path.endsWith('.aivl') ? code : copied(code)) + '\n');
        continue;
      }
      // Another form is another service, so it starts again after the change.
      const served = rest.live || rest.site;
      if (served) service ??= await serve(place);
      else if (/\baivk form\b.*=/.test(command)) {
        await service?.stop();
        service = null;
      }
      const setup = `aivk() { '${kits[other]}' "$@"; }\ncurl() { command curl -s "$@" && echo; }\n${served ? service.names : ''}`;
      // Stop on an unhandled failure, including a failed producer in a pipeline.
      const {status, out, err} = await start('bash', ['-eo', 'pipefail', '-c', `${setup}{ ${copied(command)}\n} 2>&1`], '', place);
      const exit = rest.exit ?? Number(refused(rest.expected) || /^\{"code":"[A-Z]+\d+"/.test(rest.expected));
      if (status !== exit) return `${rest.at} exited with ${status}, expected ${exit}\n${(out + err).replace(/^/gm, '    ')}`;
      for (const [, name, value] of out.matchAll(/"(base|id|revision|key)": ?"([^"]+)"/g)) last[name.toUpperCase()] = value;
      last.DIGEST = out.match(/--expect ([0-9a-f]+)/)?.[1] ?? last.DIGEST;
      last.PUBLIC = out.match(/^Public half.* ([0-9a-f]+)$/m)?.[1] ?? last.PUBLIC;
      const problem = check({...rest, out: out.trimEnd()});
      if (problem) return problem;
    }
    return null;
  } finally {
    await service?.stop();
    rmSync(place, {recursive: true, force: true});
  }
}
/** In an answer, … stands for a part of a line and a line with ... for any number of lines.
 * The page breaks a long JSON object into lines, and all after the first start with a space. */
export function fits(expected, actual) {
  const line = text => text.split('…').map(part => part.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('.*');
  if (!expected) return !actual;
  expected = expected.replace(/^\{.*(?:\n .*)+/gm, json => json.replace(/\n +/g, ''));
  const pattern = expected.split('\n').map(text => text === '...' ? '(?:.*\n)*' : line(text) + '\n').join('');
  return new RegExp(`^${pattern}$`).test(actual + '\n');
}

/** Run `work` over `items`, a few at a time. */
export async function each(items, work, atOnce = 6, budget = process.env.AIV_TEST_JOBS ?? '16') {
  if (!/^(?:[1-9]|1[0-6])$/.test(budget)) throw Error('AIV_TEST_JOBS must be an integer from 1 to 16');
  const pending = items[Symbol.iterator]();
  await Promise.all(Array.from({length: Math.min(atOnce, Number(budget))}, async () => {
    for (const item of pending) await work(item);
  }));
}

export const needsLive = item => item.kit || item.steps?.some(step => step.live);
const withoutLocation = ({at, ...fields}) => fields;

/** Reuse only identical programs, including all inputs and expectations. A session is one job:
 * its commands must run in order, and a live session cannot stand in for a cached local run. */
export async function checkExamples(list, {live = false, passed, keyFor, check = wrong}) {
  const jobs = new Map(), now = new Set(), problems = [];
  const counts = {run: 0, cached: 0, shared: 0, deferred: 0};
  for (const program of list) {
    const service = live && Boolean(needsLive(program));
    const commands = program.steps?.filter(step => step.command);
    const total = commands?.length ?? 1;
    const count = service ? total : program.kit ? 0 : commands?.filter(step => !step.live).length ?? 1;
    counts.deferred += total - count;
    if (!count) continue;
    const example = withoutLocation(program);
    if (example.steps) example.steps = example.steps.map(withoutLocation);
    const key = keyFor(JSON.stringify(example));
    if (passed.has(key)) {
      now.add(key);
      if (!service) {
        counts.cached += count;
        continue;
      }
    }
    if (jobs.has(key)) {
      counts.shared += count;
      jobs.get(key).also.push(program.at);
    } else {
      counts.run += count;
      jobs.set(key, {key, program, service, also: []});
    }
  }
  for (const service of [true, false]) {
    await each([...jobs.values()].filter(job => job.service === service), async job => {
      // Finish the other sessions (including their service cleanup) if one process fails.
      let problem;
      try {
        problem = await check(job.program, service);
      } catch (error) {
        problem = `${job.program.at}: ${error.message}`;
      }
      if (problem) problems.push(problem + (job.also.length ? '\nAlso used at ' + job.also.join(', ') : ''));
      else if (!service) now.add(job.key);
    }, service ? 3 : 6);
  }
  return {counts, now, problems};
}

/** The Kit corrects some programs and runs them. A page shows what `aivk build` leaves of such a program in a
 * `built` block, and every other example is written as the build leaves it. */
const single = 'aivk form modules/main exports=main imports=aiv/console grants=Print';
async function corrected({at, manifest = plain, forms = single, css, modules, built}) {
  const entry = manifest.match(/^entry = "(.+)"$/m)[1];
  const project = mkdtempSync(join(tmpdir(), 'aiv-guide-'));
  const file = name => join(project, source(name));
  try {
    const failure = await write(project, {manifest, forms, css, modules});
    if (failure) return `${at} fills no form\n${failure.out + failure.err}`;
    // Without Erlang the build stops after the files.
    const {status, out, err} = await start(kit, ['build', project], '', undefined, '');
    if (status !== 0 && !/^B001 · Could not run escript\./m.test(err)) return `${at} failed to build\n${out + err}`;
    for (const [name, code] of Object.entries(modules)) {
      const left = readFileSync(file(name), 'utf8');
      if (left !== (name === entry ? built ?? code : code) + '\n') return `${at} has another text after aivk build\n${left.replace(/^/gm, '    ')}`;
    }
    return null;
  } finally {
    rmSync(project, {recursive: true, force: true});
  }
}

/** Each line of a types block has a value and its type, which the Kit works out again. */
async function mistyped({at, types}) {
  const main = ['main = 0', ...types.map(([value], i) => `v${i} = ${value}`)].join('\n');
  const {status, out, err} = await execute({manifest: plain, forms: 'aivk form modules/main exports=main', modules: {main}}, ['context', 'main', '--json']);
  const local = !status && out ? JSON.parse(out).local : null;
  if (!local) return `${at} has a value that Aiv refuses\n${err}`;
  const bad = types.filter(([, type], i) => local[`main.v${i}`].signature !== `fn() -> ${type}`);
  return bad.length ? `${at} shows another type for ${bad.map(([value]) => value).join(' and ')}` : null;
}

/** A refusal shows the first lines of the message, each of them complete. */
export async function wrong(program, live) {
  if (program.kit && !live) return null;
  if (program.types) return mistyped(program);
  if (program.steps) return play(program, ({at, expected, out}) => fits(expected, out) ? null : `${at} answered something else\n${out.replace(/^/gm, '    ')}`, live);
  // A service needs its database to run, so the page shows what aivk check says.
  const {status, out, err} = await execute(program, program.expected.startsWith('OK · ') ? ['check'] : ['run']);
  const fine = refused(program.expected) ? status !== 0 && err.startsWith(program.expected + '\n')
    : status === 0 && out === program.expected + '\n';
  if (fine) return refused(program.expected) ? null : corrected(program);
  return `${program.at} printed something else\n${(out + err).trimEnd().replace(/^/gm, '    ')}`;
}

/** What the Kit exports, by module. `NAME` in the menu stands for a store that the author names. */
export async function library() {
  const once = ['stage', 'request', 'commit', 'confirm'].map(name => `aiv/once/chapters.${name}`);
  const form = (imports, more = '') => `aivk form modules/main exports=main imports=${imports.split(' ').map(name => 'aiv/' + name)} ${more}`;
  const contexts = await Promise.all([
    [plain, form('console observe clock person store store/pages text list dict day json html ui colors style flow protocol tx outbound external/decimal external/gleam_string',
      "'grants=Print,Trace,Clock,Person,Read,Write,Read<pages>,Write<pages>,External'"), 'main = 1'],
    [plain, form('once/chapters', `calls=${once}`), 'main = 1'],
    [plain + '\n[encryption]\ncipher = "aes-256-gcm"\nkey_id = "v1"\nkey_env = "AIV_CONTACT_SECRET"\n[postgres]\nrole = "aiv_contact_reader"', form('privacy'),
      'main viewer email = privacy.reply(viewer,email)'],
  ].map(async ([manifest, forms, main]) => {
    const {status, out, err} = await execute({manifest, forms, modules: {main}}, ['context', 'main', '--types', '--json']);
    if (status) throw Error('The Kit does not list its modules. ' + out + err);
    return JSON.parse(out);
  }));
  const modules = new Map();
  const add = (key, kind, value) => {
    const [path, name] = key === 'print' ? ['aiv/console', key] : key.split(/\.(?=[^.]+$)/);
    const id = path.replace(/^(aiv\/(?:store|once))\/.+/, '$1/NAME');
    if (!modules.has(id)) modules.set(id, {functions: new Map(), types: new Map()});
    modules.get(id)[kind].set(name, value);
  };
  for (const {available, types} of contexts) {
    for (const [key, value] of Object.entries(available)) add(key, 'functions', value);
    for (const [key, value] of Object.entries(types)) if (key.startsWith('aiv/')) add(key, 'types', value);
  }
  // Only the native Kit lists this module, and its signatures are in this file.
  for (const [, name, inputs, result] of readFileSync(join(home, 'runtime/native/machine.gleam'), 'utf8').matchAll(/^pub fn (\w+)\((.*)\) -> (.+)$/gm))
    add('aiv/machine.' + name, 'functions', {signature: `fn(${inputs.replace(/\w+: /g, '')}) -> ${result}`.replaceAll('json.', ''), effects: ['Machine']});
  // The Kit leaves trace out of this list.
  add('aiv/observe.trace', 'functions', {signature: 'fn(a) -> a', effects: ['Trace']});
  return modules;
}

/** A signature as the reader writes it. A function without parameters and effects is a value. */
export function signature(name, {signature: text, effects}) {
  const rest = text.replace(/^fn/, '').replaceAll('<pages>', '<NAME>').replaceAll('<chapters>', '<NAME>');
  return !effects.length && rest.startsWith('() -> ') ? `${name} ${rest.slice(6)}` : name + rest;
}
export function declaration(name, {constructors, opaque, parameters = []}) {
  const head = name + (parameters.length ? `(${parameters.join(', ')})` : '');
  if (opaque || !constructors.length) return head;
  return constructors.length === 1 && constructors[0].startsWith(name + '(') && !parameters.length ? constructors[0]
    : `${head} = ${constructors.join('\n  | ')}`;
}
