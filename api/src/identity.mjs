import { createRemoteJWKSet, customFetch, errors, jwtVerify } from 'jose';

export class IdentityError extends Error {
  constructor(status, code) {
    super(code);
    this.status = status;
  }
}

// A host tool binds its browser request to the verified assistant owner. An
// empty header explicitly requests guest access. An absent header is a normal UI request.
export const nyxDiscovery = 'https://api.nyxid.ai/.well-known/openid-configuration';

export function matchesBrowserSubject(request, subject, discovery = nyxDiscovery) {
  const expected = request.headers['x-chrono-expected-subject'];
  if (expected === undefined) return true;
  if (expected === '') return subject === null;
  return discovery === nyxDiscovery && typeof subject === 'string' && expected === encodeURIComponent(subject);
}

const rejected = () => new IdentityError(401, 'invalid_identity');
const unavailable = () => new IdentityError(503, 'identity_unavailable');

function identifier(value) {
  return typeof value === 'string' && value.length > 0 && value.length <= 256 && !/[\s\p{Cc}]/u.test(value);
}

function trustedEndpoint(env, name) {
  const value = env[name];
  const url = URL.canParse(value) ? new URL(value) : null;
  if (!url || url.protocol !== 'https:' || url.username || url.password || url.search || url.hash || value.trim() !== value) {
    throw new Error(name + ' must be an HTTPS URL without credentials, query or fragment');
  }
  return url;
}

// NyxID signs a fresh assertion for each proxied request. Claim its jti only after verification.
// These entries protect the read-only example within one running API process.
function replayGuard() {
  const used = new Map();
  let cleanedAt = 0;
  return (jti, expires, now) => {
    if (now !== cleanedAt) {
      for (const [key, until] of used) {
        if (until <= now) used.delete(key);
      }
      cleanedAt = now;
    }
    if (used.has(jti)) throw rejected();
    if (used.size >= 10000) throw unavailable();
    used.set(jti, expires);
  };
}

export function identityVerifier(env, fetchJwks = fetch) {
  const names = ['NYXID_JWT_ISSUER', 'NYXID_JWKS_URL', 'NYXID_JWT_AUDIENCE', 'NYXID_SERVICE_ID'];
  if (names.every(name => env[name] === undefined)) {
    return () => { throw new IdentityError(503, 'identity_not_configured'); };
  }
  for (const name of names) {
    if (typeof env[name] !== 'string' || !env[name].trim()) throw new Error('Missing ' + name);
  }
  trustedEndpoint(env, 'NYXID_JWT_ISSUER');
  if (!identifier(env.NYXID_SERVICE_ID)) throw new Error('Invalid NYXID_SERVICE_ID');
  const keys = createRemoteJWKSet(trustedEndpoint(env, 'NYXID_JWKS_URL'), {
    [customFetch]: fetchJwks,
    timeoutDuration: 3000,
    cooldownDuration: 5000,
    cacheMaxAge: 300000,
  });
  const claimOnce = replayGuard();
  const resolveKey = async (header, token) => {
    if (header.typ !== 'JWT' || !identifier(header.kid)) throw rejected();
    try {
      return await keys(header, token);
    } catch (error) {
      if (error instanceof errors.JWKSNoMatchingKey) throw rejected();
      throw unavailable();
    }
  };

  return async (headers, { discussion = false } = {}) => {
    const values = headers['x-nyxid-identity-token'];
    if (values?.length !== 1 || values[0].length > 16384) throw rejected();
    let payload;
    try {
      ({ payload } = await jwtVerify(values[0], resolveKey, {
        issuer: env.NYXID_JWT_ISSUER,
        audience: env.NYXID_JWT_AUDIENCE,
        algorithms: ['RS256'],
        requiredClaims: ['exp', 'iat', 'sub', 'jti', 'nyx_service_id'],
        clockTolerance: 5,
      }));
    } catch (error) {
      if (error instanceof IdentityError) throw error;
      throw rejected();
    }

    if (payload.aud !== env.NYXID_JWT_AUDIENCE || payload.nyx_service_id !== env.NYXID_SERVICE_ID ||
        Object.hasOwn(payload, 'token_type') || !identifier(payload.sub) || !identifier(payload.jti)) {
      throw rejected();
    }
    const now = Math.floor(Date.now() / 1000);
    const { iat, exp, nbf } = payload;
    if (!Number.isSafeInteger(iat) || !Number.isSafeInteger(exp) || iat < 0 || iat > now + 5 ||
        exp <= now || exp <= iat || exp - iat > 60 ||
        (nbf !== undefined && (!Number.isSafeInteger(nbf) || nbf < 0 || nbf >= exp))) {
      throw rejected();
    }
    claimOnce(payload.jti, exp, now);
    const identity = { subject: payload.sub, serviceId: payload.nyx_service_id };
    if (discussion) identity.name = typeof payload.name === 'string' ? payload.name.slice(0, 120) : null;
    return identity;
  };
}
