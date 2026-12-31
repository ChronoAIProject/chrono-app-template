import test from 'node:test'
import assert from 'node:assert/strict'
import { configFile, isAppConfig, moduleKeys } from './config.ts'
import { errorKey } from './discussions.ts'
import { markRead, readOrganizations, readReceipts, readUpdates, revision, tablePage } from './modules/data.ts'
import { destination, recordVisit } from './modules/metrics.ts'

const app = { name: 'Workspace', layout: 'workspace', theme: 'nyx', permissionNamespace: 'workspace' }
const row = { id: 'id-4', title: 'A thread', ownerType: 'personal', ownerId: 'a:b', visibility: 'private',
  commentCount: 1, updatedAt: '2026-12-20T15:00:05Z', lastReplyAt: '2026-12-21T15:00:05Z' }
const signal = new AbortController().signal

test('workspace pages are independent flags with no arbitrary keys or nested values', () => {
  assert.ok(isAppConfig(app))
  for (const key of moduleKeys) {
    const config = { ...app, modules: { [key]: true } }
    assert.ok(isAppConfig(config))
    assert.deepEqual(JSON.parse(configFile(config)), config)
  }
  for (const modules of [null, [], 'all', { analytics: 'yes' }, { apiKey: true }, { activity: {} }]) {
    assert.equal(isAppConfig({ ...app, modules }), false)
  }
})

test('read state follows the reply revision and only retains 200 markers', () => {
  const seen = markRead([], [row], true)
  assert.deepEqual(readReceipts(JSON.stringify(seen)), [revision(row)])
  assert.deepEqual(markRead(seen, [row, row], true), seen)
  assert.deepEqual(markRead(seen, [row], false), [])
  assert.equal(revision(row), revision({ ...row, updatedAt: '2026-12-23T00:00:00Z' }))
  assert.notEqual(revision(row), revision({ ...row, commentCount: 2 }))
  assert.notEqual(revision(row), revision({ ...row, lastReplyAt: '2026-12-24T12:00:00Z' }))
  for (const raw of ['[null,false]', '{', null, '42']) assert.deepEqual(readReceipts(raw), [])
  const keys = markRead(seen, Array.from({ length: 205 }, (_, i) => ({ ...row, id: String(i) })), true)
  assert.equal(keys.length, 200)
  assert.equal(keys.includes(seen[0]), false)
  assert.ok(keys.at(-1)?.includes('204'))
  assert.doesNotMatch(JSON.stringify(keys), /thread|a:b/i)
})

test('workspace requests pin identity, escape cursors, and reject mismatched or malformed rows', async () => {
  const page = await readUpdates('a:b', '', 'a&b', signal, async (url, init) => {
    assert.equal(url, '/api/v1/threads?space=personal&before=a%26b')
    assert.equal(new Headers(init?.headers).get('X-Chrono-Expected-Subject'), 'a%3Ab')
    assert.equal(init?.cache, 'no-store')
    assert.equal(init?.signal, signal)
    return Response.json({ threads: [row], nextCursor: 'older' })
  })
  assert.equal(page.nextCursor, 'older')
  for (const diff of [{ ownerId: 'other' }, { ownerType: 'organization' }, { visibility: 'internal' },
    { commentCount: -1 }, { lastReplyAt: 'oops' }, { id: '' }]) {
    await assert.rejects(readUpdates('a:b', '', '', signal, async () =>
      Response.json({ threads: [{ ...row, ...diff }], nextCursor: null })))
  }
  await assert.rejects(readUpdates('a:b', '', 'a', signal, async () => Response.json({ threads: [], nextCursor: 'a' })))
  await assert.rejects(readUpdates('', '', '', signal, async () => assert.fail('no subject')))
})

test('organization metadata fails closed on lost membership, changed accounts and denied requests', async () => {
  const actor = { kind: 'browser', subject: 'a:b' }
  const organizations = [{ id: 'org/1', name: 'Design' }]
  const response = { actor, organizations, organizationsUnavailable: false }
  assert.deepEqual(await readOrganizations('a:b', signal, async () => Response.json(response)), organizations)
  for (const changes of [{ actor: null }, { actor: { ...actor, subject: 'b' } }, { organizationsUnavailable: true }]) {
    await assert.rejects(readOrganizations('a:b', signal, async () => Response.json({ ...response, ...changes })))
  }
  const org = { ...row, ownerId: 'org/1', ownerType: 'organization', visibility: 'internal' }
  assert.deepEqual((await readUpdates('a:b', 'org/1', '', signal, async path => {
    assert.equal(path, '/api/v1/threads?space=organization&orgId=org%2F1')
    return Response.json({ threads: [org], nextCursor: null })
  })).threads, [org])
  for (const [status, key] of [[403, 'forbidden'], [401, 'signInRequired'], [404, 'notFound']] as const) {
    await assert.rejects(readUpdates('a:b', 'org/1', '', signal, async () => Response.json({}, { status })),
      err => errorKey(err) === key)
  }
})

