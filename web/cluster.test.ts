import assert from 'node:assert/strict'
import { once } from 'node:events'
import test from 'node:test'

test('the proxied presence stream delivers its current connection count', { timeout: 8000 }, async () => {
  const socket = new WebSocket('ws://127.0.0.1:5173/api/v1/live/connections')
  try {
    const [frame] = await once(socket, 'message', { signal: AbortSignal.timeout(5000) })
    const { connections } = JSON.parse(frame.data)
    assert.ok(Number.isSafeInteger(connections) && connections > 0)
  } finally {
    socket.close()
  }
})
