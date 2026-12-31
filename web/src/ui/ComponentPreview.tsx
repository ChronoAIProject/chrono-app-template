import { useEffect, useState } from 'react'
import { ArrowRight, Check, RotateCcw } from 'lucide-react'
import { themes } from '../config'
import type { Theme } from '../config'
import type { Locale } from '../locale'
import { messages } from '../messages'
import { Badge, Button, Feedback, Input } from './Controls'
import './preview.css'

export function ComponentPreview({ locale, initialTheme }: { locale: Locale; initialTheme: Theme }) {
  const t = messages(locale, 'components')
  const app = messages(locale, 'app')
  const [theme, setTheme] = useState<Theme | null>(null)
  const [name, setName] = useState('')
  const [state, setState] = useState<'idle' | 'invalid' | 'pending' | 'done'>('idle')
  const active = theme ?? initialTheme
  const pending = state === 'pending'
  useEffect(() => {
    if (!pending) return
    const timer = window.setTimeout(() => setState('done'), 1200)
    return () => window.clearTimeout(timer)
  }, [pending])

  return <section className="developer-section" aria-labelledby="component-heading">
    <h2 id="component-heading">Untitled UI · {t.title}</h2>
    <div className="preview-grid">
      <fieldset className="preview-themes">
        <legend>{app.palette}</legend>
        {themes.map(id => <label key={id}>
          <input type="radio" name="preview-theme" value={id} checked={id === active} onChange={() => setTheme(id)} />
          <span className={'swatches swatch-' + id} aria-hidden="true"><i /><i /><i /></span>
          {app[id]}
          {id === active && <Check size={16} aria-hidden="true" />}
        </label>)}
      </fieldset>
      <div className="ui-sample" data-theme={active}>
        <div className="preview-caption"><strong>{app[active]}</strong><Badge tone="brand">{t.local}</Badge></div>
        <form noValidate onSubmit={event => {
          event.preventDefault()
          if (!pending) setState(name.trim() ? 'pending' : 'invalid')
        }}>
          <Input label={t.name} hint={t.hint} error={state === 'invalid' ? t.required : undefined}
            isRequired isDisabled={pending} maxLength={80} value={name} placeholder={t.placeholder}
            onChange={value => { setName(value); setState('idle') }} />
          <div className="preview-actions">
            <Button type="submit" iconLeading={<ArrowRight size={16} aria-hidden="true" />} isLoading={pending}>
              {pending ? t.saving : t.submit}
            </Button>
            <Button color="secondary" iconLeading={<RotateCcw size={15} aria-hidden="true" />}
              isDisabled={pending || (!name && state === 'idle')} onPress={() => { setName(''); setState('idle') }}>{t.reset}</Button>
          </div>
          {state === 'done' && <Feedback kind="success">{t.done.replace('{name}', () => name.trim())}</Feedback>}
          {state === 'invalid' && <Feedback kind="error">{t.invalid}</Feedback>}
        </form>
      </div>
    </div>
  </section>
}
