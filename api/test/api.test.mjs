import assert from 'node:assert/strict';
import { once } from 'node:events';
import { randomUUID } from 'node:crypto';
import { test } from 'node:test';
import { exportJWK, generateKeyPair, SignJWT } from 'jose';
import fixture from './nyxid-assertion.json' with { type: 'json' };
import { createApi, validateConfig } from '../src/app.mjs';

const settings = {
  NYXID_JWT_ISSUER: fixture.iss,
  NYXID_JWT_AUDIENCE: fixture.aud,
  NYXID_JWKS_URL: fixture.iss + '/.well-known/jwks.json',
  NYXID_SERVICE_ID: fixture.nyx_service_id,
};
const header = 'x-nyxid-identity-token';
const sample = { name: '测试', layout: 'focus', theme: 'cma' };
const pair = await generateKeyPair('RS256');
const jwk = { ...await exportJWK(pair.publicKey), kid: 'test-key', alg: 'RS256', use: 'sig' };

async function sign(overrides = {}, protectedHeader = {}, key = pair.privateKey) {
  const now = Math.floor(Date.now() / 1000);
  return new SignJWT({ ...fixture, iat: now, exp: now + 60, jti: randomUUID(), ...overrides })
    .setProtectedHeader({ alg: 'RS256', typ: 'JWT', kid: jwk.kid, ...protectedHeader })
    .sign(key);
}

async function listen(t, env, fetchJwks = async (url) => {
  assert.equal(String(url), settings.NYXID_JWKS_URL);
  return Response.json({ keys: [jwk] });
}) {
  const server = createApi(sample, env, fetchJwks);
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  t.after(() => new Promise(resolve => server.close(resolve)));
  const base = 'http://127.0.0.1:' + server.address().port;
  return (path, options) => fetch(base + path, options);
}

test('config accepts every preset and rejects malformed or unsupported defaults', () => {
  for (const theme of ['nyx', 'cma', 'chronoai']) {
    for (const layout of ['workspace', 'gallery', 'focus', 'corporate']) {
      assert.deepEqual(validateConfig({ name: '  示例  ', theme, layout }), { name: '示例', theme, layout });
    }
  }
  for (const config of [null, [], { ...sample, theme: 'unknown' }, { ...sample, layout: 'unknown' },
    { ...sample, name: '' }, { ...sample, name: 'a\nb' }, { ...sample, name: 'a'.repeat(81) }]) {
    assert.throws(() => validateConfig(config), /app\.config\.json/);
  }
});

test('public app and health work without NyxID, identity fails closed', async t => {
  const read = await listen(t, {});
  assert.deepEqual(await (await read('/api/app')).json(), { ...sample, assistant: true });
  assert.deepEqual(await (await read('/api/healthz')).json(), { status: 'ok' });
  assert.equal((await read('/api/v1/me')).status, 503);
  assert.equal((await read('/api/app/subpath')).status, 404);
  const post = await read('/api/app', { method: 'POST' });
  assert.equal(post.status, 405);
  assert.ok(post.headers.get('allow').includes('GET'));
  assert.throws(() => createApi(sample, { NYXID_SERVICE_ID: 'only-one' }), /NYXID_/);
  assert.throws(() => createApi(sample, { ...settings, NYXID_JWKS_URL: 'http://public.example/jwks' }), /NYXID_JWKS_URL/);
});

test('Assistant can be enabled or disabled with an explicit deployment override', async t => {
  for (const value of ['true', 'false']) {
    const read = await listen(t, { NYX_ASSISTANT_ENABLED: value });
    assert.equal((await (await read('/api/app')).json()).assistant, value === 'true');
  }
  for (const invalid of ['', 'off', ' true']) {
    assert.throws(() => createApi(sample, { NYX_ASSISTANT_ENABLED: invalid }), /NYX_ASSISTANT_ENABLED/);
  }
});

test('one proxy assertion yields exactly one subject even on concurrent requests', async t => {
  const read = await listen(t, settings);
  const token = await sign();
  const call = () => read('/api/v1/me', { headers: { [header]: token, 'x-nyxid-user-id': 'unsigned' } });
  const responses = await Promise.all([call(), call()]);
  assert.deepEqual(responses.map(r => r.status).sort(), [200, 401]);
  const success = responses.find(r => r.ok);
  assert.equal(success.headers.get('cache-control'), 'no-store');
  assert.deepEqual(await success.json(), { subject: fixture.sub, serviceId: fixture.nyx_service_id });
});

test('reject unsigned identity, access tokens and invalid sender, claims, signature or lifetime', async t => {
  const read = await listen(t, settings);
  const call = (headers) => read('/api/v1/me', { headers });
  const token = await sign();
  for (const headers of [{}, { authorization: 'Bearer ' + token, 'x-nyxid-user-id': fixture.sub },
    [[header, token], [header, token]]]) {
    assert.equal((await call(headers)).status, 401);
  }
  const otherPair = await generateKeyPair('RS256');
  for (const invalid of [await sign({}, {}, otherPair.privateKey), await sign({}, { kid: undefined }),
    await sign({}, { kid: 'unknown' }), await sign({}, { typ: 'at+jwt' })]) {
    assert.equal((await call({ [header]: invalid })).status, 401);
  }
  const now = Math.floor(Date.now() / 1000);
  for (const override of [{ iss: 'https://other.example' }, { aud: 'wrong' }, { aud: [fixture.aud] },
    { nyx_service_id: 'other-service' }, { token_type: null }, { token_type: 'access' },
    { iat: now - 60, exp: now }, { iat: now + 20, exp: now + 60 }, { exp: now + 120 },
    { nbf: now + 30 }, { sub: '' }, { jti: undefined }]) {
    const response = await call({ [header]: await sign(override) });
    assert.equal(response.status, 401, JSON.stringify(override));
  }
});

test('temporarily unavailable signing keys return 503', async t => {
  const read = await listen(t, settings, async () => new Response(null, { status: 503 }));
  assert.equal((await read('/api/v1/me', { headers: { [header]: await sign() } })).status, 503);
});

test('published OpenAPI describes the running app and its callable same-origin routes', async t => {
  const read = await listen(t, {});
  const response = await read('/api/openapi.json');
  assert.equal(response.status, 200);
  const spec = await response.json();
  assert.equal(spec.info.title, sample.name);
  assert.equal(spec.servers[0].url, '/');
  assert.equal(spec.paths['/api/app'].get.operationId, 'getAppConfig');
  const actual = await (await read('/api/app')).json();
  const configSchema = spec.components.schemas.AppConfig;
  assert.deepEqual(configSchema.required.toSorted(), Object.keys(actual).toSorted());
  assert.ok(configSchema.properties.layout.enum.includes(actual.layout));
  const me = spec.paths['/api/v1/me'].get;
  assert.equal(me.operationId, 'getMyIdentity');
  assert.deepEqual(me.security, [{ NyxIDProxy: [] }]);
  assert.equal(spec.components.securitySchemes.NyxIDProxy.name.toLowerCase(), header);
  assert.equal((await read('/api/v1/me')).status, 503);
  assert.ok(me.responses['503']);
});
