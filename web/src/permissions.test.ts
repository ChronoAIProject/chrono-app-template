import assert from 'node:assert/strict'
import test from 'node:test'
import { invalidatesEditor, reviewPermissionDraft, conditionBranches, checkManagementAccess, requestClaimOptions, requestPermissions, siteClaimValues, validClaimValue } from './permissions.ts'

const subject = 'user:管理'
const signal = new AbortController().signal
const review = {
  id: 'review', defaultRoles: ['admin'], roles: [], overridden: true,
  defaultAgentRoles: [], agentRoles: [], agentRolesOverridden: false,
  serviceAccountScope: 'app:review', serviceAccountSubjects: [],
}
const policy = {
  organizationId: 'org-a', currentRole: 'admin', roles: ['admin', 'member', 'viewer'],
  revision: 2, subject, actions: [review],
}

test('navigation requires a live administrator policy for the requested subject', async () => {
  const response = (data: unknown, status = 200) => async () => Response.json(data, { status })
  assert.equal(await checkManagementAccess(subject, signal, response(policy)), true)
  for (const read of [
    response({ ...policy, subject: 'another account' }),
    response({ ...policy, currentRole: 'member' }),
    response({ ...policy, currentRole: 'viewer' }),
    response({ subject, currentRole: 'admin' }),
    response({}, 401), response({}, 403), response({}, 404), response({}, 503),
    async () => { throw new TypeError('Failed to fetch') },
  ]) {
    assert.equal(await checkManagementAccess(subject, signal, read), false)
  }
  const obsolete = new AbortController()
  assert.equal(await checkManagementAccess(subject, obsolete.signal, async () => {
    obsolete.abort()
    return Response.json(policy)
  }), false)
})

test('reads current effective roles and allows an empty rule to deny every role', async () => {
  const result = await requestPermissions(subject, signal, undefined, async (url, options) => {
    assert.equal(url, '/api/v1/admin/permissions')
    assert.equal(options?.method, 'GET')
    assert.equal(options?.credentials, 'same-origin')
    assert.equal(options?.cache, 'no-store')
    return Response.json(policy)
  })
  assert.deepEqual(result, policy)
})

test('writes an override or restores defaults for the observed revision and signed-in subject', async () => {
  for (const roles of [null, [], ['member']]) {
    const change = { organizationId: 'org-a', revision: 2, action: 'review', roles }
    const updated = { ...policy, revision: 3, actions: [
      { ...review, roles: roles ?? ['admin'], overridden: roles !== null },
    ] }
    const received = await requestPermissions(subject, signal, change, async (url, options) => {
      assert.equal(url, '/api/v1/admin/permissions')
      assert.equal(options?.method, 'PUT')
      assert.equal(new Headers(options?.headers).get('Content-Type'), 'application/json')
      assert.deepEqual(JSON.parse(String(options?.body)), { organizationId: 'org-a', revision: 2, action: 'review', roles, subject })
      return Response.json(updated)
    })
    assert.deepEqual(received, updated)
  }
})

test('consumes policy responses only for the signed-in subject and declared roles', async () => {
  await assert.rejects(requestPermissions(subject, signal, undefined,
    async () => Response.json({ ...policy, subject: 'other' })), /accountChanged/)
  await assert.rejects(requestPermissions(subject, signal, undefined,
    async () => Response.json({ ...policy, roles: ['viewer'] })), /unavailable/)
  await assert.rejects(requestPermissions(subject, signal, undefined,
    async () => Response.json({ ...policy, actions: [{ ...policy.actions[0], roles: ['other'] }] })), /unavailable/)
})

test('saves independent Agent Key roles and rejects an acknowledgement for another rule', async () => {
  const base = { organizationId: 'org-a', revision: 2, action: 'review' }
  const update = { ...base, agentRoles: ['member'] }
  const saved = { ...review, agentRoles: ['member'], agentRolesOverridden: true }
  const result = await requestPermissions(subject, signal, update, async (_url, init) => {
    assert.deepEqual(JSON.parse(String(init?.body)), { ...update, subject })
    return Response.json({ ...policy, actions: [saved] })
  })
  assert.deepEqual(result.actions[0].roles, [])
  assert.deepEqual(result.actions[0].agentRoles, ['member'])
  for (const row of [review, { ...saved, agentRolesOverridden: false }]) {
    await assert.rejects(requestPermissions(subject, signal, update,
      async () => Response.json({ ...policy, actions: [row] })), /saveFailed/)
  }
  await assert.rejects(requestPermissions(subject, signal, { ...update, roles: [] },
    async () => Response.json({ ...policy, actions: [{ ...saved, roles: ['member'] }] })), /saveFailed/)
  for (const value of [null, []]) {
    const reply = { ...review, agentRolesOverridden: value !== null }
    await requestPermissions(subject, signal, { ...base, agentRoles: value },
      async () => Response.json({ ...policy, actions: [reply] }))
  }
})