test('search before sorting and paging, numeric ordering and a valid empty page', () => {
  const input = [10, 2, 3, 1, 11]
  assert.deepEqual(tablePage(input, n => n > 1, n => 'Thread ' + n, true, 1, 2, 'en'),
    { items: [10, 11], total: 4, current: 1, pages: 2 })
  assert.deepEqual(tablePage(input, () => true, n => n, false, 20, 2, 'zh').items, [1])
  assert.deepEqual(tablePage(input, () => false, n => n, true, 2, 2, 'zh'), { items: [], current: 0, pages: 1, total: 0 })
  assert.deepEqual(input, [10, 2, 3, 1, 11])
})

const qa = 'https://qa.example.org'
const prod = 'https://example.org'
const settings = { VITE_ANALYTICS_ENV: 'qa', VITE_POSTHOG_QA_KEY: 'phc_test_qa',
  VITE_POSTHOG_PRODUCTION_KEY: 'phc_test_prod', VITE_POSTHOG_QA_ORIGIN: qa, VITE_POSTHOG_PRODUCTION_ORIGIN: prod,
  VITE_POSTHOG_REGION: 'eu' }

test('metrics never fall back across origins, credentials, stages or regions, and honor Do Not Track', () => {
  assert.equal(destination({}, qa), null)
  assert.equal(destination(settings, qa, '1'), null)
  assert.equal(destination(settings, prod), null)
  for (const overrides of [{ VITE_ANALYTICS_ENV: 'staging' }, { VITE_POSTHOG_PRODUCTION_KEY: 'phc_test_qa' },
    { VITE_POSTHOG_QA_KEY: 'phx_personal' }, { VITE_POSTHOG_PRODUCTION_ORIGIN: qa }, { VITE_POSTHOG_REGION: 'other' }]) {
    assert.equal(destination({ ...settings, ...overrides }, qa), null)
  }
  for (const origin of ['http://qa.example.org', 'http://localhost.example.org', qa + '/', qa + '/path', 'bad']) {
    assert.equal(destination({ ...settings, VITE_POSTHOG_QA_ORIGIN: origin }, origin), null)
  }
  for (const origin of ['http://localhost:5173', 'http://127.0.0.1:5173', 'http://[::1]:5173']) {
    assert.equal(destination({ ...settings, VITE_POSTHOG_QA_ORIGIN: origin }, origin)?.token, 'phc_test_qa')
  }
  const live = { ...settings, VITE_ANALYTICS_ENV: 'production', VITE_POSTHOG_REGION: 'us' }
  assert.equal(destination(live, prod)?.token, 'phc_test_prod')
  assert.equal(destination(live, qa), null)
  assert.equal(destination({ ...live, VITE_POSTHOG_PRODUCTION_ORIGIN: 'http://localhost' }, 'http://localhost'), null)
})

test('capture requires consent and builds a fixed, credential-free envelope for eligible pages only', async () => {
  const target = destination(settings, qa)
  const blocked = async () => assert.fail('unexpected tracking request')
  await recordVisit(null, 'anon', 'activity', signal, blocked)
  await recordVisit(target, null, 'activity', signal, blocked)
  await recordVisit(target, 'anon', 'analytics', signal, blocked)
  await recordVisit(target, 'anon', 'activity', AbortSignal.abort(), blocked)
  let sent = 0
  await recordVisit(target, 'anon', 'activity', signal, async (url, init) => {
    sent++
    assert.equal(url, 'https://eu.i.posthog.com/i/v0/e/')
    assert.equal(init?.signal, signal)
    assert.equal(init?.method, 'POST')
    assert.equal(init?.cache, 'no-store')
    assert.deepEqual(init?.headers, { 'Content-Type': 'application/json' })
    assert.equal(init?.credentials, 'omit')
    assert.equal(init?.referrerPolicy, 'no-referrer')
    assert.equal(init?.redirect, 'error')
    assert.deepEqual(JSON.parse(String(init?.body)), {
      api_key: 'phc_test_qa', distinct_id: 'anon', event: 'workspace_module_viewed',
      properties: { module: 'activity', environment: 'qa', $process_person_profile: false, $geoip_disable: true },
    })
    return Response.json({ status: 1 })
  })
  assert.equal(sent, 1)
  await assert.rejects(recordVisit(target, 'anon', 'connections', signal, async () => Response.json({}, { status: 400 })))
})

test('a module visit requires a successful HTTP response and an explicit capture receipt', async () => {
  const target = destination(settings, qa)
  const visit = (response: Response) => recordVisit(target, 'anon', 'connections', signal, async () => response)
  await visit(Response.json({ status: 'Ok' }, { status: 202 }))
  await visit(Response.json({ status: 1 }))
  for (const status of [0, false, true, null, '1', 'ok', 'OK', 'Ok ', ['Ok']]) {
    await assert.rejects(visit(Response.json({ status })), /Capture unavailable/)
  }
  for (const response of [Response.json({ status: 'Ok' }, { status: 503 }), new Response(null, { status: 204 }),
    new Response('invalid'), Response.json(null), Response.json({}), Response.json('Ok')]) {
    await assert.rejects(visit(response), /Capture unavailable/)
  }
})
