import type { ConfigContext, ExpoConfig } from 'expo/config'
import { qaTarget } from './src/telemetry.ts'

export function configForEnvironment(
  config: Partial<ExpoConfig>,
  env: Record<string, string | undefined>,
): ExpoConfig {
  const variant = env.APP_VARIANT ?? 'development'
  if (variant !== 'development' && variant !== 'qa' && variant !== 'production') {
    throw new Error('APP_VARIANT must be development, qa or production')
  }

  const { name, slug, scheme, ios, android } = config
  if (!name || !slug || !scheme || typeof scheme !== 'string' || !ios?.bundleIdentifier || !android?.package) {
    throw new Error('Set name, slug, one scheme, ios.bundleIdentifier and android.package in app.json')
  }

  const suffix = variant === 'production' ? '' : variant === 'qa' ? 'qa' : 'dev'
  const posthogQA = variant === 'qa' && env.EXPO_PUBLIC_ANALYTICS_ENV === 'qa'
    ? qaTarget(env.EXPO_PUBLIC_POSTHOG_QA_KEY, env.EXPO_PUBLIC_POSTHOG_REGION)
    : null

  return {
    ...config,
    name: name + (variant === 'development' ? ' Dev' : variant === 'qa' ? ' QA' : ''),
    slug,
    scheme: suffix ? scheme + '-' + suffix : scheme,
    ios: { ...ios, bundleIdentifier: suffix ? ios.bundleIdentifier + '.' + suffix : ios.bundleIdentifier },
    android: { ...android, package: suffix ? android.package + '.' + suffix : android.package },
    extra: { ...config.extra, appVariant: variant, posthogQA: posthogQA ?? undefined },
  }
}

export default ({ config }: ConfigContext) => configForEnvironment(config, process.env)
