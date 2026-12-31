import { readFile } from 'node:fs/promises'
import { relative } from 'node:path'
import { Agent } from 'node:http'
import { connect } from 'node:net'
import { fileURLToPath } from 'node:url'
import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'
import { compileGuide, defaultTemplate, guideEdition } from './src/guideMarkdown.ts'

const root = (path: string) => fileURLToPath(new URL(path, import.meta.url))
const repo = process.env.SOURCE_REPOSITORY || defaultTemplate

export function templateUrl(repository = defaultTemplate) {
  if (!/^[a-z0-9](?:[a-z0-9]|-(?=[a-z0-9])){0,38}\/(?!\.{1,2}$)[a-z0-9_.-]{1,100}$/i.test(repository)) {
    throw new Error('TEMPLATE_REPOSITORY must be a GitHub owner/repository')
  }
  return 'https://github.com/' + repository + '/generate'
}

const createUrl = templateUrl(process.env.TEMPLATE_REPOSITORY)
const sourceUrl = 'https://github.com/' + repo

// Vite shares the Agent between HTTP and WS. Never retry after handing it a socket.
export function apiProxy(ports: number[]) {
  const agent = new Agent({ keepAlive: false })
  let next = 0
  agent.createConnection = (_, done) => {
    const first = next
    next = (next + 1) % ports.length
    function dial(offset: number) {
      const socket = connect(ports[(first + offset) % ports.length], '127.0.0.1')
      function failed(error: Error) {
        if (offset + 1 === ports.length) done!(error, socket)
        else dial(offset + 1)
      }
      socket.once('error', failed)
      socket.once('connect', () => {
        socket.off('error', failed)
        done!(null, socket)
      })
    }
    dial(0)
    return undefined
  }
  return { target: `http://127.0.0.1:${ports[0]}`, ws: true, agent }
}

const ports = (process.env.APP_DEV_API_PORTS ?? process.env.PORT ?? '3001').split(',').map(Number)

export default defineConfig({
  define: {
    'import.meta.env.VITE_SOURCE_URL': JSON.stringify(sourceUrl),
    'import.meta.env.VITE_TEMPLATE_URL': JSON.stringify(createUrl),
  },
  plugins: [react(), tailwindcss(), {
    name: 'repository-developer-guides',
    enforce: 'pre',
    async load(id) {
      const [path, query] = id.split('?')
      if (query !== 'guide') return
      const file = relative(root('../docs/'), path)
      if (!guideEdition(file)) return
      this.addWatchFile(path)
      const html = compileGuide(await readFile(path, 'utf8'), file, sourceUrl, createUrl)
      return 'export default ' + JSON.stringify(html)
    },
  }],
  server: {
    fs: { allow: [root('./'), root('../locales.json'), root('../docs/')] },
    proxy: { '/api': apiProxy(ports) },
  },
})
