// Does a browser read the tree that the value describes? This script takes the types of
// aiv/html from its source and writes pages that they accept. The Kit renders each page, an
// HTML parser reads the text, and both trees have to be the same. Then it writes every
// pair of parent and child that the types do not accept, and the Kit has to refuse it.
//
//   PARSE5=/path/to/parse5 node bench/html/check.mjs [pages] [seed]
import { execFile, execFileSync } from "node:child_process"
import { createHash } from "node:crypto"
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs"
import { availableParallelism, tmpdir } from "node:os"
import { join, resolve } from "node:path"
import { pathToFileURL } from "node:url"

const root = resolve(import.meta.dirname, "../..")
const kit = process.env.AIVK ?? join(root, "bin/aivk")
const { parse } = await import(process.env.PARSE5 ? pathToFileURL(resolve(process.env.PARSE5, "dist/index.js")) : "parse5")
const [count, seed] = [Number(process.argv[2] ?? 1000), Number(process.argv[3] ?? 1)]
const work = mkdtempSync(join(tmpdir(), "aiv-html-"))
process.on("exit", () => rmSync(work, { recursive: true }))

// ---- The types, as the module declares them.
function term(text) {
  let at = 0
  const read = () => {
    const name = /^[A-Za-z]+/.exec(text.slice(at))[0]
    at += name.length
    const args = []
    if (text[at] === "(") {
      do { at++; args.push(read()) } while (text[at] === ",")
      at++
    }
    return { name, args }
  }
  return read()
}
const free = (t) => /^[a-z]/.test(t.name)
const fill = (t, known) => free(t) ? known[t.name] ?? t : { name: t.name, args: t.args.map((x) => fill(x, known)) }
const same = (wanted, given, known) => free(given)
  ? (known[given.name] ??= wanted, show(known[given.name]) === show(wanted))
  : given.name === wanted.name && given.args.every((x, i) => same(wanted.args[i], x, known))
const show = (t) => t.args.length ? `${t.name}(${t.args.map(show)})` : t.name

const elements = {}
const module = readFileSync(join(root, "packages/core/html.gleam"), "utf8")
for (const [, name, inputs, gives] of module.matchAll(/^pub fn (\w+)\(([^)]*(?:\([^{]*\))?[^)]*)\) -> Node\((.*)\) \{$/gm)) {
  // A form needs the acts of a program. tools/cli/tests/acts.rs has it.
  if (["class", "id", "lang", "size", "lazy", "colspan", "rowspan", "form", "button", "sign_in", "sign_out"].includes(name) || /InForm|InControl/.test(gives)) continue
  const children = /List\(Node\((.*)\)\),?\s*$/.exec(inputs)
  elements[name] = { label: inputs.startsWith("\n  label: String"), gives: term(gives.replaceAll(", ", ",")), takes: children && term(children[1].replaceAll(", ", ",")) }
}
/// The settings that only one element takes.
const settings = { img: ["size", "lazy"], td: ["colspan", "rowspan"], th: ["colspan", "rowspan"] }
const summary = elements.summary.takes = fill(elements.summary.takes, { form: term("NoForm") })
const body = term("Inside(FlowContent,NoCaption,Around(WithLinks,NoForm))")
/// What may stand at a place, with the place of its own children.
const allowed = (place) => Object.entries(elements).flatMap(([name, { gives, takes }]) => {
  const known = {}
  return same(place, gives, known) ? [[name, takes && fill(takes, known)]] : []
})

