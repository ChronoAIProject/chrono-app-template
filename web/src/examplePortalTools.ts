import type { AssistantHost, Json, ToolResult, z as schemas } from '@chronoai/nyx-assistant-sdk'
import { draftProblem, layouts, themes } from './config.ts'
import type { AppConfig, Layout, Theme } from './config.ts'
import { developerTopics, type DeveloperTopic } from './locale.ts'
import { portalContext, registerPortalTools, type Portal } from './portalTools.ts'

export const resources = ['create', 'source', 'docs', 'config', 'openapi', 'deployment', 'oauth'] as const
export type Resource = typeof resources[number]
export type Device = 'desktop' | 'mobile'
export type Preview = { layout?: Layout; theme?: Theme; device?: Device }
export type ExamplePortal = Portal & {
  draft: AppConfig
  device: Device
  preview: (selection: Preview) => void
  reset: () => void
  download: () => void
  resource: (resource: Resource) => string
  guide: (topic: DeveloperTopic) => string | null
}

export function exampleContext(portal: ExamplePortal) {
  const { draft, device } = portal
  return { ...portalContext(portal), studio: { layout: draft.layout, theme: draft.theme, device } }
}

const success = (value: Json): ToolResult => ({ ok: true, value })

export function registerExampleTools(host: AssistantHost, z: typeof schemas, portal: () => ExamplePortal, owner: () => string | null) {
  const releasePortal = registerPortalTools(host, z, portal, owner, () => exampleContext(portal()))
  const empty = z.object({})
  function readGuide(topic: DeveloperTopic): ToolResult {
    const content = portal().guide(topic)
    return content ? success(content) : { ok: false, code: 'guide_unavailable', message: 'This guide is missing from the current build.' }
  }
  const bindings = [
    host.registerTool({ name: 'studio_preview', description: 'Open Studio and change the draft layout, palette or preview device.',
      parameters: z.object({ layout: z.enum(layouts).optional(), theme: z.enum(themes).optional(), device: z.enum(['desktop', 'mobile']).optional() }),
      execute: selection => { portal().preview(selection); return success(exampleContext(portal()).studio) } }),
    host.registerTool({ name: 'studio_reset', description: 'Restore the Studio draft to the deployed app configuration.',
      parameters: empty, execute: () => { portal().reset(); return success(exampleContext(portal()).studio) } }),
    host.registerTool({ name: 'studio_export', description: 'Request a browser download of the current Studio draft as app.config.json.',
      parameters: empty, execute: () => {
        if (draftProblem(portal().draft)) {
          return { ok: false, code: 'invalid_draft', message: 'Resolve the Studio validation message before exporting.' }
        }
        portal().download()
        return success({ requested: 'app.config.json' })
      } }),
    host.registerTool({ name: 'portal_resource', description: 'Locate a developer link for creating an app, source, documentation, app configuration, OpenAPI, deployment or OAuth setup.',
      parameters: z.object({ resource: z.enum(resources) }), execute: ({ resource }) => success({ url: portal().resource(resource) }) }),
    host.registerTool({ name: 'read_developer_guide', description: 'Open and read the requested Developer Center topic in the selected language, including collapsed reference sections.',
      parameters: z.object({ topic: z.enum(developerTopics) }), execute: ({ topic }) => readGuide(topic) }),
    host.registerTool({ name: 'read_identity_guide', description: 'Open and read the identity guide in the selected language.',
      parameters: empty, execute: () => readGuide('identity') }),
  ]
  return () => {
    for (const remove of bindings) remove()
    releasePortal()
  }
}
