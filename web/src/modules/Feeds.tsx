import { useEffect, useState } from 'react'
import { ArrowUpRight, Bell, CheckCheck, Inbox as Box, Mail, MailOpen, RotateCw } from 'lucide-react'
import { pageHref } from '../locale'
import type { Locale } from '../locale'
import { messages } from '../messages'
import { Badge, Button, Feedback } from '../ui/Controls'
import { threadHref } from '../discussions'
import type { ThreadSummary } from '../discussions'
import { DataTable } from './DataTable'
import { readOrganizations } from './data'
import { useUpdates } from './useUpdates'
import type { Inbox, Updates } from './useUpdates'

type Localized = { locale: Locale }
export function Moment({ value, locale }: Localized & { value: string }) {
  return <time dateTime={value}>{new Intl.DateTimeFormat(locale, { dateStyle: 'medium', timeStyle: 'short' }).format(new Date(value))}</time>
}

function FeedStatus({ feed, locale }: Localized & { feed: Updates }) {
  const t = messages(locale, 'modules')
  if (feed.busy) return <Feedback kind="loading">{t.loading}</Feedback>
  if (feed.error) return <Feedback kind="error" action={<Button color="secondary" onPress={feed.reload}>{t.retry}</Button>}>
    {feed.error === 'accountChanged' ? t.changed : messages(locale, 'discussions')[feed.error]}
    {' '}<a href={pageHref(locale, 'account')}>{t.account}</a>
  </Feedback>
  return feed.more && <div className="feed-more"><Button color="secondary" onPress={feed.more}>{t.more}</Button></div>
}

export function Notifications({ feed, locale }: Localized & { feed: Inbox }) {
  const [onlyUnread, setOnlyUnread] = useState(false)
  const t = messages(locale, 'modules')
  const shown = onlyUnread ? feed.rows.filter(feed.isUnread) : feed.rows
  return <>
    <div className="tools-row">
      <div className="feed-tabs">
        <button type="button" aria-pressed={!onlyUnread} onClick={() => setOnlyUnread(false)}>{t.all}</button>
        <button type="button" aria-pressed={onlyUnread} onClick={() => setOnlyUnread(true)}>{t.unread} <b>{feed.count}</b></button>
      </div>
      <div className="tools-actions">
        <Button color="secondary" isDisabled={!feed.count || feed.busy} iconLeading={<CheckCheck size={16} aria-hidden="true" />}
          onPress={() => feed.mark(feed.rows, true)}>{t.readAll}</Button>
        <Refresh locale={locale} feed={feed} />
      </div>
    </div>
    <p className="tools-caption" role="status">{t.receipts.replace('{count}', String(feed.count))}</p>
    {shown.length > 0 ? <ul className="inbox-list">
      {shown.map(item => {
        const unread = feed.isUnread(item)
        const Icon = unread ? Bell : Box
        return <li key={item.id} data-unread={unread}>
          <a href={threadHref(locale, item.id)} onClick={() => feed.mark([item], true)}>
            <span className="tools-icon"><Icon size={18} aria-hidden="true" /></span>
            <div><div className="inbox-label"><bdi>{item.title}</bdi>
              {unread && <Badge tone="brand">{t.unread}</Badge>}</div>
              <div className="inbox-meta">
                <span>{t.replyCount.replace('{count}', String(item.commentCount))}</span>
                <Moment locale={locale} value={item.lastReplyAt ?? item.updatedAt} />
              </div>
            </div>
          </a>
          <button type="button" title={unread ? t.read : t.undoRead}
            aria-label={(unread ? t.read : t.undoRead) + ' · ' + item.title}
            onClick={() => feed.mark([item], unread)}>
            {unread ? <MailOpen size={18} /> : <Mail size={18} />}
          </button>
        </li>
      })}
    </ul> : !feed.busy && !feed.error && <Feedback kind="info">{onlyUnread ? t.caughtUp : t.noNotifications}</Feedback>}
    <FeedStatus locale={locale} feed={feed} />
  </>
}

function Refresh({ locale, feed }: Localized & { feed: Updates }) {
  const label = messages(locale, 'modules').refresh
  return <Button color="secondary" isDisabled={feed.busy} onPress={feed.reload}
    iconLeading={<RotateCw size={15} aria-hidden="true" />}>{label}</Button>
}

function recent(item: ThreadSummary) {
  return item.lastReplyAt && Date.parse(item.lastReplyAt) > Date.parse(item.updatedAt) ? item.lastReplyAt : item.updatedAt
}

export function Activity({ locale, subject, personal }: Localized & { subject: string; personal?: Updates }) {
  const t = messages(locale, 'modules')
  const discussion = messages(locale, 'discussions')
  const [orgs, setOrgs] = useState<{ id: string; name: string }[]>([])
  const [failed, setFailed] = useState(false)
  const [attempt, setAttempt] = useState(0)
  const [org, setOrg] = useState('')
  const selected = useUpdates(!org && personal ? null : subject, org)
  const feed = !org && personal ? personal : selected
  useEffect(() => {
    const controller = new AbortController()
    setFailed(false)
    readOrganizations(subject, controller.signal).then(list => {
      if (!controller.signal.aborted) setOrgs(list)
    }).catch(() => { if (!controller.signal.aborted) setFailed(true) })
    return () => controller.abort()
  }, [subject, attempt])
  const source = org ? orgs.find(entry => entry.id === org)?.name ?? t.organization : t.personal
  return <>
    <div className="tools-row">
      <label className="tools-select">{t.source}
        <select value={org} onChange={event => setOrg(event.target.value)}>
          <option value="">{t.personal}</option>
          {orgs.map(item => <option key={item.id} value={item.id}>{item.name}</option>)}
        </select>
      </label>
      <Refresh locale={locale} feed={feed} />
    </div>
    {failed && <Feedback kind="error" action={<Button color="secondary" onPress={() => setAttempt(i => i + 1)}>{t.retry}</Button>}>
      {t.noOrgs} <a href={pageHref(locale, 'account')}>{t.account}</a>
    </Feedback>}
    {!feed.error && (!feed.busy || feed.rows.length > 0) &&
      <DataTable<ThreadSummary> key={org} locale={locale} rows={feed.rows} caption={t.activities} empty={t.noActivity}
        searchText={item => [item.title, source, discussion[item.visibility]].join(' ')}
        rowKey={item => item.id} initialSort={3} columns={[
          { label: t.thread, value: item => item.title, render: item =>
            <a href={threadHref(locale, item.id)}><bdi>{item.title}</bdi><ArrowUpRight size={14} aria-hidden="true" /></a> },
          { label: t.source, value: item => discussion[item.visibility], render: item =>
            <><bdi>{source}</bdi> <Badge>{discussion[item.visibility]}</Badge></> },
          { label: t.replies, value: item => item.commentCount, render: item => item.commentCount },
          { label: t.updated, value: item => Date.parse(recent(item)), render: item => <Moment locale={locale} value={recent(item)} /> },
        ]} />}
    <FeedStatus locale={locale} feed={feed} />
  </>
}
