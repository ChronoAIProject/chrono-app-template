import {
  ArrowRight, ArrowUpRight, BookOpen, Braces, ChevronRight, Code2,
  FileJson2, Layers3, LayoutTemplate, Palette, SlidersHorizontal,
} from 'lucide-react'
import type { AppConfig } from './config'
import { layouts, themes } from './config'
import { Orbit } from './Orbit'

export const cdGuide = 'https://github.com/ChronoAIProject/chrono-cd/blob/main/skills/chrono-cd/SKILL.md'

const resources = [
  { title: 'Interface studio', detail: 'Preview layouts and brand palettes.', icon: LayoutTemplate, href: '#studio', tone: 'violet' },
  { title: 'Application API', detail: 'Inspect the configuration served by your backend.', icon: Braces, href: '/api/app', tone: 'blue' },
  { title: 'Deployment guide', detail: 'Publish your application with chrono-cd.', icon: BookOpen, href: cdGuide, tone: 'amber' },
]

export function AppPage({ config, preview = false }: { config: AppConfig; preview?: boolean }) {
  const { name, layout, theme } = config
  const Heading = preview ? 'h2' : 'h1'
  return <div className={'app-page layout-' + layout} data-theme={theme}>
    <section className="app-hero">
      <div className="hero-art" aria-hidden="true"><Orbit theme={theme} /></div>
      <div className="hero-content">
        <span className="hero-context"><span className="context-line" /> Developer workspace</span>
        <Heading>{name}</Heading>
        <p>Build your interface, explore the API and prepare your app for deployment.</p>
        <a className="primary-button" href={preview ? '/api/app' : '#studio'} target={preview ? '_blank' : undefined} rel={preview ? 'noreferrer' : undefined}>
          {preview ? <Code2 size={16} /> : <SlidersHorizontal size={16} />}
          {preview ? 'View application API' : 'Customize interface'} <ArrowRight size={15} />
        </a>
      </div>
    </section>
    <div className="workspace-content">
      <section className="resources">
        <header className="section-heading"><h2>Resources</h2></header>
        <div className="resource-list">
          {resources.map(({ title, detail, icon: Icon, href, tone }) =>
            <a className="resource-link" key={title} href={preview && href === '#studio' ? '#settings' : href}
              target={href.startsWith('#') ? undefined : '_blank'} rel={href.startsWith('#') ? undefined : 'noreferrer'}>
              <span className={'resource-icon tone-' + tone}><Icon size={20} strokeWidth={1.65} /></span>
              <span className="resource-copy"><strong>{title}</strong><small>{detail}</small></span>
              {href.startsWith('#') ? <ChevronRight className="resource-arrow" size={16} /> : <ArrowUpRight className="resource-arrow" size={16} />}
            </a>)}
        </div>
      </section>
      <section className="settings-summary">
        <header className="section-heading"><h2>Configuration</h2></header>
        <div className="summary-card">
          <dl>
            <div><dt><Layers3 size={15} />Layout</dt><dd>{layouts[layout].title}</dd></div>
            <div><dt><Palette size={15} />Palette</dt><dd><i className="color-dot" />{themes[theme].title}</dd></div>
          </dl>
          <div className="config-source"><FileJson2 size={15} /><code>app.config.json</code></div>
        </div>
      </section>
    </div>
  </div>
}
