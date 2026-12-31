export type Destination = 'home' | 'settings'

// Navigation only. Links cannot change preferences, consent or pass along another URL.
export function destination(url: string, scheme: string, expoGo = false): Destination | null {
  const prefix = scheme + '://'
  let route: string
  if (scheme && url.startsWith(prefix)) route = url.slice(prefix.length)
  else if (expoGo && /^exps?:\/\/[a-z0-9.-]+(:\d+)?\/--\//i.test(url)) route = url.slice(url.indexOf('/--/') + 4)
  else return null
  return route === 'home' || route === 'settings' ? route : null
}
