import { useLayoutEffect, useRef, useState } from 'react'
import { AppState, Platform } from 'react-native'
import { randomUUID } from 'expo-crypto'
import Constants from 'expo-constants'
import { canPost } from './http'
import { eventForChange, type Action, type StarterState } from './starter'
import { qaTarget, startSession, type Session } from './telemetry'

const extra = Constants.expoConfig?.extra
const target = __DEV__ && canPost && extra?.appVariant === 'qa'
  ? qaTarget(extra.posthogQA?.token, extra.posthogQA?.region)
  : null

// These are JS milestones. A frame callback cannot tell us when pixels reached the display.
const moduleStarted = performance.now()

export function useTelemetry(state: StarterState, dispatch: (action: Action) => void) {
  // Each button belongs to one consent snapshot, including when sharing is off.
  const [consent, setConsent] = useState<{ session: Session | null }>({ session: null })
  const active = useRef(consent)
  const [caught, setCaught] = useState(false)
  const foreground = useRef(0)
  // undefined before layout, null once shared. Rotation must not create another sample.
  const firstLayout = useRef<number | null | undefined>(undefined)
  const pending = useRef<{ since: number; session: Session; before: StarterState } | null>(null)

  function onLayout() {
    if (target && firstLayout.current === undefined) firstLayout.current = performance.now() - moduleStarted
  }

  function nextFrame(session: Session, metric: 'action_to_frame_ms' | 'resume_to_frame_ms', since: number) {
    const period = foreground.current
    requestAnimationFrame(() => {
      if (period !== foreground.current || session !== active.current.session || AppState.currentState !== 'active') return
      void session.measure(metric, performance.now() - since)
    })
  }

  function startSharing() {
    if (!target || consent.session || consent !== active.current) return
    const session = startSession(target, Platform.OS, randomUUID())
    if (!session) return
    active.current = { session }
    setConsent(active.current)
    if (typeof firstLayout.current === 'number') {
      void session.measure('js_to_first_layout_ms', firstLayout.current)
      firstLayout.current = null
    }
  }

  function invalidate() {
    const { session } = active.current
    active.current = { session: null }
    pending.current = null
    session?.stop()
  }

  function stopSharing() {
    if (!consent.session || consent !== active.current) return
    invalidate()
    setConsent(active.current)
    setCaught(false)
  }

  useLayoutEffect(() => {
    // Fast Refresh can preserve state while running cleanup and setup again.
    setConsent(active.current)
    setCaught(false)
    let previous = AppState.currentState
    const listener = AppState.addEventListener('change', current => {
      if (current !== 'active') {
        foreground.current++
        pending.current = null
      } else if (previous !== 'active' && active.current.session) {
        nextFrame(active.current.session, 'resume_to_frame_ms', performance.now())
      }
      previous = current
    })
    return () => {
      listener.remove()
      invalidate()
    }
  }, [])

  function onAction(action: Action) {
    if (consent === active.current && consent.session) {
      pending.current = { session: consent.session, since: performance.now(), before: state }
    }
    dispatch(action)
  }

  // Count only changes that reached the UI, never the URL or selected language.
  useLayoutEffect(() => {
    const change = pending.current
    pending.current = null
    if (!change || change.session !== active.current.session) return
    const { before, since, session } = change
    const event = eventForChange(before, state)
    if (!event) return
    nextFrame(session, 'action_to_frame_ms', since)
    void session.track(event)
  }, [state])

  function testException() {
    if (!consent.session || consent !== active.current) return
    try {
      throw new Error('Sample error')
    } catch {
      // Never serialize arbitrary error messages or stacks.
      setCaught(true)
      void consent.session.track('$exception')
    }
  }

  return { available: !!target, enabled: !!consent.session, caught, startSharing, stopSharing, onLayout, onAction, testException }
}
