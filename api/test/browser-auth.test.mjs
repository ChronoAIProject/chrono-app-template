import assert from 'node:assert/strict';
import { createHash, randomBytes } from 'node:crypto';
import { once } from 'node:events';
import { createServer } from 'node:http';
import { test } from 'node:test';
import { SignJWT, EncryptJWT, jwtDecrypt, exportJWK, generateKeyPair } from 'jose';
import { createApi } from '../src/app.mjs';
import { browserAuth } from '../src/browser-auth.mjs';
import discovery from './oidc-discovery.json' with { type: 'json' };

const auth = '/api/auth/nyxid';
const cookieKey = randomBytes(32).toString('base64');
const options = {
  PUBLIC_BASE_URL: 'https://app.example',
  NYXID_OAUTH_CLIENT_ID: 'local-test',
  NYXID_OAUTH_CLIENT_SECRET: 'test-only',
  NYXID_OAUTH_ENCRYPTION_KEY: cookieKey,
  NYXID_OAUTH_DISCOVERY_URL: 'https://id.example/.well-known/openid-configuration',
};
const template = { name: 'Test', layout: 'workspace', theme: 'nyx' };
const keys = await generateKeyPair('RS256');
const jwk = { ...await exportJWK(keys.publicKey), kid: 'test-key', alg: 'RS256' };

async function api(t, env, provider, handle) {
  const server = handle ? createServer((req, res) => handle(req, res, req.url.split('?')[0], (status, payload) => {
    res.writeHead(status, { 'Content-Type': 'application/json' });
    res.end(JSON.stringify(payload));
  })) : createApi(template, env, undefined, provider);
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  t.after(() => new Promise(resolve => server.close(resolve)));
  return (path, init) => fetch('http://127.0.0.1:' + server.address().port + auth + path,
    { ...init, redirect: 'manual' });
}

const pair = raw => raw.split(';')[0];

async function login(t, mutation = {}, signer = keys.privateKey, loginQuery = '', database) {
  let params, exchanged = false;
  const provider = async (url, init) => {
    if (url.toString() === options.NYXID_OAUTH_DISCOVERY_URL) return Response.json(discovery);
    if (url.toString() === discovery.jwks_uri) return Response.json({ keys: [jwk] });
    if (url.toString() !== discovery.token_endpoint) throw new Error('unknown endpoint');
    const form = new URLSearchParams(init.body);
    assert.equal(form.get('client_id'), options.NYXID_OAUTH_CLIENT_ID);
    assert.equal(form.get('client_secret'), options.NYXID_OAUTH_CLIENT_SECRET);
    assert.equal(form.get('redirect_uri'), options.PUBLIC_BASE_URL + auth + '/callback');
    assert.equal(form.get('code'), 'one-time-test-code');
    const challenge = createHash('sha256').update(form.get('code_verifier')).digest('base64url');
    assert.equal(challenge, params.get('code_challenge'));
    if (exchanged) return Response.json({ error: 'invalid_grant' }, { status: 400 });
    exchanged = true;
    const now = Math.floor(Date.now() / 1000);
    const id = await new SignJWT({ sub: 'member-1', name: 'Jules', iss: discovery.issuer,
      aud: options.NYXID_OAUTH_CLIENT_ID, iat: now, exp: now + 1800, nonce: params.get('nonce'), ...mutation })
      .setProtectedHeader({ alg: 'RS256', kid: jwk.kid }).sign(signer);
    return Response.json({ token_type: 'Bearer', access_token: 'test-access', id_token: id, expires_in: 1800 });
  };
  const handler = database && browserAuth(options, provider, database);
  const read = await api(t, options, provider, handler);
  const start = await read('/login' + loginQuery, { headers: { 'x-forwarded-host': 'foreign.example' } });
  assert.equal(start.status, 302);
  const location = new URL(start.headers.get('location'));
  assert.equal(location.origin + location.pathname, discovery.authorization_endpoint);
  params = location.searchParams;
  assert.equal(params.get('response_type'), 'code');
  assert.equal(params.get('redirect_uri'), options.PUBLIC_BASE_URL + auth + '/callback');
  assert.equal(params.get('code_challenge_method'), 'S256');
  assert.equal(params.get('scope'), 'openid profile');
  assert.ok(params.get('state') && params.get('nonce'));
  const flowCookie = start.headers.getSetCookie()[0];
  assert.match(flowCookie, /HttpOnly/i);
  assert.match(flowCookie, /Secure/i);
  assert.match(flowCookie, /SameSite=Lax/i);
  const callback = (query, cookie = pair(flowCookie)) => read('/callback?' + query, { headers: { cookie } });
  const query = new URLSearchParams({ state: params.get('state'), code: 'one-time-test-code' });
  return { read, callback, query, flowCookie, handler };
}

