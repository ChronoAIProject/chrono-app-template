import { useCallback, useEffect, useRef, useState } from 'react'
import { BarChart3, Check, Clock3, Play, Plus, RefreshCw, X } from 'lucide-react'
import type { Locale } from '../locale'
import { pageHref } from '../locale'
import { messages } from '../messages'
import { Badge, Button, Feedback } from '../ui/Controls'
import { Moment } from './Feeds'
import { changeReport, loadReports, newSubmission, ranges, ReportError } from './reports'
import type { Action, Command, Range, Report, Reports, Submission } from './reports'
import './tasks.css'

type Localized = { locale: Locale }
type Confirm = Command & { range: Range; owner: string }

function ReportCard({ row, locale, busy, approvals, select }: Localized & {
  row: Report; busy: boolean; approvals: boolean; select: (next: Confirm) => void
}) {
  const t = messages(locale, 'tasks')
  const { status, result, permissions, history, cost } = row
  const choose = (action: Action) => select({ action, id: row.id, range: row.range, owner: row.owner })
  const tone = status === 'succeeded' ? 'success' : status === 'failed' ? 'error'
    : status === 'pending' || status === 'ready' ? 'brand' : 'neutral'
  return <li className="report-card">
    <div className="tools-row">
      <h3><BarChart3 size={17} aria-hidden="true" />{t.report} · {t[row.range]}</h3>
      <Badge tone={tone}>{t[status]}</Badge>
    </div>
    <div className="report-meta">
      <span>{row.mine ? t.mine : row.service ? t.service_account : t.requester} · <bdi>{row.owner}</bdi></span>
      <Moment locale={locale} value={history[0].at} />
    </div>
    {result && <dl className="report-result">
      {(['threads', 'replies', 'unanswered'] as const).map(key => <div key={key}>
        <dt>{t[key]}</dt><dd>{result[key].toLocaleString(locale)}</dd>
      </div>)}
    </dl>}
    {status === 'pending' && <p>{permissions.review ? t.reviewHint : approvals ? t.waiting : t.newPolicy}</p>}
    {status === 'ready' && row.mine && !permissions.run && <p>{t.newPolicy}</p>}
    {status === 'failed' && <Feedback kind="error">{t.failedHelp}</Feedback>}
    {cost && <dl className="report-cost">
      <div><dt>{t.estimate}</dt><dd>{t.usage.replace('{n}', String(cost.estimate.reports)).replace('{usd}', String(cost.estimate.externalUsd))}</dd></div>
      <div><dt>{t.actual}</dt><dd>{cost.actual
        ? t.usage.replace('{n}', String(cost.actual.reports)).replace('{usd}', String(cost.actual.externalUsd)) : t.noActual}</dd></div>
    </dl>}
    <div className="tools-row">
      <details className="report-history">
        <summary>{t.history}</summary>
        <div>{t.identifier} <code>{row.id}</code></div>
        <div>{t.requestId} <code>{row.requestId}</code></div>
        <ol>{history.map(entry => <li key={entry.traceId}>
          <strong>{t[entry.event]}</strong> · {t[entry.channel]} · <bdi>{entry.actor}</bdi>
          <div><Moment locale={locale} value={entry.at} /></div>
          <div>{t.trace} <code>{entry.traceId}</code></div>
        </li>)}</ol>
        <div>{t.expires} <Moment locale={locale} value={row.expiresAt} /></div>
      </details>
      <div className="tools-actions">
        {permissions.cancel && <Button color="secondary" isDisabled={busy} onPress={() => choose('cancel')}>{t.cancel}</Button>}
        {permissions.review && <>
          <Button color="secondary" isDisabled={busy} onPress={() => choose('reject')}
            iconLeading={<X size={15} aria-hidden="true" />}>{t.reject}</Button>
          <Button isDisabled={busy} onPress={() => choose('approve')} iconLeading={<Check size={15} aria-hidden="true" />}>
            {t.approve}
          </Button>
        </>}
        {permissions.run && <Button isDisabled={busy} onPress={() => choose('run')}
          iconLeading={<Play size={15} aria-hidden="true" />}>{t.run}</Button>}
      </div>
    </div>
  </li>
}

