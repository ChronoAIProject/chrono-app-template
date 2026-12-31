import assert from 'node:assert/strict'
import test from 'node:test'
import { changeReport, loadReports, newSubmission, ReportError } from './modules/reports.ts'
import type { Report, Reports } from './modules/reports.ts'
import { recordVisit } from './modules/metrics.ts'

const signal = new AbortController().signal
const subject = 'user:example'
const task: Report = {
  id: '1234567890abcdef00000001', requestId: '0'.repeat(24), owner: subject, mine: true, service: false,
  range: 'week', requiresApproval: true, status: 'pending', expiresAt: '2027-01-13T00:00:00Z',
  permissions: { review: false, run: false, cancel: true },
  history: [{ event: 'created', actor: subject, channel: 'proxy', traceId: 'abc', at: '2026-12-14T00:00:00Z' }],
  result: null, cost: { estimate: { reports: 1, externalUsd: 0 }, actual: null },
}
const page: Reports = { items: [task], organizationId: 'team', approvals: true, costs: true, nextCursor: null }

test('creating with the same request key reuses the receipt and only sends the allowed fields', async () => {
  const input = newSubmission('week')
  assert.match(input.requestId, /^[a-f0-9]{24}$/)
  assert.notEqual(input.requestId, newSubmission('week').requestId)
  let calls = 0
  const transport: typeof fetch = async (url, init) => {
    assert.equal(url, '/api/v1/agent/tasks')
    assert.equal(new Headers(init?.headers).get('X-Chrono-Expected-Subject'), encodeURIComponent(subject))
    assert.equal(init?.method, 'POST')
    assert.equal(init?.credentials, 'same-origin')
    assert.equal(init?.redirect, 'error')
    assert.deepEqual(JSON.parse(String(init?.body)), input)
    if (++calls === 1) throw new Error('disconnected')
    return Response.json({ task: { ...task, ...input }, replayed: true })
  }
  const change = { ...input, organizationId: 'wrong', session: 'hidden' }
  await assert.rejects(changeReport(subject, change, signal, transport), /disconnected/)
  assert.equal(calls, 1)
  const replay = await changeReport(subject, change, signal, transport)
  assert.equal(replay.replayed, true)
  assert.equal(calls, 2)
})

test('list pins account, validates ownership and refuses inconsistent permissions, costs, scope or cursor', async () => {
  assert.deepEqual(await loadReports(subject, task.id, signal, async (url, init) => {
    assert.equal(url, '/api/v1/agent/tasks?before=' + task.id)
    assert.equal(init?.cache, 'no-store')
    assert.equal(init?.signal, signal)
    return Response.json(page)
  }), page)
  const reject = async (diff: object) => assert.rejects(loadReports(subject, '', signal,
    async () => Response.json({ ...page, ...diff })), /unavailable/)
  for (const change of [{ owner: 'other' }, { service: true }, { permissions: { ...task.permissions, review: true } },
    { status: 'succeeded' }, { result: { threads: 2, replies: 1, unanswered: 1 } }, { id: 'bogus' },
    { cost: { ...task.cost, actual: { reports: 1, externalUsd: 0 } } }, { history: [] }]) {
    await reject({ items: [{ ...task, ...change }] })
  }
  await reject({ nextCursor: 'bad' })
  await reject({ costs: false })
  await reject({ organizationId: '' })
  const without = { ...page, costs: false, items: [{ ...task, cost: undefined }] }
  assert.ok(!(await loadReports(subject, '', signal, async () => Response.json(without))).items[0].cost)
  const review = { ...task, owner: 'other', mine: false, history: [{ ...task.history[0], actor: 'other' }],
    permissions: { review: true, run: false, cancel: false } }
  const queue = await loadReports(subject, '', signal, async () => Response.json({ ...page, items: [review] }))
  assert.equal(queue.items[0].permissions.review, true)
  const noCall = async () => assert.fail('unexpected request')
  await assert.rejects(loadReports('', '', signal, noCall), /signIn/)
  await assert.rejects(loadReports(subject, '../', signal, noCall), /invalid/)
})

