import { lstatSync, mkdirSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs'
import { basename, dirname, join, resolve, sep } from 'node:path'
import { parseArgs } from 'node:util'

const usage = 'node mobile/init.ts <new-directory> --name "North Star" --slug north-star --id org.example.northstar [--scheme northstar] [--color "#315B8A"]'
const singlePostFiles = new Set([
  'modules/single-post/expo-module.config.json',
  'modules/single-post/bridge/build.gradle',
  'modules/single-post/bridge/src/main/AndroidManifest.xml',
  'modules/single-post/bridge/src/main/java/expo/modules/singlepost/SinglePostModule.kt',
  'modules/single-post/bridge/src/test/java/expo/modules/singlepost/SinglePostTest.kt',
])
const reserved = new Set(`abstract assert boolean break byte case catch char class const continue default do double
  else enum extends false final finally float for goto if implements import instanceof int interface long native new
  null package private protected public return short static strictfp super switch synchronized this throw throws
  transient true try void volatile while`.split(/\s+/))

export function createProject(args: string[], source = import.meta.dirname) {
  const { positionals, values } = parseArgs({
    args, allowPositionals: true,
    options: {
      name: { type: 'string' }, slug: { type: 'string' }, id: { type: 'string' },
      scheme: { type: 'string' }, color: { type: 'string' },
    },
  })
  if (positionals.length !== 1 || !positionals[0].trim()) throw new Error(usage)
  const { name, slug, id, scheme = slug, color } = values
  if (!name?.trim() || /[\x00-\x1f/\\]/.test(name)) throw new Error('Invalid --name')
  if (!slug || !/^[a-z][a-z0-9-]*$/.test(slug) || slug.length > 214) throw new Error('Invalid --slug')
  if (!id || !/^[a-z][a-z0-9]*(\.[a-z][a-z0-9]*)+$/.test(id) || id.split('.').some(part => reserved.has(part))) {
    throw new Error('Invalid --id. Use a dotted package name without Java keywords.')
  }
  if (!scheme || !/^[a-z][a-z0-9+.-]*$/.test(scheme)) throw new Error('Invalid --scheme')
  if (color !== undefined && !/^#[a-f0-9]{6}$/i.test(color)) throw new Error('Invalid --color')

  const root = realpathSync(source)
  const requested = resolve(positionals[0])
  const output = join(realpathSync(dirname(requested)), basename(requested))
  if (output.startsWith(root + sep)) throw new Error('Choose a directory outside mobile/')

  // Use the repository inventory so local files are never discovered by a directory walk.
  const registry = JSON.parse(readFileSync(join(root, '../.chrono-harness/FILEMAP.json'), 'utf8'))
  const files = new Map<string, string>()
  for (const { path } of registry.files as { path: string }[]) {
    if (!path.startsWith('mobile/')) continue
    const file = path.slice('mobile/'.length)
    if (file === 'init.ts' || file === 'src/init.test.ts') continue
    if (!singlePostFiles.has(file) &&
      !/^(?:[A-Za-z][\w.-]*\.(?:ts|tsx|md|json|yaml)|\.gitignore|src\/[\w.-]+\.tsx?|\.maestro\/(?:[\w-]+\.yaml|test\.sh))$/.test(file)) continue
    const input = join(root, file)
    if (realpathSync(input) !== input || !lstatSync(input).isFile()) throw new Error('Invalid template file: ' + file)
    files.set(file, readFileSync(input, 'utf8'))
  }
  for (const file of singlePostFiles) {
    if (!files.has(file)) throw new Error('Missing template file: ' + file)
  }

  const app = JSON.parse(files.get('app.json')!)
  const pkg = JSON.parse(files.get('package.json')!)
  const { expo } = app
  for (const [file, text] of files) {
    if (file.endsWith('.md')) {
      files.set(file, text.replace(/<!-- template -->[\s\S]*?<!-- \/template -->\n*/g, '')
        .replaceAll(expo.ios.bundleIdentifier, id).replaceAll(expo.scheme, scheme)
        .replaceAll(expo.name, () => name.trim()))
    }
  }
  expo.name = name.trim()
  expo.slug = pkg.name = slug
  expo.scheme = scheme
  expo.ios.bundleIdentifier = expo.android.package = id
  if (color) expo.extra.brandColor = color
  files.set('app.json', JSON.stringify(app, null, 2) + '\n')
  files.set('package.json', JSON.stringify(pkg, null, 2) + '\n')
  // Never transfer credentials appended to local tool settings or a populated QA example.
  files.set('.npmrc', 'node-linker=hoisted\n')
  files.set('.env.example', 'APP_VARIANT=development\nEXPO_PUBLIC_ANALYTICS_ENV=\nEXPO_PUBLIC_POSTHOG_REGION=\nEXPO_PUBLIC_POSTHOG_QA_KEY=\n')

  // Exclusive mkdir stays outside cleanup. Even an existing empty directory belongs to the caller.
  mkdirSync(output)
  try {
    for (const [file, text] of files) {
      const path = join(output, file)
      mkdirSync(dirname(path), { recursive: true })
      writeFileSync(path, text, { flag: 'wx' })
    }
  } catch (error) {
    rmSync(output, { recursive: true, force: true })
    throw error
  }
  return output
}

if (process.argv[1] && resolve(process.argv[1]) === import.meta.filename) {
  try {
    console.log('Created', createProject(process.argv.slice(2)))
    console.log('In the new directory run pnpm install --frozen-lockfile, then pnpm start.')
  } catch (error) {
    console.error(error instanceof Error ? error.message : error)
    process.exitCode = 1
  }
}
