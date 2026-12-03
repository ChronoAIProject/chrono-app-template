import { useCallback, useEffect, useRef, useState } from 'react'
import { resolveRoute } from './locale'
import { requestSession } from './account'
import type { BrowserSession } from './account'

export function useBrowserAccount() {
  const [session, setSession] = useState<BrowserSession | null>(null)
  const [lastConfirmedSubject, setLastConfirmedSubject] = useState<string>()
  const [error, setError] = useState('')
  const [leaving, setLeaving] = useState(false)
  const current = useRef<AbortController | null>(null)
  const logoutPending = useRef(false)
  const channel = useRef<BroadcastChannel | null>(null)
  const refresh = useCallback(async () => {
    if (logoutPending.current) return
    current.current?.abort()
    const request = new AbortController()
    current.current = request
    setError('')
    try {
      const next = await requestSession('session', request.signal)
      if (!request.signal.aborted) {
        setSession(next)
        setLastConfirmedSubject(next.user?.subject)
        setError('')
      }
    } catch {
      if (!request.signal.aborted) { setSession(null); setError('sessionError') }
    }
  }, [])

  useEffect(() => {
    void refresh()
    try { channel.current = new BroadcastChannel('chrono-app:account') } catch { /* Focus also rechecks the session. */ }
    if (channel.current) {
      channel.current.onmessage = refresh
      // OAuth returns to a new document. Other open tabs may hold the previous account.
      if (resolveRoute(new URL(location.href), null).page === 'account') channel.current.postMessage('refresh')
    }
    const visible = () => { if (document.visibilityState === 'visible') void refresh() }
    const restored = (event: PageTransitionEvent) => { if (event.persisted) void refresh() }
    document.addEventListener('visibilitychange', visible)
    window.addEventListener('pageshow', restored)
    return () => {
      current.current?.abort()
      channel.current?.close()
      channel.current = null
      document.removeEventListener('visibilitychange', visible)
      window.removeEventListener('pageshow', restored)
    }
  }, [refresh])

  async function logout(expectedSubject: string, signal?: AbortSignal) {
    if (logoutPending.current) throw new Error('Sign-out is already in progress.')
    logoutPending.current = true
    setLeaving(true)
    current.current?.abort()
    try {
      const next = await requestSession('logout', signal, fetch, expectedSubject)
      setSession(next)
      setLastConfirmedSubject(next.user?.subject)
      setError('')
      channel.current?.postMessage('refresh')
      return next
    } catch (cause) {
      setSession(null)
      setError('logoutError')
      throw cause
    } finally {
      logoutPending.current = false
      setLeaving(false)
    }
  }

  return { session, lastConfirmedSubject, error, refresh, logout, leaving }
}

export type BrowserAccount = ReturnType<typeof useBrowserAccount>
