import { IdentityError } from './identity.mjs';

const denied = () => new IdentityError(401, 'invalid_identity');
const unavailable = () => new IdentityError(503, 'organization_unavailable');
const signIn = () => new IdentityError(401, 'organization_sign_in_required');
const roles = new Set(['admin', 'member', 'viewer']);
const isOrgId = value => typeof value === 'string' && /^[a-zA-Z0-9][a-zA-Z0-9_-]{0,127}$/.test(value);

export function discussionsAuth({ browser, verify, env, request = fetch }) {
  // The browser token came from this trusted OIDC installation. Forwarded credentials
  // may only go to its TLS origin, never a URL from the HTTP request.
  const base = new URL(env.NYXID_BASE_URL ?? new URL(env.NYXID_OAUTH_DISCOVERY_URL ?? 'https://api.nyxid.ai').origin);
  if (base.protocol !== 'https:' || base.username || base.password || base.search || base.hash || base.pathname !== '/') {
    throw new Error('NYXID_BASE_URL must be an HTTPS origin');
  }
  const credentials = new WeakMap();
  const signed = new WeakSet();

  async function read(path, token, membership = false) {
    try {
      const reply = await request(new URL(path, base), { redirect: 'error', signal: AbortSignal.timeout(8000),
        headers: { Authorization: 'Bearer ' + token, Accept: 'application/json' } });
      if (reply.status === 401) throw signIn();
      if (membership && [403, 404].includes(reply.status)) return null;
      if (!reply.ok) throw unavailable();
      return await reply.json();
    } catch (error) {
      if (error instanceof IdentityError) throw error;
      throw unavailable();
    }
  }

  async function orgToken(actor) {
    const grant = credentials.get(actor);
    if (!grant) throw signIn();
    const token = grant.session ? await browser.organizationToken(grant.session) : grant.token;
    // Confirm that the stored OAuth or forwarded access token can act for this subject.
    const profile = await read('/oauth/userinfo', token);
    if (profile?.sub !== actor.subject) throw denied();
    return token;
  }

  return {
    async actor(req, { write = false } = {}) {
      const headers = req.headersDistinct;
      const proxy = headers['x-nyxid-identity-token'];
      if (proxy !== undefined || headers.authorization !== undefined) {
        if (!proxy) throw denied();
        const identity = await verify(headers, { discussion: true });
        if (write) throw new IdentityError(403, 'browser_write_required');
        const actor = { subject: identity.subject, name: identity.name, kind: 'proxy' };
        signed.add(actor);
        if (headers.authorization !== undefined) {
          const values = headers.authorization;
          const token = values.length === 1 && /^Bearer ([\x21-\x7e]{1,16384})$/i.exec(values[0])?.[1];
          if (!token || token.includes(',')) throw denied();
          credentials.set(actor, { token });
        }
        return actor;
      }
      const session = await browser.session(req, { write });
      if (!session) return null;
      const actor = { subject: session.user.subject, name: session.user.name, kind: 'browser' };
      credentials.set(actor, { session });
      return actor;
    },
    async organizations(actor) {
      if (!actor) return [];
      const token = await orgToken(actor);
      const data = await read('/api/v1/orgs', token);
      if (!Array.isArray(data?.orgs)) throw unavailable();
      return data.orgs.map(row => {
        const name = row?.display_name || row?.slug;
        if (!isOrgId(row?.id) || typeof name !== 'string' || !name || name.length > 1024 || !roles.has(row.your_role)) throw unavailable();
        return { id: row.id, name, role: row.your_role };
      });
    },
    async role(actor, orgId) {
      if (!actor || !isOrgId(orgId)) return null;
      // Direct access is only used for a stored organization resource: its canonical
      // NyxID ID and the signed subject are both identities from the same authority.
      if (signed.has(actor) && actor.subject === orgId && !credentials.has(actor)) return 'admin';
      const token = await orgToken(actor);
      const row = await read('/api/v1/orgs/' + encodeURIComponent(orgId) + '/authorization', token, true);
      if (!row) return null;
      if (row.id !== orgId || !roles.has(row.your_role)) throw unavailable();
      return row.your_role;
    },
  };
}
