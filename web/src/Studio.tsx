import { useState } from 'react'
import {
  ArrowLeft, Check, Download, Monitor, RotateCcw, Smartphone, SquareDashed,
} from 'lucide-react'
import { AppPage } from './AppPage'
import { configFile, layouts, themes } from './config'
import type { AppConfig, Layout, Theme } from './config'

export function Studio({ draft, update, reset }: {
  draft: AppConfig; update: (value: AppConfig) => void; reset: () => void
}) {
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
    setNotice('Place the downloaded app.config.json at the root of your repository.')
  }
  return <main className="shell studio">
    <div className="page-heading">
      <div><a className="back-link" href="#"><ArrowLeft size={13} /> Overview</a><h1>Interface studio</h1></div>
      <button className="primary-button" onClick={download}><Download size={16} /> Export config</button>
    </div>
    <p className="studio-intro">Choose a layout and palette, then export the defaults for your app.</p>
    <div className="studio-grid">
      <section className="canvas-panel">
        <header className="panel-bar">
          <span className="panel-label"><SquareDashed size={16} />Live preview</span>
          <div className="device-switch" aria-label="Preview size" role="group">
            <button aria-label="Desktop preview" aria-pressed={device === 'desktop'} onClick={() => setDevice('desktop')}><Monitor size={16} /></button>
            <button aria-label="Mobile preview" aria-pressed={device === 'mobile'} onClick={() => setDevice('mobile')}><Smartphone size={15} /></button>
          </div>
        </header>
        <div className={'canvas-bed device-' + device}><div className="canvas-frame"><AppPage config={draft} preview /></div></div>
      </section>
      <section id="settings" className="inspector" aria-label="Appearance settings" tabIndex={-1}>
        <fieldset>
          <legend>Layout</legend>
          {(Object.keys(layouts) as Layout[]).map(id => <label className="choice" key={id}>
            <input type="radio" name="layout" value={id} checked={draft.layout === id} onChange={() => select({ ...draft, layout: id })} />
            <span aria-hidden="true" className={'wireframe wire-' + id}><i /><b /><em /></span>
            <span className="choice-copy"><strong>{layouts[id].title}</strong><small>{layouts[id].detail}</small></span>
            <span className="radio-mark" aria-hidden="true">{draft.layout === id && <Check size={11} />}</span>
          </label>)}
        </fieldset>
        <fieldset>
          <legend>Palette</legend>
          {(Object.keys(themes) as Theme[]).map(id => <label className="choice" key={id}>
            <input type="radio" name="theme" value={id} checked={draft.theme === id} onChange={() => select({ ...draft, theme: id })} />
            <span aria-hidden="true" className={'swatches swatch-' + id}><i /><i /><i /></span>
            <span className="choice-copy"><strong>{themes[id].title}</strong><small>{themes[id].detail}</small></span>
            <span className="radio-mark" aria-hidden="true">{draft.theme === id && <Check size={11} />}</span>
          </label>)}
        </fieldset>
        <button className="reset-button" onClick={() => { reset(); setNotice('Restored the defaults served by your app.') }}><RotateCcw size={14} /> Reset to app defaults</button>
      </section>
    </div>
    <p className="notice" role="status">{notice}</p>
  </main>
}
