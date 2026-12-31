import assert from 'node:assert/strict'
import { once } from 'node:events'
import { createServer, get } from 'node:http'
import test from 'node:test'
import { readFile } from 'node:fs/promises'
import { apiProxy, templateUrl } from './vite.config.ts'
import { compileGuide } from './src/guideMarkdown.ts'

test('template links use the native starter in both languages and allow a separate fork', async () => {
  const starter = 'https://github.com/ChronoAIProject/chrono-app-template/generate'
  assert.equal(templateUrl(), starter)
  const override = templateUrl('example-org/another_template.v2')
  assert.equal(override, 'https://github.com/example-org/another_template.v2/generate')
  for (const input of ['', '.', 'owner/..', '/repo', 'owner/-/repo', 'repo', 'a-/b', 'https://example.org/a', 'a/b#c', 'a/b?x']) {
    assert.throws(() => templateUrl(input), /TEMPLATE_REPOSITORY/)
  }
  const source = 'https://github.com/example/current-app'
  for (const suffix of ['.md', '.zh.md']) {
    for (const path of ['README', 'docs/quickstart']) {
      const text = await readFile(new URL('../' + path + suffix, import.meta.url), 'utf8')
      assert.deepEqual(text.match(/https:\/\/github.com\/[^)\s]+\/generate/g), [starter])
      if (path === 'README') continue
      const html = compileGuide(text, 'quickstart' + suffix, source, override)
      assert.ok(html.includes('href="' + override + '"'))
      assert.ok(!html.includes(starter))
      assert.ok(html.includes('href="' + source + '/blob/HEAD/mobile/README' + suffix + '"'))
    }
  }
})

test('rotate per connection, skip a stopped replica, then use it after recovery', async t => {
  const servers = [0, 1, 2].map(i => createServer((_, res) => res.end(String(i))))
  t.after(() => servers.forEach(server => server.close()))
  const ports = await Promise.all(servers.map(async server => {
    server.listen(0, '127.0.0.1')
    await once(server, 'listening')
    return server.address().port
  }))
  const { ws, target, agent } = apiProxy(ports)
  assert.equal(ws, true)
  const read = () => new Promise((resolve, reject) => {
    get(target, { agent }, res => {
      let body = ''
      res.on('data', chunk => body += chunk)
      res.on('end', () => resolve(body))
    }).on('error', reject)
  })
  assert.deepEqual(await Promise.all([read(), read(), read()]), ['0', '1', '2'])
  servers[0].close()
  await once(servers[0], 'close')
  assert.equal(await read(), '1')
  servers[0].listen(ports[0], '127.0.0.1')
  await once(servers[0], 'listening')
  assert.deepEqual(await Promise.all([read(), read(), read()]), ['1', '2', '0'])
  await Promise.all(servers.map(server => new Promise(resolve => server.close(resolve))))
  await assert.rejects(read(), { code: 'ECONNREFUSED' })
})

test('component preview renders each palette and can be excluded from the portal', async () => {
  const { createServer: vite } = await import('vite')
  const { createElement } = await import('react')
  const { renderToStaticMarkup } = await import('react-dom/server')
  const { themes } = await import('./src/config.ts')
  for (const enabled of [true, false]) {
    const server = await vite({
      define: { 'import.meta.env.VITE_COMPONENT_PREVIEW': JSON.stringify(String(enabled)) },
      server: { middlewareMode: true, watch: null, hmr: false },
      optimizeDeps: { noDiscovery: true, include: [] },
    })
    try {
      const css = await server.transformRequest('/src/ui/controls.css?direct')
      assert.ok(css?.code.includes('.ui\\:inline-flex'))
      assert.ok(!css.code.includes('::file-selector-button'), 'avoid a global Preflight reset')
      const { DeveloperCenter } = await server.ssrLoadModule('/src/DeveloperCenter.tsx')
      for (const locale of ['en', 'zh']) for (const theme of themes) {
        const html = renderToStaticMarkup(createElement(DeveloperCenter, { locale, theme }))
        assert.equal(html.includes('id="component-heading"'), enabled)
        if (!enabled) continue
        assert.ok(html.includes('data-theme="' + theme + '"'))
        assert.equal(html.match(/name="preview-theme"/g)?.length, themes.length)
        assert.ok(html.includes(locale === 'zh' ? '应用名称' : 'Application name'))
        assert.ok(html.includes('type="submit"'))
        assert.ok(html.includes('disabled=""'))
      }
    } finally {
      await server.close()
    }
  }
})

