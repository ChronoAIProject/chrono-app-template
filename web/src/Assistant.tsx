import { useEffect, useRef, useState } from 'react'

export function Assistant() {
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

  return <div ref={container}>
    {failed && <button onClick={() => location.reload()}>Reload to start Nyx assistant</button>}
  </div>
}
