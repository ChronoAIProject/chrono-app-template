import { useEffect, useState } from 'react'
import { ArrowLeft, ArrowUpRight, BookOpen, Braces, Copy, KeyRound, LogIn, LogOut, Network, RefreshCw } from 'lucide-react'
import { authNotice, cliServicePrompt, signInHref } from './account'
import type { AppConfig } from './config'
import type { BrowserAccount } from './useBrowserAccount'

import { messages, resourceLinks } from './messages'
import { pageHref } from './locale'
import type { Locale } from './locale'

function CliPrompt({ prompt, copy }: { prompt: string; copy: Record<string, string> }) {
  const [status, setStatus] = useState('')

  async function copyPrompt() {
    try {
      await navigator.clipboard.writeText(prompt)
      setStatus(copy.cliCopied)
    } catch {
      setStatus(copy.cliManual)
    }
  }

  return <details className="cli-prompt">
    <summary>{copy.cliTitle}</summary>
    <textarea aria-label={copy.cliPromptLabel} value={prompt} readOnly rows={7} />
    <button type="button" className="secondary-button" onClick={copyPrompt}><Copy size={15} />{copy.cliCopy}</button>
    <span role="status">{status}</span>
  </details>
}

export function Account({ config, locale, account, serviceChat, changeChat }: {
  config: AppConfig | null; locale: Locale; account: BrowserAccount; serviceChat: boolean; changeChat: () => void
}) {
  const copy = messages(locale, 'account')
  const links = resourceLinks(locale)
  const displayName = config?.name || copy.appFallback
  const agent = config?.agentService
  const { session, leaving, error } = account
  const setupDescription = !agent?.catalogSlug ? copy.existingDescription
    : session && !session.hostedNyxID ? copy.hostedSignInRequired
    : session?.user ? copy.addDescription : copy.signInForService
  const [notice, setNotice] = useState(() => authNotice(new URLSearchParams(location.search).get('auth')))

  useEffect(() => {
    const url = new URL(location.href)
    if (url.searchParams.has('auth')) {
      url.searchParams.delete('auth')
      history.replaceState(history.state, '', url)
    }
  }, [])

  async function logout() {
    if (!session?.user) return
    setNotice('')
    try { await account.logout(session.user.subject); setNotice('signedOut') } catch { /* The session card shows the error. */ }
  }

  return <main className="shell account">
    <a className="back-link" href={pageHref(locale, 'overview')}><ArrowLeft size={13} /> {copy.overview}</a>
    <h1 id="account-heading" tabIndex={-1}>{copy.title}</h1>
    {notice && <p className="notice" role="status">{copy[notice]}</p>}
    <div className="account-grid">
      <section className="account-card" aria-labelledby="browser-heading">
        <span className="resource-icon tone-violet"><KeyRound size={20} /></span>
        <h2 id="browser-heading">{copy.session}</h2>
        {error ? <>
          <p role="alert">{copy[error]}</p>
          <button className="secondary-button" onClick={account.refresh}><RefreshCw size={15} /> {copy.check}</button>
        </> : !session ? <p role="status">{copy.checking}</p>
        : session.user ? <>
          <p>{copy.signedIn.replace('{appName}', () => displayName)}</p>
          <dl className="account-details">
            {session.user.name && <><dt>{copy.name}</dt><dd>{session.user.name}</dd></>}
            <dt>{copy.accountId}</dt><dd><code>{session.user.subject}</code></dd>
          </dl>
          <div className="account-links"><a href={pageHref(locale, 'admin')}>{messages(locale, 'permissions').title}</a></div>
          <button disabled={leaving} className="secondary-button" onClick={logout}><LogOut size={15} />{leaving ? copy.signingOut : copy.signOut}</button>
        </> : session.enabled ? <>
          <p>{copy.signInDescription.replace('{appName}', () => displayName)}</p>
          <a className="primary-button" id="nyxid-sign-in" href={signInHref(locale)}><LogIn size={15} /> {copy.signIn}</a>
        </> : <>
          <p>{copy.disabled}</p>
          <a className="secondary-button" href={links.oauth} target="_blank" rel="noreferrer">{copy.setup} <ArrowUpRight size={14} /></a>
        </>}
      </section>
      <section className="account-card" aria-labelledby="registration-heading">
        <span className="resource-icon tone-blue"><Network size={20} /></span>
        <h2 id="registration-heading" tabIndex={-1}>{copy.registration}</h2>
        {agent ? <>
          <p>{setupDescription}</p>
          <div className="account-links">
            {agent.catalogSlug && session?.hostedNyxID && session.user && <form action="/api/auth/nyxid/service" method="post">
              <input type="hidden" name="subject" value={session.user.subject} />
              <input type="hidden" name="lang" value={locale} />
              <button type="submit" className="primary-button">{copy.addService} <ArrowUpRight size={14} /></button>
            </form>}
            <a className="secondary-button" target="_blank" rel="noreferrer"
              href={'https://nyxid.ai/keys?' + new URLSearchParams({ tab: 'nyxid', action: 'setup-agent', ...(agent.catalogSlug ? {} : { service: agent.id }) })}>
              {copy.authorizeKey} <ArrowUpRight size={14} /></a>
          </div>
          <CliPrompt key={locale + ':' + agent.id + ':' + (agent.catalogSlug ?? '')}
            prompt={cliServicePrompt(copy, location.origin, agent)} copy={copy} />
          {config?.assistant && session?.hostedNyxID && session.user && <>
            <p>{agent.catalogSlug ? copy.chatDescription : copy.existingChatDescription}</p>
            <button className="secondary-button" onClick={changeChat}>{serviceChat ? copy.pageChat : copy.serviceChat}</button>
          </>}
        </> : <p>{copy.registrationDescription}</p>}
        <div className="account-links">
          <a href={links.openapi} target="_blank" rel="noreferrer"><Braces size={16} /> {copy.openapi} <ArrowUpRight size={14} /></a>
          <a href={pageHref(locale, 'identity')}><BookOpen size={16} /> {copy.guide}</a>
        </div>
      </section>
    </div>
  </main>
}
