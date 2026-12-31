import assert from 'node:assert/strict'
import test from 'node:test'
import { accountSteps, updateBrowserAccount, authNotice, cliServicePrompt, requestSession, signInHref } from './account.ts'

import en from './messages/en/account.json' with { type: 'json' }
import zh from './messages/zh/account.json' with { type: 'json' }

const signedIn = { enabled: true, user: { subject: 'person-1', name: 'Ada' } }
const signedOut = { enabled: true, user: null }

test('the sign-in entry uses the same-origin OAuth endpoint in the selected locale', () => {
  for (const locale of ['en', 'zh', 'pt-BR']) {
    assert.equal(signInHref(locale), '/api/auth/nyxid/login?lang=' + locale)
  }
})

test('a failed session read retains only the display identity until the next confirmed response', async () => {
  let state = updateBrowserAccount({ session: null }, signedIn)
  const unavailable = async () => new Response(null, { status: 503 })
  await assert.rejects(requestSession('session', undefined, unavailable), /503/)
  state = updateBrowserAccount(state, 'unavailable')
  assert.equal(state.session, null)
  assert.equal(state.displayIdentity, 'Ada')
  assert.equal(updateBrowserAccount(state, 'unavailable').displayIdentity, 'Ada')
  assert.deepEqual(updateBrowserAccount(state, signedIn).session, signedIn)

  const switched = updateBrowserAccount(state, 'changed')
  assert.equal(switched.session, null)
  assert.equal(switched.displayIdentity, undefined)
  assert.equal(updateBrowserAccount(switched, 'unavailable').displayIdentity, undefined)
  assert.equal(switched.lastConfirmedSubject, 'person-1')
  const bob = { enabled: true, user: { subject: 'person-2', name: null } }
  const next = updateBrowserAccount(switched, bob)
  assert.equal(next.lastConfirmedSubject, 'person-2')
  assert.equal(next.displayIdentity, 'person-2')
  assert.deepEqual(next.session, bob)

  const guest = updateBrowserAccount(next, signedOut)
  assert.deepEqual(guest.session, signedOut)
  assert.equal(guest.displayIdentity, undefined)
  assert.equal(guest.lastConfirmedSubject, undefined)
})

test('the session endpoint supplies the account when sign-in is enabled', async () => {
  for (const state of [signedIn, { ...signedIn, hostedNyxID: true }, { ...signedIn, user: { subject: 'person-1', name: null } }, signedOut, { enabled: false, user: null }]) {
    const result = await requestSession('session', undefined, async (url, init) => {
      assert.equal(url, '/api/auth/nyxid/session')
      assert.equal(init?.method, 'GET')
      assert.equal(init?.credentials, 'same-origin')
      assert.equal(init?.cache, 'no-store')
      return Response.json(state)
    })
    assert.deepEqual(result, state)
  }
})

test('logout posts to the same-origin API and checks that the session ended', async () => {
  const result = await requestSession('logout', undefined, async (url, init) => {
    assert.equal(url, '/api/auth/nyxid/logout')
    assert.equal(init?.method, 'POST')
    assert.equal(init?.credentials, 'same-origin')
    assert.equal(init?.body, undefined)
    return Response.json(signedOut)
  })
  assert.deepEqual(result, signedOut)
  await assert.rejects(requestSession('logout', undefined, async () => Response.json(signedIn)))
})

test('unavailable or malformed responses never appear as signed out', async () => {
  for (const payload of [null, {}, { enabled: false, user: signedIn.user }, { enabled: true, user: {} }]) {
    await assert.rejects(requestSession('session', undefined, async () => Response.json(payload)))
  }
  await assert.rejects(requestSession('session', undefined, async () => new Response(null, { status: 503 })), /503/)
})

test('only fixed provider outcomes reach the browser message', () => {
  for (const code of ['cancelled', 'unavailable', 'failed', 'serviceSignIn', 'serviceUnavailable']) assert.equal(authNotice(code), code)
  for (const marker of [null, 'anything from a query', 'constructor']) assert.equal(authNotice(marker), '')
})

