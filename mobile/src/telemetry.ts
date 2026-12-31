import { requestJson } from './http.ts'

const actions = ['settings_opened', 'settings_closed', 'language_changed'] as const
const metrics = ['js_to_first_layout_ms', 'resume_to_frame_ms', 'action_to_frame_ms'] as const
const uuidV4 = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i

export type AppEvent = typeof actions[number]
export type Metric = typeof metrics[number]
type Target = { token: string; region: 'us' | 'eu' }
type Result = 'accepted' | 'failed' | 'skipped'
export type Session = {
  track(event: AppEvent | '$exception'): Promise<Result>
  measure(name: Metric, elapsedMs: number): Promise<Result>
  stop(): void
}

export function qaTarget(token: string | undefined, region: string | undefined): Target | null {
  if (typeof token !== 'string' || !/^phc_[a-zA-Z0-9_-]+$/.test(token) || (region !== 'us' && region !== 'eu')) {
    return null
  }
  return { token, region }
}

// The caller supplies a new random ID on each opt-in. No persistence, queuing or retries.
export function startSession(target: Target | null, platform: string, id: string, request?: typeof fetch): Session | null {
  const qa = qaTarget(target?.token, target?.region)
  if (!qa || (platform !== 'ios' && platform !== 'android') || typeof id !== 'string' || !uuidV4.test(id)) return null

  const { token, region } = qa
  const endpoint = 'https://' + region + '.i.posthog.com/i/v0/e/'
  const session = new AbortController()
  const { signal } = session

  async function send(event: AppEvent | '$exception' | 'native_performance', metric?: {
    metric_name: Metric; metric_value: number
  }): Promise<Result> {
    if (signal.aborted) return 'skipped'
    const response = await requestJson(endpoint, {
      method: 'POST', signal,
      validate: (data): data is { status: 1 | 'Ok' } =>
        typeof data === 'object' && data !== null && 'status' in data && (data.status === 1 || data.status === 'Ok'),
      body: {
        api_key: token, distinct_id: id, event,
        properties: {
          environment: 'qa', platform, $process_person_profile: false, $geoip_disable: true, ...metric,
          $exception_list: event === '$exception' ? [{
            type: 'Error', value: 'Sample error', mechanism: { handled: true, synthetic: false },
          }] : undefined,
        },
      },
    }, request)
    if (signal.aborted) return 'skipped'
    return response.ok ? 'accepted' : 'failed'
  }

  return {
    async track(event) {
      if (event !== '$exception' && !actions.includes(event)) return 'skipped'
      return send(event)
    },
    async measure(name, elapsedMs) {
      if (!metrics.includes(name) || !Number.isFinite(elapsedMs) || elapsedMs < 0) return 'skipped'
      return send('native_performance', { metric_name: name, metric_value: elapsedMs })
    },
    stop() {
      session.abort()
    },
  }
}
