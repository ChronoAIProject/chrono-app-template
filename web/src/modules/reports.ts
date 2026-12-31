const path = '/api/v1/agent/tasks'
export const ranges = ['week', 'month', 'all'] as const
export type Range = typeof ranges[number]
export type Submission = { requestId: string; range: Range }
export type Action = 'approve' | 'reject' | 'cancel' | 'run'
export type Command = { id: string; action: Action }
const states = ['pending', 'ready', 'rejected', 'cancelled', 'failed', 'succeeded'] as const
type State = typeof states[number]
type Entry = {
  at: string
  actor: string
  channel: 'browser' | 'proxy' | 'service_account'
  traceId: string
  event: 'created' | 'approved' | 'rejected' | 'cancelled' | 'failed' | 'succeeded'
}
type Usage = { reports: 1; externalUsd: 0 }
export type Report = Submission & {
  id: string
  owner: string
  service: boolean
  mine: boolean
  requiresApproval: boolean
  status: State
  permissions: { review: boolean; run: boolean; cancel: boolean }
  expiresAt: string
  history: Entry[]
  result: { threads: number; replies: number; unanswered: number } | null
  cost?: { estimate: Usage; actual: Usage | null }
}
export type Reports = {
  organizationId: string; approvals: boolean; costs: boolean
  items: Report[]; nextCursor: string | null
}
export type Receipt = { task: Report; replayed: boolean }
export type Problem = 'denied' | 'signIn' | 'accountChanged' | 'conflict' | 'duplicateKey' | 'unavailable' | 'invalid'

export class ReportError extends Error {
  problem: Problem
  trace: string
  constructor(problem: Problem, trace = '') {
    super(problem)
    this.problem = problem
    this.trace = trace
  }
}

const validId = (v: unknown): v is string => typeof v === 'string' && /^[a-f0-9]{24}$/.test(v)
const text = (v: unknown): v is string => typeof v === 'string' && v.length > 0
const count = (v: number) => Number.isSafeInteger(v) && v >= 0
const time = (v: string) => text(v) && Number.isFinite(Date.parse(v))
const usage = (v?: Usage | null) => v?.reports === 1 && v.externalUsd === 0

// Never display an approval or a completed run from an inconsistent history.
function validHistory({ history, owner, service, status, requiresApproval }: Report): boolean {
  if (!Array.isArray(history) || history.length < 1 || history.length > 3) return false
  const traces = new Set<string>()
  let state: State | undefined
  for (const entry of history) {
    if (!entry || !time(entry.at) || !text(entry.traceId) || traces.has(entry.traceId) || !text(entry.actor) ||
      !['browser', 'proxy', 'service_account'].includes(entry.channel)) return false
    traces.add(entry.traceId)
    const byOwner = entry.actor === owner && (entry.channel === 'service_account') === service
    const action = entry.event
    if (action === 'created' && !state && byOwner) state = requiresApproval ? 'pending' : 'ready'
    else if ((action === 'approved' || action === 'rejected') && state === 'pending' &&
      !byOwner && entry.channel !== 'service_account') state = action === 'approved' ? 'ready' : 'rejected'
    else if (action === 'cancelled' && byOwner && (state === 'pending' || state === 'ready')) state = action
    else if ((action === 'succeeded' || action === 'failed') && byOwner && state === 'ready') state = action
    else return false
  }
  return state === status
}

// Reject unexpected capabilities, receipts and usage instead of inventing missing amounts.
function validReport(row: Report, subject: string): boolean {
  if (!validId(row?.id) || !validId(row.requestId) || !ranges.includes(row.range) || !states.includes(row.status)
      || !time(row.expiresAt) || !text(row.owner) || typeof row.service !== 'boolean'
      || row.mine !== (row.owner === subject && !row.service) || typeof row.requiresApproval !== 'boolean') return false
  const access = row.permissions
  if (!access || ![access.review, access.run, access.cancel].every(flag => typeof flag === 'boolean')
    || (access.run && (!row.mine || row.status !== 'ready'))
    || (access.cancel && (!row.mine || !['pending', 'ready'].includes(row.status)))
    || (access.review && (row.mine || row.status !== 'pending' || !row.requiresApproval))) return false
  const { result, cost } = row
  const completed = row.status === 'succeeded'
  if (completed ? !result || !count(result.threads) || !count(result.replies)
    || !count(result.unanswered) || result.unanswered > result.threads : result !== null) return false
  if (cost !== undefined && (!usage(cost?.estimate) || (completed ? !usage(cost.actual) : cost.actual !== null))) return false
  return validHistory(row)
}