test('reports stale revisions, session changes and authorization failures for recovery', async () => {
  const cases = [
    [401, 'login_required', 'signInRequired'], [403, 'denied', 'denied'], [404, 'unconfigured', 'unconfigured'],
    [409, 'policy_conflict', 'conflict'], [409, 'account_changed', 'accountChanged'], [503, 'unavailable', 'saveFailed'],
  ] as const
  for (const [status, error, reason] of cases) {
    await assert.rejects(requestPermissions(subject, signal, { organizationId: 'org-a', revision: 2, action: 'review', roles: [] },
      async () => Response.json({ error }, { status })), { message: reason })
  }
})

test('editing round-trips compound and legacy conditions, preserves untouched conditions and can clear all conditions', async () => {
  for (const condition of [undefined, null, { claim: 'groups' as const, value: 'publication' },
    { groups: ['review', 'publish'], permissions: ['draft:publish'] },
    { anyOf: [{ groups: ['editors'], permissions: ['draft.write'] }, { groups: ['on-call'], permissions: ['release.approve'] }] }]) {
    const change = { organizationId: 'org-a', revision: 2, action: 'review', roles: [],
      ...(condition !== undefined && { proxyCondition: condition }) }
    const data = { ...policy, actions: [{ ...policy.actions[0], supportsProxyCondition: true, proxyCondition: condition ?? null }] }
    const result = await requestPermissions(subject, signal, change, async (_url, options) => {
      const edit = JSON.parse(String(options?.body))
      assert.equal(Object.hasOwn(edit, 'proxyCondition'), condition !== undefined)
      assert.deepEqual(edit.proxyCondition, condition)
      return Response.json(data)
    })
    assert.deepEqual(result.actions[0].proxyCondition, condition ?? null)
  }
})

test('reads an action’s registered scope and confirms grants and revocation for that action', async () => {
  const id = 'df3b4c30-82ec-46bc-987f-e963fc340408'
  const actions = [
    { ...policy.actions[0], id: 'jobs.execute', serviceAccountScope: 'jobs:run', serviceAccountSubjects: [id] },
    { ...policy.actions[0], id: 'tasks.inspect', serviceAccountScope: 'tasks:inspect', serviceAccountSubjects: [] },
    policy.actions[0],
  ]
  const initial = await requestPermissions(subject, signal, undefined, async () => Response.json({ ...policy, actions }))
  assert.deepEqual(initial.actions, actions)

  for (const [action, expected] of [[actions[1], [id]], [actions[0], []]] as const) {
    const change = { organizationId: policy.organizationId, action: action.id, revision: 2, roles: [], serviceAccountSubjects: [...expected] }
    const saved = actions.map(row => row.id === action.id ? { ...row, serviceAccountSubjects: expected } : row)
    const result = await requestPermissions(subject, signal, change, async (_url, options) => {
      assert.deepEqual(JSON.parse(String(options?.body)), { ...change, subject })
      return Response.json({ ...policy, revision: 3, actions: saved })
    })
    assert.deepEqual(result.actions, saved)
    await assert.rejects(requestPermissions(subject, signal, change,
      async () => Response.json({ ...policy, actions })), /saveFailed/)
  }
})

test('service account editing requires a registered scope and an exact list of distinct account IDs', async () => {
  const account = 'df3b4c30-82ec-46bc-987f-e963fc340408'
  const registered = { serviceAccountScope: 'jobs:run', serviceAccountSubjects: [account] }
  for (const props of [
    { serviceAccountSubjects: undefined }, { serviceAccountScope: undefined },
    ...[null, false, '', 'jobs:run roles', 'jobs:run\n', 'invalid"scope', 'invalid\\scope']
      .map(serviceAccountScope => ({ ...registered, serviceAccountScope })),
    ...[null, account, [account, account], ['sa_client'], [account.toUpperCase()], [account + '\n'], [1]]
      .map(serviceAccountSubjects => ({ ...registered, serviceAccountSubjects })),
  ]) {
    await assert.rejects(requestPermissions(subject, signal, undefined,
      async () => Response.json({ ...policy, actions: [{ ...policy.actions[0], ...props }] })), /unavailable/)
  }
})

