import * as oidc from 'openid-client';
import { EncryptJWT, jwtDecrypt } from 'jose';

const authPath = '/api/auth/nyxid';
const defaultDiscovery = 'https://api.nyxid.ai/.well-known/openid-configuration';
const flowLifetime = 600;
const sessionLifetime = 3600;

function secureUrl(raw, label, allowLocal = false) {
  const url = URL.canParse(raw) ? new URL(raw) : undefined;
  const local = url && allowLocal && url.protocol === 'http:' &&
    ['localhost', '127.0.0.1', '[::1]'].includes(url.hostname);
  if (!url || (url.protocol !== 'https:' && !local) || url.username || url.password || url.search || url.hash) {
    throw new Error('Invalid ' + label);
  }
  return url;
}

function settings(env) {
  const fields = ['NYXID_OAUTH_CLIENT_ID', 'NYXID_OAUTH_CLIENT_SECRET', 'NYXID_OAUTH_ENCRYPTION_KEY'];
  if (fields.every(field => env[field] === undefined) && env.NYXID_OAUTH_DISCOVERY_URL === undefined) return null;
  for (const field of [...fields, 'PUBLIC_BASE_URL']) {
    if (!env[field]?.trim()) throw new Error('Missing ' + field);
  }
  const base = secureUrl(env.PUBLIC_BASE_URL, 'PUBLIC_BASE_URL', true);
  if (base.pathname !== '/') throw new Error('PUBLIC_BASE_URL must be an origin');
  const discovery = secureUrl(env.NYXID_OAUTH_DISCOVERY_URL ?? defaultDiscovery, 'NYXID_OAUTH_DISCOVERY_URL');
  if (!discovery.pathname.includes('/.well-known/')) throw new Error('Expected the OIDC discovery document URL');
  const key = Buffer.from(env.NYXID_OAUTH_ENCRYPTION_KEY, 'base64');
  if (key.length !== 32 || key.toString('base64') !== env.NYXID_OAUTH_ENCRYPTION_KEY) {
    throw new Error('NYXID_OAUTH_ENCRYPTION_KEY must encode 32 bytes as standard base64');
  }
  return { origin: base.origin, secure: base.protocol === 'https:', key, discovery,
    clientId: env.NYXID_OAUTH_CLIENT_ID, clientSecret: env.NYXID_OAUTH_CLIENT_SECRET };
}

function cookies(config) {
  const cookieName = purpose => (config.secure ? '__Host-' : '') + 'chrono-' + purpose;
  const serialize = (purpose, value, seconds) =>
    cookieName(purpose) + '=' + value + '; Path=/; HttpOnly; SameSite=Lax; Max-Age=' + seconds +
    (config.secure ? '; Secure' : '');
  const audience = purpose => JSON.stringify([config.origin, config.clientId, config.discovery.href, purpose]);
  return {
    clear: purpose => serialize(purpose, '', 0),
    async seal(purpose, data, seconds) {
      const token = await new EncryptJWT(data)
        .setProtectedHeader({ alg: 'dir', enc: 'A256GCM' })
        .setAudience(audience(purpose))
        .setExpirationTime(Math.floor(Date.now() / 1000) + seconds)
        .encrypt(config.key);
      return serialize(purpose, token, seconds);
    },
    async read(purpose, request) {
      const prefix = cookieName(purpose) + '=';
      const candidates = (request.headers.cookie ?? '').split(';').map(v => v.trim()).filter(v => v.startsWith(prefix));
      if (candidates.length !== 1 || candidates[0].length > 4096) return null;
      try {
        const { payload } = await jwtDecrypt(candidates[0].slice(prefix.length), config.key, {
          keyManagementAlgorithms: ['dir'], contentEncryptionAlgorithms: ['A256GCM'],
          audience: audience(purpose), requiredClaims: ['exp'],
        });
        return payload;
      } catch {
        return null;
      }
    },
  };
}

