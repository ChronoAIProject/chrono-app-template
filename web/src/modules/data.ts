import { discussionRequest, feedPath } from '../discussions.ts'
import type { Feed, ThreadSummary } from '../discussions.ts'

export type FeedResult = { threads: ThreadSummary[]; nextCursor: string | null }
const isText = (value: unknown): value is string => typeof value === 'string' && Boolean(value)

// Project only the metadata used by the workspace. The server checks current
// membership for each organization request and pins browser reads to the subject.
export async function readUpdates(subject: string, orgId: string, before: string, signal: AbortSignal,
  request: typeof fetch = fetch): Promise<FeedResult> {
  if (!subject) throw new Error('Missing session')
  const feed: Feed = orgId ? { space: 'organization', orgId } : { space: 'personal' }
  const url = feedPath(feed) + (before ? '&before=' + encodeURIComponent(before) : '')
  const page = await discussionRequest<FeedResult>(url, 'GET', undefined, signal, request, subject)
  const valid = Array.isArray(page?.threads) && page.threads.length <= 20 && page.threads.every(item =>
    item?.ownerType === feed.space && item.ownerId === (orgId || subject) && isText(item.id) && isText(item.title)
    && (item.visibility === 'public' || item.visibility === (orgId ? 'internal' : 'private'))
    && Number.isSafeInteger(item.commentCount) && item.commentCount >= 0
    && (item.lastReplyAt === undefined || (isText(item.lastReplyAt) && Number.isFinite(Date.parse(item.lastReplyAt))))
    && isText(item.updatedAt) && Number.isFinite(Date.parse(item.updatedAt)))
  if (!valid || !(page.nextCursor === null || (isText(page.nextCursor) && page.nextCursor !== before))) {
    throw new Error('Unexpected discussion page')
  }
  return page
}

export async function readOrganizations(subject: string, signal: AbortSignal, request: typeof fetch = fetch) {
  const context = await discussionRequest<{
    actor: { kind: string; subject: string } | null
    organizations: { id: string; name: string }[]
    organizationsUnavailable: boolean
  }>('/api/v1/discussions/context', 'GET', undefined, signal, request, subject)
  if (context.actor?.kind !== 'browser' || context.actor.subject !== subject || context.organizationsUnavailable ||
      !Array.isArray(context.organizations) || !context.organizations.every(org => isText(org?.id) && isText(org.name))) {
    throw new Error('Organization membership unavailable')
  }
  return context.organizations
}

type Update = Pick<ThreadSummary, 'id' | 'commentCount' | 'updatedAt' | 'lastReplyAt'>
export function revision(item: Update) {
  return JSON.stringify([item.id, item.lastReplyAt ?? item.updatedAt, item.commentCount])
}

// Read receipts are a bounded, tab-local preference. No message text is cached.
export function markRead(current: string[], items: Update[], read: boolean) {
  const keys = new Set(items.map(revision))
  const rest = current.filter(key => !keys.has(key))
  return read ? [...rest, ...keys].slice(-200) : rest
}

export function readReceipts(raw: string | null): string[] {
  try {
    const data = JSON.parse(raw || '[]')
    return Array.isArray(data) ? data.filter(value => isText(value) && value.length <= 256).slice(-200) : []
  } catch { return [] }
}

export type SortValue = string | number
export function tablePage<T>(records: T[], include: (item: T) => boolean, value: (item: T) => SortValue,
  ascending: boolean, page: number, size: number, locale: string) {
  const compare = new Intl.Collator(locale, { numeric: true, sensitivity: 'base' })
  const selected = records.filter(include).sort((a, b) => {
    const l = value(a), r = value(b)
    return (ascending ? 1 : -1) * (typeof l === 'number' && typeof r === 'number' ? l - r : compare.compare(String(l), String(r)))
  })
  const pages = Math.max(1, Math.ceil(selected.length / size))
  const current = Math.min(Math.max(0, page), pages - 1)
  return { items: selected.slice(current * size, (current + 1) * size), total: selected.length, current, pages }
}
