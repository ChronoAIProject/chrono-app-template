import { useEffect, useState } from 'react'
import { ArrowLeft, ArrowRight, ArrowUpRight, BookOpen, Braces, Copy, Fingerprint, LogIn, LogOut, Network, RefreshCw, ShieldCheck } from 'lucide-react'
import { AgentKeyPermissions } from './AgentKeyPermissions'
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
  const prompt = config && cliServicePrompt(copy, location.origin, agent)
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

  let identityDescription
  let sessionAction
  if (error) {
    identityDescription = <p role="alert">{copy[error]}</p>
    sessionAction = <button className="secondary-button" onClick={account.refresh}><RefreshCw size={15} aria-hidden="true" />{copy.check}</button>
  } else if (!session) {
    identityDescription = <p role="status">{copy.checking}</p>
  } else if (session.user) {
    identityDescription = <>
      <p>{copy.signedIn.replace('{appName}', () => displayName)}</p>
      <dl className="account-details">
        <dt>{copy.accountId}</dt><dd><code><bdi translate="no">{session.user.subject}</bdi></code></dd>
      </dl>
    </>
    sessionAction = <button disabled={leaving} className="secondary-button" onClick={logout}><LogOut size={15} aria-hidden="true" />{leaving ? copy.signingOut : copy.signOut}</button>
  } else if (session.enabled) {
    identityDescription = <p>{copy.signInDescription.replace('{appName}', () => displayName)}</p>
    sessionAction = <a className="primary-button" id="nyxid-sign-in" href={signInHref(locale)}><LogIn size={15} aria-hidden="true" />{copy.signIn}</a>
  } else {
    identityDescription = <p>{copy.disabled}</p>
    sessionAction = <a className="secondary-button" href={links.oauth} target="_blank" rel="noreferrer">{copy.setup} <ArrowUpRight size={14} aria-hidden="true" /></a>
  }

  return <main className="shell account">
    <a className="back-link" href={pageHref(locale, 'overview')}><ArrowLeft size={13} /> {copy.overview}</a>
    <h1 id="account-heading" tabIndex={-1}>{copy.title}</h1>
    {notice && <p className="notice" role="status">{copy[notice]}</p>}
    <section className="account-identity" aria-labelledby="browser-heading">
      <span className="identity-icon"><Fingerprint size={28} aria-hidden="true" /></span>
      <div className="identity-summary">
        <h2 id="browser-heading">{session?.user?.name?.trim() ? <bdi translate="no">{session.user.name}</bdi> : copy.session}</h2>
        {identityDescription}
      </div>
      {sessionAction}
    </section>
    <div className="account-grid">
      <section className="account-card" aria-labelledby="registration-heading">
        <h2 id="registration-heading" tabIndex={-1}><Network aria-hidden="true" size={20} />{copy.registration}</h2>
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
          {config?.assistant && session?.hostedNyxID && session.user && <>
            <p>{agent.catalogSlug ? copy.chatDescription : copy.existingChatDescription}</p>
            <button className="secondary-button" onClick={changeChat}>{serviceChat ? copy.pageChat : copy.serviceChat}</button>
          </>}
        </> : <p>{copy.registrationDescription}</p>}
        {prompt && <CliPrompt key={prompt} prompt={prompt} copy={copy} />}
        <div className="account-links account-references">
          <a href={links.openapi} target="_blank" rel="noreferrer"><Braces size={16} /> {copy.openapi} <ArrowUpRight size={14} /></a>
          <a href={pageHref(locale, 'identity')}><BookOpen size={16} /> {copy.guide}</a>
        </div>
      </section>
      {session?.user && !error && !leaving && agent && <AgentKeyPermissions key={session.user.subject}
        subject={session.user.subject} locale={locale} refresh={account.refresh} />}
      {account.canManagePermissions && <a className="account-organization" href={pageHref(locale, 'admin')}>
        <ShieldCheck size={22} aria-hidden="true" />
        <span><strong>{messages(locale, 'permissions').title}</strong><small>{copy.permissionsHint}</small></span>
        <ArrowRight size={17} aria-hidden="true" />
      </a>}
    </div>
  </main>
}
