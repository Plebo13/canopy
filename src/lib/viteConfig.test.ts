import { describe, expect, it } from 'vitest'
import type { UserConfig } from 'vite'
import config from '../../vite.config'

function resolveFor(mode: string): UserConfig {
  const factory = config as unknown as (env: { mode: string }) => UserConfig
  return factory({ mode })
}

describe('vite.config resolve.conditions', () => {
  it('does not override the default conditions in dev and production', () => {
    // An explicit list (even an empty one) replaces Vite's defaults and drops the
    // `browser` condition, so Svelte would resolve to its server build.
    for (const mode of ['development', 'production']) {
      expect(resolveFor(mode).resolve?.conditions).toBeUndefined()
    }
  })

  it('uses the browser build of Svelte in tests', () => {
    expect(resolveFor('test').resolve?.conditions).toEqual(['browser'])
  })
})
