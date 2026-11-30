import test from 'node:test'
import assert from 'node:assert/strict'
import { docPath, languageLocation, localized, resolveRoute } from './locale.ts'

test('the first visit uses English and a returning visit uses the saved language', () => {
  assert.equal(resolveRoute(new URL('https://app.test/'), null).locale, 'en')
  assert.equal(resolveRoute(new URL('https://app.test/'), 'zh').locale, 'zh')
  assert.equal(resolveRoute(new URL('https://app.test/'), 'other').locale, 'en')
})

test('an explicit deep link takes precedence over saved language', () => {
  assert.deepEqual(resolveRoute(new URL('https://app.test/en/#identity'), 'zh'), { locale: 'en', page: 'identity' })
  assert.deepEqual(resolveRoute(new URL('https://app.test/zh#settings'), 'en'), { locale: 'zh', page: 'studio' })
})

test('localizing a legacy OAuth return preserves the status, query parameters and account destination', () => {
  const url = new URL('https://app.test/?auth=cancelled&source=a%2Fb#account')
  const { locale, page } = resolveRoute(url, 'zh')
  assert.equal(page, 'account')
  assert.equal(languageLocation(url, locale), '/zh/?auth=cancelled&source=a%2Fb#account')
  url.search = ''
  assert.equal(languageLocation(url, 'en'), '/en/#account')
})

test('switching language round-trips each portal page', () => {
  for (const hash of ['', '#studio', '#settings', '#account', '#identity']) {
    const original = new URL('https://app.test/en/' + hash)
    const translated = new URL(languageLocation(original, 'zh'), original)
    assert.equal(translated.pathname, '/zh/')
    assert.equal(resolveRoute(original, 'zh').page, resolveRoute(translated, 'en').page)
    assert.equal(languageLocation(translated, 'en'), original.pathname + original.hash)
  }
})

test('a third registered language uses the same navigation, catalog and documentation rules', () => {
  const languages = { defaultLocale: 'en', locales: [{ code: 'en', label: 'English' }, { code: 'pt-BR', label: 'Português' }] }
  const url = new URL('https://app.test/pt-BR/#identity')
  assert.equal(resolveRoute(url, null, languages).locale, 'pt-BR')
  assert.equal(resolveRoute(new URL('https://app.test/'), 'pt-BR', languages).locale, 'pt-BR')
  assert.equal(resolveRoute(new URL('https://app.test/en/#identity'), 'pt-BR', languages).locale, 'en')
  assert.equal(localized({ en: 'guide', 'pt-BR': 'guia' }, 'pt-BR'), 'guia')
  assert.equal(localized({ en: 'guide' }, 'pt-BR'), 'guide')
  assert.equal(docPath('api/README.md', 'pt-BR'), 'api/README.pt-BR.md')
  assert.equal(docPath('api/README.md', 'en'), 'api/README.md')
})
