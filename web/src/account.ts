import type { AgentService } from './config'

export function cliServicePrompt(copy: Record<string, string>, origin: string, service?: AgentService): string | null {
  if (new URL(origin).protocol !== 'https:') return null
  const values: Record<string, string> = { origin, id: service?.id ?? '', slug: service?.catalogSlug ?? '' }
  const steps = [copy.cliStart]
  if (service) steps.push(service.catalogSlug ? copy.cliCatalog : copy.cliShared, copy.cliVerify)
  if (!service?.catalogSlug) {
    steps.push(copy.cliPublic, copy.cliPublicAdd,
      'nyxid service add --custom --terminal --slug "$PUBLIC_SLUG" --label "{origin} (public)" --auth-method none --endpoint-url "{origin}" --openapi-spec-url "{origin}/api/nyxid/openapi.json" --output json',
      copy.cliPublicVerify)
  }
  return steps.join('\n\n').replace(/\{(origin|id|slug)\}/g, (_, name: string) => values[name])
}

export type BrowserSession = {
  enabled: boolean
  hostedNyxID?: boolean
  user: { subject: string; name: string | null } | null
}

export type BrowserAccountState = {
  session: BrowserSession | null
  displayIdentity?: string
  lastConfirmedSubject?: string
}

export function updateBrowserAccount(
  previous: BrowserAccountState, result: BrowserSession | 'unavailable' | 'changed',
): BrowserAccountState {
  if (result === 'unavailable') return { ...previous, session: null }
  if (result === 'changed') return { session: null, lastConfirmedSubject: previous.lastConfirmedSubject }
  return {
    session: result,
    displayIdentity: result.user?.name?.trim() || result.user?.subject,
    lastConfirmedSubject: result.user?.subject,
  }
}

export function signInHref(locale: string): string {
  return '/api/auth/nyxid/login?' + new URLSearchParams({ lang: locale })
}

export function authNotice(marker: string | null): string {
  switch (marker) {
    case 'serviceSignIn':
    case 'serviceUnavailable':
    case 'cancelled':
    case 'failed':
    case 'unavailable': return marker
    default: return ''
  }
}

export async function requestSession(
  action: 'session' | 'logout', signal?: AbortSignal, request: typeof fetch = fetch, expectedSubject?: string,
): Promise<BrowserSession> {
  const response = await request('/api/auth/nyxid/' + action, {
    method: action === 'logout' ? 'POST' : 'GET', credentials: 'same-origin',
    headers: { Accept: 'application/json', ...(expectedSubject === undefined ? {} : {
      'X-Chrono-Expected-Subject': encodeURIComponent(expectedSubject),
    }) }, cache: 'no-store', signal,
  })
  if (!response.ok) throw new Error('The session API returned HTTP ' + response.status + '.')
  const data = await response.json()
  if (typeof data?.enabled !== 'boolean') throw new Error('Unexpected session response.')
  const provider = data.hostedNyxID === true ? { hostedNyxID: true } : {}
  if (data.user === null) return { ...provider, enabled: data.enabled, user: null }
  if (action !== 'session' || !data.enabled || typeof data.user?.subject !== 'string' ||
      !data.user.subject || !(data.user.name === null || typeof data.user.name === 'string')) {
    throw new Error('Unexpected session response.')
  }
  return { ...provider, enabled: true, user: { subject: data.user.subject, name: data.user.name } }
}

// Configuration describes the deployment. The browser session cannot attest to a
// personal service connection or the grants on an assistant's selected key.
export function accountSteps(session: BrowserSession | null, unavailable: boolean, leaving: boolean,
  config: { agentService?: AgentService; assistant?: boolean } | null) {
  const browser = unavailable ? 'needsReview'
    : !session || leaving ? 'checkingStatus'
    : session.user ? 'ready' : session.enabled ? 'needsLogin' : 'unconfigured'
  const service = !config ? 'checkingStatus'
    : !config.agentService ? 'setupNeeded'
    : !config.agentService.catalogSlug ? 'shared'
    : browser === 'checkingStatus' || browser === 'needsReview' ? browser
    : !session?.hostedNyxID ? 'hostedRequired'
    : browser === 'ready' ? 'configured' : browser
  const key = !config ? 'checkingStatus' : config.assistant ? 'verifyKey' : 'optional'
  return { browser, service, key }
}
