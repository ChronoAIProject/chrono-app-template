import assert from 'node:assert/strict';
import test from 'node:test';
import { deploy } from './deploy.mjs';
import { deploymentTarget, imageSpecs } from './release.mjs';

const options = { repository: 'org/demo', project: 'apps', app: 'demo', org: '', key: 'test-only' };
const target = deploymentTarget(options);
const digests = { web: 'sha256:' + 'a'.repeat(64), api: 'sha256:' + 'b'.repeat(64) };
const manifest = imageSpecs(target, digests).create;
const applied = {
  project: 'apps', name: 'demo', owner: 'user', owner_type: 'person', generation: 3, revision: 2,
  url: 'https://demo-test.apps.nyxid.ai',
  spec: { services: Object.fromEntries(Object.entries(manifest.services).map(([name, spec]) => [
    name, { ...spec, image_digest: spec.image.split('@')[1] },
  ])) },
};
const status = {
  phase: 'ready', route: { serving: true },
  services: Object.fromEntries(Object.entries(manifest.services).map(([name, spec]) => [
    name, { phase: 'ready', replicas: 1, ready: 1, available: 1, updated: 1,
      pods: [{ ready: true, app_container: { image_id: spec.image } }] },
  ])),
};
const notFound = [404, { error: 'app_not_found', error_code: 13000 }];

function transport(replies) {
  const calls = [];
  return { calls, request: async (url, init) => {
    calls.push({ url, ...init });
    assert.ok(replies.length, 'unexpected request');
    const [code, body] = replies.shift();
    return Response.json(body, { status: code });
  }, pause: async () => {} };
}

test('creates only on explicit app absence and verifies the serving pods and generations', async () => {
  const fresh = { ...applied, generation: 1, revision: 1 };
  const io = transport([notFound, [201, fresh], [200, status], [200, fresh]]);
  const result = await deploy(options, manifest, io);
  assert.equal(result.url, fresh.url);
  assert.equal(result.generation, 1);
  assert.deepEqual(io.calls.map(c => [c.method, c.url]), [
    ['GET', 'https://api.nyxid.ai/api/v1/proxy/s/chrono-cd/' + target.paths.app],
    ['PUT', 'https://api.nyxid.ai/api/v1/proxy/s/chrono-cd/' + target.paths.app],
    ['GET', 'https://api.nyxid.ai/api/v1/proxy/s/chrono-cd/' + target.paths.status],
    ['GET', 'https://api.nyxid.ai/api/v1/proxy/s/chrono-cd/' + target.paths.app],
  ]);
  assert.equal(io.calls[1].headers['If-Match'], '0');
  assert.deepEqual(JSON.parse(io.calls[1].body), manifest);
  for (const call of io.calls) {
    assert.equal(call.headers['X-API-Key'], options.key);
    assert.equal(call.redirect, 'error');
  }
});

test('organization update repairs the API owner even with current images and preserves other settings', async () => {
  const org = '90ab1301-7d51-4c03-810f-5d65291eeb03';
  const orgManifest = imageSpecs(deploymentTarget({ ...options, org }), digests).create;
  const latest = { ...structuredClone(applied), owner: org, owner_type: 'org' };
  latest.spec.services['demo-api'].env = { CUSTOM: 'yes', NYXID_ORG_ID: org };
  const before = structuredClone(latest);
  before.generation = 2;
  before.spec.services['demo-api'].env = { CUSTOM: 'yes' };
  before.spec.services.worker = { image: 'ghcr.io/team/worker:v1', image_digest: digests.web };
  const io = transport([[200, before], [200, latest], [200, status], [200, latest]]);
  await deploy({ ...options, org }, orgManifest, io);
  const body = JSON.parse(io.calls[1].body);
  assert.equal(io.calls[1].headers['If-Match'], '2');
  assert.equal(body.services['demo-api'].image, manifest.services['demo-api'].image);
  assert.deepEqual(body.services['demo-api'].env, { CUSTOM: 'yes', NYXID_ORG_ID: org });
  assert.deepEqual(body.services.worker, { image: 'ghcr.io/team/worker:v1' });
  assert.ok(io.calls.every(c => c.url.endsWith('?org_id=' + org)));
  const retry = transport([[200, latest], [200, status], [200, latest]]);
  await deploy({ ...options, org }, orgManifest, retry);
  assert.deepEqual(retry.calls.map(c => c.method), ['GET', 'GET', 'GET']);
  const wrong = structuredClone(latest);
  delete wrong.spec.services['demo-api'].env.NYXID_ORG_ID;
  const dropped = transport([[200, before], [200, latest], [200, status], [200, wrong]]);
  await assert.rejects(deploy({ ...options, org }, orgManifest, dropped), /NYXID_ORG_ID/);
});

test('identical desired release can verify a previous write without sending a second PUT', async () => {
  const io = transport([[200, applied], [200, status], [200, applied]]);
  await deploy(options, manifest, io);
  assert.deepEqual(io.calls.map(call => call.method), ['GET', 'GET', 'GET']);
});

test('rejects edited artifacts, wrong owners or mismatched service packages', async () => {
  const changed = structuredClone(manifest);
  changed.services['demo-web'].image = 'ghcr.io/other/site@' + digests.web;
  const io = transport([]);
  await assert.rejects(deploy(options, changed, io));
  assert.equal(io.calls.length, 0);
  for (const current of [{ ...applied, owner_type: 'org' }, { ...applied, project: 'other' },
    { ...applied, spec: { services: changed.services } }]) {
    const mock = transport([[200, current]]);
    await assert.rejects(deploy(options, manifest, mock));
    assert.equal(mock.calls.length, 1);
  }
});

