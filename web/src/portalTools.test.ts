import assert from 'node:assert/strict'
import test from 'node:test'
import { AssistantHost, z } from '@chronoai/nyx-assistant-sdk'
import { registerPortalTools, portalContext } from './portalTools.ts'
import type { Portal } from './portalTools.ts'
import { locales } from './locale.ts'

const guest = { enabled: true, user: null }
const alice = { enabled: true, user: { subject: 'alice', name: 'Alice' } }
function setup() {
  const calls: string[] = []
  let subject: string | null = 'alice'
  const base = { name: 'Example', layout: 'workspace', theme: 'nyx' } as const
  const portal: Portal = {
    page: 'overview', locale: locales[0].code, base, draft: { ...base }, device: 'desktop',
    navigate(page) { portal.page = page },
    language(locale) { portal.locale = locale },
    preview({ layout, theme, device }) {
      portal.page = 'studio'
      portal.draft = { ...base, layout: layout ?? base.layout, theme: theme ?? base.theme }
      portal.device = device ?? portal.device
    },
    reset() { portal.draft = { ...base } },
    download() { calls.push('download') },
    resource(key) { return '/docs/' + key },
    guide() { return 'Published guide' },
    account: async () => alice,
    signIn() { calls.push('show sign-in'); return true },
    async logout(expected) { calls.push('logout ' + expected); return guest },
  }
  const host = new AssistantHost({ async turn() { throw Error('Unexpected service request') } }, () => portalContext(portal))
  const release = registerPortalTools(host, z, () => portal, () => subject)
  const capture = host.captureTools()
  const invoke = (name: string, args: unknown = {}) => capture.invoke(name, args, new AbortController().signal)
  return { portal, calls, invoke, release, capture, owner(value: string | null) { subject = value } }
}

test('Studio and language tools operate on current state and the published catalog', async () => {
  const { invoke, portal, calls, capture, release } = setup()
  assert.equal((await invoke('navigate_page', { page: 'identity' })).ok, true)
  assert.equal(portal.page, 'identity')
  for (const { code } of locales) {
    assert.equal((await invoke('set_language', { locale: code })).ok, true)
    assert.equal(portal.locale, code)
  }
  assert.equal((await invoke('set_language', { locale: 'unregistered' })).ok, false)
  assert.deepEqual(await invoke('studio_preview', { device: 'mobile', layout: 'corporate', theme: 'chronoai' }),
    { ok: true, value: { layout: 'corporate', theme: 'chronoai', device: 'mobile' } })
  assert.deepEqual(await invoke('portal_state'), { ok: true, value: capture.context() })
  assert.equal(JSON.stringify(capture.context()).includes('alice'), false)
  assert.equal((await invoke('studio_export')).ok, true)
  assert.deepEqual(calls, ['download'])
  await invoke('studio_reset')
  assert.deepEqual(portal.draft, portal.base)
  assert.equal((await invoke('portal_resource', { resource: 'https://example.com' })).ok, false)
  assert.deepEqual(await invoke('read_identity_guide'), { ok: true, value: 'Published guide' })
  release()
  assert.equal((await invoke('studio_export')).ok, false)
})

test('account details and logout depend on the verified owner at the time of the call', async () => {
  const { invoke, calls, portal, owner } = setup()
  assert.deepEqual(await invoke('account_status'), { ok: true, value: { ...alice, signedIn: true } })
  portal.account = async () => { owner(null); return alice }
  assert.equal((await invoke('account_status')).ok, false)
  assert.deepEqual(await invoke('account_status'), { ok: true, value: { ...guest, signedIn: true } })
  assert.equal((await invoke('account_action', { action: 'sign_out' })).ok, false)
  assert.equal((await invoke('account_action', { action: 'sign_in' })).ok, true)
  owner('alice')
  assert.equal((await invoke('account_action', { action: 'sign_out' })).ok, true)
  assert.deepEqual(calls, ['show sign-in', 'logout alice'])
})
