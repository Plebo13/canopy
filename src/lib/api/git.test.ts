import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { afterEach, describe, expect, it } from 'vitest'
import { errorMessage, gitVersion } from './git'

afterEach(() => clearMocks())

describe('gitVersion', () => {
  it('calls the git_version command', async () => {
    mockIPC((cmd) => (cmd === 'git_version' ? 'git version 2.47.0' : undefined))
    await expect(gitVersion()).resolves.toBe('git version 2.47.0')
  })
})

describe('errorMessage', () => {
  it('reads the message of a command error', () => {
    expect(errorMessage({ message: 'git failed' })).toBe('git failed')
  })

  it('falls back to a string', () => {
    expect(errorMessage('boom')).toBe('boom')
  })
})
