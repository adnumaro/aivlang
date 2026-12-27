// What an answer of the host of pages costs: a service with `aivk dev` and a site with a
// certificate, beside a server of Node.js that sends a fixed text. Three rounds, and the lowest
// median of each case, because something else can run on the computer at the same time. Then what
// a form costs that changes a record, beside the same change in JSON.
import http from 'node:http';
import https from 'node:https';
import {spawn, execFileSync} from 'node:child_process';
import {chmodSync, mkdtempSync, mkdirSync, readFileSync, realpathSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir, loadavg} from 'node:os';
import {join, resolve} from 'node:path';

const kit = resolve(process.argv[2] ?? 'bin/aivk'), dir = realpathSync(mkdtempSync(join(tmpdir(), 'aiv-host-'))), shop = join(dir, 'shop');
const aivk = (...args) => execFileSync(kit, args, {cwd: dir, stdio: ['ignore', 'ignore', 'pipe']});
const form = (name, ...values) => aivk('form', name, '--project', 'shop', ...values);
const write = (name, text) => writeFileSync(join(shop, name), text);
const frame = 'frame title parts = Html(lang: "en", title, head: [], before: [], main: [html.h1(title), ..parts], after: [])\n';
const rows = `numbers n all =
  n > 0 -> numbers(n - 1, [n, ..all])
  _ -> all
number n = html.li(f"Row $n:d")
list n = n, [] |> numbers map(number) html.ul
now!Clock =
  time = clock.now()
  html.p(f"$time:d")
`;

aivk('new', 'shop', '--web');
mkdirSync(join(shop, 'static'));
write('static/a.txt', 'x'.repeat(6000));
write('src/sitemap.aivl', 'Page = Rows | Now | Who | All | Each | One(key task.Key) | Desk(key task.Key)\n');
write('src/asks.aivl', 'Act = Rename(key task.Key, title String) | Add(title String, status Status, effort Int, notes String)\n');
write('src/task.aivl', readFileSync(join(shop, 'src/task.aivl'), 'utf8').replace(' && next == Task(..old, status: Done)', ''));
write('src/site.aivl', `view page!Clock,Person,Read<task> = case page
  Rows -> "Rows", list(50) |> frame Ok
  Now -> "Now", now() |> frame Ok
  Who -> hello(person.signed_in()), [] |> frame Ok
  All ->
    all = mine() |> map(title) html.ul
    "All", all |> frame Ok
  Each ->
    each = mine() |> map(again) html.ul
    "Each", each |> frame Ok
  One(key) -> case task.get(key)
    Ok(found) -> found.value.title, [] |> frame Ok
    Error(Nil) -> Error(Nil)
  Desk(key) -> case task.get(key)
    Ok(found) -> found |> desk Ok
    Error(Nil) -> Error(Nil)
desk found task.Found =
  rename = html.form(Rename(key: found.key, title: found.value.title), renaming)
  add = html.form(Add(title: _, status: Open, effort: 9, notes: "x"), adding)
  found.value.title, [rename, add] |> frame
renaming _ title = [html.input(title, "Title", []), html.submit("Rename")]
adding title _ _ _ = [html.input(title, "Title", []), html.submit("Add")]
done act key _ = case act
  Rename(..) -> html.done(Desk(task.key(key)), "Renamed.")
  Add(..) -> html.done(Desk(task.key(key)), "Added.")
refused _ _ _ = html.refused("That is not allowed.")
say trouble _ = case trouble
  Empty -> "Fill this in."
  NoNumber -> "Write a whole number."
  NoDay -> "Write a day."
  NoChoice -> "Choose one."
  Stale -> "Somebody changed this task."
  SentBefore -> "You have sent this form before."
  Unknown -> "Nobody knows whether that was saved."
hello there =
  there -> "Welcome back"
  _ -> "Welcome"
mine!Read<task> =
  page = Nil |> Error task.list
  page.items
title found task.Found = html.li(found.value.title)
again found task.Found!Read<task> = case task.get(found.key)
  Ok(own) -> title(own)
  Error(Nil) -> html.li("none")
enter _ = frame("Sign in", [])
${rows}${frame}`);
form('modules/sitemap', 'exports=none', 'imports=aiv/store/task');
form('modules/asks', 'exports=none', 'imports=domain,aiv/store/task');
form('modules/site', 'exports=view,done,refused,say,enter', 'imports=aiv/html,aiv/clock,aiv/person,asks,domain,sitemap', 'grants=Clock,Person,Read<task>');
form('web/tasks', 'list=true', 'owned=1000');
form('pages/sitemap', 'view=site.view', 'sign_in=site.enter', 'Rows.path=/', 'Now.path=/now/', 'Who.path=/who/', 'All.path=/list/', 'Each.path=/each/', 'One.path=/one/{key}/', 'Desk.path=/desk/{key}/');
form('acts/asks', 'done=site.done', 'refused=site.refused', 'say=site.say', 'Rename.does=task.change', 'Add.does=task.create');