export function browserAuth(env, providerFetch = fetch) {
  const config = settings(env);
  const jar = config && cookies(config);
  const callback = config && new URL(authPath + '/callback', config.origin);
  let discoveryRequest;
  function provider() {
    // The NyxID discovery URL and its published issuer use different origins.
    // openid-client uses the fetched issuer when validating signed ID tokens.
    discoveryRequest ??= oidc.discovery(config.discovery, config.clientId,
      { id_token_signed_response_alg: 'RS256' }, oidc.ClientSecretPost(config.clientSecret), {
        [oidc.customFetch]: providerFetch,
        execute: [oidc.enableNonRepudiationChecks],
        timeout: 8,
      }).catch(error => {
        discoveryRequest = undefined;
        throw error;
      });
    return discoveryRequest;
  }

  return async (request, response, path, send) => {
    response.setHeader('Cache-Control', 'no-store');
    response.setHeader('Referrer-Policy', 'no-referrer');
    function redirect(location) {
      response.writeHead(302, { Location: location });
      response.end();
    }
    const route = path.slice(authPath.length);
    const method = route === '/logout' ? 'POST' : 'GET';
    if (request.method !== method) {
      response.setHeader('Allow', method);
      return send(405, { error: 'method_not_allowed' });
    }
    switch (route) {
      case '/session': {
        const session = jar && await jar.read('session', request);
        return send(200, { enabled: !!config, user: session?.user ?? null });
      }
      case '/logout':
        if (config && request.headers.origin !== config.origin) return send(403, { error: 'invalid_origin' });
        if (jar) response.setHeader('Set-Cookie', [jar.clear('session'), jar.clear('flow')]);
        return send(200, { enabled: !!config, user: null });
      case '/login': {
        if (!config) return redirect('/?auth=unavailable#account');
        try {
          const state = oidc.randomState();
          const nonce = oidc.randomNonce();
          const verifier = oidc.randomPKCECodeVerifier();
          const url = oidc.buildAuthorizationUrl(await provider(), {
            response_type: 'code', redirect_uri: callback.href, scope: 'openid profile', state, nonce,
            code_challenge: await oidc.calculatePKCECodeChallenge(verifier), code_challenge_method: 'S256',
          });
          response.setHeader('Set-Cookie', await jar.seal('flow', { state, nonce, verifier }, flowLifetime));
          return redirect(url.href);
        } catch {
          return redirect('/?auth=unavailable#account');
        }
      }
      case '/callback': {
        if (!config) return redirect('/?auth=unavailable#account');
        const flow = await jar.read('flow', request);
        response.setHeader('Set-Cookie', jar.clear('flow'));
        if (!flow) return redirect('/?auth=failed#account');
        const url = new URL(callback);
        url.search = request.url.slice(path.length);
        try {
          const tokens = await oidc.authorizationCodeGrant(await provider(), url, {
            expectedState: flow.state, expectedNonce: flow.nonce, pkceCodeVerifier: flow.verifier, idTokenExpected: true,
          });
          const claims = tokens.claims();
          if (!claims?.sub || claims.sub.length > 255) return redirect('/?auth=failed#account');
          const user = { subject: claims.sub, name: typeof claims.name === 'string' ? claims.name.slice(0, 120) : null };
          const remaining = Math.min(sessionLifetime, claims.exp - Math.floor(Date.now() / 1000));
          if (remaining <= 0) return redirect('/?auth=failed#account');
          response.setHeader('Set-Cookie', [jar.clear('flow'), await jar.seal('session', { user }, remaining)]);
          return redirect('/#account');
        } catch (error) {
          const denied = error instanceof oidc.AuthorizationResponseError && error.error === 'access_denied';
          return redirect(denied ? '/?auth=cancelled#account' : '/?auth=failed#account');
        }
      }
      default: return send(404, { error: 'not_found' });
    }
  };
}