test('assistant account calls bind the request to the verified subject', async () => {
  for (const action of ['session', 'logout'] as const) {
    await requestSession(action, undefined, async (_, init) => {
      assert.equal(new Headers(init?.headers).get('X-Chrono-Expected-Subject'), 'Ada%2F%E7%94%B2')
      return Response.json(signedOut)
    }, 'Ada/甲')
  }
})

test('CLI prompts use the current deployment and choose its supported connection flow in both languages', () => {
  for (const copy of [en, zh]) {
    const origin = 'https://tenant.example'
    const catalog = cliServicePrompt(copy, origin, { id: 'catalog-42', catalogSlug: 'tenant-forum' })
    const shared = cliServicePrompt(copy, origin, { id: 'shared-7' })
    assert.ok(catalog && shared)
    for (const prompt of [catalog, shared]) {
      assert.deepEqual(prompt.match(/https?:\/\/[^\s]+/g)?.[0], origin)
      assert.ok(prompt.includes('command -v nyxid'))
      assert.ok(prompt.includes('nyxid service list --output json'))
      assert.ok(prompt.includes('api/v1/me'))
      assert.doesNotMatch(prompt, /\{(?:origin|id|slug)\}/)
    }
    assert.ok(catalog.includes('catalog-42'))
    assert.ok(catalog.includes('nyxid connect tenant-forum'))
    assert.ok(shared.includes('shared-7'))
    assert.ok(!shared.includes('nyxid connect'))
  }
})


test('a public HTTPS deployment can be added personally with or without an existing shared identity', () => {
  const origin = 'https://public.example:8443'
  const add = 'nyxid service add --custom --terminal --slug "$PUBLIC_SLUG" --label "https://public.example:8443 (public)" --auth-method none --endpoint-url "https://public.example:8443" --openapi-spec-url "https://public.example:8443/api/nyxid/openapi.json" --output json'
  for (const copy of [en, zh]) {
    assert.equal(cliServicePrompt(copy, 'http://localhost:5173'), null)
    for (const service of [undefined, { id: 'shared-7' }]) {
      const prompt = cliServicePrompt(copy, origin, service)
      assert.ok(prompt)
      assert.deepEqual(prompt.split('\n').filter(line => line.startsWith('nyxid service add ')), [add])
      assert.ok(prompt.includes('nyxid proxy request <slug> api/app --via-service <connection-id>'))
      assert.ok(prompt.includes('nyxid mcp discover --output json'))
      assert.equal(prompt.includes('api/v1/me'), Boolean(service))
    }
    const catalog = cliServicePrompt(copy, origin, { id: 'catalog-id', catalogSlug: 'example' })
    assert.ok(catalog)
    assert.deepEqual(catalog.split('\n').filter(line => line.startsWith('nyxid service add ')), [])
  }
})

test('separates browser access, service configuration and unverified key grants', () => {
  const app = { assistant: true, agentService: { id: 'site', catalogSlug: 'site' } }
  const signedIn = { enabled: true, hostedNyxID: true, user: { name: 'Guest', subject: 'user' } }
  assert.deepEqual(accountSteps(signedIn, false, false, app), { browser: 'ready', service: 'configured', key: 'verifyKey' })
  assert.equal(accountSteps({ ...signedIn, user: null }, false, false, app).service, 'needsLogin')
  assert.equal(accountSteps({ ...signedIn, hostedNyxID: false }, false, false, app).service, 'hostedRequired')
  assert.equal(accountSteps(signedIn, true, false, app).browser, 'needsReview')
  assert.equal(accountSteps(signedIn, false, true, app).browser, 'checkingStatus')
  assert.equal(accountSteps(null, false, false, null).service, 'checkingStatus')
  assert.deepEqual(accountSteps({ enabled: false, user: null }, false, false, {}), {
    browser: 'unconfigured', service: 'setupNeeded', key: 'optional',
  })
  assert.equal(accountSteps(null, false, false, { agentService: { id: 'org' } }).service, 'shared')
})
