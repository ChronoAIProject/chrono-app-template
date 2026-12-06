import { useState } from 'react'
import { ArrowLeft } from 'lucide-react'
import { pageHref } from './locale'
import type { Locale } from './locale'
import { messages } from './messages'
import './permissionGuide.css'

function ScenarioRecipes({ copy, examples }: { copy: Record<string, string>; examples: readonly string[] }) {
  const [selected, setSelected] = useState(examples[0])
  return <section className="guide-recipes" aria-labelledby="recipe-heading">
    <h2 id="recipe-heading">{copy.recipeHeading}</h2>
    <label>{copy.recipeChoose}
      <select value={selected} onChange={event => setSelected(event.currentTarget.value)}>
        {examples.map(id => <option key={id} value={id}>{copy['recipe.' + id + '.title']}</option>)}
      </select>
    </label>
    <dl className="guide-results">
      {['identity', 'policy', 'check'].map(step => <div key={step}>
        <dt>{copy['recipe.' + step]}</dt>
        <dd>{copy['recipe.' + selected + '.' + step]}</dd>
      </div>)}
    </dl>
  </section>
}

export function PermissionGuide({ locale }: { locale: Locale }) {
  const copy = messages(locale, 'permissionGuide')
  return <main className="shell permissions permission-guide" aria-labelledby="permission-guide">
    <a className="back-link" href={pageHref(locale, 'admin')}><ArrowLeft size={15} aria-hidden="true" />{messages(locale, 'permissions').title}</a>
    <header><h1 id="permission-guide" tabIndex={-1}>{copy.title}</h1></header>
    <ScenarioRecipes copy={copy} examples={['memberThread', 'pairedThread', 'browserModeration', 'orgMonitor']} />
    <div className="guide-paths">
      <section><h2>{copy.configure}</h2>
        <pre aria-hidden="true">{`Browser session
  |
  +-- org admin --> edit policy
  \`-- other role -> deny edit

Personal Key --> user subject
Org Key -------> org subject
Org-owned Service Account
  +-- owner_user_id = org ID
  \`-- signed sub = account ID`}</pre>
        <p>{copy.configureText}</p>
        <p>{copy.set}</p>
      </section>
      <section><h2>{copy.invoke}</h2>
        <pre aria-hidden="true">{`Web session / Agent Key -> current org role --+
                                               |
Service account token -> granted account ID ---+
                                               v
                         organization + action policy
                            + automated claim conditions
                            + resource checks
                                    |
                                    v
                               allow / deny`}</pre>
        <p>{copy.gateway}</p><p>{copy.checks}</p><p>{copy.identity}</p>
        <a href={pageHref(locale, 'identity')}>{copy.serviceAccountGuide}</a>
      </section>
    </div>
    <section className="guide-alternatives">
      <h2>{copy.paths}</h2>
      <p>{copy.pathsIntro}</p>
      <pre aria-hidden="true">{`Agent claim alternatives
  |
  +-- editors AND draft.write
  |
  OR
  |
  \`-- on-call AND release.approve`}</pre>
      <p>{copy.pathsAccessible}</p>
      <dl className="guide-results">
        <div><dt>{copy.pairPass}</dt><dd>{copy.pairPassResult}</dd></div>
        <div><dt>{copy.pairDeny}</dt><dd>{copy.pairDenyResult}</dd></div>
        <div><dt>{copy.webCase}</dt><dd>{copy.webResult}</dd></div>
      </dl>
    </section>
    <section className="guide-examples"><h2>{copy.compare}</h2>
      <dl className="guide-results">{['your','colleague','org','serviceAccount','rotation','foreign','revoked'].map(kind => <div key={kind}>
        <dt>{copy[kind + 'Key']}</dt><dd>{copy[kind + 'Result']}</dd>
      </div>)}</dl>
    </section>
  </main>
}