test('registers an eligible account without granting access and confirms what the server saved', async () => {
  const account = 'df3b4c30-82ec-46bc-987f-e963fc340408'
  const action = { ...policy.actions[0], serviceAccountScope: 'jobs:run', serviceAccountSubjects: [] }
  const change = { organizationId: policy.organizationId, revision: 2, action: action.id, roles: [],
    verifiedServiceAccountSubjects: [account] }
  const stored = { ...action, verifiedServiceAccountSubjects: [account] }
  const read = (row: object) => async () => Response.json({ ...policy, actions: [row] })
  const updated = await requestPermissions(subject, signal, change, async (_url, options) => {
    assert.deepEqual(JSON.parse(String(options?.body)), { ...change, subject })
    return Response.json({ ...policy, actions: [stored] })
  })
  assert.deepEqual(updated.actions[0], stored)
  await assert.rejects(requestPermissions(subject, signal, change, read({ ...stored, verifiedServiceAccountSubjects: [] })), /saveFailed/)
  for (const invalid of [[account, account], ['invalid']]) {
    await assert.rejects(requestPermissions(subject, signal, undefined, read({ ...action, verifiedServiceAccountSubjects: invalid })), /unavailable/)
  }
  await assert.rejects(requestPermissions(subject, signal, undefined, read({
    ...policy.actions[0], serviceAccountScope: undefined, verifiedServiceAccountSubjects: [],
  })), /unavailable/)
})

test('invalid identity conditions cannot be displayed as an unrestricted operation', async () => {
  for (const props of [
    { supportsProxyCondition: false, proxyCondition: { claim: 'groups', value: 'review' } },
    { supportsProxyCondition: true },
    ...[{}, [], { anyOf: [] }, { anyOf: [null] }, { anyOf: [{}] }, { anyOf: [{ groups: [] }] },
      { anyOf: [{ claim: 'groups', value: 'review' }] }, { anyOf: [{ anyOf: [{ groups: ['x'] }] }] },
      { anyOf: [{ groups: ['x'] }], permissions: ['p'] }, { groups: [] }, { groups: 'review' }, { groups: ['review', 7] },
      { groups: ['review'], other: ['x'] }, { groups: ['review'], claim: 'groups', value: 'review' },
    ].map(proxyCondition => ({ supportsProxyCondition: true, proxyCondition })),
    { supportsProxyCondition: true, proxyCondition: { claim: 'sub', value: 'review' } },
    ...['', ' review', 'group\nname', '组'.repeat(86)].map(value => ({
      supportsProxyCondition: true, proxyCondition: { claim: 'roles', value },
    })),
  ]) {
    await assert.rejects(requestPermissions(subject, signal, undefined,
      async () => Response.json({ ...policy, actions: [{ ...policy.actions[0], ...props }] })), /unavailable/)
  }
})

test('only claim values from the current administrator and deployment populate the picker', async () => {
  const options = { roles: ['editor'], groups: [], permissions: ['draft:read'] }
  const result = await requestClaimOptions(subject, 'org-a', signal, async (url, init) => {
    assert.equal(url, '/api/v1/admin/permissions/claim-options')
    assert.equal(init?.cache, 'no-store')
    assert.equal(init?.credentials, 'same-origin')
    return Response.json({ organizationId: 'org-a', subject, ...options })
  })
  assert.deepEqual(result, options)
  for (const patch of [{ subject: 'else' }, { organizationId: 'else' }, { roles: 'editor' }, { groups: [' '] }]) {
    await assert.rejects(requestClaimOptions(subject, 'org-a', signal,
      async () => Response.json({ subject, organizationId: 'org-a', ...options, ...patch })))
  }
  await assert.rejects(requestClaimOptions(subject, 'org-a', signal, async () => Response.json({}, { status: 503 })),
    /optionsUnavailable/)
})

test('saved choices share only the selected field and keep values no longer visible in NyxID', () => {
  const groups = ['local', 'old', 'old', 'shared'].map(value =>
    ({ ...policy.actions[0], proxyCondition: { claim: 'groups' as const, value } }))
  const rows = [...groups,
    { ...policy.actions[0], proxyCondition: { roles: ['review'], groups: ['old', 'new'] } },
    { ...policy.actions[0], proxyCondition: { anyOf: [{ groups: ['on-call'] }, { roles: ['other'], groups: ['night'] }] } },
  ]
  assert.deepEqual(conditionBranches(groups[0].proxyCondition), [{ groups: ['local'] }])
  assert.deepEqual(conditionBranches(null), [])
  assert.deepEqual(siteClaimValues(rows, 'groups', ['shared']), ['local', 'new', 'night', 'old', 'on-call'])
  assert.deepEqual(siteClaimValues(rows, 'groups', []), ['local', 'new', 'night', 'old', 'on-call', 'shared'])
})

