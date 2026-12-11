import { appendFileSync, readFileSync } from 'node:fs';
import { setTimeout as delay } from 'node:timers/promises';
import { pathToFileURL } from 'node:url';
import { isDeepStrictEqual } from 'node:util';
import { deploymentTarget, imageSpecs } from './release.mjs';
import { appIdentity, integer, policy } from './policy.mjs';

const proxy = 'https://api.nyxid.ai/api/v1/proxy/s/chrono-cd/';
// chrono-cd documents an eight-minute startup window. Take one snapshot at its end.
const rolloutDelay = 8 * 60_000;

function expectedServices(target, manifest) {
  const digests = {};
  for (const kind of ['web', 'api']) {
    const image = manifest?.services?.[target.prefix + '-' + kind]?.image;
    digests[kind] = image?.split('@')[1];
  }
  const release = imageSpecs(target, digests);
  if (!isDeepStrictEqual(manifest, release.create)) throw new Error('构建规格与本仓库、应用或组织不匹配');
  return release.update.services;
}

function checkIdentity(view, options) {
  if (!appIdentity(view, options)) {
    throw new Error('chrono-cd 返回的应用身份或 generation 不符合目标');
  }
}

export function updateSpec(current, services) {
  const spec = structuredClone(current.spec);
  for (const [name, { image, env }] of Object.entries(services)) {
    const live = spec?.services?.[name];
    if (live?.image?.split(/[:@]/)[0] !== image.split(/[:@]/)[0]) {
      throw new Error(name + ' 的镜像不属于本仓库，无法确定部署目标');
    }
    live.image = image;
    if (env) live.env = { ...live.env, ...env };
  }
  // image_digest is the registry observation on a GET, not part of the writable spec.
  for (const service of Object.values(spec.services)) delete service.image_digest;
  return spec;
}

function pendingRollout(reason, generation) {
  return new Error('部署待确认，' + reason + '。收到完成信号后，用原工件只读核验：CD_VERIFY_GENERATION=' +
    generation + ' node infra/chrono-cd/deploy.mjs app.json');
}

function verifyStatus(status, images, spec, generation) {
  if (status?.phase === 'progressing') {
    throw pendingRollout('集群状态 progressing，route.serving=' + String(status.route?.serving), generation);
  }
  if (!policy.route_serving(status?.phase === 'ready', status?.route?.serving === true)) {
    throw new Error('部署尚未验证，集群状态 ' + (status?.phase ?? 'unknown') +
      '，route.serving=' + String(status?.route?.serving));
  }
  for (const [name, { image }] of Object.entries(images)) {
    const service = status.services?.[name];
    const desired = spec.services[name];
    if (!desired.autoscaling && service?.replicas !== (desired.replicas ?? 1)) {
      const reason = name + ' replicas: expected ' + (desired.replicas ?? 1) + ', observed ' + service?.replicas;
      if (service?.replicas > (desired.replicas ?? 1)) throw pendingRollout(reason, generation);
      throw new Error(reason);
    }
    const digest = image.split('@')[1];
    const readyPods = service?.pods?.filter(pod => pod.ready === true) ?? [];
    if (name.endsWith('-api') && (readyPods.length !== service?.pods?.length || readyPods.length !== service?.replicas)) {
      throw pendingRollout(name + ' still has a retiring or unready API pod', generation);
    }
    const allDigests = readyPods.every(pod => {
      const running = pod.app_container?.image_id;
      return policy.pod_digest(running === digest, Boolean(running?.endsWith('@' + digest)),
        Boolean(running?.endsWith('://' + digest)));
    });
    if (!policy.service_replicas(service?.phase === 'ready', integer(service?.replicas),
        service?.ready >= service?.replicas, service?.updated >= service?.replicas,
        BigInt(readyPods.length), allDigests)) {
      throw new Error(name + ' 缺少本次镜像的就绪副本');
    }
  }
}