export function Tasks({ locale, subject }: Localized & { subject: string }) {
  const t = messages(locale, 'tasks')
  const common = messages(locale, 'modules')
  const active = useRef<AbortController | null>(null)
  const [page, setPage] = useState<Reports | null>(null)
  const [range, setRange] = useState<Range>('week')
  const [confirm, setConfirm] = useState<Confirm | null>(null)
  const [retry, setRetry] = useState<Submission | null>(null)
  const [busy, setBusy] = useState(true)
  const [error, setError] = useState<ReportError | null>(null)
  const [notice, setNotice] = useState('')
  const question = useRef<HTMLDivElement>(null)
  const trigger = useRef<HTMLElement | null>(null)
  function ask(next: Confirm) {
    trigger.current = document.activeElement instanceof HTMLElement ? document.activeElement : null
    setConfirm(next)
  }

  // A fresh scope check replaces the visible snapshot. An uncertain write is
  // never retried automatically. Only a deliberate retry reuses the same key.
  const refresh = useCallback(async (before = '', change?: Submission | Command) => {
    if (active.current) return
    const controller = new AbortController()
    const { signal } = controller
    active.current = controller
    setBusy(true)
    setError(null)
    setConfirm(null)
    setNotice('')
    if (!change) setPage(null)
    let committed = false
    try {
      if (change) {
        const receipt = await changeReport(subject, change, signal)
        if (signal.aborted) return
        committed = true
        setRetry(null)
        const row = receipt.task
        setNotice(receipt.replayed ? 'replayed' : 'requestId' in change ? 'submitted'
          : change.action === 'approve' ? 'approved' : row.status)
      }
      const next = await loadReports(subject, before, signal)
      if (signal.aborted) return
      setPage(next)
      setRetry(prior => prior && next.items.some(item => item.mine && item.requestId === prior.requestId) ? null : prior)
    } catch (cause) {
      if (signal.aborted) return
      const problem = cause instanceof ReportError ? cause : new ReportError('unavailable')
      setPage(null)
      setError(problem)
      if (!committed && change && 'requestId' in change && problem.problem === 'unavailable') setRetry(change)
      else if (problem.problem !== 'unavailable') setRetry(null)
    } finally {
      if (!signal.aborted) { active.current = null; setBusy(false) }
    }
  }, [subject])

  useEffect(() => {
    void refresh()
    const check = () => { if (document.visibilityState === 'visible') void refresh() }
    document.addEventListener('visibilitychange', check)
    return () => {
      document.removeEventListener('visibilitychange', check)
      active.current?.abort()
      active.current = null
    }
  }, [refresh])
  useEffect(() => {
    if (confirm) question.current?.focus()
    else {
      if (!busy) trigger.current?.focus()
      trigger.current = null
    }
  }, [confirm, busy])

  const locked = busy || Boolean(confirm) || Boolean(retry)
  return <>
    {notice && <Feedback kind={notice === 'failed' ? 'error' : 'success'}>{t[notice]}</Feedback>}
    {error && <Feedback kind="error" action={<Button color="secondary" isDisabled={busy} onPress={() => void refresh()}>
      {common.refresh}
    </Button>}>
      {t[error.problem]} <a href={pageHref(locale, 'account')}>{common.account}</a>
      {error.trace && <div>{t.trace} <code>{error.trace}</code></div>}
    </Feedback>}
    {retry && <Feedback kind="info" action={<Button isDisabled={busy} onPress={() => void refresh('', retry)}>{t.retrySame}</Button>}>
      {t.uncertain} {t[retry.range]} · <code>{retry.requestId}</code>
    </Feedback>}
    {busy && <Feedback kind="loading">{t.checking}</Feedback>}
    {page && <>
      <section className="task-compose" aria-labelledby="task-heading">
        <div className="tools-row">
          <h2 id="task-heading">{t.report}</h2>
          <Badge>{t.org} · <bdi>{page.organizationId}</bdi></Badge>
        </div>
        <p>{t.explain}</p>
        <div className="task-settings"><Clock3 size={15} aria-hidden="true" />
          {page.approvals ? t.approvalRequired : t.direct}
        </div>
        {page.costs && <p>{t.quote}</p>}
        <div className="tools-row">
          <label className="tools-select">{t.range}
            <select value={range} disabled={locked} onChange={e => setRange(e.target.value as Range)}>
              {ranges.map(item => <option key={item} value={item}>{t[item]}</option>)}
            </select>
          </label>
          <Button isDisabled={locked} onPress={() => void refresh('', newSubmission(range))}
            iconLeading={<Plus size={17} aria-hidden="true" />}>{t.submit}</Button>
        </div>
      </section>
      <div className="tools-row">
        <h2>{t.queue}</h2>
        <Button color="secondary" isDisabled={busy} onPress={() => void refresh()}
          iconLeading={<RefreshCw size={15} aria-hidden="true" />}>{common.refresh}</Button>
      </div>
      <p className="tools-caption">{t.scope}</p>
      {confirm && <div className="task-confirm" ref={question} tabIndex={-1} role="group" aria-labelledby="confirm-heading"
        onKeyDown={e => { if (e.key === 'Escape') setConfirm(null) }}>
        <h3 id="confirm-heading">{t[confirm.action + 'Title']}</h3>
        <p>{t[confirm.range]} · <bdi>{confirm.owner}</bdi> · <code>{confirm.id}</code></p>
        <p>{t[confirm.action + 'Help']}</p>
        <div className="tools-actions">
          <Button color="secondary" onPress={() => setConfirm(null)}>{t.back}</Button>
          <Button color={confirm.action === 'cancel' || confirm.action === 'reject' ? 'destructive' : 'primary'}
            onPress={() => void refresh('', confirm)}>{t[confirm.action]}</Button>
        </div>
      </div>}
      {page.items.length ? <ul className="report-list">{page.items.map(row =>
        <ReportCard key={row.id} row={row} locale={locale} busy={locked} approvals={page.approvals} select={ask} />)}
      </ul> : <Feedback kind="info">{t.empty}</Feedback>}
      {page.nextCursor && <div className="feed-more">
        <Button color="secondary" isDisabled={locked} onPress={() => void refresh(page.nextCursor ?? '')}>{t.older}</Button>
      </div>}
    </>}
  </>
}
