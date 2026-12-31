import { useEffect, useRef, useState } from 'react'
import { Cable, ChevronRight, CircleUserRound, Database, RefreshCw, ShieldCheck } from 'lucide-react'
import type { AppConfig, ModuleKey } from '../config'
import { moduleKeys } from '../config'
import { pageHref } from '../locale'
import type { Locale, Page } from '../locale'
import { messages } from '../messages'
import type { BrowserAccount } from '../useBrowserAccount'
import { Badge, Button, Feedback } from '../ui/Controls'
import { Activity, Notifications } from './Feeds'
import { Tasks } from './Tasks'
import { createConsentIssuer, destination, recordVisit } from './metrics'
import type { Inbox } from './useUpdates'
import './modules.css'

export function isModule(page: Page): page is ModuleKey {
  return moduleKeys.some(key => key === page)
}

type Props = { locale: Locale; account: BrowserAccount; config: AppConfig }
type Health = 'checking' | 'healthy' | 'offline'

function Connections({ locale, account, config }: Props) {
  const t = messages(locale, 'modules')
  const identity = messages(locale, 'account')
  const [health, setHealth] = useState<Health>('checking')
  const [attempt, setAttempt] = useState(0)
  useEffect(() => {
    const controller = new AbortController()
    const timeout = window.setTimeout(() => { controller.abort(); setHealth('offline') }, 8000)
    setHealth('checking')
    fetch('/api/healthz', { signal: controller.signal, cache: 'no-store', credentials: 'omit' }).then(async response => {
      const data = response.ok && await response.json()
      if (!controller.signal.aborted) setHealth(data?.status === 'ok' ? 'healthy' : 'offline')
    }).catch(() => { if (!controller.signal.aborted) setHealth('offline') })
      .finally(() => window.clearTimeout(timeout))
    return () => { window.clearTimeout(timeout); controller.abort() }
  }, [attempt])
  const session = account.error ? 'sessionError' : !account.session || account.leaving ? 'checkingStatus'
    : account.session.user ? 'ready' : account.session.enabled ? 'needsLogin' : 'unconfigured'
  const cards = [
    { icon: Database, title: t.api, text: t.apiHint, state: t[health], href: '/api/openapi.json', action: t.schema,
      tone: health === 'healthy' ? 'success' : health === 'offline' ? 'error' : 'neutral' },
    { icon: CircleUserRound, title: identity.browserStep, text: identity.browserIntro, state: identity[session],
      href: pageHref(locale, 'account'), action: t.account, tone: account.error ? 'error' : session === 'ready' ? 'success' : 'neutral' },
    { icon: Cable, title: identity.serviceStep, text: identity.serviceIntro,
      state: config.agentService ? identity.configured : identity.setupNeeded, tone: 'neutral',
      href: pageHref(locale, 'account') + '#registration-heading', action: identity.inspectService },
    { icon: ShieldCheck, title: identity.keyStep, text: identity.keyIntro, state: identity.verifyKey,
      href: pageHref(locale, 'identity'), action: identity.inspectKey, tone: 'neutral' },
  ] as const
  return <>
    <div className="tools-row">
      <h2>{t.diagnostics}</h2>
      <Button color="secondary" isDisabled={health === 'checking' || account.leaving} onPress={() => {
        setAttempt(i => i + 1); void account.refresh()
      }} iconLeading={<RefreshCw size={15} aria-hidden="true" />}>{t.check}</Button>
    </div>
    {health === 'offline' && <Feedback kind="error">{t.offlineHelp}</Feedback>}
    <ul className="connection-list">{cards.map(({ icon: Icon, title, text, state, tone, href, action }) =>
      <li key={title}>
        <span className="tools-icon"><Icon size={20} aria-hidden="true" /></span>
        <div><h3>{title}</h3><p>{text}</p></div>
        <Badge tone={tone}>{state}</Badge>
        <a href={href} {...(href.startsWith('/api/') ? { target: '_blank', rel: 'noreferrer' } : {})}>
          {action}<ChevronRight size={15} aria-hidden="true" />
        </a>
      </li>)}</ul>
  </>
}

const issueConsent = createConsentIssuer()

