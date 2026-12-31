import assert from 'node:assert/strict'
import { test } from 'node:test'
import { configForEnvironment } from '../app.config.ts'

const base = {
  name: 'My App', slug: 'my-app', scheme: 'my-app',
  ios: { bundleIdentifier: 'com.example.iosapp', supportsTablet: true },
  android: { package: 'com.example.androidapp', softwareKeyboardLayoutMode: 'resize' as const },
  extra: { locale: 'en' },
}
const qa = {
  APP_VARIANT: 'qa',
  EXPO_PUBLIC_ANALYTICS_ENV: 'qa',
  EXPO_PUBLIC_POSTHOG_REGION: 'eu',
  EXPO_PUBLIC_POSTHOG_QA_KEY: 'phc_fixture',
}

test('unspecified variant defaults to development and misspellings never select production', () => {
  const config = configForEnvironment(base, {})
  assert.deepEqual(config, configForEnvironment(base, { APP_VARIANT: 'development' }))
  assert.equal(config.name, 'My App Dev')
  assert.equal(config.scheme, 'my-app-dev')
  assert.equal(config.ios?.bundleIdentifier, 'com.example.iosapp.dev')
  assert.equal(config.android?.package, 'com.example.androidapp.dev')
  for (const value of ['', 'prod', 'QA', 'production ']) {
    assert.throws(() => configForEnvironment(base, { APP_VARIANT: value }), /APP_VARIANT/)
  }
})

test('QA changes both application IDs and the link scheme while preserving app-specific options', () => {
  const config = configForEnvironment(base, { APP_VARIANT: 'qa' })
  assert.equal(config.name, 'My App QA')
  assert.equal(config.scheme, 'my-app-qa')
  assert.deepEqual(config.ios, { ...base.ios, bundleIdentifier: 'com.example.iosapp.qa' })
  assert.deepEqual(config.android, { ...base.android, package: 'com.example.androidapp.qa' })
  assert.deepEqual(config.extra, { locale: 'en', appVariant: 'qa', posthogQA: undefined })
})

test('production keeps the original identifiers and ignores stale QA configuration', () => {
  const config = configForEnvironment(base, { ...qa, APP_VARIANT: 'production' })
  assert.deepEqual(config, { ...base, extra: { locale: 'en', appVariant: 'production', posthogQA: undefined } })
  assert.equal(JSON.stringify(config).includes('phc_fixture'), false)
  assert.equal(configForEnvironment(base, { ...qa, APP_VARIANT: 'development' }).extra?.posthogQA, undefined)
})

test('only an explicitly configured QA project with a public capture key can reach the manifest', () => {
  assert.deepEqual(configForEnvironment(base, qa).extra?.posthogQA, { token: 'phc_fixture', region: 'eu' })
  for (const override of [
    { EXPO_PUBLIC_ANALYTICS_ENV: undefined }, { EXPO_PUBLIC_ANALYTICS_ENV: 'production' },
    { EXPO_PUBLIC_POSTHOG_REGION: 'unknown' }, { EXPO_PUBLIC_POSTHOG_QA_KEY: 'phx_personal' },
  ]) {
    const config = configForEnvironment(base, { ...qa, ...override })
    assert.equal(config.extra?.posthogQA, undefined)
    assert.equal(JSON.stringify(config).includes('phx_personal'), false)
  }
})

test('missing base identifiers fail before malformed native targets can be generated', () => {
  for (const missing of ['name', 'slug', 'scheme', 'ios', 'android']) {
    assert.throws(() => configForEnvironment({ ...base, [missing]: undefined }, qa), /app.json/)
  }
})
