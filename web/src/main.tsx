import { useEffect, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { ArrowUpRight, BookOpen, CircleAlert, Command, PanelsTopLeft, SlidersHorizontal, UserRound } from 'lucide-react'
import '@fontsource-variable/mona-sans/wght.css'
import '@fontsource-variable/geist/wght.css'
import { AppPage, cdGuide } from './AppPage'
import { Studio } from './Studio'
import { Account } from './AccountPage'
import { Assistant } from './Assistant'
import { isAppConfig, storedDraft } from './config'
import type { AppConfig } from './config'
import './styles.css'

const draftKey = 'chrono-app:studio-draft'
function currentPage() {
  if (location.hash === '#account') return 'account'
  return ['#studio', '#settings'].includes(location.hash) ? 'studio' : 'overview'
}

function Application() {
  const [page, setPage] = useState(currentPage)
  const [base, setBase] = useState<AppConfig | null>(null)
  const [draft, setDraft] = useState<AppConfig | null>(null)
  const [error, setError] = useState('')
  const [attempt, setAttempt] = useState(0)
  useEffect(() => {
    const onHashChange = () => { setPage(currentPage()); if (location.hash !== '#settings') window.scrollTo(0, 0) }
    window.addEventListener('hashchange', onHashChange)
    return () => window.removeEventListener('hashchange', onHashChange)
  }, [])
  useEffect(() => {
    const request = new AbortController()
    async function load() {
      try {
        const response = await fetch('/api/app', { signal: request.signal, headers: { Accept: 'application/json' } })
        if (!response.ok) throw new Error('The API returned HTTP ' + response.status + '.')
        const config: unknown = await response.json()
        if (!isAppConfig(config)) throw new Error('The API returned an unsupported app configuration.')
        let saved: string | null = null
        try { saved = localStorage.getItem(draftKey) } catch { /* Browser storage is optional. */ }
        setBase(config)
        setDraft(storedDraft(saved, config))
        document.title = config.name
      } catch (cause) {
        if (!request.signal.aborted) setError(cause instanceof Error ? cause.message : 'The API request failed.')
      }
    }
    void load()
    return () => request.abort()
  }, [attempt])

  function save(value: AppConfig) {
    setDraft(value)
    try { localStorage.setItem(draftKey, JSON.stringify({ base, draft: value })) } catch { /* Preserve the current selection in memory. */ }
  }

  const theme = (page === 'studio' ? draft : base)?.theme ?? 'nyx'
  return <div className="site" data-theme={theme}>
    <header className="topbar"><div className="topbar-inner">
      <a className="brand" href="#" aria-label="Chrono app overview"><span className="brand-mark"><Command size={21} strokeWidth={2.4} /></span>chrono<span className="brand-product">app</span></a>
      <nav className="main-nav" aria-label="Main navigation">
        <a className={page === 'overview' ? 'active' : ''} aria-current={page === 'overview' ? 'page' : undefined} href="#"><PanelsTopLeft size={15} /> Overview</a>
        <a className={page === 'studio' ? 'active' : ''} aria-current={page === 'studio' ? 'page' : undefined} href="#studio"><SlidersHorizontal size={15} /> Interface studio</a>
        <a className={page === 'account' ? 'active' : ''} aria-current={page === 'account' ? 'page' : undefined} href="#account"><UserRound size={15} /> Account</a>
      </nav>
      <a className="docs-link" href={cdGuide} target="_blank" rel="noreferrer"><BookOpen size={15} /><span>Platform docs</span><ArrowUpRight size={13} /></a>
    </div></header>
    {page === 'account' ? <Account appName={base?.name} /> : error ? <main className="shell state-panel" role="alert"><CircleAlert size={25} /><h1>Configuration unavailable</h1>
      <p>{error} Check the backend, then retry.</p>
      <button className="primary-button" onClick={() => { setError(''); setAttempt(attempt + 1) }}>Retry connection</button></main>
      : !base || !draft ? <main className="shell state-panel" role="status">Loading your app…</main>
      : page === 'studio' ? <Studio draft={draft} update={save} reset={() => save(base)} />
      : <main className="shell overview"><div className="page-heading"><h2>Overview</h2><span className="connected"><i /> API connected</span></div><AppPage config={base} /></main>}
    <footer className="footer"><span>Chrono app template</span><a href="https://github.com/ChronoAIProject/chrono-app-template" target="_blank" rel="noreferrer">Template source <ArrowUpRight size={12} /></a></footer>
    {base?.assistant === true && <Assistant />}
  </div>
}

createRoot(document.getElementById('root')!).render(<Application />)
