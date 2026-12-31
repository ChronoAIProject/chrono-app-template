import type { Destination } from './routes.ts'
import type { AppEvent } from './telemetry.ts'

export type StarterState = { locale: 'zh' | 'en'; screen: Destination }
export type Action = 'language' | 'settings' | 'back' | { link: Destination }
export const initial: StarterState = { locale: 'zh', screen: 'home' }

export function starter(state: StarterState, action: Action): StarterState {
  if (action === 'language') return { ...state, locale: state.locale === 'zh' ? 'en' : 'zh' }
  if (typeof action === 'object' && state.screen === 'settings') return state
  const screen = typeof action === 'object' ? action.link : action === 'back' ? 'home' : 'settings'
  return state.screen === screen ? state : { ...state, screen }
}

export function eventForChange(before: StarterState, after: StarterState): AppEvent | null {
  if (before.screen !== after.screen) return after.screen === 'settings' ? 'settings_opened' : 'settings_closed'
  return before.locale !== after.locale ? 'language_changed' : null
}
