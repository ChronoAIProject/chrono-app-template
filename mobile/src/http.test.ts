import assert from 'node:assert/strict'
import { once } from 'node:events'
import { createServer } from 'node:http'
import test from 'node:test'
import { androidTransport, requestJson } from './http.ts'

const validate = (value: unknown): value is number => typeof value === 'number'
const read = { validate, retries: 2 } as const
const url = 'https://example.invalid/queue'

test('a missing Android module cannot fall back to a replaying transport', async t => {
  const fallback = t.mock.method(globalThis, 'fetch', async () => Response.json(42))
  const unavailable = androidTransport(null)
  assert.equal(unavailable, null)
  assert.deepEqual(await requestJson(url, { method: 'POST', body: 1, validate }, unavailable),
    { ok: false, kind: 'invalid-request' })
  assert.deepEqual(await requestJson(url, read, unavailable), { ok: false, kind: 'invalid-request' })
  assert.equal(fallback.mock.callCount(), 0)
})

test('Android delivers only the remaining deadline and releases the completed request', async t => {
  let now = 0
  t.mock.method(performance, 'now', () => now)
  const events: unknown[] = []
  const transport = androidTransport({
    PendingRequest: class {
      constructor(...args: unknown[]) { events.push(args) }
      async send() { return { status: 200, body: '42' } }
      cancel() { events.push('cancel') }
      release() { events.push('release') }
    },
  })
  const owner = new AbortController()
  const body = { toJSON() { now += 30; return { count: 1 } } }
  const result = await requestJson(url, { method: 'POST', body, timeoutMs: 50, signal: owner.signal, validate }, transport)
  owner.abort()
  assert.deepEqual(result, { ok: true, status: 200, data: 42 })
  assert.deepEqual(events, [[url, '{"count":1}', 20], 'release'])
})

test('Android GET surfaces the first status, honors zero Retry-After and only retries on opt-in', async () => {
  for (const [status, retryAfter, retries, count] of [
    [408, null, 0, 1], [503, '0', 0, 1], [503, '0', 2, 1], [408, null, 2, 3], [503, null, 1, 2],
  ] as const) {
    const bodies: unknown[] = []
    let released = 0
    const transport = androidTransport({
      PendingRequest: class {
        constructor(_url: string, body: string | null) { bodies.push(body) }
        async send() {
          if (bodies.length === 2 && status === 503) return { status: 200, body: '42' }
          return { status, body: null, retryAfter }
        }
        cancel() {}
        release() { released++ }
      },
    })
    const result = await requestJson(url, { validate, retries }, transport)
    assert.deepEqual(result, count === 2 ? { ok: true, status: 200, data: 42 } : { ok: false, kind: 'http', status })
    assert.deepEqual(bodies, Array(count).fill(null))
    assert.equal(released, count)
  }
})

test('Android cancellation stops the native call and discards its late reply', async () => {
  const owner = new AbortController()
  const events: string[] = []
  const transport = androidTransport({
    PendingRequest: class {
      async send() {
        owner.abort()
        return { status: 200, body: '42' }
      }
      cancel() { events.push('cancel') }
      release() { events.push('release') }
    },
  })
  const result = await requestJson(url, { method: 'POST', body: 1, signal: owner.signal, validate }, transport)
  assert.deepEqual(result, { ok: false, kind: 'cancelled' })
  assert.deepEqual(events, ['cancel', 'release'])
})

test('a real GET recovers from 503 and a POST is sent only once', async t => {
  const calls: string[] = []
  const server = createServer((req, res) => {
    calls.push(String(req.method))
    res.writeHead(calls.length === 2 ? 200 : 503, { 'Content-Type': 'application/json' })
    res.end('42')
  })
  server.listen(0, '127.0.0.1')
  t.after(() => { server.close() })
  await once(server, 'listening')
  const address = server.address()
  assert.ok(address && typeof address !== 'string')
  const endpoint = 'http://127.0.0.1:' + address.port
  assert.deepEqual(await requestJson(endpoint, read), { ok: true, status: 200, data: 42 })
  const post = await requestJson(endpoint, { method: 'POST', body: { count: 1 }, validate })
  assert.deepEqual(post, { ok: false, kind: 'http', status: 503 })
  assert.deepEqual(calls, ['GET', 'GET', 'POST'])
})

for (const status of [307, 308]) {
  test(`a ${status} cannot replay the POST at the redirect destination`, async t => {
    const received: string[] = []
    const server = createServer(async (req, res) => {
      let body = ''
      for await (const chunk of req) body += chunk
      received.push(`${req.method} ${req.url} ${body}`)
      if (req.url === '/write') res.writeHead(status, { Location: '/target' }).end()
      else res.end('42')
    })
    server.listen(0, '127.0.0.1')
    t.after(() => { server.close() })
    await once(server, 'listening')
    const address = server.address()
    assert.ok(address && typeof address !== 'string')
    const result = await requestJson(`http://127.0.0.1:${address.port}/write`, {
      method: 'POST', body: { count: 1 }, validate,
    })
    assert.deepEqual(received, ['POST /write {"count":1}'])
    assert.deepEqual(result, { ok: false, kind: 'http', status })
  })
}

test('cancellation or expiry during serialization prevents any send', async t => {
  let now = 0
  t.mock.method(performance, 'now', () => now)
  let calls = 0
  for (const kind of ['cancelled', 'timeout']) {
    const owner = new AbortController()
    const body = { toJSON() {
      if (kind === 'cancelled') owner.abort()
      else now += 50
      return 1
    } }
    const result = await requestJson(url, { method: 'POST', body, validate, signal: owner.signal, timeoutMs: 50 },
      async () => { calls++; return Response.json(1) })
    assert.deepEqual(result, { ok: false, kind })
  }
  assert.equal(calls, 0)
})