test('nested workspace pages link to localized parents and guests have no admin entry', async () => {
  const { createServer: vite } = await import('vite')
  const { createElement } = await import('react')
  const { renderToStaticMarkup } = await import('react-dom/server')
  const server = await vite({
    server: { middlewareMode: true, watch: null, hmr: false },
    optimizeDeps: { noDiscovery: true, include: [] },
  })
  try {
    const { WorkspaceNavigation } = await server.ssrLoadModule('/src/WorkspaceNavigation.tsx')
    const { PermissionsPage } = await server.ssrLoadModule('/src/PermissionsPage.tsx')
    for (const locale of ['zh', 'en']) {
      for (const [page, parent] of [['identity', 'developers'], ['permission-guide', 'account']]) {
        const html = renderToStaticMarkup(createElement(WorkspaceNavigation, { locale, page, title: 'Guide', tools: null }))
        assert.ok(html.includes('href="/' + locale + '/' + parent + '" aria-current="location"'))
        assert.ok(html.includes('aria-current="page" title="Guide"'))
        assert.ok(html.includes('aria-haspopup="dialog"'))
        assert.ok(!html.includes('href="/' + locale + '/admin"'))
      }
      const account = { error: '', leaving: false, session: { enabled: true, user: null } }
      const guest = renderToStaticMarkup(createElement(PermissionsPage, { locale, account }))
      assert.ok(guest.includes('href="/' + locale + '/account"'))
      assert.ok(!guest.includes('permission-editor'))
      assert.ok(guest.includes(locale === 'zh' ? '管理员' : 'administrator'))
    }
  } finally {
    await server.close()
  }
})

test('the configured home leads to Studio and the quickstart in the selected language', async () => {
  const { createServer: vite } = await import('vite')
  const { createElement } = await import('react')
  const { renderToStaticMarkup } = await import('react-dom/server')
  const { isAppConfig } = await import('./src/config.ts')
  const { resolveRoute } = await import('./src/locale.ts')
  const config = JSON.parse(await readFile(new URL('../app.config.json', import.meta.url), 'utf8'))
  assert.ok(isAppConfig(config))
  const server = await vite({
    server: { middlewareMode: true, watch: null, hmr: false },
    optimizeDeps: { noDiscovery: true, include: [] },
  })
  try {
    const { DeveloperCenter } = await server.ssrLoadModule('/src/DeveloperCenter.tsx')
    const { AppPage } = await server.ssrLoadModule('/src/AppPage.tsx')
    const { WorkspaceNavigation } = await server.ssrLoadModule('/src/WorkspaceNavigation.tsx')
    for (const locale of ['zh', 'en']) {
      const route = resolveRoute(new URL('https://app.test/'), locale)
      assert.deepEqual(route, { locale, page: 'overview', suffix: '/' })
      const home = renderToStaticMarkup(createElement(AppPage, { config, locale }))
      assert.ok(home.trim())
      // Projects replace the home content. Keep navigation independent of its text and links.
      const navigation = renderToStaticMarkup(createElement(WorkspaceNavigation, {
        locale, page: route.page, name: config.name, modules: config.modules, title: '', tools: null,
      }))
      assert.ok(navigation.includes(renderToStaticMarkup(createElement('bdi', null, config.name))))
      assert.ok(navigation.includes('href="/' + locale + '/studio"'))
      assert.ok(navigation.includes('href="/' + locale + '/developers"'))
      const links = renderToStaticMarkup(createElement(DeveloperCenter, { locale, theme: config.theme }))
      assert.ok(links.includes('href="/' + locale + '/developers/quickstart"'))
      assert.ok(links.includes(locale === 'zh' ? '从模板开始' : 'Start the quickstart'))
      assert.ok(links.includes('href="/api/openapi.json"'))
    }
  } finally {
    await server.close()
  }
})

