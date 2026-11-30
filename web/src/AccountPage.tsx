import { useEffect, useState } from 'react'
import { ArrowLeft, ArrowUpRight, BookOpen, Braces, KeyRound, LogIn, LogOut, Network, RefreshCw } from 'lucide-react'
import { authNotice, requestSession } from './account'
import type { BrowserSession } from './account'

const templateApiDocs = 'https://github.com/ChronoAIProject/chrono-app-template/blob/HEAD/api/'

export function Account({ appName }: { appName?: string }) {
  const [session, setSession] = useState<BrowserSession | null>(null)
  const [attempt, setAttempt] = useState(0)
  const [leaving, setLeaving] = useState(false)
  const [error, setError] = useState('')
  const [notice, setNotice] = useState(() => authNotice(new URLSearchParams(location.search).get('auth')))

  useEffect(() => {
    const url = new URL(location.href)
    if (url.searchParams.has('auth')) {
      url.searchParams.delete('auth')
      history.replaceState(history.state, '', url)
    }
  }, [])

  useEffect(() => {
    const controller = new AbortController()
    requestSession('session', controller.signal)
      .then(next => { if (!controller.signal.aborted) setSession(next) })
      .catch(cause => {
        if (!controller.signal.aborted) setError(cause instanceof Error ? cause.message : 'The session API is unavailable.')
      })
    function refreshRestoredPage(event: PageTransitionEvent) {
      if (event.persisted) {
        setSession(null)
        setError('')
        setAttempt(current => current + 1)
      }
    }
    window.addEventListener('pageshow', refreshRestoredPage)
    return () => {
      controller.abort()
      window.removeEventListener('pageshow', refreshRestoredPage)
    }
  }, [attempt])

  async function logout() {
    setLeaving(true)
    setNotice('')
    try {
      setSession(await requestSession('logout'))
      setNotice('Signed out of this app.')
    } catch {
      setSession(null)
      setError('Sign-out could not be confirmed. Check your session before trying again.')
    } finally {
      setLeaving(false)
    }
  }

  return <main className="shell account">
    <a className="back-link" href="#"><ArrowLeft size={13} /> Overview</a>
    <h1>NyxID account</h1>
    {notice && <p className="notice" role="status">{notice}</p>}
    <div className="account-grid">
      <section className="account-card" aria-labelledby="browser-heading">
        <span className="resource-icon tone-violet"><KeyRound size={20} /></span>
        <h2 id="browser-heading">Browser session</h2>
        {error ? <>
          <p role="alert">{error}</p>
          <button className="secondary-button" onClick={() => { setError(''); setAttempt(attempt + 1) }}><RefreshCw size={15} /> Check session</button>
        </> : !session ? <p role="status">Checking your session…</p>
        : session.user ? <>
          <p>Signed in to {appName || 'this app'}.</p>
          <dl className="account-details">
            {session.user.name && <><dt>Name</dt><dd>{session.user.name}</dd></>}
            <dt>Account ID</dt><dd><code>{session.user.subject}</code></dd>
          </dl>
          <button disabled={leaving} className="secondary-button" onClick={logout}><LogOut size={15} />{leaving ? 'Signing out…' : 'Sign out'}</button>
        </> : session.enabled ? <>
          <p>Sign in to {appName || 'this app'} with your NyxID account.</p>
          <a className="primary-button" href="/api/auth/nyxid/login"><LogIn size={15} /> Sign in with NyxID</a>
        </> : <>
          <p>Browser sign-in is disabled. App owners can enable it by registering an OAuth client for this deployment.</p>
          <a className="secondary-button" href={templateApiDocs + 'oauth.md'} target="_blank" rel="noreferrer">Set up browser sign-in <ArrowUpRight size={14} /></a>
        </>}
      </section>
      <section className="account-card" aria-labelledby="registration-heading">
        <span className="resource-icon tone-blue"><Network size={20} /></span>
        <h2 id="registration-heading">Service registration</h2>
        <p>Register this app’s API as a NyxID service so authorized agents can call it.</p>
        <div className="account-links">
          <a href="/api/openapi.json" target="_blank" rel="noreferrer"><Braces size={16} /> OpenAPI specification <ArrowUpRight size={14} /></a>
          <a href={templateApiDocs + 'README.md'} target="_blank" rel="noreferrer"><BookOpen size={16} /> Service registration guide <ArrowUpRight size={14} /></a>
        </div>
      </section>
    </div>
  </main>
}