test('browser login is optional and rejects incomplete trust settings on startup', async t => {
  const read = await api(t, {}, () => { throw new Error('unexpected provider request'); });
  assert.deepEqual(await (await read('/session')).json(), { enabled: false, user: null });
  assert.equal((await read('/login')).headers.get('location'), '/en/?auth=unavailable#account');
  assert.throws(() => createApi(template, { NYXID_OAUTH_CLIENT_ID: 'alone' }), /PUBLIC_BASE_URL|NYXID_OAUTH/);
  for (const override of [{ PUBLIC_BASE_URL: 'http://public.example' }, { PUBLIC_BASE_URL: 'https://public.example/path' },
    { NYXID_OAUTH_ENCRYPTION_KEY: 'invalid' }, { NYXID_OAUTH_DISCOVERY_URL: 'http://foreign.example/' }]) {
    assert.throws(() => createApi(template, { ...options, ...override }));
  }
});

test('verified code flow produces only a browser profile, portable across replicas; exact-origin logout clears it', async t => {
  const { read, callback, query } = await login(t);
  assert.deepEqual(await (await read('/session')).json(), { enabled: true, user: null });
  const done = await callback(query);
  assert.equal(done.headers.get('location'), '/en/#account');
  assert.equal(done.headers.get('referrer-policy'), 'no-referrer');
  const cookie = done.headers.getSetCookie().find(value => !value.includes('Max-Age=0'));
  assert.ok(cookie);
  assert.doesNotMatch(cookie, /test-access|Jules|member-1/);
  const replica = await api(t, options);
  const headers = { cookie: pair(cookie) };
  const session = await replica('/session', { headers });
  assert.equal(session.headers.get('cache-control'), 'no-store');
  assert.deepEqual(await session.json(), { enabled: true, user: { subject: 'member-1', name: 'Jules' } });
  const guarded = { ...headers, 'X-Chrono-Expected-Subject': 'member-1', origin: options.PUBLIC_BASE_URL };
  // Same user ID on a self-hosted discovery service belongs to a different realm.
  assert.equal((await replica('/session', { headers: guarded })).status, 409);
  const blockedLogout = await replica('/logout', { method: 'POST', headers: guarded });
  assert.equal(blockedLogout.status, 409);
  assert.deepEqual(blockedLogout.headers.getSetCookie(), []);
  const badCookie = pair(cookie).replace(/=./, '=!');
  assert.equal((await (await read('/session', { headers: { cookie: badCookie } })).json()).user, null);
  assert.equal((await replica('/logout', { method: 'POST', headers })).status, 403);
  const loggedOut = await replica('/logout', { method: 'POST', headers: { ...headers, origin: options.PUBLIC_BASE_URL } });
  assert.equal(loggedOut.status, 200);
  assert.ok(loggedOut.headers.getSetCookie().every(c => c.includes('Max-Age=0')));
  assert.equal((await loggedOut.json()).user, null);
  assert.equal((await callback(query)).headers.get('location'), '/en/?auth=failed#account');
});

test('callback rejects missing browser binding, mismatched state and invalid signatures or identity claims', async t => {
  const { callback, query } = await login(t);
  assert.equal((await callback(query, '')).headers.get('location'), '/en/?auth=failed#account');
  const wrong = new URLSearchParams(query);
  wrong.set('state', 'other');
  assert.equal((await callback(wrong)).headers.get('location'), '/en/?auth=failed#account');
  const cancelled = new URLSearchParams({ error: 'access_denied', state: query.get('state') });
  assert.equal((await callback(cancelled)).headers.get('location'), '/en/?auth=cancelled#account');
  const invalidKey = (await generateKeyPair('RS256')).privateKey;
  for (const [mutation, signer] of [[{ nonce: 'other' }], [{ iss: 'https://other.example' }], [{ aud: 'other' }], [{ exp: 1 }], [{}, invalidKey]]) {
    const flow = await login(t, mutation, signer);
    const done = await flow.callback(flow.query);
    assert.equal(done.headers.get('location'), '/en/?auth=failed#account');
    assert.ok(done.headers.getSetCookie().every(c => c.includes('Max-Age=0')));
  }
});

