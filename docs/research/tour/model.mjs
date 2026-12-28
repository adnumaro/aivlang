// Inputs are reviewed examples and expected outcomes. Keep captured evidence separate.
import {createHash} from 'node:crypto';
import assert from 'node:assert/strict';

export const directory = 'docs/research/tour/';
export const groups = {
  basics: 'First expressions', functions: 'Functions & flow', types: 'Types & inference',
  results: 'Results', data: 'Data & collections', streams: 'Workers & streams',
  authority: 'Modules & authority', strategies: 'Policy modules',
  server: 'Contracts & services', setup: 'Server setup',
  postgres: 'PostgreSQL & policies', documents: 'Documents & collaboration',
  infrastructure: 'Infrastructure & SQL'
};
export const labels = {
  equivalent: 'Equivalent', sugar: 'Sugar / expansion', spacing: 'Spacing',
  grouping: 'Grouping', different: 'Different meaning', corrected: 'Corrected by aivk build', rejected: 'Rejected'
};
export const counted = v => ['equivalent', 'sugar'].includes(v.kind);
export const main = 'src/main.aivl';
// What an author runs to fill the forms in contracts/. Only the Kit writes those files.
export const forms = 'contracts.sh';
// The rule of a record is main of the module with its name.
export const home = l => {
  const record = /aivk form access\/([a-z_]+)/.exec(l.files?.[forms] || '');
  return record ? `src/${record[1]}.aivl` : main;
};
export const surface = op => op.file === 'aiv.toml' ? 'Manifest' : op.file === forms ? 'Contracts' : op.file?.startsWith('infra/') ? 'Infrastructure' : 'Aiv source';
export const projectFiles = l => ({[home(l)]:l.source, ...l.files, ...(l.manifest ? {'aiv.toml':l.manifest} : {})});
export const withLF = s => s.endsWith('\n') ? s : s + '\n';

// Invalidate this snapshot when the selected syntax and library sources change.
// A replay against a built Kit is still necessary after other compiler changes.
const inputs = [
  'Cargo.toml', 'compiler/core/src/parse.rs', 'compiler/core/src/parse/lexer.rs',
  'compiler/core/src/parse/token.rs', 'compiler/core/src/type_/expression.rs', 'compiler/core/src/type_/prelude.rs',
  'compiler/transition/src/manifest.rs', 'packages/postgres/src/policy.rs',
  ...['lib','field_syntax','object_syntax','string_syntax'].map(s => 'compiler/frontend/src/' + s + '.rs'),
  ...['equations','equations/canonical','equations/loops','equations/pipes','equations/shapes','equations/names','equations/types','single','web/projection',
      'effects','inputs','loops','runtime','context','protocol','protocol/check','access','web/records','infra/entities',
      'infra/reads','infra/http','web/related'].map(s => 'tools/cli/src/' + s + '.rs'),
  'packages/core/flow.gleam','packages/core/scoped_store.gleam','packages/core/privacy.gleam',
  'packages/json/json.gleam',
  'examples/decisions/visibility.toml','examples/decisions/invariants.toml',
  'packages/collections/dict.gleam', 'packages/collections/loops.gleam', 'packages/json/aiv_json.erl', 'packages/json/aiv_search.erl',
  directory + 'reference.json', directory + 'model.mjs', directory + 'verify.mjs', ...Object.keys(groups).map(k => directory + k + '.json')
];

export function loadTour(read) {
  const digest = createHash('sha256');
  for (const file of inputs) digest.update(file + '\0' + read(file) + '\0');
  const lessons = Object.entries(groups).flatMap(([key, group]) =>
    JSON.parse(read(directory + key + '.json')).map(l => ({...l, group, key})));
  const ids = new Set();
  for (const lesson of lessons) {
    for (const {id,title} of [lesson,...lesson.operations]) {
      assert.match(id, /^[a-z][a-z0-9-]*$/);
      assert(!ids.has(id) && title, id);
      ids.add(id);
    }
    if (!lesson.manifest) assert(!lesson.files && typeof lesson.output === 'string', lesson.id);
    for (const file of Object.keys(lesson.files || {}))
      assert(file !== home(lesson) && (file === forms || /^(src\/[a-z][a-z0-9_]*\.aivl|contracts\/modules\/[a-z][a-z0-9_]*\.aivl|infra\/(entities\.aivl|(storage|reads|http)\.toml))$/.test(file)), file);
    const files = projectFiles(lesson);
    if (lesson.focus) assert(files[lesson.focus],lesson.focus);
    if (lesson.generate) assert(['schema.sql','routes.json'].includes(lesson.generate));
    if (lesson.stdin) assert(lesson.manifest && lesson.output);
    if (lesson.lines) for (const pair of lesson.lines)
      assert(Array.isArray(pair) && pair.length===2 && pair.every(s=>typeof s==='string'),lesson.id);
    for (const op of lesson.operations) {
      assert(op.canonical && files[op.file || home(lesson)].split(op.canonical).length === 2, op.id);
      const seen = new Set([op.canonical]);
      assert(op.variants.length && op.note, op.id);
      for (const v of op.variants) {
        assert(Object.hasOwn(labels,v.kind) && typeof v.code === 'string' && !seen.has(v.code), op.id);
        seen.add(v.code);
        assert.equal(!!v.error, v.kind === 'rejected', op.id);
        assert.equal(typeof v.output === 'string', v.kind === 'different' && lesson.output !== undefined, op.id);
      }
    }
  }
  return {lessons, fingerprint:digest.digest('hex')};
}

export function* cases(lessons) {
  for (const lesson of lessons) {
    const files = projectFiles(lesson);
    yield {id:lesson.id, lesson, files};
    for (const op of lesson.operations) {
      const file = op.file || home(lesson);
      for (const [i,v] of op.variants.entries()) {
        const edited = files[file].replace(op.canonical, () => v.code);
        yield {id:op.id + '/' + i, lesson, v, files:{...files,[file]:edited}};
      }
    }
  }
}
