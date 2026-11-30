import { useEffect, useState } from 'react'
import { ArrowLeft, ArrowUpRight, BookOpen, Braces, KeyRound, LogIn, LogOut, Network, RefreshCw } from 'lucide-react'
import { authNotice, requestSession } from './account'
import type { BrowserSession } from './account'

import { messages, docsUrl } from './messages'
import type { Locale } from './locale'

export function Account({ appName, locale }: { appName?: string; locale: Locale }) {
  const copy = messages(locale, 'account')
  const displayName = appName || copy.appFallback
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
      .catch(() => {
        if (!controller.signal.aborted) setError('sessionError')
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
      setNotice('signedOut')
    } catch {
      setSession(null)
      setError('logoutError')
    } finally {
      setLeaving(false)
    }
  }

  return <main className="shell account">
    <a className="back-link" href="#"><ArrowLeft size={13} /> {copy.overview}</a>
    <h1>{copy.title}</h1>
    {notice && <p className="notice" role="status">{copy[notice]}</p>}
    <div className="account-grid">
      <section className="account-card" aria-labelledby="browser-heading">
        <span className="resource-icon tone-violet"><KeyRound size={20} /></span>
        <h2 id="browser-heading">{copy.session}</h2>
        {error ? <>
          <p role="alert">{copy[error]}</p>
          <button className="secondary-button" onClick={() => { setError(''); setAttempt(attempt + 1) }}><RefreshCw size={15} /> {copy.check}</button>
        </> : !session ? <p role="status">{copy.checking}</p>
        : session.user ? <>
          <p>{copy.signedIn.replace('{appName}', () => displayName)}</p>
          <dl className="account-details">
            {session.user.name && <><dt>{copy.name}</dt><dd>{session.user.name}</dd></>}
            <dt>{copy.accountId}</dt><dd><code>{session.user.subject}</code></dd>
          </dl>
          <button disabled={leaving} className="secondary-button" onClick={logout}><LogOut size={15} />{leaving ? copy.signingOut : copy.signOut}</button>
        </> : session.enabled ? <>
          <p>{copy.signInDescription.replace('{appName}', () => displayName)}</p>
          <a className="primary-button" href={'/api/auth/nyxid/login?' + new URLSearchParams({ lang: locale })}><LogIn size={15} /> {copy.signIn}</a>
        </> : <>
          <p>{copy.disabled}</p>
          <a className="secondary-button" href={docsUrl('api/oauth.md', locale)} target="_blank" rel="noreferrer">{copy.setup} <ArrowUpRight size={14} /></a>
        </>}
      </section>
      <section className="account-card" aria-labelledby="registration-heading">
        <span className="resource-icon tone-blue"><Network size={20} /></span>
        <h2 id="registration-heading">{copy.registration}</h2>
        <p>{copy.registrationDescription}</p>
        <div className="account-links">
          <a href="/api/openapi.json" target="_blank" rel="noreferrer"><Braces size={16} /> {copy.openapi} <ArrowUpRight size={14} /></a>
          <a href="#identity"><BookOpen size={16} /> {copy.guide}</a>
        </div>
      </section>
    </div>
  </main>
}
