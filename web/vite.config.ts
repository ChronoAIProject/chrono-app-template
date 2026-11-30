import { readFile } from 'node:fs/promises'
import { fileURLToPath } from 'node:url'
import { Marked } from 'marked'
import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'

const root = (path: string) => fileURLToPath(new URL(path, import.meta.url))
const repo = process.env.SOURCE_REPOSITORY || 'ChronoAIProject/chrono-app-template'
const sourceUrl = 'https://github.com/' + repo
const guide = new Marked({
  walkTokens(token) {
    if (token.type === 'link' && !/^[a-z]+:/i.test(token.href)) {
      token.href = new URL(token.href, sourceUrl + '/blob/HEAD/docs/').href
    }
  },
})

export default defineConfig({
  define: { 'import.meta.env.VITE_SOURCE_URL': JSON.stringify(sourceUrl) },
  plugins: [react(), {
    name: 'repository-identity-guide',
    enforce: 'pre',
    async load(id) {
      const [path, query] = id.split('?')
      if (query !== 'guide' || !path.startsWith(root('../docs/identity')) || !path.endsWith('.md')) return
      this.addWatchFile(path)
      const html = await guide.parse(await readFile(path, 'utf8'))
      return 'export default ' + JSON.stringify(html)
    },
  }],
  server: {
    fs: { allow: [root('./'), root('../locales.json'), root('../docs/')] },
    proxy: { '/api': 'http://127.0.0.1:3001' },
  },
})