const children = [];
const started = child => new Promise((done, failed) => {
  children.push(child);
  let out = '';
  child.on('exit', () => failed(Error('It ended before it answered.')));
  child.stdout.on('data', data => { out += data; if (out.includes('\n')) done(out.trim()); });
});
process.on('uncaughtException', error => {
  console.error(error);
  for (const child of children) child.kill('SIGINT');
  process.exitCode = 1;
});
const dev = spawn(kit, ['dev', 'shop'], {cwd: dir, stdio: ['ignore', 'pipe', 'inherit']});
const told = JSON.parse(await started(dev)), token = readFileSync(told.owner, 'utf8').match(/Bearer ([0-9a-f]+)/)[1];
const ask = (site, path, {method = 'GET', body, headers, agent} = {}) => new Promise((done, failed) => {
  const {hostname, port, protocol} = new URL(site), secure = protocol === 'https:';
  const more = body ? {'content-length': Buffer.byteLength(body)} : {};
  const request = (secure ? https : http).request({hostname, port, path, method, agent, rejectUnauthorized: false, headers: {...headers, ...more}}, answer => {
    let text = '';
    answer.setEncoding('utf8').on('data', data => text += data);
    answer.on('end', () => done({status: answer.statusCode, text, headers: answer.headers}));
  });
  request.on('error', failed);
  request.end(body);
});

const own = {authorization: `Bearer ${token}`};
let key;
for (let n = 0; n < 20; n++) {
  const body = JSON.stringify({id: `r${n}`, value: {title: `Task ${n}`, status: 'Open', effort: 9, notes: 'x'}});
  const path = new URL(told.url).pathname, {status} = await ask(told.site, path, {method: 'POST', body, headers: {...own, 'content-type': 'application/json'}});
  if (status !== 200) throw Error(`A record was refused with ${status}.`);
}
key = JSON.parse(execFileSync('curl', ['-q', '--config', told.owner, told.url])).items[0].key;
const entered = await ask(told.site, '/aiv/session', {method: 'POST', body: `token=${token}`, headers: {'content-type': 'application/x-www-form-urlencoded'}});
const cookie = {cookie: entered.headers['set-cookie'][0].split(';')[0]};
const tag = async (path, headers) => ({...headers, 'if-none-match': (await ask(told.site, path, {headers})).headers.etag});

// The same page without effects, with a certificate.
const cert = join(dir, 'cert.pem'), pem = join(dir, 'key.pem');
execFileSync('openssl', ['req', '-x509', '-newkey', 'ec', '-pkeyopt', 'ec_paramgen_curve:prime256v1', '-nodes', '-days', '2', '-subj', '/CN=localhost',
  '-addext', 'subjectAltName=DNS:localhost', '-keyout', pem, '-out', cert], {stdio: 'ignore'});
for (const file of [cert, pem]) chmodSync(file, 0o600);
writeFileSync(join(dir, 'https.json'), JSON.stringify({bind: '127.0.0.1', host: 'localhost', cert_file: cert, key_file: pem}), {mode: 0o600});
const only = join(dir, 'only');
mkdirSync(join(only, 'src'), {recursive: true});
writeFileSync(join(only, 'aiv.toml'), 'entry = "site"\n');
writeFileSync(join(only, 'src/sitemap.aivl'), 'Page = Rows\n');
writeFileSync(join(only, 'src/site.aivl'), `view page = case page\n  Rows -> frame("Rows", list(50))\n${rows.split('now!Clock')[0]}${frame}`);
aivk('form', 'modules/sitemap', '--project', 'only', 'exports=none');
aivk('form', 'modules/site', '--project', 'only', 'exports=view', 'imports=aiv/html,sitemap');
aivk('form', 'pages/sitemap', '--project', 'only', 'view=site.view', 'Rows.path=/');
const site = spawn(kit, ['serve', 'only', '--port', '0', '--https', join(dir, 'https.json')], {cwd: dir, stdio: ['ignore', 'pipe', 'inherit']});
const safe = await started(site);

const text = 'x'.repeat(1500), fixed = (_, answer) => answer.end(text);
const plain = http.createServer(fixed).listen(0, '127.0.0.1'), tls = https.createServer({cert: readFileSync(cert), key: readFileSync(pem)}, fixed).listen(0, '127.0.0.1');
await Promise.all([plain, tls].map(server => new Promise(done => server.on('listening', done))));

