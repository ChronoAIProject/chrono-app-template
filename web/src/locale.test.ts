import test from 'node:test'
import assert from 'node:assert/strict'
import { docPath, languageLocation, isPortalPath, localized, navigateTo, pageHref, portalPages, resolveRoute, watchNavigation } from './locale.ts'
import { compileGuide } from './guideMarkdown.ts'

test('the first visit uses English and a returning visit uses the saved language', () => {
  assert.equal(resolveRoute(new URL('https://app.test/'), null).locale, 'en')
  assert.equal(resolveRoute(new URL('https://app.test/'), 'zh').locale, 'zh')
  assert.equal(resolveRoute(new URL('https://app.test/'), 'other').locale, 'en')
})

test('shareable page links use the explicit language and survive switching back and refreshing', () => {
  for (const page of portalPages) {
    const url = new URL(pageHref('zh', page), 'https://app.test')
    assert.equal(url.hash, '')
    const route = resolveRoute(url, 'en')
    assert.equal(route.locale, 'zh')
    assert.equal(route.page, page)
    assert.equal(languageLocation(url, 'zh'), url.pathname)
    const translated = new URL(languageLocation(url, 'en'), url)
    assert.equal(translated.pathname, pageHref('en', page))
    assert.equal(resolveRoute(translated, 'zh').page, page)
    assert.equal(languageLocation(translated, 'zh'), url.pathname)
    assert.equal(isPortalPath(url.pathname), true)
  }
  assert.equal(pageHref('zh', 'overview'), '/zh/')
  assert.equal(pageHref('zh', 'identity'), '/zh/developers/identity')
  assert.equal(pageHref('en', 'studio'), '/en/studio')
  for (const path of ['/api/auth/nyxid/login', '/assets/index.js', '/en/other']) assert.equal(isPortalPath(path), false)
})

test('published bookmarks and a legacy OAuth return resolve to the canonical path', () => {
  for (const [before, after] of [
    ['/?auth=cancelled&source=a%2Fb#account', '/zh/account?auth=cancelled&source=a%2Fb'],
    ['/zh/admin?from=bookmark#permission-guide', '/zh/permission-guide?from=bookmark'],
    ['/zh#settings', '/zh/studio#settings'],
    ['/zh/#studio', '/zh/studio'],
    ['/zh/#identity', '/zh/developers/identity'],
    ['/zh/#developers/architecture', '/zh/developers/architecture'],
    ['/zh/?source=chat#discussions/thread/123', '/zh/discussions/thread/123?source=chat'],
    ['/zh/#discussions/organization/team%3A1', '/zh/discussions/organization/team%3A1'],
    ['/zh/account/?source=link#browser-heading', '/zh/account?source=link#browser-heading'],
    ['/developers/deployment', '/zh/developers/deployment'],
  ]) {
    const url = new URL(before, 'https://app.test')
    assert.equal(languageLocation(url, 'zh'), after)
    assert.equal(resolveRoute(url, 'zh').page, resolveRoute(new URL(after, url), null).page)
  }
})

test('changing language keeps the Studio inspector anchor and URL parameters', () => {
  const bookmark = new URL('https://app.test/zh/?source=preview#settings')
  const studio = new URL(languageLocation(bookmark, 'zh'), bookmark)
  assert.equal(studio.pathname, '/zh/studio')
  assert.equal(languageLocation(studio, 'en'), '/en/studio?source=preview#settings')
})