test('synchronous decoding and validation cannot outrun the deadline timer', async t => {
  let now = 0
  t.mock.method(performance, 'now', () => now)
  for (const phase of ['decode', 'validate']) {
    let checks = 0
    const result = await requestJson(url, {
      timeoutMs: 50,
      validate(value): value is number {
        checks++
        now += 50
        return validate(value)
      },
    }, async () => {
      const response = Response.json(42)
      response.json = async () => {
        if (phase === 'decode') now += 50
        return 42
      }
      return response
    })
    assert.deepEqual(result, { ok: false, kind: 'timeout' })
    assert.equal(checks, phase === 'decode' ? 0 : 1)
  }
})

test('an error response is stopped before retry and the retry gets a live signal', async () => {
  const signals: AbortSignal[] = []
  const atStart: boolean[][] = []
  const result = await requestJson(url, read, async (_, init) => {
    if (init?.signal) signals.push(init.signal)
    atStart.push(signals.map(signal => signal.aborted))
    return signals.length === 1 ? new Response('busy', { status: 503 }) : Response.json(42)
  })
  assert.deepEqual(result, { ok: true, status: 200, data: 42 })
  assert.deepEqual(atStart, [[false], [true, false]])
})

test('cancelling inside validation discards even a valid result', async () => {
  const owner = new AbortController()
  const result = await requestJson(url, {
    signal: owner.signal,
    validate(value): value is number {
      owner.abort()
      return validate(value)
    },
  }, async () => Response.json(42))
  assert.deepEqual(result, { ok: false, kind: 'cancelled' })
})

test('network failures exhaust the opt-in GET budget without exposing raw errors', async () => {
  let attempts = 0
  const offline = async () => {
    attempts++
    throw new TypeError('private network details')
  }
  const failure = { ok: false, kind: 'network' }
  assert.deepEqual(await requestJson(url, { validate }, offline), failure)
  assert.equal(attempts, 1)
  assert.deepEqual(await requestJson(url, read, offline), failure)
  assert.equal(attempts, 4)
  const write = { ...read, method: 'POST', body: {} } as const
  assert.deepEqual(await requestJson(url, write, offline), failure)
  assert.equal(attempts, 5)
})

test('client errors, rate limits and server-directed delays never trigger automatic retries', async () => {
  for (const status of [400, 401, 404, 429, 503]) {
    let calls = 0
    const result = await requestJson(url, read, async () => {
      calls++
      const headers = new Headers()
      if (status === 503) headers.set('Retry-After', '120')
      return new Response('private response', { status, headers })
    })
    assert.deepEqual(result, { ok: false, kind: 'http', status })
    assert.equal(calls, 1)
  }
})

test('malformed JSON and valid JSON with the wrong shape stop before retry', async () => {
  for (const data of ['{', '{"id":1}']) {
    let calls = 0
    const result = await requestJson(url, read, async () => {
      calls++
      return new Response(data)
    })
    assert.deepEqual(result, { ok: false, kind: 'invalid-response', status: 200 })
    assert.equal(calls, 1)
  }
})

test('a total timeout also interrupts a stalled body and cancels transport', { timeout: 2000 }, async () => {
  const signals: AbortSignal[] = []
  const result = await requestJson(url, { ...read, timeoutMs: 25 }, async (_, init) => {
    if (init?.signal) signals.push(init.signal)
    const response = new Response()
    response.json = () => new Promise(() => {})
    return response
  })
  assert.deepEqual(result, { ok: false, kind: 'timeout' })
  assert.deepEqual(signals.map(s => s.aborted), [true])
})

test('cancellation before send or during backoff prevents another request', async () => {
  const owner = new AbortController()
  let calls = 0
  const offline = async () => {
    calls++
    setTimeout(() => owner.abort(), 5)
    throw new TypeError('offline')
  }
  const options = { ...read, signal: owner.signal }
  for (let i = 0; i < 2; i++) {
    assert.deepEqual(await requestJson(url, options, offline), { ok: false, kind: 'cancelled' })
  }
  assert.equal(calls, 1)
})

test('invalid budgets and unserializable data never reach the transport', async () => {
  let calls = 0
  const transport = async () => {
    calls++
    return Response.json(1)
  }
  for (const options of [{ ...read, timeoutMs: -1 }, { ...read, retries: Infinity },
    { method: 'POST' as const, validate, body: { count: 1n } }]) {
    assert.deepEqual(await requestJson(url, options, transport), { ok: false, kind: 'invalid-request' })
  }
  assert.equal(calls, 0)
})

test('retries share a deadline even when fetch ignores the cancellation signal', { timeout: 2000 }, async () => {
  let calls = 0
  const options = { ...read, timeoutMs: 40 }
  const delayed = await requestJson(url, options, async () => {
    calls++
    return new Response(null, { status: 504 })
  })
  assert.deepEqual(delayed, { ok: false, kind: 'timeout' })
  assert.equal(calls, 1)
  const stalled = await requestJson(url, options, () => new Promise<Response>(() => {}))
  assert.deepEqual(stalled, { ok: false, kind: 'timeout' })
})

test('a late body after cancellation cannot update a departed screen', async () => {
  const owner = new AbortController()
  let validations = 0
  const options = {
    signal: owner.signal,
    validate: (value: unknown): value is number => {
      validations++
      return typeof value === 'number'
    },
  }
  const result = await requestJson(url, options, async () => {
    const response = new Response()
    response.json = async () => {
      owner.abort()
      return 12
    }
    return response
  })
  assert.deepEqual(result, { ok: false, kind: 'cancelled' })
  assert.equal(validations, 0)
})