// Consent belongs to this page session and subject, never to a saved app configuration.
export function useAnalytics(page: Page, enabled: boolean, subject: string | null) {
  const [consent, setConsent] = useState<ReturnType<typeof issueConsent> | null>(null)
  const [failed, setFailed] = useState(false)
  const target = enabled && window.isSecureContext ? destination(import.meta.env, location.origin, navigator.doNotTrack) : null
  const id = target && consent?.subject === subject ? consent.id : null
  useEffect(() => {
    if (!enabled || consent?.subject !== subject) {
      setConsent(null)
      setFailed(false)
    }
  }, [subject, enabled, consent])
  const { token, stage, endpoint } = target ?? {}
  // This effect follows consent and identity across the app, independently of module visits.
  useEffect(() => {
    if (!id || !consent || !token || !stage || !endpoint) return
    const controller = new AbortController()
    function failed() {
      if (!controller.signal.aborted) setFailed(true)
    }
    function restore(event: PageTransitionEvent) {
      if (!event.persisted) return
      controller.abort()
      setConsent(null)
      setFailed(false)
    }
    window.addEventListener('pageshow', restore, true)
    void consent.startPerformance({ token, stage, endpoint }, controller.signal, failed).catch(failed)
    return () => {
      controller.abort()
      window.removeEventListener('pageshow', restore, true)
    }
  }, [consent, id, token, stage, endpoint])
  useEffect(() => {
    if (!id || !token || !stage || !endpoint || !isModule(page)) return
    const controller = new AbortController()
    void recordVisit({ token, stage, endpoint }, id, page, controller.signal)
      .catch(() => { if (!controller.signal.aborted) setFailed(true) })
    return () => controller.abort()
  }, [page, id, token, stage, endpoint])
  return { accepted: Boolean(id), stage, failed, toggle: () => {
    setFailed(false)
    setConsent(id || !target ? null : issueConsent(subject))
  } }
}

type Metrics = ReturnType<typeof useAnalytics>

function Privacy({ locale, metrics }: { locale: Locale; metrics: Metrics }) {
  const t = messages(locale, 'modules')
  return <section className="privacy-panel">
    <div className="tools-row">
      <h2>{t.analyticsTitle}</h2>
      <Badge tone={metrics.accepted ? 'success' : 'neutral'}>{metrics.accepted ? t.enabled : t.disabled}</Badge>
    </div>
    <p>{t.analyticsHint}</p><p>{t.excluded}</p>
    {metrics.stage ? <>
      <p>{t.environment} <strong>{t[metrics.stage]}</strong></p>
      <Button color={metrics.accepted ? 'secondary' : 'primary'} onPress={metrics.toggle}>
        {metrics.accepted ? t.withdraw : t.optIn}
      </Button>
    </> : <Feedback kind="info">{t.noAnalytics}</Feedback>}
    {metrics.failed && <Feedback kind="error">{t.captureError}</Feedback>}
  </section>
}

export function WorkspacePage({ page, locale, account, config, inbox, metrics }: Props & {
  page: ModuleKey; inbox: Inbox; metrics: Metrics
}) {
  const t = messages(locale, 'modules')
  const shell = messages(locale, 'shell')
  const heading = useRef<HTMLHeadingElement>(null)
  useEffect(() => { heading.current?.focus({ preventScroll: true }) }, [page])
  const subject = !account.leaving && !account.error && account.session?.user?.subject
  const enabled = Boolean(config.modules?.[page])
  return <main className="shell tools-page">
    <header className="tools-heading"><h1 ref={heading} tabIndex={-1}>{shell[page]}</h1>{enabled && <p>{t[page + 'Intro']}</p>}</header>
    {!enabled ? <Feedback kind="info">{t.disabledModule} <a href={pageHref(locale, 'overview')}>{shell.overview}</a></Feedback>
      : page === 'analytics' ? <Privacy locale={locale} metrics={metrics} />
      : page === 'connections' ? <Connections locale={locale} config={config} account={account} />
      : account.error ? <Feedback kind="error" action={<Button color="secondary" onPress={() => void account.refresh()}>{t.retry}</Button>}>
        {messages(locale, 'account')[account.error]}</Feedback>
      : !account.session || account.leaving ? <Feedback kind="loading">{t.loading}</Feedback>
      : !subject ? <Feedback kind="info">{t.signIn} <a href={pageHref(locale, 'account')}>{t.account}</a></Feedback>
      : page === 'notifications' ? <Notifications locale={locale} feed={inbox} />
      : page === 'tasks' ? <Tasks key={subject} locale={locale} subject={subject} />
      : <Activity key={subject} locale={locale} subject={subject} personal={config.modules?.notifications ? inbox.personal : undefined} />}
  </main>
}
