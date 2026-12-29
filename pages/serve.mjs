// Local layout review only. Resolve requests against the verified names in memory.
import { createServer } from 'node:http'
import { readFileSync } from 'node:fs'
import { extname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

process.argv.push('--check')
await import('./build.mjs')
const base = fileURLToPath(new URL(process.argv.includes('--preview') ? 'build/preview/aivlang/' : 'build/aivlang/', import.meta.url))
const sums = readFileSync(join(base, 'SHA256SUMS'), 'utf8').trimEnd().split('\n')
const files = new Map([...sums.map(line => line.slice(66)), 'SHA256SUMS'].map(name =>
  ['/aivlang/' + name, readFileSync(join(base, name))]))
const types = { '.html': 'text/html', '.css': 'text/css', '.js': 'text/javascript', '.csv': 'text/csv', '.svg': 'image/svg+xml' }
const server = createServer((req, res) => {
  const path = req.url.split('?')[0]
  const file = path === '/aivlang/' ? path + 'index.html' : path
  if (!files.has(file)) {
    res.writeHead(404).end()
    return
  }
  res.setHeader('content-type', (types[extname(file)] || 'text/plain') + '; charset=utf-8')
  res.setHeader('cache-control', 'no-store')
  res.end(files.get(file))
})
server.listen(0, '127.0.0.1', () => console.log('http://127.0.0.1:' + server.address().port + '/aivlang/'))
