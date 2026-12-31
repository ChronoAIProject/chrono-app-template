import { useEffect, useState } from 'react'
import { ArrowLeft, ArrowRight, ArrowUpRight, BookOpen, Braces, Copy, Fingerprint, LogIn, LogOut, Network, RefreshCw, ShieldCheck } from 'lucide-react'
import { Badge, Button, Feedback } from './ui/Controls'
import { accountSteps, authNotice, cliServicePrompt, signInHref } from './account'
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

export function Account({ config, locale, account, serviceChat, changeChat, retryConfig }: {
  retryConfig?: () => void; config: AppConfig | null; locale: Locale; account: BrowserAccount; serviceChat: boolean; changeChat: () => void
}) {
  const copy = messages(locale, 'account')
  const shell = messages(locale, 'shell')
  const links = resourceLinks(locale)
  const displayName = config?.name || copy.appFallback
  const agent = config?.agentService
  const prompt = config && cliServicePrompt(copy, location.origin, agent)
  const { session, leaving, error } = account
  const steps = accountSteps(session, Boolean(error), leaving, config)
  const signedIn = steps.browser === 'ready'
  const onboarding = [
    { title: copy.browserStep, status: steps.browser, detail: copy.browserIntro,
      href: signedIn ? pageHref(locale, 'discussions') : '#browser-heading', action: signedIn ? copy.browse : copy.inspectSignIn },
    { title: copy.serviceStep, status: retryConfig ? 'configUnavailable' : steps.service, detail: copy.serviceIntro,
      href: '#registration-heading', action: copy.inspectService },
    { title: copy.keyStep, status: retryConfig ? 'configUnavailable' : steps.key, detail: config?.assistant ? copy.keyIntro : copy.keyOptional,
      href: pageHref(locale, 'identity'), action: copy.inspectKey },
  ]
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
    identityDescription = <Feedback kind="error">{copy[error]}</Feedback>
    sessionAction = <Button color="secondary" onPress={() => void account.refresh()} iconLeading={<RefreshCw size={15} aria-hidden="true" />}>{copy.check}</Button>
  } else if (!session) {
    identityDescription = <p role="status">{copy.checking}</p>
  } else if (session.user) {
    identityDescription = <>
      <p>{copy.signedIn.replace('{appName}', () => displayName)}</p>
      <dl className="account-details">
        <dt>{copy.accountId}</dt><dd><code><bdi translate="no">{session.user.subject}</bdi></code></dd>
      </dl>
    </>
    sessionAction = <Button color="secondary" isLoading={leaving} onPress={() => void logout()} iconLeading={<LogOut size={15} aria-hidden="true" />}>
      {leaving ? copy.signingOut : copy.signOut}
    </Button>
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
    <section className="onboarding" aria-label={copy.start}>
      <h2>{copy.start}</h2>
      <ol>
        {onboarding.map((step, index) => <li key={step.href}>
          <div className="step-status"><span aria-hidden="true">{String(index + 1).padStart(2, '0')}</span>
            <Badge tone={step.status === 'ready' ? 'success' : step.status === 'needsReview' ? 'error' : 'neutral'}>
              {copy[step.status]}
            </Badge>
          </div>
          <h3>{step.title}</h3>
          <p>{step.detail}</p>
          <a href={step.href}>{step.action} <ArrowRight size={15} aria-hidden="true" /></a>
        </li>)}
      </ol>
    </section>
    <section className="account-identity" aria-labelledby="browser-heading">
      <span className="identity-icon"><Fingerprint size={28} aria-hidden="true" /></span>
      <div className="identity-summary">
        <h2 id="browser-heading" tabIndex={-1}>{account.displayIdentity ? <bdi translate="no">{account.displayIdentity}</bdi> : copy.session}</h2>
        {identityDescription}
      </div>
      {sessionAction}
    </section>
    <div className="account-grid">
      <section className="account-card" aria-labelledby="registration-heading">
        <h2 id="registration-heading" tabIndex={-1}><Network aria-hidden="true" size={20} />{copy.registration}</h2>
        {retryConfig ? <Feedback kind="error" action={<Button color="secondary" onPress={retryConfig}>{shell.retry}</Button>}>
          {shell.unavailable}
        </Feedback> : !config ? <Feedback kind="loading">{shell.loading}</Feedback> : agent ? <>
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
          <a href={pageHref(locale, 'permission-guide')}><ShieldCheck size={16} /> {messages(locale, 'permissionGuide').title}</a>
          <a href={pageHref(locale, 'identity')}><BookOpen size={16} /> {copy.guide}</a>
        </div>
      </section>
      {account.canManagePermissions && <a className="account-organization" href={pageHref(locale, 'admin')}>
        <ShieldCheck size={22} aria-hidden="true" />
        <span><strong>{messages(locale, 'permissions').title}</strong><small>{copy.permissionsHint}</small></span>
        <ArrowRight size={17} aria-hidden="true" />
      </a>}
    </div>
  </main>
}
