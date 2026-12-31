import type { ModuleKey } from '../config.ts'
import { requireCaptureReceipt } from '../posthog.ts'

type Build = Record<string, string | boolean | undefined>
export type Destination = { stage: 'qa' | 'production'; token: string; endpoint: string }

// Only an exact, configured site origin can select its own project. No fallback
// between environments and no endpoint or key supplied by a URL or Studio file.
export function destination(env: Build, origin: string, doNotTrack?: string | null): Destination | null {
  const stage = env.VITE_ANALYTICS_ENV
  if (doNotTrack === '1' || (stage !== 'qa' && stage !== 'production')) return null
  const { VITE_POSTHOG_QA_KEY: qa, VITE_POSTHOG_PRODUCTION_KEY: production, VITE_POSTHOG_REGION: region } = env
  const token = stage === 'qa' ? qa : production
  const expected = stage === 'qa' ? env.VITE_POSTHOG_QA_ORIGIN : env.VITE_POSTHOG_PRODUCTION_ORIGIN
  if (qa === production || typeof token !== 'string' || !/^phc_[a-zA-Z0-9_-]+$/.test(token)
    || expected !== origin || env.VITE_POSTHOG_QA_ORIGIN === env.VITE_POSTHOG_PRODUCTION_ORIGIN
    || (region !== 'us' && region !== 'eu')) return null
  try {
    const source = new URL(origin)
    const local = ['localhost', '127.0.0.1', '[::1]'].includes(source.hostname)
    if (source.origin !== origin || (local ? stage !== 'qa' : source.protocol !== 'https:')) return null
  } catch { return null }
  return { stage, token, endpoint: 'https://' + region + '.i.posthog.com/i/v0/e/' }
}

export function createConsentIssuer(load = async () => (await import('./performance.ts')).monitorPerformance) {
  // Buffered timings belong to the whole document. Reserve them on the first
  // opt-in, before import or effect replay, without retaining a previous ID.
  let available = true
  return (subject: string | null) => {
    const id = crypto.randomUUID()
    const canMeasure = available
    available = false
    async function startPerformance(target: Destination, signal: AbortSignal, failed: () => void) {
      if (!canMeasure || signal.aborted) return
      const monitor = await load()
      if (!signal.aborted) monitor(target, id, signal, failed)
    }
    return { id, subject, startPerformance }
  }
}

const events = ['notifications', 'activity', 'connections'] as const

export async function recordVisit(target: Destination | null, anonymousId: string | null, page: ModuleKey,
  signal: AbortSignal, request: typeof fetch = fetch) {
  if (!target || !anonymousId || signal.aborted || !events.some(key => page === key)) return
  // Never spread route, config, actor, query, task, title or error objects into an event.
  const response = await request(target.endpoint, {
    signal, method: 'POST', credentials: 'omit', redirect: 'error', referrerPolicy: 'no-referrer', cache: 'no-store',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({
      api_key: target.token, distinct_id: anonymousId, event: 'workspace_module_viewed',
      properties: { module: page, environment: target.stage, $process_person_profile: false, $geoip_disable: true },
    }),
  })
  await requireCaptureReceipt(response)
}
