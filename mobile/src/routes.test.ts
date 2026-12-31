import test from 'node:test'
import assert from 'node:assert/strict'
import { destination } from './routes.ts'

test('only the current app scheme and exact home and settings paths may navigate', () => {
  const resolve = (url: string) => destination(url, 'sample-qa')
  assert.equal(resolve('sample-qa://home'), 'home')
  assert.equal(resolve('sample-qa://settings'), 'settings')
  assert.equal(destination('://settings', ''), null)
  for (const target of ['sample://settings', 'https://home', 'sample-qa://', 'sample-qa:///settings',
    'sample-qa://settings?share=true', 'sample-qa://settings#consent', 'sample-qa://settings/qa',
    'sample-qa://language', 'sample-qa://home/', 'sample-qa://%73ettings', 'sample-qa://settings\n']) {
    assert.equal(resolve(target), null)
  }
})

test('only Expo Go accepts the Metro link shape', () => {
  const valid = 'exp://127.0.0.1:8101/--/settings'
  assert.equal(destination(valid, 'sample'), null)
  assert.equal(destination(valid, 'sample', true), 'settings')
  assert.equal(destination('exps://dev.example/--/home', 'sample', true), 'home')
  for (const target of ['exp://localhost/--/foo/--/settings', 'exp://localhost/--/settings?share',
    'exp://localhost/settings', 'exp://user@localhost/--/settings', 'exp://localhost/--/settings/qa']) {
    assert.equal(destination(target, 'sample', true), null)
  }
})
