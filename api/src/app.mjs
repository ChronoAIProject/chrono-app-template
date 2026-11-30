import { createServer } from 'node:http';
import { IdentityError, identityVerifier } from './identity.mjs';
import { browserAuth } from './browser-auth.mjs';
import openapi from './openapi.json' with { type: 'json' };

const fields = openapi.components.schemas.AppConfig.properties;

export function validateConfig(value) {
  const name = value?.name;
  if (typeof name !== 'string' || !name.trim() || [...name.trim()].length > fields.name.maxLength || /\p{Cc}/u.test(name)) {
    throw new Error('app.config.json requires a name of 1–80 characters without control characters');
  }
  if (!fields.layout.enum.includes(value.layout)) {
    throw new Error('app.config.json layout must be one of ' + fields.layout.enum.join(', '));
  }
  if (!fields.theme.enum.includes(value.theme)) {
    throw new Error('app.config.json theme must be one of ' + fields.theme.enum.join(', '));
  }
  return { name: name.trim(), layout: value.layout, theme: value.theme };
}

export function createApi(config, env, fetchJwks, fetchOidc) {
  const app = validateConfig(config);
  const assistant = env.NYX_ASSISTANT_ENABLED ?? 'true';
  if (!['true', 'false'].includes(assistant)) throw new Error('NYX_ASSISTANT_ENABLED must be true or false');
  app.assistant = assistant === 'true';
  const specification = { ...openapi, info: { ...openapi.info, title: app.name } };
  const verify = identityVerifier(env, fetchJwks);
  const browser = browserAuth(env, fetchOidc);
  return createServer(async (request, response) => {
    const send = (status, payload) => {
      response.writeHead(status, {
        'Content-Type': 'application/json; charset=utf-8',
        'Cache-Control': 'no-store',
        'X-Content-Type-Options': 'nosniff',
      });
      response.end(JSON.stringify(payload));
    };
    const path = request.url.split('?', 1)[0];
    if (path.startsWith('/api/auth/nyxid/')) return browser(request, response, path, send);
    if (request.method !== 'GET') {
      response.setHeader('Allow', 'GET');
      return send(405, { error: 'method_not_allowed' });
    }
    switch (path) {
      case '/api/healthz': return send(200, { status: 'ok' });
      case '/api/app': return send(200, app);
      case '/api/openapi.json': return send(200, specification);
      case '/api/v1/me':
        try {
          return send(200, await verify(request.headersDistinct));
        } catch (error) {
          if (error instanceof IdentityError) return send(error.status, { error: error.message });
          return send(500, { error: 'internal_error' });
        }
      default: return send(404, { error: 'not_found' });
    }
  });
}
