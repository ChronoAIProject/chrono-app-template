import assert from 'node:assert/strict'
import test from 'node:test'
import { qaTarget, startSession, type Metric, type AppEvent } from './telemetry.ts'

const token = 'phc_test_qa'
const target = qaTarget(token, 'us')
const id = crypto.randomUUID()
const accepted = () => Response.json({ status: 1 })

test('sessions require an explicit QA target, a native platform and a fresh UUID format', () => {
  for (const key of [undefined, '', 'phc_', 'phx_personal', 'phc_a?b', ' phc_test', 'phc_test\n']) {
    assert.equal(qaTarget(key, 'us'), null)
  }
  for (const region of [undefined, 'other', 'https://qa.example.org']) {
    assert.equal(qaTarget(token, region), null)
  }
  assert.equal(startSession(null, 'ios', id), null)
  assert.equal(startSession({ region: 'eu', token: 'phx_bad' }, 'android', id), null)
  assert.equal(startSession(target, 'web', id), null)
  for (const value of ['', 'user@example.org', [id] as unknown as string, '00000000-0000-0000-0000-000000000000']) {
    assert.equal(startSession(target, 'ios', value), null)
  }
})

test('only anonymous QA fields and a sanitized, handled exception leave the device', async () => {
  for (const [region, platform] of [['us', 'ios'], ['eu', 'android']] as const) {
    const calls: unknown[] = []
    const session = startSession(qaTarget(token, region), platform, id, async (url, init) => {
      calls.push({ url, method: init?.method, credentials: init?.credentials, payload: JSON.parse(String(init?.body)) })
      return accepted()
    })
    assert.ok(session)
    const properties = { environment: 'qa', platform, $process_person_profile: false, $geoip_disable: true }
    for (const event of ['settings_opened', 'settings_closed', 'language_changed', '$exception'] as const) {
      assert.equal(await session.track(event), 'accepted')
      assert.deepEqual(calls.shift(), {
        url: 'https://' + region + '.i.posthog.com/i/v0/e/', method: 'POST', credentials: 'omit',
        payload: {
          api_key: token, distinct_id: id, event,
          properties: event === '$exception' ? { ...properties, $exception_list: [{
            type: 'Error', value: 'Sample error', mechanism: { handled: true, synthetic: false },
          }] } : properties,
        },
      })
    }
    assert.equal(calls.length, 0)
  }
})

test('each native performance measurement reports its numeric duration in ms, including zero', async () => {
  const sent: unknown[] = []
  const session = startSession(target, 'ios', id, async (_, init) => {
    sent.push(JSON.parse(String(init?.body)))
    return accepted()
  })
  assert.ok(session)
  for (const [name, value] of [['js_to_first_layout_ms', 0], ['resume_to_frame_ms', 32], ['action_to_frame_ms', 8.4]] as const) {
    assert.equal(await session.measure(name, value), 'accepted')
    assert.deepEqual(sent.shift(), {
      api_key: token, distinct_id: id, event: 'native_performance', properties: {
        environment: 'qa', platform: 'ios', $process_person_profile: false, $geoip_disable: true,
        metric_name: name, metric_value: value,
      },
    })
  }
  assert.equal(sent.length, 0)
})

test('unexpected inputs stay local even when called from untyped JavaScript', async () => {
  let calls = 0
  const session = startSession(target, 'android', id, async () => {
    calls++
    return accepted()
  })
  assert.ok(session)
  for (const event of ['project name', 'native_performance', new Error('private detail'), ['settings_opened']]) {
    assert.equal(await session.track(event as AppEvent), 'skipped')
  }
  assert.equal(await session.measure('email' as Metric, 42), 'skipped')
  for (const value of [NaN, Infinity, -1, '24', { email: 'user@example.org' }]) {
    assert.equal(await session.measure('action_to_frame_ms', value as number), 'skipped')
  }
  assert.equal(calls, 0)
})

test('withdrawal aborts in-flight requests, discards late receipts and prevents new requests', async () => {
  const pending: AbortSignal[] = []
  const session = startSession(target, 'android', id, async (_, init) => {
    if (init?.signal) pending.push(init.signal)
    return accepted()
  })
  assert.ok(session)
  const action = session.track('settings_opened')
  const metric = session.measure('action_to_frame_ms', 20)
  session.stop()
  assert.equal(await action, 'skipped')
  assert.equal(await metric, 'skipped')
  assert.equal(await session.track('$exception'), 'skipped')
  assert.equal(await session.measure('resume_to_frame_ms', 40), 'skipped')
  assert.deepEqual(pending.map(signal => signal.aborted), [true, true])
})

test('a late receipt and frame stay with the revoked session after a new opt-in', async () => {
  const sent: string[] = []
  let finish!: (response: Response) => void
  const delayed = new Promise<Response>(resolve => { finish = resolve })
  const nextId = crypto.randomUUID()
  const request: typeof fetch = async (_, init) => {
    const { distinct_id } = JSON.parse(String(init?.body))
    sent.push(distinct_id)
    return distinct_id === id ? delayed : accepted()
  }
  const previous = startSession(target, 'ios', id, request)
  assert.ok(previous)
  const receipt = previous.track('settings_opened')
  const lateFrame = () => previous.measure('action_to_frame_ms', 50)
  previous.stop()
  previous.stop()
  const current = startSession(target, 'ios', nextId, request)
  assert.ok(current)
  assert.equal(await current.track('$exception'), 'accepted')
  finish(accepted())
  assert.equal(await receipt, 'skipped')
  assert.equal(await lateFrame(), 'skipped')
  assert.deepEqual(sent, [id, nextId])
})

test('network failures and invalid receipts never reject or claim acceptance', async () => {
  for (const reply of [Response.json({ status: 1 }, { status: 404 }), new Response('invalid'),
    Response.json({ status: 'Ok' }, { status: 500 }), Response.json({ status: 'ok' }),
    Response.json({ status: 0 }), Response.json({ status: '1' }), Response.json(null), undefined]) {
    const session = startSession(target, 'android', id, async () => {
      if (!reply) throw new Error('offline')
      return reply
    })
    assert.ok(session)
    assert.equal(await session.track('$exception'), 'failed')
  }
})

test('the capture endpoint also acknowledges actions, errors and measurements with Ok', async () => {
  const session = startSession(target, 'ios', id, async () => Response.json({ status: 'Ok' }))
  assert.ok(session)
  assert.equal(await session.track('settings_opened'), 'accepted')
  assert.equal(await session.track('$exception'), 'accepted')
  assert.equal(await session.measure('action_to_frame_ms', 24), 'accepted')
  session.stop()
  assert.equal(await session.track('language_changed'), 'skipped')
})