export function newSubmission(range: Range): Submission {
  const bytes = crypto.getRandomValues(new Uint8Array(12))
  return { range, requestId: Array.from(bytes, byte => byte.toString(16).padStart(2, '0')).join('') }
}

async function send(subject: string, url: string, body: unknown, signal: AbortSignal, request: typeof fetch) {
  if (!subject) throw new ReportError('signIn')
  const response = await request(url, {
    method: body ? 'POST' : 'GET', credentials: 'same-origin', cache: 'no-store', redirect: 'error', signal,
    headers: { 'X-Chrono-Expected-Subject': encodeURIComponent(subject), Accept: 'application/json',
      ...(body ? { 'Content-Type': 'application/json' } : {}) },
    body: body ? JSON.stringify(body) : undefined,
  })
  const data = await response.json().catch(() => null)
  const trace = response.headers.get('x-request-id') ?? ''
  if (!response.ok) {
    const problem = data?.error === 'account_changed' ? 'accountChanged' : response.status === 401 ? 'signIn'
      : response.status === 403 || response.status === 404 ? 'denied'
      : data?.error === 'request_id_conflict' ? 'duplicateKey' : response.status === 409 ? 'conflict'
      : response.status === 400 || response.status === 422 ? 'invalid' : 'unavailable'
    throw new ReportError(problem, trace)
  }
  return { data, trace }
}

export async function loadReports(subject: string, before: string, signal: AbortSignal,
  request: typeof fetch = fetch): Promise<Reports> {
  if (before && !validId(before)) throw new ReportError('invalid')
  const { data, trace } = await send(subject, path + (before ? '?before=' + before : ''), null, signal, request)
  const page: Reports = data
  if (!text(page?.organizationId) || typeof page.approvals !== 'boolean' || typeof page.costs !== 'boolean'
      || !Array.isArray(page.items) || page.items.length > 20 ||
      !page.items.every(item => validReport(item, subject) && Boolean(item.cost) === page.costs && (item.mine || item.permissions.review))
      || !(page.nextCursor === null || (validId(page.nextCursor) && page.nextCursor !== before))) {
    throw new ReportError('unavailable', trace)
  }
  return page
}

export async function changeReport(subject: string, change: Submission | Command, signal: AbortSignal,
  request: typeof fetch = fetch): Promise<Receipt> {
  const submit = 'requestId' in change
  if (submit ? !validId(change.requestId) || !ranges.includes(change.range)
    : !validId(change.id) || !['approve', 'reject', 'cancel', 'run'].includes(change.action)) throw new ReportError('invalid')
  const { data, trace } = await send(subject, submit ? path : path + '/' + change.id + '/actions',
    submit ? { requestId: change.requestId, range: change.range } : { action: change.action }, signal, request)
  const receipt: Receipt = data
  if (!validReport(receipt?.task, subject) || typeof receipt.replayed !== 'boolean') throw new ReportError('unavailable', trace)
  const { task, replayed } = receipt
  const last = task.history.at(-1)!
  const acknowledged = submit
    ? task.mine && task.requestId === change.requestId && task.range === change.range && (replayed || last.event === 'created')
    : !replayed && task.id === change.id && last.actor === subject && last.channel === 'browser' &&
        (change.action === 'run' ? last.event === 'succeeded' || last.event === 'failed'
          : last.event === { approve: 'approved', reject: 'rejected', cancel: 'cancelled' }[change.action])
  if (!acknowledged) throw new ReportError('unavailable', trace)
  return receipt
}
