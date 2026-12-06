import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import { createRoot } from 'react-dom/client'
import { ArrowUpRight, BookOpen, CircleAlert, Command, MessagesSquare, PanelsTopLeft, SlidersHorizontal } from 'lucide-react'
import '@fontsource-variable/mona-sans/wght.css'
import '@fontsource-variable/geist/wght.css'
import { AppPage } from './AppPage'
import { LanguageSwitcher } from './LanguageSwitcher'
import { AccountMenu } from './AccountMenu'
import { Studio } from './Studio'
import { Account } from './AccountPage'
import { PermissionGuide } from './PermissionGuide'
import { PermissionsPage } from './PermissionsPage'
import { useBrowserAccount } from './useBrowserAccount'
import { requestSession } from './account'
import type { Device, Portal } from './portalTools'
import { Assistant } from './Assistant'
import { Discussions } from './DiscussionsPage'
import { DeveloperCenter } from './DeveloperCenter'
import { configFile, isAppConfig, storedDraft } from './config'
import type { AppConfig } from './config'
import { isDeveloperTopic, isPortalPath, languageLocation, navigateTo, navigationEvent, pageHref, resolveRoute } from './locale'
import type { Locale, Page } from './locale'
import { resourceLinks, messages } from './messages'
import './styles.css'
import './navigation.css'
import './corporate.css'
import './observatory.css'

const draftKey = 'chrono-app:studio-draft'
const languageKey = 'chrono-app:language'
const pages = [
  { id: 'overview', icon: PanelsTopLeft },
  { id: 'discussions', icon: MessagesSquare },
  { id: 'developers', icon: BookOpen },
  { id: 'studio', icon: SlidersHorizontal },
] as const

function readRoute() {
  let saved: string | null = null
  try { saved = localStorage.getItem(languageKey) } catch { /* Explicit language URLs also work without storage. */ }
  const url = new URL(location.href)
  const route = resolveRoute(url, saved)
  const target = '/' + route.locale + route.suffix
  if (new URL(target, url).href !== url.href) history.replaceState(history.state, '', target)
  document.documentElement.lang = route.locale
  try { localStorage.setItem(languageKey, route.locale) } catch { /* Storage is optional. */ }
  return route
}

type ConfigError = number | 'network' | 'invalid'

