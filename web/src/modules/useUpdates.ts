import { useEffect, useState } from 'react'
import { appendPage, discussionsChanged, errorKey } from '../discussions'
import { markRead, readReceipts, readUpdates, revision } from './data'
import type { FeedResult } from './data'
import type { ThreadSummary } from '../discussions'

type State = { key: string; busy: boolean; error: string; page?: FeedResult }

export function useUpdates(subject: string | null, orgId = '') {
  const key = JSON.stringify([subject, orgId])
  const [state, setState] = useState<State>({ key, busy: true, error: '' })
  const [query, setQuery] = useState({ key, cursor: '', attempt: 0 })
  const cursor = key === query.key ? query.cursor : ''
  useEffect(() => {
    setQuery(q => q.key === key ? q : { key, cursor: '', attempt: q.attempt })
  }, [key])
  function load(next = '') { setQuery(q => ({ key, cursor: next, attempt: q.attempt + 1 })) }
  useEffect(() => {
    if (!subject) { setState({ key, error: '', busy: false }); return }
    const controller = new AbortController()
    setState(prev => ({ key, busy: true, error: '', page: cursor && prev.key === key ? prev.page : undefined }))
    readUpdates(subject, orgId, cursor, controller.signal).then(page => {
      if (controller.signal.aborted) return
      setState(prev => ({ key, busy: false, error: '', page: {
        nextCursor: page.nextCursor,
        threads: cursor && prev.key === key ? appendPage(prev.page?.threads ?? [], page.threads) : page.threads,
      } }))
    }).catch(error => {
      if (!controller.signal.aborted) setState({ key, busy: false, error: errorKey(error) })
    })
    return () => controller.abort()
  }, [subject, orgId, cursor, key, query.attempt])
  useEffect(() => {
    if (!subject) return
    const changed = () => setQuery(q => ({ key, cursor: '', attempt: q.attempt + 1 }))
    const visible = () => { if (document.visibilityState === 'visible') changed() }
    window.addEventListener(discussionsChanged, changed)
    document.addEventListener('visibilitychange', visible)
    return () => {
      window.removeEventListener(discussionsChanged, changed)
      document.removeEventListener('visibilitychange', visible)
    }
  }, [key, subject])
  const current = key === state.key ? state : undefined
  const next = current?.page?.nextCursor
  return { rows: current?.page?.threads ?? [], busy: Boolean(subject && (!current || current.busy)),
    error: current?.error || '', reload: () => load(), more: next ? () => load(next) : undefined }
}

export type Updates = ReturnType<typeof useUpdates>

export function useInbox(subject: string | null, namespace: string) {
  const feed = useUpdates(subject)
  const key = subject ? 'chrono-app:read:' + JSON.stringify([namespace, subject]) : ''
  const [receipts, setReceipts] = useState<{ key: string; keys: string[] }>({ key: '', keys: [] })
  useEffect(() => {
    let value = null
    try { if (key) value = sessionStorage.getItem(key) } catch { /* Memory works without storage. */ }
    setReceipts({ key, keys: readReceipts(value) })
  }, [key])
  const keys = key === receipts.key ? receipts.keys : []
  const isUnread = (item: ThreadSummary) => !keys.includes(revision(item))
  const rows = feed.rows.filter(item => item.commentCount > 0)
    .sort((a, b) => Date.parse(b.lastReplyAt ?? b.updatedAt) - Date.parse(a.lastReplyAt ?? a.updatedAt))
    .slice(0, 200)
  function mark(items: ThreadSummary[], read: boolean) {
    if (!key) return
    const next = markRead(keys, items, read)
    setReceipts({ key, keys: next })
    try { sessionStorage.setItem(key, JSON.stringify(next)) } catch { /* Keep in memory. */ }
  }
  return { ...feed, personal: feed, rows, more: rows.length < 200 ? feed.more : undefined,
    count: rows.filter(isUnread).length, mark, isUnread }
}

export type Inbox = ReturnType<typeof useInbox>
