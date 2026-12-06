import { localeSource, permissionBookmark, restoreBookmark } from './browserPolicy.ts'
import registry from '../../locales.json' with { type: 'json' }

export type Locale = string
export const { defaultLocale, locales } = registry
export const developerTopics = ['quickstart', 'identity', 'architecture', 'deployment'] as const
export type DeveloperTopic = typeof developerTopics[number]
export const portalPages = ['overview', 'discussions', 'developers', 'studio', 'account', 'admin', 'permission-guide', ...developerTopics] as const
export type Page = typeof portalPages[number]

export function isDeveloperTopic(value: string): value is DeveloperTopic {
  return developerTopics.some(topic => topic === value)
}

function pageSegment(page: Page): string {
  if (page === 'overview') return ''
  return isDeveloperTopic(page) ? 'developers/' + page : page
}

export function pageHref(locale: Locale, page: Page): string {
  return '/' + locale + '/' + pageSegment(page)
}

function pageAt(path: string) {
  if (path.startsWith('discussions/')) return 'discussions'
  return portalPages.find(page => pageSegment(page) === path)
}

export function isPortalPath(pathname: string): boolean {
  const [code, ...segments] = pathname.slice(1).split('/')
  return locales.some(locale => locale.code === code) && pageAt(segments.join('/').replace(/\/$/, '')) !== undefined
}

export function resolveRoute(url: URL, saved: string | null, languages = registry) {
  const segments = url.pathname.slice(1).split('/')
  const explicit = languages.locales.find(item => item.code === segments[0])
  if (explicit) segments.shift()
  const remembered = languages.locales.find(item => item.code === saved)
  const source = localeSource(Boolean(explicit), Boolean(remembered))
  const locale = source === 'url' ? explicit!.code : source === 'saved' ? remembered!.code : languages.defaultLocale
  let path = segments.join('/').replace(/\/$/, '')
  let hash = url.hash
  if (!path && hash) {
    // Previously published bookmarks stored the route in the fragment on the locale home.
    const oldPath = hash === '#identity' ? 'developers/identity' : hash === '#settings' ? 'studio' : hash.slice(1)
    const known = Boolean(pageAt(oldPath))
    if (restoreBookmark(true, known, known && new URL('/' + oldPath, url).pathname === '/' + oldPath)) {
      path = oldPath
      hash = hash === '#settings' ? '#settings' : ''
    }
  }
  if (permissionBookmark(path === 'admin', hash === '#permission-guide')) {
    path = 'permission-guide'
    hash = ''
  }
  const page = pageAt(path)
  const suffix = '/' + (page ? path : '') + url.search + hash
  return { locale, page: page ?? 'overview', suffix }
}

export function languageLocation(url: URL, locale: Locale): string {
  return '/' + locale + resolveRoute(url, null).suffix
}

export const navigationEvent = 'chrono-portal-navigate'

export function navigateTo(href: string) {
  if (href === location.pathname + location.search + location.hash) return
  history.pushState(null, '', href)
  window.dispatchEvent(new Event(navigationEvent))
}

export function localized<T>(catalogs: Record<Locale, T>, locale: Locale): T {
  return catalogs[locale] ?? catalogs[defaultLocale]
}

export function docPath(path: string, locale: Locale): string {
  return locale === defaultLocale ? path : path.replace(/\.md$/, '.' + locale + '.md')
}
