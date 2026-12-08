import { useEffect, useState } from 'react'
import { watchConnections, type ConnectionState } from './connectionStream'
import type { Locale } from './locale'
import { messages } from './messages'

export function LiveConnections({ locale }: { locale: Locale }) {
  const t = messages(locale, 'developers')
  const [state, setState] = useState<ConnectionState>('connecting')
  useEffect(() => {
    let stop = watchConnections(setState)
    const hide = () => stop()
    const show = (event: PageTransitionEvent) => {
      if (event.persisted) stop = watchConnections(setState)
    }
    window.addEventListener('pagehide', hide)
    window.addEventListener('pageshow', show)
    return () => {
      window.removeEventListener('pagehide', hide)
      window.removeEventListener('pageshow', show)
      stop()
    }
  }, [])

  return <section className="live-connections" aria-labelledby="live-connections-title">
    <h2 id="live-connections-title">{t.connectionsTitle}</h2>
    <p>{t.connectionsHint}</p>
    <output>{typeof state === 'number' ? t.connectionsCount.replace('{count}', state.toLocaleString(locale))
      : state === 'connecting' ? t.connectionsConnecting : t.connectionsReconnecting}</output>
  </section>
}
