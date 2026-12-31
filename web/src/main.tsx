import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import { createRoot } from 'react-dom/client'
import { ArrowUpRight, CircleAlert } from 'lucide-react'
import '@fontsource-variable/mona-sans/wght.css'
import '@fontsource-variable/geist/wght.css'
import { AppPage } from './AppPage'
import { WorkspacePage, isModule, useAnalytics } from './modules/WorkspacePages'
import { useInbox } from './modules/useUpdates'
import { WorkspaceNavigation } from './WorkspaceNavigation'
import { LanguageSwitcher } from './LanguageSwitcher'
import { Studio } from './Studio'
import { useAccountShell } from './useAccountShell'
import { requestSession } from './account'
import type { Device, ExamplePortal } from './examplePortalTools'
import { Assistant } from './Assistant'
import { Discussions } from './DiscussionsPage'
import { DeveloperCenter } from './DeveloperCenter'
import { configFile, draftProblem, isAppConfig, publishedDefaults, storedDraft } from './config'
import type { AppConfig } from './config'
import { isDeveloperTopic, isPortalPath, languageLocation, navigateTo, pageHref, resolveRoute, watchNavigation } from './locale'
import type { Locale, Page } from './locale'
import { resourceLinks, messages } from './messages'
import { Button } from './ui/Controls'
import { guardUnload } from './drafts'
import './styles.css'
import './navigation.css'
import './corporate.css'
import './observatory.css'

const draftKey = 'chrono-app:studio-draft'
const languageKey = 'chrono-app:language'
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
  function retryConfig() { setError(null); setAttempt(value => value + 1) }
  const shell = useAccountShell(page, locale, base, true, error === null ? undefined : retryConfig)
  const { account, subject, serviceChat } = shell
  const actor = account.leaving || account.error ? null : subject
  const inbox = useInbox(base?.modules?.notifications ? actor : null, base?.permissionNamespace ?? '')
  const metrics = useAnalytics(page, Boolean(base?.modules?.analytics), actor)
  const topic = isDeveloperTopic(page) ? page : undefined
  const section = topic ? 'developers' : page
  const title = shell.title ?? (topic ? messages(locale, 'developers')[topic] : t[page])
  const previousPage = useRef(page)
  const links = resourceLinks(locale)
  const [device, setDevice] = useState<Device>('desktop')
  const [notice, setNotice] = useState('')
  const [undoStack, setUndoStack] = useState<AppConfig[]>([])
  useEffect(() => {
    function changed() {
      setRoute(readRoute())
      if (!location.hash) window.scrollTo(0, 0)
    }
    window.addEventListener('beforeunload', guardUnload)
    const stop = watchNavigation(changed)
    return () => {
      window.removeEventListener('beforeunload', guardUnload)
      stop()
    }
  }, [])

  useEffect(() => {
    document.title = title + ' · ' + (base?.name ?? t.portal)
  }, [title, t.portal, base?.name])

  useEffect(() => {
    if (previousPage.current !== page && section === 'developers') {
      document.querySelector<HTMLElement>('main.developer-center')?.focus({ preventScroll: true })
    }
    previousPage.current = page
  }, [page, section, locale])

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
      setUndoStack([])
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
    if (!base || draftProblem(value)) return
    try {
      localStorage.setItem(draftKey, JSON.stringify({ base: publishedDefaults(base), draft: publishedDefaults(value) }))
    } catch { /* Preserve the current selection in memory. */ }
  }

  function navigate(page: Page) {
    navigateTo(pageHref(locale, page))
  }

  function select(value: AppConfig) {
    if (draft) setUndoStack(previous => [...previous.slice(-29), draft])
    save(value)
    setNotice('')
  }
  function reset() { if (base) { select(base); setNotice('restored') } }
  function undo() {
    const previous = undoStack.at(-1)
    if (!previous) return
    setUndoStack(current => current.slice(0, -1))
    save(previous)
    setNotice('undone')
  }
  function download() {
    if (!draft || draftProblem(draft)) return
    const url = URL.createObjectURL(new Blob([configFile(draft)], { type: 'application/json' }))
    const link = document.createElement('a')
    link.href = url
    link.download = 'app.config.json'
    link.click()
    window.setTimeout(() => URL.revokeObjectURL(url), 1000)
    setNotice('downloaded')
  }

  const portal: ExamplePortal | null = base?.assistant && draft ? {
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
    <WorkspaceNavigation locale={locale} page={page} fragment={location.hash} modules={base?.modules} unread={inbox.count} name={base?.name} title={title} tools={<>
      <LanguageSwitcher locale={locale} label={t.language} onSelect={selectLanguage} />
      {shell.menu}
    </>} />
    {shell.content ?? (page === 'discussions' ? <Discussions key={account.lastConfirmedSubject} locale={locale} pathname={location.pathname}
      sessionNotice={account.leaving ? 'signingOut' : account.session ? '' : account.error || 'checking'} />
      : section === 'developers' ? <DeveloperCenter locale={locale} theme={theme} topic={topic} onLanguage={selectLanguage} />
      : error !== null ? <main className="shell state-panel" role="alert"><CircleAlert size={25} /><h1>{t.unavailable}</h1>
        <p>{typeof error === 'number' ? t.http.replace('{status}', String(error)) : t[error]}</p>
        <Button onPress={retryConfig}>{t.retry}</Button></main>
      : !base || !draft ? <main className="shell state-panel" role="status">{t.loading}</main>
      : isModule(page) ? <WorkspacePage locale={locale} config={base} account={account} page={page} inbox={inbox} metrics={metrics} />
      : page === 'studio' ? <Studio locale={locale} draft={draft} update={select} reset={reset} undo={undoStack.length ? undo : undefined} device={device} setDevice={setDevice} notice={notice} download={download} />
      : <main className="shell overview"><div className="page-heading"><h2>{t.overview}</h2><span className="connected"><i />{t.connected}</span></div><AppPage config={base} locale={locale} /></main>)}
    <footer className="footer"><span>{t.template}</span><a href={links.source} target="_blank" rel="noreferrer">{t.source} <ArrowUpRight size={12} /></a></footer>
    {portal && (account.session || account.error) && <Assistant portal={portal}
      key={JSON.stringify([subject, serviceChat])} subject={subject} service={serviceChat ? base?.agentService : undefined} />}
  </div>
}

createRoot(document.getElementById('root')!).render(<Application />)
