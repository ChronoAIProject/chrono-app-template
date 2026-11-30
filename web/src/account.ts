export type BrowserSession = {
  enabled: boolean
  user: { subject: string; name: string | null } | null
}

export function authNotice(marker: string | null): string {
  switch (marker) {
    case 'cancelled': return 'Sign-in was cancelled.'
    case 'failed': return 'Sign-in could not be completed. Try signing in again.'
    case 'unavailable': return 'NyxID sign-in is temporarily unavailable. Try again later.'
    default: return ''
  }
}

export async function requestSession(
  action: 'session' | 'logout', signal?: AbortSignal, request: typeof fetch = fetch,
): Promise<BrowserSession> {
  const response = await request('/api/auth/nyxid/' + action, {
    method: action === 'logout' ? 'POST' : 'GET', credentials: 'same-origin',
    headers: { Accept: 'application/json' }, cache: 'no-store', signal,
  })
  if (!response.ok) throw new Error('The session API returned HTTP ' + response.status + '.')
  const data = await response.json()
  if (typeof data?.enabled !== 'boolean') throw new Error('Unexpected session response.')
  if (data.user === null) return { enabled: data.enabled, user: null }
  if (action !== 'session' || !data.enabled || typeof data.user?.subject !== 'string' ||
      !data.user.subject || !(data.user.name === null || typeof data.user.name === 'string')) {
    throw new Error('Unexpected session response.')
  }
  return { enabled: true, user: { subject: data.user.subject, name: data.user.name } }
}
