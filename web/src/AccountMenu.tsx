import { useLayoutEffect, useRef, useState } from 'react'
import { BookOpen, CircleUserRound, Fingerprint, LogIn, LogOut, Network, RefreshCw } from 'lucide-react'
import { signInHref } from './account'
import type { BrowserSession } from './account'
import { HeaderMenu } from './HeaderMenu'
import { pageHref } from './locale'
import type { Locale } from './locale'
import { messages, resourceLinks } from './messages'
import type { BrowserAccount } from './useBrowserAccount'

export function AccountMenu({ account, label, locale, atCenter, atService }: {
  account: BrowserAccount; label: string; locale: Locale; atCenter: boolean; atService: boolean
}) {
  const copy = messages(locale, 'account')
  const href = pageHref(locale, 'account')
  const { session, leaving, error } = account
  const user = session?.user
  const [signedOut, setSignedOut] = useState<BrowserSession | null>(null)
  const sessionGroup = useRef<HTMLDivElement>(null)

  // Keep focus inside the disclosure when the initiating button disappears.
  useLayoutEffect(() => {
    const group = sessionGroup.current
    if (group && document.activeElement === group) {
      group.querySelector<HTMLElement>('button:enabled, a[href]')?.focus()
    }
  }, [session, leaving, error])

  function retry() {
    sessionGroup.current?.focus({ preventScroll: true })
    void account.refresh()
  }

  async function logout(subject: string) {
    sessionGroup.current?.focus({ preventScroll: true })
    try { setSignedOut(await account.logout(subject)) } catch { /* The shared session supplies the error and retry action. */ }
  }

  let status
  let action
  if (error) {
    status = copy[error]
    action = <button type="button" onClick={retry}><RefreshCw size={18} aria-hidden="true" />{copy.check}</button>
  } else if (!session) {
    status = copy.checking
  } else if (user) {
    status = <>{copy.signedInAs} <strong><bdi translate="no">{user.name?.trim() || user.subject}</bdi></strong></>
    action = <button type="button" className="account-logout" aria-live="polite" disabled={leaving} onClick={() => void logout(user.subject)}>
      <LogOut size={18} aria-hidden="true" />{leaving ? copy.signingOut : copy.signOut}
    </button>
  } else if (session.enabled) {
    if (signedOut === session) status = copy.signedOut
    action = <a className="account-sign-in" href={signInHref(locale)}><LogIn size={18} aria-hidden="true" />{copy.signIn}</a>
  } else {
    status = signedOut === session ? copy.signedOut + ' ' + copy.signInDisabled : copy.signInDisabled
    action = <a href={resourceLinks(locale).oauth} target="_blank" rel="noreferrer"><BookOpen size={18} aria-hidden="true" />{copy.setup}</a>
  }

  return <HeaderMenu className="account-menu" label={label} summary={<>
    <CircleUserRound className="account-symbol" size={19} aria-hidden="true" /><span>{label}</span>
  </>}>
    <div ref={sessionGroup} className="account-menu-session" role="group" aria-label={copy.session} tabIndex={-1}>
      <p role="status">{status}</p>
      {action}
    </div>
    <a href={href} aria-current={atCenter ? 'page' : undefined}>
      <Fingerprint size={20} aria-hidden="true" />
      <span><strong>{copy.title}</strong><small>{copy.centerHint}</small></span>
    </a>
    <a href={href + '#registration-heading'} aria-current={atService ? 'location' : undefined}>
      <Network size={20} aria-hidden="true" />
      <span><strong>{copy.registration}</strong><small>{copy.serviceHint}</small></span>
    </a>
  </HeaderMenu>
}
