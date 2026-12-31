import { onCLS, onFCP, onINP, onLCP, onTTFB, type Metric } from 'web-vitals'
import { requireCaptureReceipt } from '../posthog.ts'
import type { Destination } from './metrics.ts'

const names = ['LCP', 'INP', 'CLS', 'FCP', 'TTFB'] as const
type Reading = Pick<Metric, 'name' | 'value' | 'rating'>
const anonymousSession = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i
type Platform = 'ios' | 'android' | 'other'

export function platform(agent: string, touches: number): Platform {
  if (/Android/i.test(agent)) return 'android'
  if (/iPhone|iPad|iPod/i.test(agent) || (/Macintosh/.test(agent) && touches > 1 && !/Chrome\//.test(agent))) return 'ios'
  return 'other'
}

// A document may outlive several SPA routes. Keep only scalars, never PerformanceEntry objects.
export function createReporter(target: Destination, id: string, os: Platform, signal: AbortSignal,
  request: typeof fetch = fetch) {
  const latest = new Map<Metric['name'], { value: number; revision: number }>()
  return async ({ name, value, rating }: Reading) => {
    if (signal.aborted || !anonymousSession.test(id) || !names.includes(name) || !Number.isFinite(value) || value < 0
      || !['good', 'needs-improvement', 'poor'].includes(rating) || !['ios', 'android', 'other'].includes(os)) return
    const last = latest.get(name)
    if (last?.value === value) return
    const revision = (last?.revision ?? 0) + 1
    latest.set(name, { value, revision })
    const response = await request(target.endpoint, {
      method: 'POST', signal, keepalive: true, credentials: 'omit', redirect: 'error',
      referrerPolicy: 'no-referrer', cache: 'no-store', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        api_key: target.token, distinct_id: id, event: 'web_vital',
        properties: {
          environment: target.stage, $process_person_profile: false, $geoip_disable: true,
          platform: os, metric_name: name, metric_value: value, metric_rating: rating, revision,
        },
      }),
    })
    if (!signal.aborted) await requireCaptureReceipt(response)
  }
}

// Buffered entries and CLS/INP span the document. Never forward them to a later
// consent or account, even after a back/forward cache restore.
let installed = false

export function monitorPerformance(target: Destination, id: string, signal: AbortSignal, failed: () => void) {
  if (installed || signal.aborted || !anonymousSession.test(id) || navigator.doNotTrack === '1') return
  installed = true
  const report = createReporter(target, id, platform(navigator.userAgent, navigator.maxTouchPoints), signal)
  const measure = (metric: Metric) => {
    if (signal.aborted || navigator.doNotTrack === '1') return
    void report(metric).catch(() => { if (!signal.aborted) failed() })
  }
  onLCP(measure)
  onFCP(measure)
  onTTFB(measure)
  onCLS(measure)
  onINP(measure)
}
