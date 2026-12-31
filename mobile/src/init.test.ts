import assert from 'node:assert/strict'
import {
  copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, renameSync, rmSync, symlinkSync, writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { test, type TestContext } from 'node:test'
import { configForEnvironment } from '../app.config.ts'
import { createProject } from '../init.ts'

const options = ['--name', '远山 Studio', '--slug', 'north-star', '--id', 'org.sample.northstar']
const read = (file: string) => readFileSync(file, 'utf8')

function workspace(t: TestContext) {
  const root = mkdtempSync(join(tmpdir(), 'mobile-init-'))
  t.after(() => rmSync(root, { recursive: true, force: true }))
  return root
}

test('a standalone copy uses the new brand, package, environment IDs and routes', t => {
  const dest = join(workspace(t), 'my app')
  createProject([dest, ...options, '--scheme', 'northstar', '--color', '#315B8A'])
  const { expo } = JSON.parse(read(join(dest, 'app.json')))
  assert.equal(expo.name, '远山 Studio')
  assert.equal(expo.slug, 'north-star')
  assert.equal(expo.extra.brandColor, '#315B8A')
  assert.equal(JSON.parse(read(join(dest, 'package.json'))).name, 'north-star')
  const qa = configForEnvironment(expo, { APP_VARIANT: 'qa' })
  assert.equal(qa.scheme, 'northstar-qa')
  assert.equal(qa.ios?.bundleIdentifier, 'org.sample.northstar.qa')
  assert.equal(qa.android?.package, 'org.sample.northstar.qa')
  assert.equal(qa.android?.softwareKeyboardLayoutMode, 'resize')
  assert.equal(qa.extra?.posthogQA, undefined)
  for (const file of [
    'src/Controls.tsx', 'App.tsx', 'src/starter.ts', 'pnpm-lock.yaml', 'app.config.ts',
    '.maestro/test.sh', '.maestro/starter.yaml', '.maestro/navigation.yaml', '.maestro/language.yaml',
  ]) {
    assert.equal(read(join(dest, file)), read(join(import.meta.dirname, '..', file)))
  }
  const builds = read(join(dest, 'BUILDS.md'))
  assert.match(builds, /sh \.maestro\/test\.sh /)
  assert.match(builds, /org\.sample\.northstar\.qa/)
  assert.doesNotMatch(builds, /\.chrono-harness|\.\.\/\.github\//)
  assert.ok(read(join(dest, 'NAVIGATION.md')).includes('northstar-qa://settings'))
  assert.equal(existsSync(join(dest, 'init.ts')), false)
  assert.equal(existsSync(join(dest, 'src/init.test.ts')), false)
  for (const file of ['README.md', 'README.zh.md']) {
    const guide = read(join(dest, file))
    assert.ok(guide.includes('远山 Studio QA | org.sample.northstar.qa | northstar-qa'))
    assert.doesNotMatch(guide, /mobile\/init.ts|Chrono Mobile/)
  }
})

test('Android writes retain only the five module inputs and reject missing entries or links', t => {
  const root = workspace(t)
  const source = join(root, 'mobile')
  const module = 'modules/single-post/'
  const main = 'bridge/src/main/java/expo/modules/singlepost/SinglePostModule.kt'
  const required = ['expo-module.config.json', 'bridge/build.gradle', 'bridge/src/main/AndroidManifest.xml',
    main, 'bridge/src/test/java/expo/modules/singlepost/SinglePostTest.kt']
  createProject([source, ...options])
  for (const file of required) {
    assert.equal(read(join(source, module, file)), read(join(import.meta.dirname, '..', module, file)))
  }

  mkdirSync(join(root, '.chrono-harness'))
  const registry = '.chrono-harness/FILEMAP.json'
  const inventory = JSON.parse(read(join(import.meta.dirname, '../..', registry)))
  const extra = module + 'bridge/src/main/java/expo/modules/singlepost/Local.kt'
  writeFileSync(join(source, extra), 'private')
  inventory.files.push({ path: 'mobile/' + extra })
  writeFileSync(join(root, registry), JSON.stringify(inventory))
  const dest = join(root, 'copy')
  createProject([dest, ...options], source)
  assert.equal(existsSync(join(dest, extra)), false)

  const blocked = join(root, 'blocked')
  for (const file of [main, 'bridge/src/main/java']) {
    const path = join(source, module, file)
    renameSync(path, path + '.original')
    symlinkSync(path + '.original', path, file === main ? 'file' : 'dir')
    assert.throws(() => createProject([blocked, ...options], source), /Invalid template file/)
    assert.equal(existsSync(blocked), false)
    rmSync(path)
    renameSync(path + '.original', path)
  }
  inventory.files = inventory.files.filter(({ path }: { path: string }) => path !== 'mobile/' + module + main)
  writeFileSync(join(root, registry), JSON.stringify(inventory))
  assert.throws(() => createProject([blocked, ...options], source), /SinglePostModule.kt/)
  assert.equal(existsSync(blocked), false)
})

test('only the registered Maestro runner is copied and it must be a regular file', t => {
  const root = workspace(t)
  const source = createProject([join(root, 'mobile'), ...options])
  const registry = '.chrono-harness/FILEMAP.json'
  const { files } = JSON.parse(read(join(import.meta.dirname, '../..', registry))) as { files: { path: string }[] }
  const runner = '.maestro/test.sh'
  const extra = ['.maestro/other.sh', '.maestro/nested/test.sh', 'outside.sh']
  mkdirSync(join(source, '.maestro/nested'))
  for (const file of [runner, ...extra]) writeFileSync(join(source, file), 'private')
  mkdirSync(join(root, '.chrono-harness'))
  const entries = [...files, ...extra.map(file => ({ path: 'mobile/' + file })), { path: 'mobile/.maestro/../outside.sh' }]
  writeFileSync(join(root, registry), JSON.stringify({ files: entries.filter(f => f.path !== 'mobile/' + runner) }))
  const copy = createProject([join(root, 'copy'), ...options], source)
  for (const file of [runner, ...extra]) assert.equal(existsSync(join(copy, file)), false, file)

  writeFileSync(join(root, registry), JSON.stringify({ files: entries }))
  rmSync(join(source, runner))
  symlinkSync(join(source, 'outside.sh'), join(source, runner))
  assert.throws(() => createProject([join(root, 'linked'), ...options], source), /Invalid template file: \.maestro\/test\.sh/)
  assert.equal(existsSync(join(root, 'linked')), false)
})

test('a dirty checkout never contributes private settings, generated files or symbolic links', t => {
  const root = workspace(t)
  const source = join(root, 'mobile')
  createProject([source, ...options])
  assert.equal(JSON.parse(read(join(source, 'app.json'))).expo.scheme, 'north-star')
  assert.equal(JSON.parse(read(join(source, 'app.json'))).expo.extra.brandColor, '#11634F')
  mkdirSync(join(root, '.chrono-harness'))
  const registry = '.chrono-harness/FILEMAP.json'
  copyFileSync(join(import.meta.dirname, '../..', registry), join(root, registry))
  writeFileSync(join(source, '.npmrc'), 'private')
  writeFileSync(join(source, '.env.example'), 'EXPO_PUBLIC_POSTHOG_QA_KEY=private')
  const files = ['.env', '.env.local', '.git/config', 'node_modules/lib.ts', 'ios/a', 'android/b',
    'dist/index.js', '.expo/state', 'src/local.ts', '.maestro/tests/run.yaml']
  for (const file of files) {
    const path = join(source, file)
    mkdirSync(join(path, '..'), { recursive: true })
    writeFileSync(path, 'private')
  }
  const dest = join(root, 'copy')
  createProject([dest, ...options], source)
  assert.equal(read(join(dest, '.npmrc')), 'node-linker=hoisted\n')
  assert.doesNotMatch(read(join(dest, '.env.example')), /private/)
  assert.throws(() => createProject([join(source, 'nested'), ...options], source), /outside/)
  for (const file of files) assert.equal(existsSync(join(dest, file)), false, file)
  rmSync(join(source, 'src/starter.ts'))
  symlinkSync(join(source, '.env'), join(source, 'src/starter.ts'))
  assert.throws(() => createProject([join(root, 'linked'), ...options], source), /starter.ts/)
  assert.equal(existsSync(join(root, 'linked')), false)
})

test('invalid input and existing destinations never create or overwrite files', t => {
  const root = workspace(t)
  const dest = join(root, 'app')
  for (const [flag, value] of [['--name', ' '], ['--slug', '../x'], ['--id', 'app.42'], ['--id', 'org.class'],
    ['--scheme', 'app://'], ['--color', 'blue'], ['--unknown', 'x']]) {
    assert.throws(() => createProject([dest, ...options, flag, value]), new RegExp(flag))
    assert.equal(existsSync(dest), false)
  }
  mkdirSync(dest)
  assert.throws(() => createProject([dest, ...options]), /EEXIST/)
  writeFileSync(join(dest, 'app.json'), 'keep')
  symlinkSync(dest, join(root, 'alias'), 'dir')
  for (const name of ['app', 'alias']) assert.throws(() => createProject([join(root, name), ...options]), /EEXIST/)
  assert.deepEqual(readdirSync(dest), ['app.json'])
  assert.equal(read(join(dest, 'app.json')), 'keep')
})
