import { ArrowLeft, MessagesSquare, UserRound } from 'lucide-react'
import type { Locale } from './locale'
import { defaultLocale, docPath, locales, localized } from './locale'
import { messages } from './messages'
import './identity.css'

// Each module contains HTML compiled from the repository guide at build time.
const guides = import.meta.glob<string>('../../docs/identity*.md', { eager: true, query: '?guide', import: 'default' })

const path = '../../docs/identity.md'
const editions = Object.fromEntries(locales.map(({ code }) => [code, guides[docPath(path, code)]]))

export function IdentityGuide({ locale }: { locale: Locale }) {
  const content = localized(editions, locale)
  const t = messages(locale, 'shell')
  return <main className="shell identity-guide">
    <div className="guide-actions">
      <a className="back-link" href="#"><ArrowLeft size={14} /> {t.overview}</a>
      <a className="secondary-button" href="#discussions"><MessagesSquare size={16} /> {t.browseThreads}</a>
      <a className="primary-button" href="#account"><UserRound size={16} /> {t.openAccount}</a>
    </div>
    <article key={locale} lang={editions[locale] ? locale : defaultLocale} dangerouslySetInnerHTML={{ __html: content }} />
  </main>
}
