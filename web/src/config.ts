export const layouts = {
  workspace: { title: 'Workspace', detail: 'Dashboard and sidebar' },
  gallery: { title: 'Gallery', detail: 'A grid of resource cards' },
  focus: { title: 'Focus', detail: 'Single reading column' },
} as const

export const themes = {
  nyx: { title: 'NyxID', detail: 'Violet on obsidian' },
  cma: { title: 'Metaverse CMA', detail: 'Lime on graphite' },
} as const

export type Layout = keyof typeof layouts
export type Theme = keyof typeof themes
export type AppConfig = { name: string; layout: Layout; theme: Theme; assistant?: boolean }

export function isAppConfig(value: unknown): value is AppConfig {
  if (!value || typeof value !== 'object') return false
  const record = value as Record<string, unknown>
  return (record.assistant === undefined || typeof record.assistant === 'boolean') &&
    typeof record.name === 'string' && record.name.trim().length > 0 &&
    record.name === record.name.trim() && [...record.name].length <= 80 &&
    !/\p{Cc}/u.test(record.name) &&
    typeof record.layout === 'string' && Object.hasOwn(layouts, record.layout) &&
    typeof record.theme === 'string' && Object.hasOwn(themes, record.theme)
}

export function storedDraft(raw: string | null, base: AppConfig): AppConfig {
  if (!raw) return base
  try {
    const saved = JSON.parse(raw)
    if (isAppConfig(saved?.base) && isAppConfig(saved?.draft) &&
        saved.base.name === base.name && saved.base.theme === base.theme &&
        saved.base.layout === base.layout) {
      return saved.draft
    }
  } catch { /* Older or incomplete browser data can be discarded. */ }
  return base
}

export function configFile({ name, layout, theme }: AppConfig): string {
  return JSON.stringify({ name, layout, theme }, null, 2) + '\n'
}