const cases = [
  ['a page without effects, 50 rows', told.site, '/', {}],
  ['the same, status 304', told.site, '/', await tag('/', {})],
  ['a page that reads the clock', told.site, '/now/', {}],
  ['a file of 6 KB', told.site, '/a.txt', {}],
  ['signed_in, a visitor', told.site, '/who/', {}],
  ['signed_in, with a session', told.site, '/who/', cookie],
  ['a page with one record, with a token', told.site, `/one/${key}/`, own],
  ['the same, with a session', told.site, `/one/${key}/`, cookie],
  ['the same, status 304', told.site, `/one/${key}/`, await tag(`/one/${key}/`, cookie)],
  ['a page for a record that is not there', told.site, '/one/none/', own],
  ['the JSON route for that record', told.site, `${new URL(told.url).pathname}/none`, own],
  ['a page with a list of 20 records', told.site, '/list/', own],
  ['a page with the list and 20 times get', told.site, '/each/', own],
  ['the JSON route of the record', told.site, `${new URL(told.url).pathname}/${key}`, own],
  ['the JSON route of the list, 20 keys', told.site, new URL(told.url).pathname, own],
  ['Node.js, a fixed text of 1.5 KB', `http://127.0.0.1:${plain.address().port}`, '/', {}],
  ['a page without effects, HTTPS', safe, '/', {}],
  ['Node.js, the fixed text, HTTPS', `https://localhost:${tls.address().port}`, '/', {}],
];
const median = async (one, time) => {
  const all = [], end = performance.now() + time;
  await one();
  do {
    const start = performance.now();
    await one();
    all.push(performance.now() - start);
  } while (performance.now() < end);
  return all.sort((a, b) => a - b)[all.length >> 1];
};
const found = cases.map(() => ({kept: Infinity, fresh: Infinity}));
for (let round = 0; round < 3; round++) for (const [at, [, from, path, headers]] of cases.entries()) {
  const Agent = from.startsWith('https') ? https.Agent : http.Agent;
  const kept = new Agent({keepAlive: true, maxSockets: 1}), fresh = new Agent({keepAlive: false, maxCachedSessions: 0});
  const best = found[at], one = agent => () => ask(from, path, {headers, agent});
  best.kept = Math.min(best.kept, await median(one(kept), 300));
  best.fresh = Math.min(best.fresh, await median(one(fresh), 300));
  best.status = (await one(kept)()).status;
  kept.destroy();
}
console.log(`load ${loadavg()[0].toFixed(0)}\n| Answer | Status | Connection kept, ms | New connection, ms |\n|---|---|---|---|`);
for (const [at, [name]] of cases.entries()) console.log(`| ${name} | ${found[at].status} | ${found[at].kept.toFixed(2)} | ${found[at].fresh.toFixed(2)} |`);

// Each form is good for one change, so the page with the next one comes first and is not timed.
const path = new URL(told.url).pathname, json = {...own, 'content-type': 'application/json'}, sent = {...own, 'content-type': 'application/x-www-form-urlencoded'};
const filled = async (act, title) => {
  const {text} = await ask(told.site, `/desk/${key}/`, {headers: own}), form = text.split('<form').find(part => part.includes(`value="${act} `)).split('</form>')[0];
  const hidden = [...form.matchAll(/type="hidden" name="([^"]*)" value="([^"]*)"/g)].map(([, name, value]) => [name, value]);
  return new URLSearchParams([...hidden, ['title', title]]).toString();
};
const value = title => ({title, status: 'Open', effort: 9, notes: 'x'});
const post = body => () => ask(told.site, `/desk/${key}/`, {method: 'POST', body, headers: sent});
const acts = {
  'a form that changes a record': async n => post(await filled('rename', `Form ${n}`)),
  'the same change in JSON, PUT': async n => {
    const {version} = JSON.parse((await ask(told.site, `${path}/${key}`, {headers: own})).text);
    const body = JSON.stringify({id: `put${n}`, version, value: value(`JSON ${n}`)});
    return () => ask(told.site, `${path}/${key}`, {method: 'PUT', body, headers: json});
  },
  'the form sent once more': async n => {
    const again = post(await filled('rename', `Again ${n}`));
    await again();
    return again;
  },
  'a form out of date': async n => {
    const old = await filled('rename', `Old ${n}`);
    await post(await filled('rename', `New ${n}`))();
    return post(old);
  },
  'a form that adds a record': async n => post(await filled('add', `Form ${n}`)),
  'the same record in JSON, POST': async n => () => ask(told.site, path, {method: 'POST', body: JSON.stringify({id: `post${n}`, value: value(`JSON ${n}`)}), headers: json}),
};
// One of each in turn, so that whatever else the computer does meets all of them alike. The host
// ends a connection after a request with a body, so each has a new one.
const names = Object.keys(acts), seen = names.map(() => ({times: []}));
const quantile = (all, part) => all[Math.floor(all.length * part)].toFixed(2);
for (let count = 0; count < 200; count++) for (const [at, name] of names.entries()) {
  const one = await acts[name](count), start = performance.now();
  seen[at].status = (await one()).status;
  seen[at].times.push(performance.now() - start);
}
console.log('\n| Act | Status | Median, ms | A quarter took less than, ms |\n|---|---|---|---|');
for (const [at, name] of names.entries()) {
  const all = seen[at].times.sort((a, b) => a - b);
  console.log(`| ${name} | ${seen[at].status} | ${quantile(all, 0.5)} | ${quantile(all, 0.25)} |`);
}
console.log(`load ${loadavg()[0].toFixed(0)}`);
for (const child of [dev, site]) child.removeAllListeners('exit'), child.kill('SIGINT');
await new Promise(done => dev.on('exit', done));
rmSync(dir, {recursive: true, force: true});
process.exit(0);
