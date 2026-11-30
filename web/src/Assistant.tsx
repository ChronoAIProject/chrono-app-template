import { useEffect, useRef, useState } from 'react'

import type { Locale } from './locale'
import { messages } from './messages'

export function Assistant({ locale }: { locale: Locale }) {
  const container = useRef<HTMLDivElement>(null)
  const [failed, setFailed] = useState(false)

  useEffect(() => {
    let mounted = true
    const host = container.current!
    const widget = document.createElement('nyx-assistant')
    widget.dataset.voice = 'false'
    widget.dataset.storage = 'memory'
    async function load() {
      const { NyxAssistantElement } = await import('@chronoai/nyx-assistant-sdk/widget')
      if (!mounted) return
      if (!customElements.get('nyx-assistant')) customElements.define('nyx-assistant', NyxAssistantElement)
      host.append(widget)
    }
    load().catch(() => { if (mounted) setFailed(true) })
    return () => { mounted = false; widget.remove() }
  }, [])

  // The widget observes document.documentElement.lang and updates its open session in place.
  return <div ref={container}>
    {failed && <button onClick={() => location.reload()}>{messages(locale, 'shell').assistantRetry}</button>}
  </div>
}
