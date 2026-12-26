// How the Kit does with a large site. Writes a program with PAGES kinds of pages, one view
// for each and LINKS links and classes in it, and VALUES pages of one kind with a field.
// Prints the time of aivk check and of aivk build, and the processor time of both with
// everything that they start. A busy disk makes a build wait and does not change the last.
//
//   node bench/pages/scale.mjs [pages] [links] [values]
import { execFileSync } from "node:child_process"
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { join, resolve } from "node:path"

const kit = process.env.AIVK ?? resolve(import.meta.dirname, "../../bin/aivk")
const [pages, links, values] = [Number(process.argv[2] ?? 100), Number(process.argv[3] ?? 10), Number(process.argv[4] ?? 100)]
const root = mkdtempSync(join(tmpdir(), "aiv-pages-"))
process.on("exit", () => rmSync(root, { recursive: true }))
const run = (...args) => execFileSync(kit, args, { cwd: root, encoding: "utf8", maxBuffer: 1 << 28 })
const time = (...args) => {
  const command = `{ /usr/bin/time -p "$@" > out.txt; } 2>&1 | awk '/^real/ { r = $2 } /^(user|sys)/ { c += $2 } END { print r, c }'`
  const [real, used] = execFileSync("sh", ["-c", command, "sh", kit, ...args], { cwd: root, encoding: "utf8" }).trim().split(" ")
  console.log(`${args[0]} ${real} s, ${Number(used).toFixed(2)} s of processor time`)
  return readFileSync(join(root, "out.txt"), "utf8")
}
const all = Array.from({ length: pages }, (_, n) => n)
const of = Math.ceil(pages / 20)
const modules = Array.from({ length: Math.ceil(pages / of) }, (_, m) => all.slice(m * of, (m + 1) * of))
mkdirSync(join(root, "src"))
mkdirSync(join(root, "static"))
writeFileSync(join(root, "aiv.toml"), 'entry = "main"\n')
writeFileSync(join(root, "static/site.css"), all.map((n) => `.c${n} { color: red }\n`).join(""))
writeFileSync(join(root, "src/sitemap.aivl"), `Page = ${all.map((n) => `P${n}`).join(" | ")} | Post(slug String) | Listing(sort Sort, page Int)\nSort = Date | Name\n`)
const view = (n) => {
  const link = (i) => `html.p([html.class("c${(n * 7 + i) % pages}"), html.a(${i % 3 ? `P${(n * 13 + i) % pages}` : `Post("post-${(n + i) % values}")`}, [html.text("Page ${i}")])])`
  return `v${n} = [${Array.from({ length: links }, (_, i) => link(i)).join(", ")}]`
}
modules.forEach((own, m) => writeFileSync(join(root, `src/m${m}.aivl`), own.map(view).join("\n") + "\n"))
writeFileSync(join(root, "src/main.aivl"), `view page = case page
${modules.flatMap((own, m) => own.map((n) => `  P${n} -> frame("Page ${n}", m${m}.v${n})`)).join("\n")}
  Post(slug) -> frame(slug, [html.a(P0, [html.text("Start")])])
  Listing(sort, page: number) -> frame(f"$number:d", [html.text(sorted(sort))])
sorted sort = case sort
  Date -> "date"
  Name -> "name"
posts = made(${values - 1})
made n =
  n < 0 -> []
  _ -> [Post(f"post-$n:d"), ..made(n - 1)]
frame title body = Html(lang: "en", title, head: [html.stylesheet("/site.css")], before: [], main: body, after: [])
`)
run("form", "modules/sitemap", "exports=none")
modules.forEach((own, m) => run("form", `modules/m${m}`, `exports=${own.map((n) => `v${n}`)}`, "imports=aiv/html,sitemap"))
run("form", "modules/main", "exports=view,posts", `imports=aiv/html,sitemap,${modules.map((_, m) => `m${m}`)}`, "calls=any")
run("form", "pages/sitemap", "view=main.view", "files=main.posts", ...all.map((n) => `P${n}.path=/section-${n % 10}/p${n}`), "Post.path=/blog/{slug}", "Listing.path=/list", "Listing.state=sort Date, page 1")
console.log(`${pages} kinds of pages, ${pages * links} links and classes, ${values} values of one kind`)
time("check")
console.log(time("build").trim())
