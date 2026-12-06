import { ArrowLeft } from 'lucide-react'
import { pageHref } from './locale'
import type { Locale } from './locale'
import { messages } from './messages'
import './permissionGuide.css'

export function PermissionGuide({ locale }: { locale: Locale }) {
  const copy = messages(locale, 'permissionGuide')
  return <main className="shell permissions permission-guide" aria-labelledby="permission-guide">
    <a className="back-link" href={pageHref(locale, 'admin')}><ArrowLeft size={15} aria-hidden="true" />{messages(locale, 'permissions').title}</a>
    <header><h1 id="permission-guide" tabIndex={-1}>{copy.title}</h1>
      <p>{copy.example} · <strong>{copy.exampleAction}</strong></p></header>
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
        <pre aria-hidden="true">{`Key / OAuth access token
   |
   v
 NyxID -- deny scope --> stop
   |
   v
 signed identity    session
          |            |
          +-----+------+
                v
               App
                |
                +-- org role
                +-- claims *
                \`-- resource
                       |
                       v
                  allow / deny`}</pre>
        <p>{copy.gateway}</p><p>{copy.checks}</p><p>{copy.identity}</p>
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