// ---- One page, as Aiv writes it and as a tree.
let state = seed
const random = (n) => (state = (state * 48271) % 2147483647, state % n)
const pick = (list) => list[random(list.length)]
let words = ["", " ", "\n", "\n\n x", "a & b", "&amp;", "&lt", "<b>", "</p>", "</body></html>", "<!--", "-->", "<script>alert(1)</script>", "\"'`", "\r", "a\r\nb", "\0", "x\0y", "\t", "\u00a0", "\u0085", "\ufeff", "\u{1f600}", "é", "]]>", "=", "/>", "plain"]
const literal = (text) => `"${text.replace(/["\\]/g, "\\$&").replace(/[\0-\x1f\x7f-\xa0\ufeff]/g, (c) => `\\u{${c.charCodeAt(0).toString(16)}}`)}"`
const read = (text) => text.replaceAll("\0", "\ufffd")
// The Kit refuses a blank text in the source where a person hears it, so these come from a value.
const named = (text) => `word${words.indexOf(text)}`
const table = () => words.map((text) => `${named(text)} = ${literal(text)}\n`).join("")
const heard = (text) => /^[ \t\n\f\r]*$/.test(text) ? undefined : read(text)

function attributes(element) {
  const [source, tree] = [[], {}]
  while (random(4) === 0) {
    const [name, value] = [pick(["class", "id", "lang", ...settings[element] ?? []]), pick(words)]
    const [one, two] = [random(4), random(4)]
    if (name === "lazy") source.push("html.lazy"), tree.loading = "lazy"
    if (name === "size") source.push(`html.size(${one}, ${two})`), [tree.width, tree.height] = one && two ? [`${one}`, `${two}`] : []
    if (name.endsWith("span")) source.push(`html.${name}(${one})`), tree[name] = one > 1 ? `${one}` : undefined
    if (!["class", "id", "lang"].includes(name)) continue
    source.push(`html.${name}(${literal(value)})`)
    if (name !== "class") tree[name] = read(value)
    else tree.class = [tree.class, read(value)].filter(Boolean).join(" ")
  }
  return [source, Object.fromEntries(Object.entries(tree).filter(([, value]) => value))]
}
function link() {
  const id = pick(words)
  const quoted = encodeURIComponent(id).replace(/[!'()*]/g, (c) => "%" + c.charCodeAt(0).toString(16).toUpperCase())
  return random(2) ? [`html.at("https://example.org/a", ${literal(id)})`, "https://example.org/a#" + quoted] : [`html.fragment(${literal(id)})`, "#" + quoted]
}
function part(name, takes, deeper) {
  if (name === "text") { const text = pick(words); return [`html.text(${literal(text)})`, read(text)] }
  if (!takes) return [`html.${name}`, { name, attrs: {}, children: [] }]
  const [own, attrs] = attributes(name)
  const [parts, children] = name === "img" ? [[], []] : deeper(takes)
  // An attribute may stand anywhere in the list.
  const list = [...parts]
  let place = 0
  for (const one of own) list.splice(place += random(list.length - place + 1), 0, one), place++
  const all = `[${list.join(", ")}]`
  if (elements[name].label) {
    const label = pick(words)
    return [`html.${name}(${named(label)}, ${all})`, { name, attrs: { "aria-label": heard(label), ...attrs }, children }]
  }
  if (name === "details") {
    const [source, tree] = part("summary", summary, deeper)
    return [`html.details(${source}, ${all})`, { name, attrs, children: [tree, ...children] }]
  }
  if (name === "time") return [`html.time(Day(year: 2027, month: 1, day: 4), ${all})`, { name, attrs: { datetime: "2027-01-04", ...attrs }, children }]
  if (name !== "a" && name !== "img") return [`html.${name}(${all})`, { name, attrs, children }]
  const [to, address] = link()
  if (name === "a") return [`html.a(${to}, ${all})`, { name, attrs: { href: address, ...attrs }, children }]
  const alt = pick(words)
  const [says, value] = random(3) ? [`Alt(${named(alt)})`, heard(alt)] : ["Decoration", ""]
  return [`html.img(${to}, ${says}, ${all})`, { name, attrs: { src: address, alt: value, ...attrs }, children }]
}
function some(place, depth) {
  const all = Array.from({ length: depth ? random(4) : 0 }, () => {
    const [name, takes] = pick(allowed(place))
    return part(name, takes, (takes) => some(takes, depth - 1))
  })
  return [all.map(([source]) => source), all.map(([, tree]) => tree)]
}
function page([parts, children], [before, first] = [[], []], [after, rest] = [[], []]) {
  const [lang, title, about] = [pick(words), pick(words), pick(words)]
  const [[own, attrs], [inner, main]] = [attributes(), attributes()]
  const element = (name, attrs, children = []) => ({ name, attrs, children })
  const graph = (name, text) => heard(text) === undefined ? [] : [element("meta", { property: `og:${name}`, content: read(text) })]
  return [
    `Html(lang: ${literal(lang)}, title: ${literal(title)}, head: [html.stylesheet("/a.css"), html.description(${literal(about)}), html.icon("https://example.org/a.svg"), html.preview("https://example.org/a.png", Alt(${named(title)}))], before: [${[...own, ...before].join(", ")}], main: [${[...inner, ...parts].join(", ")}], after: [${after.join(", ")}])`,
    element("html", { lang: read(lang) }, [
      element("head", {}, [
        element("meta", { charset: "utf-8" }),
        element("meta", { name: "viewport", content: "width=device-width, initial-scale=1" }),
        element("title", {}, [read(title)]),
        element("link", { rel: "stylesheet", href: sheet }),
        element("meta", { name: "description", content: read(about) }),
        element("link", { rel: "icon", href: "https://example.org/a.svg" }),
        element("meta", { name: "twitter:card", content: "summary_large_image" }),
        ...graph("title", title), ...graph("description", about), ...graph("image", "https://example.org/a.png"), ...graph("image:alt", title),
      ]),
      element("body", attrs, [...first, element("main", main, children), ...rest]),
    ]),
  ]
}

// A th says what it names, by the part of the table that it stands in.
function scoped(tree, scope) {
  if (typeof tree === "string") return tree
  const inner = { thead: "col", tbody: "row", tfoot: "row" }[tree.name] ?? scope
  const attrs = tree.name === "th" ? { scope, ...tree.attrs } : tree.attrs
  return { name: tree.name, attrs, children: tree.children.map((child) => scoped(child, inner)) }
}

// ---- Two trees in one form. A parser joins strings that touch, and an empty one leaves nothing.
function form(tree) {
  const children = []
  for (const child of tree.children) {
    if (typeof child !== "string") children.push(form(child))
    else if (typeof children.at(-1) === "string") children.push(children.pop() + child)
    else if (child) children.push(child)
  }
  return [tree.name, Object.entries(tree.attrs).filter(([, value]) => value !== undefined).sort(([a], [b]) => a < b ? -1 : 1), children]
}
const parsed = (node) => node.nodeName === "#text" ? node.value : {
  name: node.nodeName,
  attrs: Object.fromEntries((node.attrs ?? []).map(({ name, value }) => [name, value])),
  children: node.childNodes.map(parsed),
}
const reads = (html) => {
  const [type, own, ...more] = parse(html).childNodes
  if (type.nodeName !== "#documentType" || more.length) throw new Error("No single document")
  return JSON.stringify(form(parsed(own)))
}

// ---- The Kit. A page can only have a class that a stylesheet has.
const classes = [...new Set([...words, "plain"].flatMap((word) => word.split(/[\t\n\f\r ]+/)).filter(Boolean))]
  .map((name) => `.${[...name].map((c) => `\\${c.codePointAt(0).toString(16)} `).join("")}{}\n`).join("")
// A page loads only its own stylesheets, and the address of a file has its digest.
const sheet = `/a.css?v=${createHash("sha256").update(classes).digest("hex").slice(0, 12)}`
function project(name, source) {
  const dir = join(work, name)
  mkdirSync(join(dir, "src"), { recursive: true })
  mkdirSync(join(dir, "static"))
  writeFileSync(join(dir, "static/a.css"), classes)
  writeFileSync(join(dir, "aiv.toml"), 'entry = "main"\n')
  writeFileSync(join(dir, "src/main.aivl"), source)
  execFileSync(kit, ["form", "modules/main", "--project", dir, "exports=main", "imports=aiv/html,aiv/console,aiv/day", "grants=Print"])
  return dir
}
const run = (command, dir) => new Promise((done) =>
  execFile(kit, [command, dir], { encoding: "utf8", maxBuffer: 2 ** 30 }, (error, stdout, stderr) => done({ error, stdout, stderr })))
/// Give each part of a list to `work`, some of them at the same time.
async function split(list, size, work) {
  const parts = Array.from({ length: Math.ceil(list.length / size) }, (_, i) => list.slice(i * size, (i + 1) * size)).entries()
  const worker = async () => { for (const [i, part] of parts) await work(part, i) }
  await Promise.all(Array.from({ length: Math.ceil(availableParallelism() / 2) }, worker))
}
async function rendered(name, pages, more = "") {
  const calls = pages.map((_, i) => `  _ = print(html.render(p${i}) <> "\\u{1e}")\n`)
  const source = pages.map((page, i) => `p${i} = ${page}\n`)
  const { error, stdout, stderr } = await run("run", project(name, `main!Print =\n${calls.join("")}  print("end")\n${source.join("")}${more}`))
  const texts = stdout.split("\x1e\n").slice(0, -1)
  if (error || texts.length !== pages.length) throw new Error(stderr.slice(0, 2000))
  return texts
}
let differ = 0
const compare = (name, pages) => split(pages, 100, async (pages, i) => {
  const texts = await rendered(name + i, pages.map(([source]) => source), table())
  pages.forEach(([source, tree], i) => {
    const [value, browser] = [JSON.stringify(form(scoped(tree))), reads(texts[i])]
    if (value !== browser && differ++ < 5) console.log(`DIFFERENT\n${source}\n${texts[i]}\n${value}\n${browser}\n`)
  })
})

// Every parent that the body can hold, with a page around it.
const reached = new Map()
const queue = [[body, (inner) => inner]]
for (const [place, around] of queue) {
  for (const [name, takes] of allowed(place)) {
    const key = `${name} ${takes && show(takes)}`
    if (!takes || name === "img" || reached.has(key)) continue
    const holds = (own) => (inner) => around(part(name, takes, (asked) => { const [s, t] = inner; return asked === own ? [[s], [t]] : [[], []] }))
    reached.set(key, { name, takes, within: holds(takes) })
    queue.push([takes, holds(takes)])
    if (name !== "details" || reached.has("summary")) continue
    reached.set("summary", { name: "summary", takes: summary, within: holds(summary) })
    queue.push([summary, holds(summary)])
  }
}
const pair = ({ takes, within }, child) => {
  const own = new Map(allowed(takes)).get(child) ?? elements[child].takes
  const [source, tree] = within(part(child, own, () => [[], []]))
  return page([[source], [tree]])
}
const every = [...reached.values()].flatMap((parent) => Object.keys(elements).map((child) => [parent, child]))
const accepted = ([{ takes }, child]) => new Map(allowed(takes)).has(child)
const pairs = every.filter(accepted).map((both) => pair(...both))
const pages = Array.from({ length: count }, () => page(some(body, 7), some(body, 3), some(body, 3)))
await compare("pairs", pairs)
console.log(`${Object.keys(elements).length} parts. ${pairs.length} pairs of parent and child that the types accept, rendered and read back`)
await compare("random", pages)
console.log(`${count} random pages of up to 7 levels, rendered and read back. Seed ${seed}`)

// aivk repair lists every page that the Kit refuses, by its line. It lists only the first
// one if the page has a character that it cannot show.
words = ["plain"]
const wrong = every.filter((both) => !accepted(both)).map((both) => [pair(...both), both[0].name, both[1]])
const passed = []
// A message says which elements do not go together, and not what their types are.
const [says, unclear] = [new Map(), []]
await split(wrong, 40, async (pages, i) => {
  const source = pages.map(([[source]], i) => `p${i} = ${source}\n`)
  const { stdout } = await run("repair", project("wrong" + i, `main!Print = print("")\n${source.join("")}${table()}`))
  const refused = JSON.parse(stdout).diagnostics.filter(({ code }) => code === "T001")
  const rows = new Set(refused.map(({ line }) => line - 2))
  for (const { message } of refused) {
    const kind = ["cannot stand inside", "Put ", " goes in ", "or replace ", "Take "].find((words) => message.includes(words))
    if (!kind || /Node|Inside|Content|Links|\bIn[A-Z]/.test(message)) unclear.push(message)
    says.set(kind, (says.get(kind) ?? 0) + 1)
  }
  passed.push(...pages.filter((_, i) => !rows.has(i)))
})
const written = (tree) => typeof tree === "string" ? tree
  : `<${tree.name}>${tree.children.map(written).join("")}${["br", "hr", "img"].includes(tree.name) ? "" : `</${tree.name}>`}`
const bare = (tree) => typeof tree === "string" ? tree : { name: tree.name, attrs: {}, children: tree.children.map(bare) }
const moved = wrong.filter(([[, tree]]) => JSON.stringify(form(bare(tree))) !== reads("<!doctype html>" + written(tree)))
console.log(`${wrong.length} pairs that the types do not accept, ${wrong.length - passed.length} refused by the Kit. A parser would read another tree from ${moved.length} of them`)
for (const [, parent, child] of passed.slice(0, 5)) console.log(`ACCEPTED ${child} in ${parent}`)
console.log(`${unclear.length} of the refusals name a type or no repair. ${[...says].map(([kind, times]) => `"${kind.trim()}" ${times}`).join(", ")}`)
for (const message of unclear.slice(0, 5)) console.log(`UNCLEAR ${message}`)

// ---- Addresses. The URL parser of the standard says where a browser would go.
const pieces = ["javascript:", "JAVASCRIPT:", "java\tscript:", "data:text/html,", "vbscript:", "https:", "https://", "HTTPS://", "http://", "//", "/", "\\", "/\\", "/.", "..", ":", "@", "?", "#", "evil.example", "example.org", ":80", ":x", "mailto:", "tel:", "alert(1)", " ", "\n", "\t", "\0", "\x01", "\u00a0", "é", "%", "%2f", "&#58;", "&colon;", "\"", "<", "a", "1"]
const made = () => Array.from({ length: 1 + random(5) }, () => pick(pieces)).join("")
const site = "https://site.example/one/two"
const href = (html) => /<a href="([^"]*)"/.exec(html) && JSON.parse(reads(html))[2][1][2][0][2][0][1][0][1]
const wrongly = []
let [taken, dead] = [0, 0]
const texts = [...new Set(Array.from({ length: 10 * count }, made))]
const link_to = (to) => `Html(lang: "en", title: "", head: [], before: [], main: [${to}], after: [])`
await split(texts, 1000, async (texts, i) => {
  const pages = await rendered("url" + i, texts.map((text) => link_to(`link(${literal(text)})`)), "link text = case html.url(text)\n  Ok(to) -> html.a(to, [])\n  Error(_) -> html.br\n")
  pages.forEach((html, i) => {
    const to = href(html)
    if (to === null) return
    taken++
    if (!URL.canParse(to, site)) return dead++
    const { protocol, host } = new URL(to, site)
    if (to !== texts[i] || !["https:", "http:", "mailto:", "tel:"].includes(protocol) || /^[/#]/.test(to) && host !== "site.example") wrongly.push(texts[i])
  })
})
console.log(`${texts.length} random strings given to html.url, ${taken} taken, ${dead} of them no address for a browser`)
for (const text of wrongly.slice(0, 5)) console.log(`WRONG ${JSON.stringify(text)}`)
if (differ || passed.length || unclear.length || wrongly.length) { console.log(`${differ} pages differ`); process.exit(1) }
