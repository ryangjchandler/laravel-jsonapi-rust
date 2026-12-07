// Serves the built site for hosts that run a process, such as Laravel Cloud. It listens on `PORT`
// without a host, so it accepts IPv4 and IPv6.
import { createReadStream } from 'node:fs'
import { stat } from 'node:fs/promises'
import { createServer } from 'node:http'
import { extname, join, normalize } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = fileURLToPath(new URL('./.vitepress/dist/', import.meta.url))

const types = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.ico': 'image/x-icon',
  '.woff2': 'font/woff2',
  '.txt': 'text/plain; charset=utf-8',
  '.xml': 'application/xml; charset=utf-8',
}

async function file(path) {
  try {
    const info = await stat(path)
    return info.isFile() ? path : null
  } catch {
    return null
  }
}

// `/configuration` and `/configuration.html` are the same page, and `/` is `index.html`.
async function resolve(pathname) {
  const path = normalize(join(root, decodeURIComponent(pathname)))
  if (!path.startsWith(root)) return null
  return (await file(path)) ?? (await file(`${path}.html`)) ?? (await file(join(path, 'index.html')))
}

createServer(async (request, response) => {
  const { pathname } = new URL(request.url, 'http://localhost')
  const found = await resolve(pathname).catch(() => null)
  const path = found ?? join(root, '404.html')
  response.writeHead(found ? 200 : 404, {
    'content-type': types[extname(path)] ?? 'application/octet-stream',
    // Built assets have content hashes in their names, so they never change. Pages revalidate, so a
    // deploy never leaves a browser with a page that points at assets the deploy removed.
    'cache-control': pathname.startsWith('/assets/') ? 'public, max-age=31536000, immutable' : 'no-cache',
  })
  if (request.method === 'HEAD') return response.end()
  createReadStream(path).pipe(response)
}).listen(Number(process.env.PORT) || 3000)
