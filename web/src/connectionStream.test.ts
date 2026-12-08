import assert from 'node:assert/strict'
import test from 'node:test'
import { watchConnections, type ConnectionState } from './connectionStream.ts'

class Socket {
  onmessage: ((event: { data: unknown }) => void) | null = null
  onclose: (() => void) | null = null
  closed = false
  close() {
    this.closed = true
    this.onclose?.()
  }
}

test('subscribers receive snapshots, reconnect after a close, and release the next socket', t => {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  const sockets: Socket[] = []
  const states: ConnectionState[] = []
  const stop = watchConnections(state => states.push(state), () => {
    const socket = new Socket()
    sockets.push(socket)
    return socket
  })
  sockets[0].onmessage?.({ data: '{"connections":1}' })
  sockets[0].onmessage?.({ data: '{"connections":2}' })
  sockets[0].close()
  assert.deepEqual(states, ['connecting', 1, 2, 'reconnecting'])
  t.mock.timers.tick(1000)
  sockets[1].onmessage?.({ data: '{"connections":1}' })
  stop()
  assert.equal(sockets[1].closed, true)
  sockets[1].onmessage?.({ data: '{"connections":3}' })
  t.mock.timers.tick(60000)
  assert.equal(sockets.length, 2)
  assert.equal(states.at(-1), 1)
})

test('invalid frames never become counts and leaving cancels the pending reconnect', t => {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  for (const data of ['null', 'not JSON', '{"connections":0}', '{"connections":"1"}', '{"connections":1.5}', new ArrayBuffer(1)]) {
    const socket = new Socket()
    const states: ConnectionState[] = []
    let attempts = 0
    const stop = watchConnections(state => states.push(state), () => { attempts++; return socket })
    socket.onmessage?.({ data })
    assert.equal(socket.closed, true)
    assert.deepEqual(states, ['connecting', 'reconnecting'])
    stop()
    t.mock.timers.tick(60000)
    assert.equal(attempts, 1)
  }
})