test('actions cannot change endpoints, retry automatically or return an unrelated receipt', async () => {
  const run = { id: task.id, action: 'run' } as const
  const done = { ...task, status: 'succeeded', permissions: { run: false, review: false, cancel: false },
    history: [task.history[0], { ...task.history[0], event: 'approved', actor: 'reviewer', traceId: 'd' },
      { ...task.history[0], event: 'succeeded', traceId: 'e', channel: 'browser' }],
    result: { threads: 8, replies: 2, unanswered: 6 }, cost: { ...task.cost, actual: task.cost?.estimate } }
  const ok = await changeReport(subject, run, signal, async (url, init) => {
    assert.equal(url, '/api/v1/agent/tasks/' + task.id + '/actions')
    assert.equal(init?.body, '{"action":"run"}')
    return Response.json({ task: done, replayed: false })
  })
  assert.equal(ok.task.result?.unanswered, 6)
  const noCall = async () => assert.fail('invalid command reached transport')
  await assert.rejects(changeReport(subject, { ...run, id: '../' }, signal, noCall), /invalid/)
  for (const diff of [{ id: 'a'.repeat(24) }, { result: null }, { cost: task.cost }]) {
    await assert.rejects(changeReport(subject, run, signal,
      async () => Response.json({ task: { ...done, ...diff }, replayed: false })), /unavailable/)
  }
  await recordVisit({ stage: 'qa', token: 'phc_fake', endpoint: 'https://example.org' }, 'random', 'tasks', signal, noCall)
})

test('denials, stale accounts, conflicts and outages retain only the server trace and safe reason', async () => {
  for (const [status, code, problem] of [[401, '', 'signIn'], [403, '', 'denied'], [404, '', 'denied'],
    [409, 'account_changed', 'accountChanged'], [409, 'task_conflict', 'conflict'],
    [409, 'request_id_conflict', 'duplicateKey'], [503, '', 'unavailable']] as const) {
    await assert.rejects(loadReports(subject, '', signal, async () =>
      Response.json({ error: code, detail: 'secret' }, { status, headers: { 'x-request-id': 'trace-1' } })),
    (error: unknown) => error instanceof ReportError && error.problem === problem && error.trace === 'trace-1'
      && !JSON.stringify(error).includes('secret'))
  }
})

test('a status must match its command and independent review history before showing success', async () => {
  const origin = task.history[0]
  const approved = { ...origin, event: 'approved', actor: 'admin', traceId: 'second', channel: 'browser' }
  const ready = { ...task, status: 'ready', permissions: { ...task.permissions, run: true }, history: [origin, approved] }
  const load = (row: object) => loadReports(subject, '', signal, async () => Response.json({ ...page, items: [row] }))
  for (const history of [[origin], [approved, origin], [origin, { ...approved, actor: subject }],
    [origin, { ...approved, channel: 'service_account' }]]) {
    await assert.rejects(load({ ...ready, history }), /unavailable/)
  }
  assert.equal((await load(ready)).items[0].status, 'ready')
  const receipt = async () => Response.json({ task: ready, replayed: false })
  await assert.rejects(changeReport(subject, { id: task.id, action: 'run' }, signal, receipt), /unavailable/)
  const reviewed = { ...ready, mine: false, permissions: { review: false, cancel: false, run: false } }
  const review = (actor: string, action: 'approve' | 'reject') => changeReport(actor, { id: task.id, action },
    signal, async () => Response.json({ task: reviewed, replayed: false }))
  assert.equal((await review('admin', 'approve')).task.status, 'ready')
  await assert.rejects(review('admin', 'reject'), /unavailable/)
  await assert.rejects(review('other', 'approve'), /unavailable/)
  const cancelled = { ...ready, status: 'cancelled', permissions: reviewed.permissions,
    history: [...ready.history, { ...origin, event: 'cancelled', traceId: 'third', channel: 'browser' }] }
  assert.equal((await load(cancelled)).items[0].status, 'cancelled')
})