test('preserves uncertainty on service/proxy failures and never retries a write', async () => {
  for (const [reply, count] of [[[[404, { error: 'route' }]], 1], [[[403, {}]], 1],
    [[notFound, [409, { error: 'stale_generation' }]], 2]]) {
    const io = transport(reply);
    await assert.rejects(deploy(options, manifest, io));
    assert.equal(io.calls.length, count);
  }
});

test('a pending rollout or missing/old active pod is not verified', async () => {
  const old = structuredClone(status);
  old.services['demo-api'].pods[0].app_container.image_id = manifest.services['demo-web'].image;
  const empty = structuredClone(status);
  empty.services['demo-api'].pods = [];
  for (const incomplete of [{ ...status, phase: 'progressing' }, { ...status, route: { serving: false } }, old, empty]) {
    const io = transport([[200, applied], [200, incomplete]]);
    await assert.rejects(deploy(options, manifest, io));
    assert.equal(io.calls.length, 2);
  }
  const io = transport([[200, applied], [200, status], [200, { ...applied, generation: 4 }]]);
  await assert.rejects(deploy(options, manifest, io));
});

test('verifies fixed replica counts from the submitted spec and accepts HPA-managed replicas', async () => {
  const scaled = structuredClone(applied);
  scaled.spec.services['demo-api'].replicas = 3;
  const stale = transport([[200, scaled], [200, status], [200, scaled]]);
  await assert.rejects(deploy(options, manifest, stale), /replicas/);

  const complete = structuredClone(status);
  const api = complete.services['demo-api'];
  Object.assign(api, { replicas: 3, ready: 3, updated: 3, available: 3,
    pods: Array.from({ length: 3 }, () => structuredClone(api.pods[0])) });
  await deploy(options, manifest, transport([[200, scaled], [200, complete], [200, scaled]]));

  const autoscaled = structuredClone(applied);
  autoscaled.spec.services['demo-api'].autoscaling = { min_replicas: 1, max_replicas: 3, cpu_utilization: 65 };
  await deploy(options, manifest, transport([[200, autoscaled], [200, complete], [200, autoscaled]]));
});

test('an API pod completing earlier requests must exit before a rollout is accepted', async () => {
  const draining = structuredClone(status);
  draining.services['demo-api'].pods.push({ ready: false });
  const io = transport([[200, applied], [200, draining]]);
  await assert.rejects(deploy(options, manifest, io), /retiring or unready API pod/);
});

test('takes one status snapshot after the startup window for a newly applied generation', async () => {
  const fresh = { ...applied, generation: 1 };
  const io = transport([notFound, [201, fresh], [200, status], [200, fresh]]);
  const pauses = [];
  const request = async (url, init) => {
    if (url.endsWith(target.paths.status)) {
      // The last pod becomes ready 367 seconds after the PUT.
      assert.ok(pauses[0] >= 367_000, 'rollout is still progressing');
    }
    return io.request(url, init);
  };
  const result = await deploy(options, manifest, { request, pause: async ms => pauses.push(ms) });
  assert.equal(result.generation, 1);
  assert.deepEqual(pauses, [480_000]);
  assert.equal(io.calls.filter(call => call.url.endsWith(target.paths.status)).length, 1);
});

test('keeps a generation-bound recovery handle when the rollout is still progressing or draining', async () => {
  const extra = structuredClone(status);
  extra.services['demo-api'].replicas++;
  for (const incomplete of [{ ...status, phase: 'progressing' }, extra]) {
    const io = transport([[200, applied], [200, incomplete]]);
    await assert.rejects(deploy(options, manifest, io), /待确认.*CD_VERIFY_GENERATION=3/s);
    assert.deepEqual(io.calls.map(call => call.method), ['GET', 'GET']);
  }
  const terminal = transport([[200, applied], [200, { ...status, phase: 'error' }]]);
  await assert.rejects(deploy(options, manifest, terminal), error =>
    error.message.includes('error') && !error.message.includes('待确认'));
});

test('pinned recovery verifies the original manifest by GET and never overwrites another rollout', async () => {
  const verify = { ...options, verifyGeneration: '3' };
  const io = transport([[200, applied], [200, status], [200, applied]]);
  const result = await deploy(verify, manifest, { ...io, pause: assert.fail });
  assert.equal(result.generation, 3);
  assert.deepEqual(io.calls.map(call => call.method), ['GET', 'GET', 'GET']);

  const different = structuredClone(applied);
  different.spec.services['demo-api'].image = 'ghcr.io/org/demo-api@' + digests.web;
  for (const response of [notFound, [200, different], [200, { ...applied, generation: 4 }]]) {
    const stopped = transport([response]);
    await assert.rejects(deploy(verify, manifest, stopped));
    assert.deepEqual(stopped.calls.map(call => call.method), ['GET']);
  }
  const superseded = transport([[200, applied], [200, status], [200, { ...applied, generation: 4 }]]);
  await assert.rejects(deploy(verify, manifest, superseded), /更改/);
  assert.deepEqual(superseded.calls.map(call => call.method), ['GET', 'GET', 'GET']);
  for (const invalid of ['', '0', ' 3 ', '3.1', '1e0', '9007199254740992']) {
    const malformed = transport([]);
    await assert.rejects(deploy({ ...options, verifyGeneration: invalid }, manifest, malformed), /CD_VERIFY_GENERATION/);
    assert.equal(malformed.calls.length, 0);
  }
});
