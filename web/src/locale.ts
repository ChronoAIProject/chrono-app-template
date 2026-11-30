import registry from '../../locales.json' with { type: 'json' }

export type Locale = string
export type Page = 'overview' | 'studio' | 'identity' | 'account' | 'discussions'
export const { defaultLocale, locales } = registry

export function resolveRoute(url: URL, saved: string | null, languages = registry): { locale: Locale; page: Page } {
  const code = url.pathname.replace(/^\/|\/$/g, '')
  const explicit = languages.locales.find(item => item.code === code)
  const remembered = languages.locales.find(item => item.code === saved)
  const locale = explicit?.code ?? remembered?.code ?? languages.defaultLocale
  let page: Page = 'overview'
  if (url.hash === '#studio' || url.hash === '#settings') page = 'studio'
  if (url.hash === '#account') page = 'account'
  if (url.hash === '#discussions' || url.hash.startsWith('#discussions/')) page = 'discussions'
  if (url.hash === '#identity') page = 'identity'
  return { locale, page }
}

export function languageLocation(url: URL, locale: Locale): string {
  return '/' + locale + '/' + url.search + url.hash
}

export function localized<T>(catalogs: Record<Locale, T>, locale: Locale): T {
  return catalogs[locale] ?? catalogs[defaultLocale]
}

export function docPath(path: string, locale: Locale): string {
  return locale === defaultLocale ? path : path.replace(/\.md$/, '.' + locale + '.md')
}
