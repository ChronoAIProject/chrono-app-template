import { useEffect } from 'react'
import type { Device } from './examplePortalTools'
import {
  ArrowLeft, Download, Monitor, RotateCcw, Smartphone, SquareDashed, Undo2,
} from 'lucide-react'
import { Badge, Button, Feedback, Input } from './ui/Controls'
import { AppPage } from './AppPage'
import { configFile, draftProblem, layouts, moduleKeys, moduleOptions, themes } from './config'
import type { AppConfig } from './config'
import { pageHref } from './locale'
import type { Locale } from './locale'
import { messages } from './messages'
import './studioOptions.css'

export function Studio({ draft, update, reset, undo, locale, device, setDevice, notice, download }: {
  locale: Locale; draft: AppConfig; update: (value: AppConfig) => void; reset: () => void
  undo?: () => void; device: Device; setDevice: (device: Device) => void; notice: string; download: () => void
}) {
  const t = messages(locale, 'studio')
  const app = messages(locale, 'app')
  const shell = messages(locale, 'shell')
  const error = draftProblem(draft)
  const flags = draft.modules
  const pages = moduleKeys.filter(key => flags?.[key])
  useEffect(() => {
    if (location.hash === '#settings') document.getElementById('settings')?.scrollIntoView()
  }, [locale])
  return <main className="shell studio">
    <div className="page-heading">
      <div><a className="back-link" href={pageHref(locale, 'overview')}><ArrowLeft size={13} /> {t.overview}</a><h1>{t.title}</h1></div>
      <div className="studio-actions">
        <Button color="secondary" onPress={undo} isDisabled={!undo} iconLeading={<Undo2 size={16} aria-hidden="true" />}>{t.undo}</Button>
        <Button color="secondary" onPress={reset} iconLeading={<RotateCcw size={16} aria-hidden="true" />}>{t.reset}</Button>
        <Button isDisabled={Boolean(error)} onPress={download} iconLeading={<Download size={16} aria-hidden="true" />}>{t.export}</Button>
      </div>
    </div>
    <p className="studio-intro">{t.intro}</p>
    {notice && <p className="notice" role="status">{t[notice]}</p>}
    {error && <Feedback kind="error">{t[error]}</Feedback>}
    <div className="studio-grid">
      <section className="canvas-panel">
        <header className="panel-bar">
          <span className="panel-label"><SquareDashed size={16} />{t.preview}</span>
          <div className="device-switch" aria-label={t.size} role="group">
            <button aria-label={t.desktop} aria-pressed={device === 'desktop'} onClick={() => setDevice('desktop')}><Monitor size={16} /></button>
            <button aria-label={t.mobile} aria-pressed={device === 'mobile'} onClick={() => setDevice('mobile')}><Smartphone size={15} /></button>
          </div>
        </header>
        <div className={'canvas-bed device-' + device}>
          <div className="canvas-frame">
            <div className="draft-navigation" aria-label={t.draftMenu} role="group">
              <strong>{t.draftMenu}</strong>
              {pages.length ? pages.map(page => <Badge key={page} tone="brand">{shell[page]}</Badge>) : <span>{t.noModules}</span>}
            </div>
            {flags?.tasks && <p className="draft-flow">{flags.approvals ? t.reviewFlow : t.runFlow} · {flags.costs ? t.showUsage : t.hideUsage}</p>}
            <AppPage locale={locale} config={draft} preview />
          </div>
        </div>
        <details className="studio-export">
          <summary>{t.inspect}</summary>
          <p>{t.publicOnly}</p>
          {error ? <p>{t[error]}</p> : <pre tabIndex={0}>{configFile(draft)}</pre>}
        </details>
      </section>
      <section id="settings" className="inspector" aria-label={t.settings} tabIndex={-1}>
        <div className="studio-brand">
          <Input label={t.name} isRequired value={draft.name} onChange={name => update({ ...draft, name })}
            error={error === 'invalidName' ? t.invalidName : undefined} hint={t.nameHint} />
        </div>
        <fieldset className="studio-modules">
          <legend>{t.modules}</legend>
          {moduleOptions.map(key => <label key={key}>
            <span>{shell[key] ?? t[key]}</span>
            <input type="checkbox" checked={flags?.[key] ?? false} onChange={e => {
              update({ ...draft, modules: { ...flags, [key]: e.target.checked } })
            }} />
          </label>)}
          {error === 'requiresTasks' && <p>{t.requiresTasks}</p>}
          {flags?.tasks && <p>{t.taskSetup}</p>}
          {flags?.analytics && <p>{t.analyticsSetup}</p>}
        </fieldset>
        <fieldset>
          <legend>{app.layout}</legend>
          {layouts.map(id => <label className="choice" key={id}>
            <span aria-hidden="true" className={'wireframe wire-' + id}><i /><b /><em /></span>
            <span className="choice-copy"><strong>{app[id]}</strong><small>{t[id]}</small></span>
            <input type="radio" name="layout" value={id} checked={draft.layout === id} onChange={() => update({ ...draft, layout: id })} />
          </label>)}
        </fieldset>
        <fieldset>
          <legend>{app.palette}</legend>
          {themes.map(id => <label className="choice" key={id}>
            <span aria-hidden="true" className={'swatches swatch-' + id}><i /><i /><i /></span>
            <span className="choice-copy"><strong>{app[id]}</strong><small>{t[id]}</small></span>
            <input type="radio" name="theme" value={id} checked={draft.theme === id} onChange={() => update({ ...draft, theme: id })} />
          </label>)}
        </fieldset>
      </section>
    </div>
  </main>
}