export async function deploy(options, manifest, {
  request = fetch, pause = delay, report = () => {},
} = {}) {
  const target = deploymentTarget(options);
  const services = expectedServices(target, manifest);
  if (!options.key) throw new Error('缺少 CHRONO_CD_API_KEY');

  async function call(path, { method = 'GET', body, generation, allowMissing = false } = {}) {
    const headers = { 'X-API-Key': options.key, 'Accept': 'application/json' };
    if (body) {
      headers['Content-Type'] = 'application/json';
      headers['If-Match'] = String(generation);
    }
    const response = await request(proxy + path, {
      method, headers, body: body && JSON.stringify(body),
      redirect: 'error', signal: AbortSignal.timeout(60_000),
    });
    if (!response.ok) {
      const error = await response.json().catch(() => ({}));
      if (policy.missing(allowMissing, response.status, error?.error === 'app_not_found')) return null;
      const code = /^[a-z_]{1,64}$/.test(error?.error) ? ' ' + error.error : '';
      throw new Error('chrono-cd ' + method + ' ' + path + ' HTTP ' + response.status + code);
    }
    return response.json();
  }

  const readOnly = options.verifyGeneration !== undefined;
  const expectedGeneration = Number(options.verifyGeneration);
  if (readOnly && (!/^[1-9]\d*$/.test(options.verifyGeneration) || !Number.isSafeInteger(expectedGeneration))) {
    throw new Error('CD_VERIFY_GENERATION 必须填写已接受的正整数 generation');
  }
  const current = await call(target.paths.app, { allowMissing: !readOnly });
  if (readOnly && current?.generation !== expectedGeneration) {
    throw new Error('只读核验期望 generation ' + expectedGeneration + '，当前为 ' + current?.generation);
  }
  let spec = manifest;
  if (current) {
    checkIdentity(current, options);
    spec = updateSpec(current, services);
  }
  const matches = current ? Object.entries(services).map(([name, { image, env }]) => {
    const live = current.spec.services[name];
    return live.image === image && (!env || live.env?.NYXID_ORG_ID === env.NYXID_ORG_ID);
  }) : [false, false];
  let applied = current;
  if (policy.apply(Boolean(current), matches[0], matches[1])) {
    if (readOnly) throw new Error('原发布工件与所选 generation 的配置或镜像不符');
    const generation = current?.generation ?? 0;
    applied = await call(target.paths.app, { method: 'PUT', body: spec, generation });
    checkIdentity(applied, options);
    if (!policy.next_generation(integer(generation), integer(applied.generation))) throw new Error('PUT 响应的 generation 不符合本次更新');
    report('chrono-cd 已接收 generation ' + applied.generation + '。8 分钟后验收部署。只读恢复使用 CD_VERIFY_GENERATION=' + applied.generation);
    await pause(rolloutDelay);
  }
  report('读取集群状态 ' + target.paths.status + '，generation ' + applied.generation);
  const status = await call(target.paths.status);
  verifyStatus(status, services, spec, applied.generation);
  const apiName = target.prefix + '-api';
  report('Verified all ' + status.services[apiName].pods.length + ' API pods at ' + services[apiName].image);
  const actual = await call(target.paths.app);
  checkIdentity(actual, options);
  if (!policy.same_rollout(integer(applied.generation), integer(actual.generation), actual.owner === applied.owner)) {
    throw new Error('部署验收期间目标应用已更改');
  }
  for (const [name, { image, env }] of Object.entries(services)) {
    const live = actual.spec?.services?.[name];
    if (env && live?.env?.NYXID_ORG_ID !== env.NYXID_ORG_ID) {
      throw new Error(name + ' 的 NYXID_ORG_ID 与部署组织不符');
    }
    if (!policy.live_image(live?.image === image, live?.image_digest === image.split('@')[1])) {
      throw new Error(name + ' 的线上镜像引用或摘要与本次构建不符');
    }
  }
  const url = new URL(actual.url);
  if (url.protocol !== 'https:') throw new Error('chrono-cd 返回的应用地址无效');
  return { project: actual.project, app: actual.name, generation: actual.generation,
    revision: actual.revision, url: url.origin, status: status.phase };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    const env = process.env;
    const result = await deploy({
      repository: env.GITHUB_REPOSITORY, project: env.CD_PROJECT, app: env.CD_APP,
      org: env.CD_ORG, key: env.CHRONO_CD_API_KEY, verifyGeneration: env.CD_VERIFY_GENERATION,
    }, JSON.parse(readFileSync(process.argv[2], 'utf8')), { report: console.log });
    console.log(JSON.stringify(result));
    if (env.GITHUB_OUTPUT) appendFileSync(env.GITHUB_OUTPUT, 'url=' + result.url + '\n');
    if (env.GITHUB_STEP_SUMMARY) appendFileSync(env.GITHUB_STEP_SUMMARY,
      '\n## 部署完成\n\n[' + result.app + '](' + result.url + ') · generation ' +
        result.generation + ' · revision ' + result.revision + '\n');
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
