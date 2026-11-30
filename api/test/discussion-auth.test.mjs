import { test } from 'node:test';
import assert from 'node:assert/strict';
import { discussionsAuth } from '../src/discussion-auth.mjs';
import { IdentityError } from '../src/identity.mjs';

const signedHeader = { 'x-nyxid-identity-token': ['signed-test-assertion'] };
const session = { user: { subject: 'alice', name: 'Alice' }, grant: 'opaque-id' };
const request = headersDistinct => ({ headersDistinct, headers: { origin: 'https://app.test' } });
const status = (expected, code) => e => e.status === expected && (!code || e.message === code);

function setup(responses = [], subject = 'alice') {
  const calls = [];
  const check = discussionsAuth({
    env: {},
    browser: { session: async req => req.session ?? null, organizationToken: async s => {
      assert.equal(s, session);
      return 'user-grant';
    } },
    verify: async h => {
      if (h['x-nyxid-identity-token'][0] !== 'signed-test-assertion') throw new IdentityError(401, 'invalid_identity');
      return { subject, name: null };
    },
    request: async (url, init) => {
      assert.equal(url.origin, 'https://api.nyxid.ai');
      assert.equal(init.redirect, 'error');
      calls.push([url.pathname, init.headers.Authorization]);
      assert.ok(responses.length, 'unexpected NyxID request');
      const [http, body] = responses.shift();
      return Response.json(body, { status: http });
    },
  });
  return { check, calls };
}

test('guests remain anonymous and malformed proxy headers never use a browser login', async () => {
  const { check } = setup();
  assert.equal(await check.actor(request({})), null);
  for (const h of [{ authorization: ['Bearer forwarded'] }, { 'x-nyxid-identity-token': ['invalid'] },
    { ...signedHeader, authorization: ['Bearer one', 'Bearer two'] }]) {
    await assert.rejects(check.actor({ ...request(h), session }), status(401));
  }
  assert.deepEqual(await check.organizations(null), []);
});

test('verified proxy is read-only even alongside a valid browser login', async () => {
  const { check } = setup([], 'organization-id');
  await assert.rejects(check.actor({ ...request(signedHeader), session }, { write: true }), status(403, 'browser_write_required'));
  const actor = await check.actor(request(signedHeader));
  assert.equal(await check.role(actor, actor.subject), 'admin');
  await assert.rejects(check.role({ ...actor }, actor.subject), status(401));
  await assert.rejects(check.role(actor, 'another-organization'), status(401, 'organization_sign_in_required'));
});

test('organization selection projects only name, ID and role and authorizes each resource live', async () => {
  const profile = [200, { sub: 'alice' }];
  const list = [200, { orgs: [{ id: 'team', slug: 'fallback', display_name: 'Team', your_role: 'admin', email: 'private' }] }];
  const { check, calls } = setup([profile, list, profile, [200, { id: 'team', your_role: 'viewer' }], profile, [403, {}]]);
  const actor = await check.actor({ ...request({}), session }, { write: true });
  assert.deepEqual(actor, { subject: 'alice', name: 'Alice', kind: 'browser' });
  assert.deepEqual(await check.organizations(actor), [{ id: 'team', name: 'Team', role: 'admin' }]);
  assert.equal(await check.role(actor, 'team'), 'viewer');
  assert.equal(await check.role(actor, 'team'), null);
  assert.ok(calls.every(([, authorization]) => authorization === 'Bearer user-grant'));
});

test('forwarded credentials must match the signed subject, responses must match the requested org', async () => {
  const { check, calls } = setup([[200, { sub: 'other' }], [200, { sub: 'alice' }], [200, { id: 'another-org', your_role: 'admin' }]]);
  const actor = await check.actor(request({ ...signedHeader, authorization: ['Bearer forwarded'] }));
  await assert.rejects(check.organizations(actor), status(401, 'invalid_identity'));
  assert.equal(calls.length, 1);
  await assert.rejects(check.role(actor, 'team'), status(503, 'organization_unavailable'));
  assert.equal(await check.role(actor, '../../outside'), null);
  assert.ok(calls.every(([, authorization]) => authorization === 'Bearer forwarded'));
});

test('invalid organization responses and provider outages fail closed', async () => {
  for (const reply of [[500, {}], [200, {}], [200, { orgs: [{ id: 'team', slug: 'team', your_role: 'unknown' }] }]]) {
    const { check } = setup([[200, { sub: 'alice' }], reply]);
    const actor = await check.actor({ ...request({}), session });
    await assert.rejects(check.organizations(actor), status(503));
  }
});
