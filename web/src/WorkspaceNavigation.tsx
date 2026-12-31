import { useEffect, useState } from 'react'
import type { ReactNode } from 'react'
import {
  ArrowUpRight, Bell, BookOpen, BookOpenText, Cable, ChevronRight, CircleUserRound, ClipboardList, Command, History, LayoutDashboard, ShieldCheck,
  Menu, MessagesSquare, PanelLeftClose, PanelLeftOpen, SlidersHorizontal, X,
} from 'lucide-react'
import { Dialog, Modal, ModalOverlay } from 'react-aria-components'
import { isDeveloperTopic, pageHref } from './locale'
import type { Modules } from './config'
import type { Locale, Page } from './locale'
import { messages, resourceLinks } from './messages'
import './workspace.css'

const sections = [
  { title: 'workspace', links: [
    { page: 'overview', icon: LayoutDashboard },
    { page: 'discussions', icon: MessagesSquare },
    { page: 'account', icon: CircleUserRound },
  ] },
  { title: 'tools', links: [
    { page: 'notifications', icon: Bell },
    { page: 'activity', icon: History },
    { page: 'tasks', icon: ClipboardList },
    { page: 'connections', icon: Cable },
    { page: 'analytics', icon: ShieldCheck },
  ] },
  { title: 'resources', links: [
    { page: 'developers', icon: BookOpen },
    { page: 'studio', icon: SlidersHorizontal },
  ] },
] as const

const preference = 'chrono-app:compact-sidebar'

export function WorkspaceNavigation({ page, locale, name, title, tools, fragment, modules, unread = 0 }: {
  modules?: Modules; unread?: number
  page: Page; locale: Locale; name?: string; title: string; fragment?: string; tools: ReactNode
}) {
  const t = messages(locale, 'shell')
  const [compact, setCompact] = useState(() => {
    try { return typeof window !== 'undefined' && window.localStorage.getItem(preference) === 'true' } catch { return false }
  })
  const [open, setOpen] = useState(false)
  const parent = isDeveloperTopic(page) ? 'developers'
    : page === 'admin' || page === 'permission-guide' ? 'account' : null
  const accountTitle = messages(locale, 'account').title
  const toggleLabel = compact ? t.expandNav : t.collapseNav
  const ToggleIcon = compact ? PanelLeftOpen : PanelLeftClose
  function toggle() {
    setCompact(!compact)
    try { localStorage.setItem(preference, String(!compact)) } catch { /* A temporary preference also works. */ }
  }
  useEffect(() => {
    if (!open) return
    const desktop = matchMedia('(min-width: 1000px)')
    const close = () => { if (desktop.matches) setOpen(false) }
    desktop.addEventListener('change', close)
    return () => desktop.removeEventListener('change', close)
  }, [open])
  useEffect(() => { setOpen(false) }, [page, locale])

  function navigation(mobile: boolean) {
    const short = !mobile && compact
    return <>
      <div className="workspace-brand">
        <a href={pageHref(locale, 'overview')} aria-label={t.home} onClick={() => setOpen(false)} title={name}>
          <span className="brand-mark"><Command size={19} aria-hidden="true" /></span>
          {!short && <bdi>{name || t.portal}</bdi>}
        </a>
        {mobile && <button type="button" aria-label={t.closeNav} onClick={() => setOpen(false)}><X size={19} /></button>}
      </div>
      <nav aria-label={t.nav}>
        {sections.map(section => {
          const links = section.title === 'tools' ? section.links.filter(link => modules?.[link.page]) : section.links
          if (!links.length) return null
          return <div key={section.title} className="workspace-group">
            {!short && <strong>{t[section.title]}</strong>}
            {links.map(({ page: id, icon: Icon }) => {
              const label = id === 'account' ? accountTitle : t[id]
              const hasCount = id === 'notifications' && unread > 0
              const name = hasCount ? label + ' · ' + t.unreadCount.replace('{count}', String(unread)) : label
              return <a key={id} aria-label={name} title={short ? name : undefined} href={pageHref(locale, id)}
                onClick={() => setOpen(false)} aria-current={page === id ? 'page' : parent === id ? 'location' : undefined}>
                <Icon size={18} aria-hidden="true" />{!short && label}
                {hasCount && <span className="nav-count" aria-hidden="true">{short ? '' : unread}</span>}
              </a>
            })}
          </div>
        })}
      </nav>
      <div className="workspace-bottom">
        <a href={resourceLinks(locale).docs} target="_blank" rel="noreferrer" aria-label={t.docs} title={short ? t.docs : undefined}>
          <BookOpenText size={18} aria-hidden="true" />{!short && <>{t.docs}<ArrowUpRight size={14} aria-hidden="true" /></>}
        </a>
        {!mobile && <button type="button" aria-label={toggleLabel} title={toggleLabel}
          aria-expanded={!compact} onClick={toggle}><ToggleIcon size={18} aria-hidden="true" />{!short && toggleLabel}</button>}
      </div>
    </>
  }

  return <>
    <aside className="workspace-rail" data-compact={compact}>{navigation(false)}</aside>
    <header className="topbar workspace-header">
      <button className="workspace-toggle" type="button" aria-label={t.openNav} aria-haspopup="dialog"
        aria-expanded={open} onClick={() => setOpen(true)}><Menu size={20} /></button>
      <nav className="workspace-crumbs" aria-label={t.breadcrumb}>
        {page !== 'overview' && <a href={pageHref(locale, 'overview')} aria-label={t.home}><LayoutDashboard size={16} /></a>}
        {parent && <><ChevronRight size={14} aria-hidden="true" />
          <a href={pageHref(locale, parent)}>{parent === 'account' ? accountTitle : t[parent]}</a></>}
        {page !== 'overview' && <ChevronRight size={14} aria-hidden="true" />}
        <span aria-current="page" title={title}>{title}</span>
      </nav>
      <div className="portal-tools" key={page + (fragment ?? '')}>{tools}</div>
    </header>
    {/* Adapted from Untitled UI React components/application/modals/modal.tsx (MIT). */}
    <ModalOverlay className="workspace-overlay" isOpen={open} onOpenChange={setOpen} isDismissable>
      <Modal className="workspace-modal">
        <Dialog className="workspace-drawer" aria-label={t.nav}>{navigation(true)}</Dialog>
      </Modal>
    </ModalOverlay>
  </>
}
