import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { afterEach, describe, expect, it } from 'vitest'
import { errorMessage, gitInfo, type GitInfo } from './git'

afterEach(() => clearMocks())

describe('gitInfo', () => {
  it('calls the git_info command', async () => {
    const info: GitInfo = {
      versionText: 'git version 2.47.0',
      version: { major: 2, minor: 47, patch: 0 },
      path: '/usr/bin/git',
      minimum: '2.34.0',
      supported: true,
    }
    mockIPC((cmd) => (cmd === 'git_info' ? info : undefined))
    await expect(gitInfo()).resolves.toEqual(info)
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
