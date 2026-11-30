import { useEffect, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { ArrowUpRight, BookOpen, CircleAlert, Command, Fingerprint, Globe2, PanelsTopLeft, SlidersHorizontal, UserRound } from 'lucide-react'
import '@fontsource-variable/mona-sans/wght.css'
import '@fontsource-variable/geist/wght.css'
import { AppPage } from './AppPage'
import { Studio } from './Studio'
import { Account } from './AccountPage'
import { Assistant } from './Assistant'
import { IdentityGuide } from './IdentityGuide'
import { isAppConfig, storedDraft } from './config'
import type { AppConfig } from './config'
import { languageLocation, locales, resolveRoute } from './locale'
import type { Locale } from './locale'
import { docsUrl, messages } from './messages'
import './styles.css'
import './navigation.css'
import './corporate.css'

const draftKey = 'chrono-app:studio-draft'
const languageKey = 'chrono-app:language'
const pages = [
  { id: 'overview', href: '#', icon: PanelsTopLeft },
  { id: 'identity', href: '#identity', icon: Fingerprint },
  { id: 'studio', href: '#studio', icon: SlidersHorizontal },
  { id: 'account', href: '#account', icon: UserRound },
] as const

function readRoute() {
  let saved: string | null = null
  try { saved = localStorage.getItem(languageKey) } catch { /* Explicit language URLs also work without storage. */ }
  const url = new URL(location.href)
  const route = resolveRoute(url, saved)
  const target = languageLocation(url, route.locale)
  if (target !== url.pathname + url.search + url.hash) history.replaceState(history.state, '', target)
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

  useEffect(() => {
    function navigate() {
      setRoute(readRoute())
      if (location.hash !== '#settings') window.scrollTo(0, 0)
    }
    window.addEventListener('popstate', navigate)
    window.addEventListener('hashchange', navigate)
    return () => {
      window.removeEventListener('popstate', navigate)
      window.removeEventListener('hashchange', navigate)
    }
  }, [])

  useEffect(() => {
    document.title = t[page] + ' · ' + (base?.name ?? t.portal)
  }, [page, t, base?.name])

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
    history.pushState(null, '', languageLocation(new URL(location.href), next))
    setRoute(readRoute())
  }

  function save(value: AppConfig) {
    setDraft(value)
    try { localStorage.setItem(draftKey, JSON.stringify({ base, draft: value })) } catch { /* Preserve the current selection in memory. */ }
  }

  const theme = (page === 'studio' ? draft : base)?.theme ?? 'nyx'
  return <div className="site" data-theme={theme}>
    <header className="topbar portal-header"><div className="topbar-inner">
      <a className="brand portal-brand" href="#" aria-label={t.home}><span className="brand-mark"><Command size={21} strokeWidth={2.4} /></span><span>chrono</span><span className="portal-label">{t.portal}</span></a>
      <nav className="main-nav" aria-label={t.nav}>
        {pages.map(({ id, href, icon: Icon }) => <a key={id} className={page === id ? 'active' : ''} aria-current={page === id ? 'page' : undefined} href={href}><Icon size={15} aria-hidden="true" />{t[id]}</a>)}
      </nav>
      <div className="portal-tools">
        <a className="docs-link" href={docsUrl('README.md', locale)} aria-label={t.docs} target="_blank" rel="noreferrer"><BookOpen size={15} /><span>{t.docs}</span><ArrowUpRight size={13} /></a>
        <label className="language-selector"><Globe2 aria-hidden="true" size={15} />
          <select aria-label={t.language} value={locale} onChange={event => selectLanguage(event.target.value as Locale)}>
            {locales.map(({ code, label }) => <option key={code} value={code} lang={code}>{label}</option>)}
          </select>
        </label>
      </div>
    </div></header>
    {page === 'identity' ? <IdentityGuide locale={locale} /> : page === 'account' ? <Account appName={base?.name} locale={locale} />
      : error !== null ? <main className="shell state-panel" role="alert"><CircleAlert size={25} /><h1>{t.unavailable}</h1>
        <p>{typeof error === 'number' ? t.http.replace('{status}', String(error)) : t[error]}</p>
        <button className="primary-button" onClick={() => { setError(null); setAttempt(attempt + 1) }}>{t.retry}</button></main>
      : !base || !draft ? <main className="shell state-panel" role="status">{t.loading}</main>
      : page === 'studio' ? <Studio locale={locale} draft={draft} update={save} reset={() => save(base)} />
      : <main className="shell overview"><div className="page-heading"><h2>{t.overview}</h2><span className="connected"><i />{t.connected}</span></div><AppPage config={base} locale={locale} /></main>}
    <footer className="footer"><span>{t.template}</span><a href="https://github.com/ChronoAIProject/chrono-app-template" target="_blank" rel="noreferrer">{t.source} <ArrowUpRight size={12} /></a></footer>
    {base?.assistant === true && <Assistant locale={locale} />}
  </div>
}

createRoot(document.getElementById('root')!).render(<Application />)