test('an administrator can use an exact identifier outside the available and saved choices', async () => {
  const supplied = '审稿组/Réviseurs'
  assert.equal(validClaimValue(supplied), true)
  assert.equal(validClaimValue('组'.repeat(85) + 'a'), true)
  for (const invalid of ['', ' group', 'group ', 'review\nmanager', '组'.repeat(86), '\ud800']) {
    assert.equal(validClaimValue(invalid), false)
  }
  const change = { organizationId: 'org-a', revision: 2, action: 'review', roles: ['member'],
    proxyCondition: { groups: [supplied] } }
  const updated = await requestPermissions(subject, signal, change, async (_url, init) => {
    const request = JSON.parse(String(init?.body))
    assert.deepEqual(request.proxyCondition, { groups: [supplied] })
    return Response.json({ ...policy, actions: [{ ...policy.actions[0],
      roles: ['member'], supportsProxyCondition: true, proxyCondition: request.proxyCondition }] })
  })
  assert.deepEqual(siteClaimValues(updated.actions, 'groups', []), [supplied])
  assert.deepEqual(siteClaimValues(updated.actions, 'roles', []), [])
})

test('conflict review replays only the edited memberships on the latest policy', () => {
  const first = '00000000-0000-0000-0000-000000000001'
  const second = '00000000-0000-0000-0000-000000000002'
  const third = '00000000-0000-0000-0000-000000000003'
  const original = { ...review, roles: ['admin'], serviceAccountSubjects: [first], verifiedServiceAccountSubjects: [first] }
  const base = { ...policy, actions: [original] }
  const server = {
    ...original, roles: ['admin', 'viewer'], agentRoles: ['member'], agentRolesOverridden: true,
    serviceAccountSubjects: [first, second], verifiedServiceAccountSubjects: [first, second],
  }
  const latest = { ...policy, revision: 3, actions: [server] }
  const change = { organizationId: 'org-a', revision: 2, action: 'review', roles: ['member'], serviceAccountSubjects: [third] }
  const draft = reviewPermissionDraft(base, change, latest)
  assert.deepEqual(draft.roles, ['viewer', 'member'])
  assert.deepEqual(draft.agentRoles, ['member'])
  assert.deepEqual(draft.serviceAccountSubjects, [second, third])
  assert.deepEqual(draft.verifiedServiceAccountSubjects, [first, second])
  assert.deepEqual(latest.actions[0].roles, ['admin', 'viewer'])
  assert.equal(latest.revision, 3)
  assert.deepEqual(reviewPermissionDraft(base, { ...change, roles: null }, latest).roles, ['admin'])
  assert.equal(reviewPermissionDraft(base, { ...change, roles: null }, latest).overridden, false)
})

test('review keeps a concurrent revocation and an unrelated condition intact', () => {
  const row = { ...review, roles: ['admin', 'member'], supportsProxyCondition: true, proxyCondition: { groups: ['A'] } }
  const latest = { ...policy, revision: 3, actions: [{ ...row, roles: ['admin'], proxyCondition: { groups: ['B'] } }] }
  const change = { organizationId: 'org-a', action: 'review', revision: 2, roles: ['admin', 'member', 'viewer'] }
  const draft = reviewPermissionDraft({ ...policy, actions: [row] }, change, latest)
  assert.deepEqual(draft.roles, ['admin', 'viewer'])
  assert.deepEqual(draft.proxyCondition, { groups: ['B'] })
})

test('an old draft is never applied to a different subject, tenant, role or action contract', () => {
  const change = { organizationId: 'org-a', revision: 2, action: 'review', roles: [] }
  for (const [patch, message] of [
    [{ subject: 'another-user' }, 'accountChanged'],
    [{ organizationId: 'org-b' }, 'organizationChanged'],
    [{ currentRole: 'member' }, 'denied'],
    [{ actions: [] }, 'ruleChanged'],
    [{ roles: ['admin'] }, 'ruleChanged'],
    [{ actions: [{ ...review, serviceAccountScope: 'changed:review' }] }, 'ruleChanged'],
    [{ actions: [{ ...review, verifiedServiceAccountSubjects: [] }] }, 'ruleChanged'],
  ] as const) {
    assert.throws(() => reviewPermissionDraft(policy, change, { ...policy, ...patch }), { message })
    assert.equal(invalidatesEditor(message), true)
  }
  assert.throws(() => reviewPermissionDraft(policy, change, { ...policy, revision: 1 }), /checkFailed/)
  for (const reason of ['signInRequired', 'unconfigured']) assert.ok(invalidatesEditor(reason))
  for (const reason of ['saveFailed', 'conflict', 'checkFailed', 'Failed to fetch']) assert.ok(!invalidatesEditor(reason))
})

test('an acknowledgement must still match the organization, administrator and requested claim rules', async () => {
  const change = { organizationId: 'org-a', revision: 2, action: 'review', proxyCondition: { groups: ['alpha'] } }
  const request = (patch: Partial<typeof policy>) =>
    requestPermissions(subject, signal, change, async () => Response.json({ ...policy, ...patch }))
  await assert.rejects(request({ organizationId: 'org-b' }), /organizationChanged/)
  await assert.rejects(request({ currentRole: 'viewer' }), /denied/)
  await assert.rejects(request({}), /saveFailed/)
})
