export function localeSource(explicit: boolean, saved: boolean) {
  if (explicit) return 'url'
  return saved ? 'saved' : 'fallback'
}

export function restoreBookmark(eligible: boolean, known: boolean, canonical: boolean) {
  return eligible && known && canonical
}

export function permissionBookmark(admin: boolean, guide: boolean) {
  return admin && guide
}

export function serviceSetup(service: boolean, subject: boolean, catalog: boolean) {
  if (!service || !subject) return 'none'
  return catalog ? 'catalog' : 'connection'
}

export function personalOwner(subject: boolean, host: boolean, personal: boolean, matches: boolean) {
  return subject && host && personal && matches
}

export function accountView(owner: boolean, current: boolean, browser: boolean) {
  if (!owner) return 'redacted'
  return current && browser ? 'personal' : 'denied'
}

export function permissionView(error: boolean, session: boolean, leaving: boolean, subject: boolean) {
  if (error) return 'error'
  if (!session || leaving) return 'waiting'
  return subject ? 'editor' : 'signin'
}

export function savePermission(valid: boolean, changed: boolean, saving: boolean) {
  return valid && changed && !saving
}

export function validAppearance(name: boolean, layout: boolean, theme: boolean, assistant: boolean, service: boolean) {
  return name && layout && theme && assistant && service
}

export function validService(provided: boolean, id: boolean, slug: boolean) {
  return !provided || (id && slug)
}

export function restoreAppearance(valid: boolean, name: boolean, layout: boolean, theme: boolean) {
  return valid && name && layout && theme
}