test('guide compilation preserves app actions and links to the correct repository anchors', () => {
  const source = 'https://github.com/example/custom-template'
  const html = compileGuide([
    '[Identity](./identity.zh.md)',
    '[Architecture](../docs/architecture.md)',
    '[Deployment](deployment.md)',
    '[Section of Identity](identity.zh.md#browser-setup)',
    '[OAuth](../api/oauth.zh.md#client)',
    '[Local section](#verify)',
    '[Studio](/zh/studio)',
    '[OpenAPI](/api/openapi.json)',
    '[External](https://example.com/docs#task)',
    '[English](quickstart.md)',
  ].join('\n\n'), 'quickstart.zh.md', source)
  for (const href of ['identity', 'architecture', 'deployment',
    source + '/blob/HEAD/docs/identity.zh.md#browser-setup', source + '/blob/HEAD/api/oauth.zh.md#client',
    source + '/blob/HEAD/docs/quickstart.zh.md#verify', '/zh/studio', '/api/openapi.json', 'https://example.com/docs#task',
    '/en/developers/quickstart']) {
    assert.ok(html.includes('href="' + href + '"'), href)
  }
})

test('a third registered language uses the same navigation, catalog and documentation rules', () => {
  const languages = { defaultLocale: 'en', locales: [{ code: 'en', label: 'English' }, { code: 'pt-BR', label: 'Português' }] }
  const url = new URL('https://app.test/pt-BR/developers/identity')
  assert.equal(resolveRoute(url, null, languages).locale, 'pt-BR')
  assert.equal(resolveRoute(new URL('https://app.test/'), 'pt-BR', languages).locale, 'pt-BR')
  assert.equal(resolveRoute(new URL('https://app.test/en/developers/identity'), 'pt-BR', languages).locale, 'en')
  assert.equal(localized({ en: 'guide', 'pt-BR': 'guia' }, 'pt-BR'), 'guia')
  assert.equal(localized({ en: 'guide' }, 'pt-BR'), 'guide')
  assert.equal(docPath('api/README.md', 'pt-BR'), 'api/README.pt-BR.md')
  assert.equal(docPath('api/README.md', 'en'), 'api/README.md')
})

test('Back and Forward return to the same draft on cancel without adding history entries', t => {
  const location = new URL('https://app.test/zh/account')
  let dirty = false
  let accept = false
  let prompts = 0
  let changes = 0
  let cursor = 0
  const entries = [{ href: location.href, state: null }]
  const browser = Object.assign(new EventTarget(), { confirm: () => { prompts++; return accept } })
  const history = {
    get state() { return entries[cursor].state },
    replaceState(state) { entries[cursor].state = state },
    pushState(state, _, href) {
      location.href = new URL(href, location).href
      entries.splice(++cursor, entries.length, { href: location.href, state })
    },
    go(delta) {
      cursor += delta
      location.href = entries[cursor].href
      browser.dispatchEvent(new Event('popstate'))
    },
  }
  const document = { querySelector: () => dirty ? { dataset: { draft: 'Discard?' } } : null }
  const globals = { location, history, window: browser, document }
  const originals = new Map(Object.keys(globals).map(name => [name, Object.getOwnPropertyDescriptor(globalThis, name)]))
  for (const [name, value] of Object.entries(globals)) Object.defineProperty(globalThis, name, { configurable: true, value })
  const stop = watchNavigation(() => { changes++ })
  t.after(() => {
    stop()
    for (const [name, old] of originals) {
      if (old) Object.defineProperty(globalThis, name, old)
      else Reflect.deleteProperty(globalThis, name)
    }
  })
  navigateTo('/zh/discussions/personal')
  dirty = true
  navigateTo('/en/discussions/personal')
  history.go(-1)
  assert.equal(prompts, 0)
  assert.equal(changes, 3)
  history.go(-1)
  assert.equal(location.pathname, '/zh/discussions/personal')
  assert.equal(changes, 3)
  assert.equal(prompts, 1)
  navigateTo('/zh/account')
  assert.equal(cursor, 1)
  assert.equal(prompts, 2)
  accept = true
  history.go(-1)
  assert.equal(location.pathname, '/zh/account')
  assert.equal(changes, 4)
  accept = false
  history.go(2)
  assert.equal(location.pathname, '/zh/account')
  assert.equal(changes, 4)
  assert.equal(entries.length, 3)
  assert.equal(prompts, 4)
})
