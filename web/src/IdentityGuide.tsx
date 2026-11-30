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
  return <main className="shell identity-guide">
    <a className="back-link" href="#">{messages(locale, 'shell').overview}</a>
    <article lang={editions[locale] ? locale : defaultLocale} dangerouslySetInnerHTML={{ __html: content }} />
    <a className="primary-button" href="#account">{messages(locale, 'shell').account}</a>
  </main>
}
