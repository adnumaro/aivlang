// The rows of time.aivl with the server renderer of Vue. PACKAGES is a folder in which both
// packages can be found: PACKAGES=/path/to/node_modules NODE_ENV=production node vue.mjs
import { createRequire } from "node:module"
import { resolve } from "node:path"
const need = createRequire(resolve(process.env.PACKAGES, "from.js"))
const { h } = need("vue")
const { renderToString } = need("@vue/server-renderer")
const row = (n) => h("tr", { class: "row" }, [h("td", String(n)), h("td", [h("a", { href: "/people/" + n }, `Name <${n}> & Co`)]), h("td", `person${n}@example.org`), h("td", "12.50")])
const table = (count) => h("table", [h("thead", [h("tr", ["Id", "Name", "Mail", "Total"].map((name) => h("th", name)))]), h("tbody", Array.from({ length: count }, (_, i) => row(count - i)))])
for (const count of [5000, 20000]) {
  const times = []
  let size
  for (let i = 0; i < 5; i++) {
    const tree = table(count)
    const start = performance.now()
    size = (await renderToString(tree)).length
    times.push(performance.now() - start)
  }
  console.log(`vue ${count} rows - ${size} characters - median ${times.sort((a, b) => a - b)[2].toFixed(1)} ms`)
}