function Application() {
  const [{ page, locale }, setRoute] = useState(readRoute)
  const [base, setBase] = useState<AppConfig | null>(null)
  const [draft, setDraft] = useState<AppConfig | null>(null)
  const [error, setError] = useState<ConfigError | null>(null)
  const [attempt, setAttempt] = useState(0)
  const t = messages(locale, 'shell')
  const atService = page === 'account' && location.hash === '#registration-heading'
  const topic = isDeveloperTopic(page) ? page : undefined
  const section = topic ? 'developers' : page
  const title = topic ? messages(locale, 'developers')[topic] : page === 'account' ? messages(locale, 'account').title : page === 'admin' ? messages(locale, 'permissions').title : page === 'permission-guide' ? messages(locale, 'permissionGuide').title : t[page]
  const anchorHeading = atService ? 'registration-heading' : null
  const destination = anchorHeading ?? page
  const previousDestination = useRef(destination)
  const links = resourceLinks(locale)
  const [accountMenuOpen, setAccountMenuOpen] = useState(false)
  const account = useBrowserAccount(accountMenuOpen || page === 'account')
  const [device, setDevice] = useState<Device>('desktop')
  const [notice, setNotice] = useState('')
  const [serviceChatOwner, setServiceChatOwner] = useState<string | null>(null)
  const subject = account.session?.user?.subject ?? null
  const serviceChat = Boolean(account.session?.hostedNyxID && subject && subject === serviceChatOwner && base?.agentService)
  useEffect(() => { setServiceChatOwner(null) }, [subject])

  useEffect(() => {
    function changed() {
      setRoute(readRoute())
      if (!location.hash) window.scrollTo(0, 0)
    }
    window.addEventListener('popstate', changed)
    window.addEventListener('hashchange', changed)
    window.addEventListener(navigationEvent, changed)
    return () => {
      window.removeEventListener('popstate', changed)
      window.removeEventListener('hashchange', changed)
      window.removeEventListener(navigationEvent, changed)
    }
  }, [])

  useEffect(() => {
    document.title = title + ' · ' + (base?.name ?? t.portal)
  }, [title, t.portal, base?.name])

  useEffect(() => {
    if (anchorHeading) {
      const heading = document.getElementById(anchorHeading)
      heading?.focus({ preventScroll: true })
      heading?.scrollIntoView({ block: 'start' })
    } else if (previousDestination.current !== destination && page === 'account' && !location.hash) {
      document.getElementById('account-heading')?.focus({ preventScroll: true })
    } else if (previousDestination.current !== destination && (page === 'admin' || page === 'permission-guide')) {
      document.getElementById(page === 'admin' ? 'permissions-heading' : 'permission-guide')?.focus({ preventScroll: true })
    } else if (previousDestination.current !== destination && section === 'developers') {
      document.querySelector<HTMLElement>('main.developer-center')?.focus({ preventScroll: true })
    }
    previousDestination.current = destination
  }, [page, section, destination, anchorHeading, locale])

  useEffect(() => {
    const request = new AbortController()
    async function load() {
      let response: Response
      try {
        response = await fetch('/api/app', { signal: request.signal, headers: { Accept: 'application/json' } })
      } catch {
        if (!request.signal.aborted) setError('network')
        return
      }
      if (request.signal.aborted) return
      if (!response.ok) { setError(response.status); return }
      const config: unknown = await response.json().catch(() => null)
      if (request.signal.aborted) return
      if (!isAppConfig(config)) { setError('invalid'); return }
      let saved: string | null = null
      try { saved = localStorage.getItem(draftKey) } catch { /* Browser storage is optional. */ }
      setBase(config)
      setDraft(storedDraft(saved, config))
    }
    void load()
    return () => request.abort()
  }, [attempt])

  function selectLanguage(next: Locale) {
    if (locale === next) return
    navigateTo(languageLocation(new URL(location.href), next))
  }

  function save(value: AppConfig) {
    setDraft(value)
    try { localStorage.setItem(draftKey, JSON.stringify({ base, draft: value })) } catch { /* Preserve the current selection in memory. */ }
  }

  function navigate(page: Page) {
    navigateTo(pageHref(locale, page))
  }

  function select(value: AppConfig) { save(value); setNotice('') }
  function reset() { if (base) { save(base); setNotice('restored') } }
  function download() {
    if (!draft) return
    const url = URL.createObjectURL(new Blob([configFile(draft)], { type: 'application/json' }))
    const link = document.createElement('a')
    link.href = url
    link.download = 'app.config.json'
    link.click()
    window.setTimeout(() => URL.revokeObjectURL(url), 1000)
    setNotice('downloaded')
  }

  const portal: Portal | null = base?.assistant && draft ? {
    page, locale, base, draft, device,
    navigate: next => flushSync(() => navigate(next)),
    language: next => flushSync(() => selectLanguage(next)),
    preview: ({ layout, theme, device: size }) => flushSync(() => {
      navigate('studio')
      select({ ...draft, layout: layout ?? draft.layout, theme: theme ?? draft.theme })
      if (size) setDevice(size)
    }),
    reset: () => flushSync(() => { navigate('studio'); reset() }),
    download: () => { flushSync(() => navigate('studio')); download() },
    resource: resource => {
      flushSync(() => navigate(resource === 'oauth' ? 'account' : 'developers'))
      const url = new URL(links[resource], location.href).href
      Array.from(document.links).find(link => link.href === url)?.focus()
      return url
    },
    guide: topic => {
      flushSync(() => navigate(topic))
      // The published guide includes reference material inside collapsed disclosures.
      return document.querySelector<HTMLElement>('.developer-article article')?.textContent.trim() ?? null
    },
    account: (signal, expected) => requestSession('session', signal, fetch, expected),
    signIn: () => {
      flushSync(() => navigate('account'))
      const link = document.getElementById('nyxid-sign-in')
      link?.focus()
      return Boolean(link)
    },
    logout: account.logout,
  } : null
  const theme = (page === 'studio' ? draft : base)?.theme ?? 'nyx'
  useLayoutEffect(() => { document.documentElement.dataset.theme = theme }, [theme])

  return <div className="site" onClick={event => {
    if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return
    const link = event.target instanceof Element ? event.target.closest('a[href]') : null
    if (!(link instanceof HTMLAnchorElement) || link.hasAttribute('download') || (link.target && link.target !== '_self')) return
    if (link.origin !== location.origin || !isPortalPath(link.pathname)) return
    // Let the browser scroll to same-document anchors and preserve native link gestures.
    if (link.hash && link.pathname === location.pathname && link.search === location.search) return
    event.preventDefault()
    navigateTo(link.pathname + link.search + link.hash)
  }}>
    <header className="topbar portal-header"><div className="topbar-inner">
      <a className="brand portal-brand" href={pageHref(locale, 'overview')} aria-label={t.home}><span className="brand-mark"><Command size={21} strokeWidth={2.4} /></span><span>chrono</span><span className="portal-label">{t.portal}</span></a>
      <nav className="main-nav" aria-label={t.nav}>
        {pages.map(({ id, icon: Icon }) => <a key={id} className={section === id ? 'active' : ''} aria-current={section === id ? 'page' : undefined} href={pageHref(locale, id)}><Icon size={15} aria-hidden="true" />{t[id]}</a>)}
      </nav>
      <div className="portal-tools">
        <a className="docs-link" href={links.docs} aria-label={t.docs} target="_blank" rel="noreferrer"><BookOpen size={15} /><span>{t.docs}</span><ArrowUpRight size={13} /></a>
        <LanguageSwitcher locale={locale} label={t.language} onSelect={selectLanguage} />
        <AccountMenu account={account} label={t.account} locale={locale} atCenter={page === 'account' && !atService}
          atService={atService} atAdmin={page === 'admin'} onOpenChange={setAccountMenuOpen} />
      </div>
    </div></header>
    {page === 'discussions' ? <Discussions key={account.lastConfirmedSubject} locale={locale} pathname={location.pathname}
      sessionNotice={account.leaving ? 'signingOut' : account.session ? '' : account.error || 'checking'} />
      : section === 'developers' ? <DeveloperCenter locale={locale} topic={topic} onLanguage={selectLanguage} />
      : page === 'permission-guide' ? <PermissionGuide locale={locale} />
      : page === 'admin' ? <PermissionsPage locale={locale} account={account} />
      : page === 'account' ? <Account config={base} locale={locale} account={account}
          serviceChat={serviceChat} changeChat={() => setServiceChatOwner(serviceChat ? null : subject)} />
      : error !== null ? <main className="shell state-panel" role="alert"><CircleAlert size={25} /><h1>{t.unavailable}</h1>
        <p>{typeof error === 'number' ? t.http.replace('{status}', String(error)) : t[error]}</p>
        <button className="primary-button" onClick={() => { setError(null); setAttempt(attempt + 1) }}>{t.retry}</button></main>
      : !base || !draft ? <main className="shell state-panel" role="status">{t.loading}</main>
      : page === 'studio' ? <Studio locale={locale} draft={draft} update={select} reset={reset} device={device} setDevice={setDevice} notice={notice} download={download} />
      : <main className="shell overview"><div className="page-heading"><h2>{t.overview}</h2><span className="connected"><i />{t.connected}</span></div><AppPage config={base} locale={locale} /></main>}
    <footer className="footer"><span>{t.template}</span><a href={links.source} target="_blank" rel="noreferrer">{t.source} <ArrowUpRight size={12} /></a></footer>
    {portal && (account.session || account.error) && <Assistant portal={portal}
      key={JSON.stringify([subject, serviceChat])} subject={subject} service={serviceChat ? base?.agentService : undefined} />}
  </div>
}

createRoot(document.getElementById('root')!).render(<Application />)