test('module links, unread state, disabled routes, guests and denied feeds are localized', async t => {
  const { createServer: vite } = await import('vite')
  const { createElement } = await import('react')
  const { renderToStaticMarkup } = await import('react-dom/server')
  const server = await vite({ server: { middlewareMode: true, watch: null, hmr: false },
    optimizeDeps: { noDiscovery: true, include: [] } })
  t.after(() => server.close())
  const { WorkspaceNavigation } = await server.ssrLoadModule('/src/WorkspaceNavigation.tsx')
  const { WorkspacePage } = await server.ssrLoadModule('/src/modules/WorkspacePages.tsx')
  const { DataTable } = await server.ssrLoadModule('/src/modules/DataTable.tsx')
  for (const locale of ['en', 'zh']) {
    const page = 'notifications'
    const modules = { notifications: true, analytics: true }
    const account = { session: { user: { subject: 'member' } } }
    const config = { modules }
    const props = { locale, page, account, config, inbox: { rows: [], count: 0, error: 'forbidden' } }
    const render = (changes = {}) => renderToStaticMarkup(createElement(WorkspacePage, { ...props, ...changes }))
    const nav = renderToStaticMarkup(createElement(WorkspaceNavigation, { page, locale, tools: null, modules, unread: 2 }))
    assert.match(nav, /class="nav-count"[^>]*>2</)
    assert.ok(nav.includes('/' + locale + '/notifications'))
    assert.ok(!nav.includes('/' + locale + '/connections'))
    assert.ok(render({ config: {} }).includes(locale === 'en' ? 'disabled' : '未开启'))
    assert.ok(render({ account: { session: { user: null } } }).includes('/' + locale + '/account'))
    const denied = render()
    assert.ok(denied.includes('role="alert"') && denied.includes(locale === 'en' ? 'Retry' : '重试'))
    const metrics = render({ page: 'analytics', metrics: { accepted: false, stage: 'qa' } })
    assert.ok(metrics.includes('PostHog') && metrics.includes(locale === 'en' ? 'Allow for' : '本次会话同意'))
    assert.match(metrics, /网页性能|page performance/)
    const table = renderToStaticMarkup(createElement(DataTable, { locale, rows: [3, 10, 5], size: 2, rowKey: String,
      searchText: String, columns: [{ label: 'Time', render: String, value: Number }], initialSort: 0, caption: 'List' }))
    assert.match(table, /aria-sort="descending"/)
    assert.match(table, /<td>10<\/td>.*<td>5<\/td>/)
    assert.match(table, /role="region" aria-label="List" tabindex="0"/i)
  }
})

test('Studio previews flags without publishing routes, and blocks invalid exports in both languages', async t => {
  const { createServer: vite } = await import('vite')
  const { createElement } = await import('react')
  const { renderToStaticMarkup } = await import('react-dom/server')
  const server = await vite({ server: { middlewareMode: true, watch: null, hmr: false },
    optimizeDeps: { noDiscovery: true, include: [] } })
  t.after(() => server.close())
  const { Studio } = await server.ssrLoadModule('/src/Studio.tsx')
  const { WorkspaceNavigation } = await server.ssrLoadModule('/src/WorkspaceNavigation.tsx')
  const { WorkspacePage } = await server.ssrLoadModule('/src/modules/WorkspacePages.tsx')
  const { messages } = await server.ssrLoadModule('/src/messages.ts')
  const base = { name: 'Example', permissionNamespace: 'example', theme: 'light', layout: 'focus' }
  const modules = { tasks: true, approvals: true, costs: true }
  for (const locale of ['en', 'zh']) {
    const copy = messages(locale, 'studio')
    const page = 'tasks'
    const studio = (changes: object) => renderToStaticMarkup(createElement(Studio, {
      locale, draft: { ...base, ...changes }, device: 'mobile', notice: '', undo() {}, reset() {}, download() {},
    }))
    const draft = studio({ modules, name: 'Public draft', agentService: { id: 'secret-service' } })
    assert.ok(draft.includes(copy.reviewFlow) && draft.includes(copy.showUsage) && draft.includes('Public draft'))
    assert.ok(!draft.includes('secret-service'))
    const invalid = studio({ modules: { costs: true } })
    assert.ok(invalid.includes(copy.requiresTasks) && invalid.includes('role="alert"'))
    assert.ok(!invalid.includes('<pre'))
    assert.match(invalid, /<button[^>]*disabled[^>]*>[^]*?<\/button>/)
    const nav = (flags: object) => renderToStaticMarkup(createElement(WorkspaceNavigation,
      { page, locale, tools: null, modules: flags }))
    assert.ok(!nav({}).includes('/' + locale + '/tasks'))
    assert.ok(nav(modules).includes('/' + locale + '/tasks'))
    const render = (flags: object, user: object | null) => renderToStaticMarkup(createElement(WorkspacePage,
      { locale, page, config: { ...base, modules: flags }, account: { session: { user } } }))
    assert.ok(render({}, { subject: 'member' }).includes(messages(locale, 'modules').disabledModule))
    assert.ok(render(modules, null).includes('/' + locale + '/account'))
    assert.ok(render(modules, { subject: 'member' }).includes(messages(locale, 'tasks').checking))
  }
})
