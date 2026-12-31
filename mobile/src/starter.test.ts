import assert from 'node:assert/strict'
import test from 'node:test'
import { initial, starter, eventForChange } from './starter.ts'
import { messages } from './messages.ts'

test('switching language keeps the active screen and returning home keeps the language', () => {
  assert.deepEqual(initial, { locale: 'zh', screen: 'home' })
  const settings = starter(initial, 'settings')
  const english = starter(settings, 'language')
  assert.deepEqual(english, { locale: 'en', screen: 'settings' })
  const home = starter(english, 'back')
  assert.equal(messages[home.locale].settings, 'Settings')
  assert.deepEqual(starter(home, 'language'), initial)
  assert.equal(messages[initial.locale].settings, '设置')
})

test('links can open settings but cannot dismiss an active dialog', () => {
  const english = starter(initial, 'language')
  const opened = starter(english, { link: 'settings' })
  assert.deepEqual(opened, { locale: 'en', screen: 'settings' })
  for (const link of ['home', 'settings'] as const) {
    assert.equal(starter(opened, { link }), opened)
  }
  assert.deepEqual(starter(opened, 'back'), english)
  assert.equal(starter(english, { link: 'home' }), english)
})

test('QA events describe committed changes only', () => {
  const settings = starter(initial, 'settings')
  const english = starter(settings, 'language')
  const home = starter(english, 'back')
  assert.equal(eventForChange(initial, settings), 'settings_opened')
  assert.equal(eventForChange(settings, english), 'language_changed')
  assert.equal(eventForChange(english, home), 'settings_closed')
  assert.equal(eventForChange(home, starter(home, 'back')), null)
  assert.equal(eventForChange(settings, starter(settings, 'settings')), null)
  assert.equal(eventForChange(settings, starter(english, 'language')), null)
})
