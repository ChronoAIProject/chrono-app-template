import assert from 'node:assert/strict'
import test from 'node:test'
import { createReporter, monitorPerformance, platform } from './modules/performance.ts'
import { createConsentIssuer, destination, recordVisit } from './modules/metrics.ts'

const origin = 'http://127.0.0.1:5197'
const target = destination({ VITE_ANALYTICS_ENV: 'qa', VITE_POSTHOG_REGION: 'eu',
  VITE_POSTHOG_QA_ORIGIN: origin, VITE_POSTHOG_QA_KEY: 'phc_test_qa' }, origin)!
const id = crypto.randomUUID()
const signal = new AbortController().signal
const example = { name: 'CLS', value: 0, rating: 'good' } as const

for (const nextSubject of ['alice', 'bob']) {
  const reason = nextSubject === 'alice' ? 'withdrawal' : 'account change'
  test(`a delayed import cannot hand performance to another consent after ${reason}`, async () => {
    const pending = Promise.withResolvers<void>()
    const started: string[] = []
    let loads = 0
    const issue = createConsentIssuer(async () => {
      loads++
      await pending.promise
      return (_, session) => { started.push(session) }
    })
    const controller = new AbortController()
    const first = issue('alice')
    const loading = first.startPerformance(target, controller.signal, assert.fail)
    assert.equal(loads, 1)
    controller.abort()
    const next = issue(nextSubject)
    assert.notEqual(next.id, first.id)
    pending.resolve()
    await loading
    await next.startPerformance(target, signal, assert.fail)
    assert.deepEqual(started, [])
    assert.equal(loads, 1)
    const visits: string[] = []
    await recordVisit(target, next.id, 'connections', signal, async (_, init) => {
      visits.push(JSON.parse(String(init?.body)).distinct_id)
      return Response.json({ status: 1 })
    })
    assert.deepEqual(visits, [next.id])
  })
}

test('effect replay keeps the first consent eligible and a new document starts fresh', async () => {
  const started: string[] = []
  const load = async () => (_: typeof target, session: string) => { started.push(session) }
  const first = createConsentIssuer(load)(null)
  const controller = new AbortController()
  const loading = first.startPerformance(target, controller.signal, assert.fail)
  controller.abort()
  await Promise.all([loading, first.startPerformance(target, signal, assert.fail)])
  assert.deepEqual(started, [first.id])
  const refreshed = createConsentIssuer(load)(null)
  assert.notEqual(refreshed.id, first.id)
  assert.deepEqual(started, [first.id])
  await refreshed.startPerformance(target, signal, assert.fail)
  assert.deepEqual(started, [first.id, refreshed.id])
})

test('classifies the OS locally, including iPads and touch emulation on desktop', () => {
  assert.equal(platform('iPhone', 5), 'ios')
  assert.equal(platform('Macintosh', 5), 'ios')
  assert.equal(platform('Macintosh', 0), 'other')
  assert.equal(platform('Macintosh Chrome/160.0.0.0 Safari/537.36', 5), 'other')
  assert.equal(platform('Linux Android 16', 5), 'android')
})

test('sends only measured scalars with the anonymous ID, including genuine zeroes', async () => {
  const calls: string[] = []
  for (const name of ['LCP', 'INP', 'CLS', 'FCP', 'TTFB'] as const) {
    const report = createReporter(target, id, 'android', signal, async (url, init) => {
      assert.equal(url, 'https://eu.i.posthog.com/i/v0/e/')
      assert.equal(init?.method, 'POST')
      assert.equal(init?.keepalive, true)
      assert.equal(init?.referrerPolicy, 'no-referrer')
      assert.equal(init?.credentials, 'omit')
      assert.equal(init?.redirect, 'error')
      assert.equal(init?.signal, signal)
      assert.deepEqual(JSON.parse(String(init?.body)), {
        api_key: 'phc_test_qa', distinct_id: id, event: 'web_vital', properties: {
          metric_name: name, metric_value: 0, metric_rating: 'good', platform: 'android', revision: 1,
          environment: 'qa', $process_person_profile: false, $geoip_disable: true,
        },
      })
      calls.push(name)
      return Response.json({ status: 'Ok' })
    })
    const reading = { ...example, name, entries: [{ url: 'private' }], title: 'private', distinct_id: 'account' }
    await report(reading)
  }
  assert.deepEqual(calls, ['LCP', 'INP', 'CLS', 'FCP', 'TTFB'])
})

test('deduplicates per metric, keeps revisions in measurement order, and stops after revocation', async () => {
  const controller = new AbortController()
  const readings: unknown[] = []
  const report = createReporter(target, id, 'ios', controller.signal, async (_, init) => {
    const { metric_name, metric_value, revision } = JSON.parse(String(init?.body)).properties
    readings.push([metric_name, metric_value, revision])
    return Response.json({ status: 1 })
  })
  assert.deepEqual(readings, [])
  for (const value of [0, 0, .1, .09, .09]) await report({ ...example, value })
  await report({ name: 'INP', value: 390, rating: 'needs-improvement' })
  controller.abort()
  await report({ ...example, value: .3 })
  assert.deepEqual(readings, [['CLS', 0, 1], ['CLS', .1, 2], ['CLS', .09, 3], ['INP', 390, 1]])
})

test('discards invalid or anonymous-ID-free readings, including a late import after revocation', async () => {
  const block = async () => assert.fail('unexpected request')
  const report = createReporter(target, id, 'other', signal, block)
  for (const change of [{ value: Infinity }, { value: NaN }, { value: -1 },
    { name: 'custom' }, { rating: 'headline' }]) await report({ ...example, ...change } as typeof example)
  await createReporter(target, 'account', 'ios', signal, block)(example)
  await createReporter(target, id, 'user-agent' as 'ios', signal, block)(example)
  monitorPerformance(target, id, AbortSignal.abort(), block)
})

test('distinguishes HTTP, transport and ingestion errors from acceptance', async () => {
  for (const request of [async () => Response.json({ status: 0 }), async () => Response.json({}, { status: 503 }),
    async () => Response.json({ status: 'ok' }), async () => Response.json({ status: 'Ok' }, { status: 400 }),
    async () => new Response('invalid'), async () => { throw new Error('offline') }]) {
    await assert.rejects(createReporter(target, id, 'ios', signal, request)(example))
  }
})
