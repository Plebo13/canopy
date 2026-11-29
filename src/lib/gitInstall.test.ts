import { describe, expect, it } from 'vitest'
import { detectPlatform, installHint } from './gitInstall'

describe('detectPlatform', () => {
  it('detects the three platforms', () => {
    expect(detectPlatform('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)')).toBe('macos')
    expect(detectPlatform('Mozilla/5.0 (Windows NT 10.0; Win64; x64)')).toBe('windows')
    expect(detectPlatform('Mozilla/5.0 (X11; Linux x86_64)')).toBe('linux')
  })
})

describe('installHint', () => {
  it('gives a URL for every platform', () => {
    for (const p of ['macos', 'windows', 'linux'] as const) {
      expect(installHint(p).url).toMatch(/^https:\/\/git-scm\.com\//)
    }
  })
})
