import { useState } from 'react'
import {
  ArrowLeft, Check, Download, Monitor, RotateCcw, Smartphone, SquareDashed,
} from 'lucide-react'
import { AppPage } from './AppPage'
import { configFile, layouts, themes } from './config'
import type { AppConfig } from './config'
import type { Locale } from './locale'
import { messages } from './messages'

export function Studio({ draft, update, reset, locale }: {
  locale: Locale; draft: AppConfig; update: (value: AppConfig) => void; reset: () => void
}) {
  const t = messages(locale, 'studio')
  const app = messages(locale, 'app')
  const [device, setDevice] = useState<'desktop' | 'mobile'>('desktop')
  const [notice, setNotice] = useState('')
  function select(next: AppConfig) { update(next); setNotice('') }
  function download() {
    const url = URL.createObjectURL(new Blob([configFile(draft)], { type: 'application/json' }))
    const link = document.createElement('a')
    link.href = url
    link.download = 'app.config.json'
    link.click()
    window.setTimeout(() => URL.revokeObjectURL(url), 1000)
    setNotice('downloaded')
  }
  return <main className="shell studio">
    <div className="page-heading">
      <div><a className="back-link" href="#"><ArrowLeft size={13} /> {t.overview}</a><h1>{t.title}</h1></div>
      <button className="primary-button" onClick={download}><Download size={16} /> {t.export}</button>
    </div>
    <p className="studio-intro">{t.intro}</p>
    <div className="studio-grid">
      <section className="canvas-panel">
        <header className="panel-bar">
          <span className="panel-label"><SquareDashed size={16} />{t.preview}</span>
          <div className="device-switch" aria-label={t.size} role="group">
            <button aria-label={t.desktop} aria-pressed={device === 'desktop'} onClick={() => setDevice('desktop')}><Monitor size={16} /></button>
            <button aria-label={t.mobile} aria-pressed={device === 'mobile'} onClick={() => setDevice('mobile')}><Smartphone size={15} /></button>
          </div>
        </header>
        <div className={'canvas-bed device-' + device}><div className="canvas-frame"><AppPage locale={locale} config={draft} preview /></div></div>
      </section>
      <section id="settings" className="inspector" aria-label={t.settings} tabIndex={-1}>
        <fieldset>
          <legend>{app.layout}</legend>
          {layouts.map(id => <label className="choice" key={id}>
            <input type="radio" name="layout" value={id} checked={draft.layout === id} onChange={() => select({ ...draft, layout: id })} />
            <span aria-hidden="true" className={'wireframe wire-' + id}><i /><b /><em /></span>
            <span className="choice-copy"><strong>{app[id]}</strong><small>{t[id]}</small></span>
            <span className="radio-mark" aria-hidden="true">{draft.layout === id && <Check size={11} />}</span>
          </label>)}
        </fieldset>
        <fieldset>
          <legend>{app.palette}</legend>
          {themes.map(id => <label className="choice" key={id}>
            <input type="radio" name="theme" value={id} checked={draft.theme === id} onChange={() => select({ ...draft, theme: id })} />
            <span aria-hidden="true" className={'swatches swatch-' + id}><i /><i /><i /></span>
            <span className="choice-copy"><strong>{app[id]}</strong><small>{t[id]}</small></span>
            <span className="radio-mark" aria-hidden="true">{draft.theme === id && <Check size={11} />}</span>
          </label>)}
        </fieldset>
        <p className="brand-source"><a href="https://github.com/ChronoAIProject/Branding/tree/0d9efe7587198529bd89e9924f1db800c3192203/ChronoAI" target="_blank" rel="noreferrer">{t.source} ↗</a></p>
        <button className="reset-button" onClick={() => { reset(); setNotice('restored') }}><RotateCcw size={14} /> {t.reset}</button>
      </section>
    </div>
    <p className="notice" role="status">{t[notice]}</p>
  </main>
}
