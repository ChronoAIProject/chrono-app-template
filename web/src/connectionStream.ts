export type ConnectionState = number | 'connecting' | 'reconnecting'

export function watchConnections(
  publish: (state: ConnectionState) => void,
  openSocket = () => new WebSocket('/api/v1/live/connections'),
) {
  let socket: WebSocket | undefined
  let retryTimer: ReturnType<typeof setTimeout>
  let retryDelay = 1000

  function reconnect() {
    publish('reconnecting')
    retryTimer = setTimeout(connect, retryDelay)
    retryDelay = Math.min(retryDelay * 2, 30000)
  }

  function connect() {
    try {
      socket = openSocket()
    } catch {
      reconnect()
      return
    }
    const current = socket
    current.onclose = reconnect
    current.onmessage = ({ data }) => {
      let count: unknown
      if (typeof data === 'string') {
        try { count = JSON.parse(data)?.connections } catch { /* Reject malformed frames below. */ }
      }
      if (typeof count !== 'number' || !Number.isSafeInteger(count) || count < 1) {
        current.close()
        return
      }
      retryDelay = 1000
      publish(count)
    }
  }

  publish('connecting')
  connect()
  return () => {
    clearTimeout(retryTimer)
    if (socket) {
      socket.onmessage = null
      socket.onclose = null
      socket.close()
    }
  }
}