test('each tab resumes its own language from the sealed OAuth flow', async t => {
  const english = await login(t, {}, keys.privateKey, '?lang=en');
  const chinese = await login(t, {}, keys.privateKey, '?lang=zh');
  const cookies = [english, chinese].map(flow => pair(flow.flowCookie)).join('; ');
  assert.notEqual(pair(english.flowCookie).split('=')[0], pair(chinese.flowCookie).split('=')[0]);
  chinese.query.set('lang', '//untrusted.example');
  assert.equal((await chinese.callback(chinese.query, cookies)).headers.get('location'), '/zh/#account');
  const cancelled = new URLSearchParams({ error: 'access_denied', state: english.query.get('state'), lang: 'zh' });
  assert.equal((await english.callback(cancelled, cookies)).headers.get('location'), '/en/?auth=cancelled#account');
});

test('invalid locale and return URL inputs cannot select a redirect origin', async t => {
  const disabled = await api(t, {});
  assert.equal((await disabled('/login?lang=zh')).headers.get('location'), '/zh/?auth=unavailable#account');
  for (const lang of ['//other.example', '../secret', 'zh/..', 'xx-invalid', '']) {
    const params = new URLSearchParams({ lang, next: 'https://other.example' });
    assert.equal((await disabled('/login?' + params)).headers.get('location'), '/en/?auth=unavailable#account');
  }
  const invalid = await login(t, {}, keys.privateKey, '?lang=//other.example');
  assert.equal((await invalid.callback(invalid.query)).headers.get('location'), '/en/#account');
});

test('a valid callback for an old flow without locale still completes at the default account route', async t => {
  const apiCall = await api(t, options, async () => Response.json(discovery));
  const state = 'state-from-before-deploy';
  const token = await new EncryptJWT({ state, nonce: 'old-nonce', verifier: 'old-verifier' })
    .setProtectedHeader({ alg: 'dir', enc: 'A256GCM' })
    .setAudience(JSON.stringify([options.PUBLIC_BASE_URL, options.NYXID_OAUTH_CLIENT_ID, options.NYXID_OAUTH_DISCOVERY_URL, 'flow']))
    .setExpirationTime('10m').encrypt(Buffer.from(cookieKey, 'base64'));
  const query = new URLSearchParams({ error: 'access_denied', state, lang: '//untrusted.example' });
  const done = await apiCall('/callback?' + query, { headers: { cookie: '__Host-chrono-flow=' + token } });
  assert.equal(done.headers.get('location'), '/en/?auth=cancelled#account');
  assert.match(done.headers.get('set-cookie'), /^__Host-chrono-flow=;/);
});

test('MongoDB only stores a sealed bearer bound to the browser login; logout removes its use across replicas', async t => {
  const rows = new Map();
  const collection = {
    async createIndex(keys, opts) { assert.deepEqual(keys, { expiresAt: 1 }); assert.equal(opts.expireAfterSeconds, 0); },
    async insertOne(row) { rows.set(row._id, row); },
    async findOne({ _id, subject, expiresAt }) {
      const row = rows.get(_id);
      return row && row.subject === subject && row.expiresAt > expiresAt.$gt ? row : null;
    },
    async deleteOne({ _id, subject }) { if (rows.get(_id)?.subject === subject) rows.delete(_id); },
  };
  const database = async () => ({ collection(name) { assert.equal(name, 'discussionOAuthGrants'); return collection; } });
  const flow = await login(t, {}, keys.privateKey, '', database);
  const done = await flow.callback(flow.query);
  const cookie = pair(done.headers.getSetCookie().find(value => !value.includes('Max-Age=0')));
  const { payload } = await jwtDecrypt(cookie.substring(cookie.indexOf('=') + 1), Buffer.from(cookieKey, 'base64'));
  assert.deepEqual(Object.keys(payload).sort(), ['aud', 'exp', 'grant', 'user']);
  assert.equal(rows.size, 1);
  assert.doesNotMatch(JSON.stringify([...rows.values()]), /test-access/);
  const replica = browserAuth(options, undefined, database);
  const req = { headers: { cookie, origin: options.PUBLIC_BASE_URL } };
  const session = await replica.session(req, { write: true });
  assert.equal(await replica.organizationToken(session), 'test-access');
  await assert.rejects(replica.session({ headers: { cookie, origin: 'https://other.test' } }, { write: true }), /invalid_origin/);
  await assert.rejects(replica.organizationToken({ ...session, user: { subject: 'someone-else' } }), /organization_sign_in_required/);
  const logout = await flow.read('/logout', { method: 'POST', headers: req.headers });
  assert.equal(logout.status, 200);
  assert.equal(rows.size, 0);
  await assert.rejects(replica.organizationToken(session), /organization_sign_in_required/);
});
