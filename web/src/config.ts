import { validAppearance, validService, restoreAppearance } from './browserPolicy.ts'

export const layouts = ['workspace', 'gallery', 'focus', 'corporate', 'observatory'] as const
export const themes = ['nyx', 'cma', 'chronoai', 'holo', 'matrix', 'light'] as const

export type Layout = typeof layouts[number]
export type Theme = typeof themes[number]
export type AgentService = { id: string; catalogSlug?: string }
export const moduleKeys = ['notifications', 'activity', 'connections', 'analytics', 'tasks'] as const
export type ModuleKey = typeof moduleKeys[number]
export const moduleOptions = [...moduleKeys, 'approvals', 'costs'] as const
export type ModuleOption = typeof moduleOptions[number]
export type Modules = Partial<Record<ModuleOption, boolean>>

function consistent(flags: Modules | undefined) {
  return !flags || flags.tasks || (!flags.approvals && !flags.costs)
}

export function isModules(value: unknown): value is Modules {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return false
  return Object.entries(value).every(([key, flag]) => moduleOptions.some(name => name === key) && typeof flag === 'boolean')
}

export type AppConfig = { modules?: Modules; name: string; permissionNamespace: string; layout: Layout; theme: Theme; assistant?: boolean; agentService?: AgentService }

function validName(name: unknown) {
  return typeof name === 'string' && name.length > 0 && name === name.trim() &&
    [...name].length <= 80 && !/\p{Cc}/u.test(name)
}

export function draftProblem(draft: AppConfig) {
  if (!validName(draft.name)) return 'invalidName'
  if (!consistent(draft.modules)) return 'requiresTasks'
  return isAppConfig(draft) ? null : 'invalidConfig'
}

export function isAppConfig(value: unknown): value is AppConfig {
  if (!value || typeof value !== 'object') return false
  const record = value as Record<string, unknown>
  if (record.modules !== undefined && (!isModules(record.modules) || !consistent(record.modules))) return false
  const service = record.agentService as Partial<AgentService> | null | undefined
  const validId = typeof service?.id === 'string' && service.id.length > 0
  const slug = service?.catalogSlug
  const validSlug = slug === undefined || (typeof slug === 'string' && /^[a-z0-9][a-z0-9-]{0,127}$/.test(slug))
  return typeof record.permissionNamespace === 'string' && /^[a-z][a-z0-9-]{0,63}$/.test(record.permissionNamespace) &&
    validAppearance(validName(record.name), layouts.some(id => id === record.layout), themes.some(id => id === record.theme),
    record.assistant === undefined || typeof record.assistant === 'boolean', validService(service !== undefined, validId, validSlug))
}

// Explicitly reconstruct the public configuration. No spread of an API response,
// agent binding, session, environment value or untrusted storage object.
export function publishedDefaults(config: AppConfig): AppConfig {
  if (!isAppConfig(config)) throw new Error('Invalid configuration')
  const { name, permissionNamespace, layout, theme, modules } = config
  const value: AppConfig = { name, permissionNamespace, layout, theme }
  if (modules) {
    const flags: Modules = {}
    for (const key of moduleOptions) if (typeof modules[key] === 'boolean') flags[key] = modules[key]
    value.modules = flags
  }
  return value
}

export function storedDraft(raw: string | null, base: AppConfig): AppConfig {
  if (!raw) return base
  try {
    const saved = JSON.parse(raw)
    if (restoreAppearance(isAppConfig(saved?.base) && isAppConfig(saved?.draft),
        saved?.base?.name === base.name, saved?.base?.layout === base.layout, saved?.base?.theme === base.theme)
        && saved.base.permissionNamespace === base.permissionNamespace
        && moduleOptions.every(key => Boolean(saved.base.modules?.[key]) === Boolean(base.modules?.[key]))) {
      const next = publishedDefaults(saved.draft)
      return { ...next, permissionNamespace: base.permissionNamespace }
    }
  } catch { /* Older or incomplete browser data can be discarded. */ }
  return base
}

export function configFile(value: AppConfig): string {
  return JSON.stringify(publishedDefaults(value), null, 2) + '\n'
}
