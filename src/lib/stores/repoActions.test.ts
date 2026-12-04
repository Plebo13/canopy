import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { Refs } from '../api/branches'
import { confirm } from './confirm.svelte'
import { credentials } from './credentials.svelte'
import { RepoActions, STALL_MS } from './repoActions.svelte'
import { settings } from './settings.svelte'

type Call = { cmd: string; args: Record<string, unknown> }

function mockBackend(answers: Record<string, (args: Record<string, unknown>) => unknown> = {}) {
  const calls: Call[] = []
  mockIPC((cmd, args) => {
    const a = (args ?? {}) as Record<string, unknown>
    calls.push({ cmd, args: a })
    return answers[cmd]?.(a) ?? null
  })
  return calls
}

const refs = (upstream: boolean, remotes = ['origin']): Refs => ({
  head: { kind: 'branch', name: 'main' },
  headCommit: 'a'.repeat(40),
  branches: [
    {
      name: 'main',
      refname: 'refs/heads/main',
      commit: 'a'.repeat(40),
      current: true,
      upstream: upstream
        ? {
            name: 'origin/main',
            refname: 'refs/remotes/origin/main',
            gone: false,
            ahead: 1,
            behind: 0,
          }
        : null,
    },
  ],
  remotes: remotes.map((name) => ({
    name,
    fetchUrls: ['https://example.invalid/r.git'],
    pushUrls: ['https://example.invalid/r.git'],
    branches:
      name === 'origin'
        ? [
            {
              name: 'main',
              shortName: 'origin/main',
              refname: 'refs/remotes/origin/main',
              commit: 'b'.repeat(40),
            },
          ]
        : [],
  })),
  tags: [],
})

async function waitForConfirm() {
  for (let i = 0; i < 50 && !confirm.pending; i++) await new Promise((r) => setTimeout(r, 1))
  return confirm.pending
}

afterEach(() => {
  clearMocks()
  vi.useRealTimers()
})

describe('RepoActions.push', () => {
  it('pushes to the upstream when there is one', async () => {
    const calls = mockBackend()
    await new RepoActions('/repo').push(refs(true))
    expect(calls.find((c) => c.cmd === 'push')?.args.mode).toEqual({ kind: 'upstream' })
  })

  it('sets the upstream on the only remote', async () => {
    const calls = mockBackend()
    await new RepoActions('/repo').push(refs(false))
    expect(calls.find((c) => c.cmd === 'push')?.args.mode).toEqual({
      kind: 'setUpstream',
      remote: 'origin',
    })
  })

  it('asks which remote when there are several, and does nothing on cancel', async () => {
    const calls = mockBackend()
    const actions = new RepoActions('/repo')
    await actions.push(refs(false, ['origin', 'fork']), async () => 'fork')
    expect(calls.find((c) => c.cmd === 'push')?.args.mode).toEqual({
      kind: 'setUpstream',
      remote: 'fork',
    })

    const before = calls.length
    await actions.push(refs(false, ['origin', 'fork']), async () => null)
    expect(calls.slice(before).some((c) => c.cmd === 'push')).toBe(false)
  })
})

describe('RepoActions.forcePush', () => {
  it('confirms with the commit the user saw and leases on it', async () => {
    const calls = mockBackend()
    const done = new RepoActions('/repo').forcePush(refs(true))
    const pending = await waitForConfirm()
    expect(pending?.items).toEqual(['origin/main at bbbbbbb'])
    expect(pending?.acknowledge).toBeTruthy()
    confirm.answer(true)
    await done
    expect(calls.find((c) => c.cmd === 'push')?.args.mode).toEqual({
      kind: 'forceWithLease',
      expected: 'b'.repeat(40),
    })
  })

  it('does not push when the dialog is cancelled', async () => {
    const calls = mockBackend()
    const done = new RepoActions('/repo').forcePush(refs(true))
    await waitForConfirm()
    confirm.answer(false)
    await done
    expect(calls.some((c) => c.cmd === 'push')).toBe(false)
  })
})

describe('RepoActions.reset', () => {
  it('lists the files a hard reset loses', async () => {
    const calls = mockBackend({
      reset_preview: () => ({
        commitsLeft: 2,
        changedFiles: ['a.txt', 'b/c.txt'],
        filesTruncated: false,
      }),
    })
    const done = new RepoActions('/repo').reset('c'.repeat(40), 'hard', 'main')
    const pending = await waitForConfirm()
    expect(pending?.items).toEqual(['a.txt', 'b/c.txt'])
    expect(pending?.message).toContain('2 commits leave main')
    expect(pending?.acknowledge).toContain('2 files')
    confirm.answer(true)
    await done
    expect(calls.find((c) => c.cmd === 'reset')?.args).toMatchObject({ mode: 'hard' })
  })
})

describe('RepoActions.removeWorktree', () => {
  it('asks again when the worktree has changes, then forces', async () => {
    const calls = mockBackend({
      remove_worktree: (a) => {
        if (!a.force) throw { message: 'dirty', code: 'worktreeDirty', files: 3 }
        return null
      },
    })
    const tree = {
      path: '/r-wt',
      main: false,
      head: 'c',
      branch: 'x',
      bare: false,
      locked: null,
      prunable: null,
    }
    const done = new RepoActions('/repo').removeWorktree(tree)
    await waitForConfirm()
    confirm.answer(true)
    for (let i = 0; i < 50 && confirm.pending?.title !== 'The worktree has changes'; i++) {
      await new Promise((r) => setTimeout(r, 1))
    }
    expect(confirm.pending?.message).toContain('3 files')
    confirm.answer(true)
    await done
    expect(calls.filter((c) => c.cmd === 'remove_worktree').map((c) => c.args.force)).toEqual([
      false,
      true,
    ])
  })
})

describe('RepoActions stall check', () => {
  it('warns after a minute without progress, but not while a prompt is open', async () => {
    vi.useFakeTimers()
    let finish: () => void = () => {}
    mockBackend({ fetch: () => new Promise<void>((r) => (finish = r)) })
    const actions = new RepoActions('/repo')
    const done = actions.fetch()

    credentials.push({
      id: 1,
      repo: '/repo',
      operation: 'Fetch',
      text: 'Password:',
      kind: 'secret',
    })
    await vi.advanceTimersByTimeAsync(STALL_MS + 10_000)
    expect(actions.stalled).toBe(false)

    await credentials.answer(1, null)
    await vi.advanceTimersByTimeAsync(STALL_MS + 10_000)
    expect(actions.stalled).toBe(true)

    actions.keepWaiting()
    expect(actions.stalled).toBe(false)
    finish()
    await done
  })
})

describe('RepoActions.openIn', () => {
  afterEach(() => {
    settings.terminalCommand = ''
    settings.editorCommand = ''
  })

  it('opens the repository with the target, the path and the command of the setting', async () => {
    settings.editorCommand = '  code --reuse-window  '
    const calls = mockBackend()
    await new RepoActions('/repo').openIn('editor', 'src/a.ts')
    expect(calls).toEqual([
      {
        cmd: 'open_in',
        args: { repo: '/repo', target: 'editor', path: 'src/a.ts', command: 'code --reuse-window' },
      },
    ])
  })

  it.each([
    ['a leading dash', '-rf'],
    ['a hash and a percent sign', 'docs/#1 100%.md'],
    ['spaces', 'my docs/a b.txt'],
    ['a newline', 'weird\nname.txt'],
    ['non-ASCII letters', 'über/日本語/ñ.txt'],
    ['a dot-dot name that is a file name', '..foo'],
    ['a backslash', 'a\\b.txt'],
  ])('sends a path with %s unchanged, as one value', async (_name, path) => {
    // The UI adds no quotes and no escapes. The backend takes the path as one argument.
    settings.editorCommand = 'code'
    const calls = mockBackend()
    await new RepoActions('/repo with space').openIn('editor', path)
    expect(calls).toEqual([
      {
        cmd: 'open_in',
        args: { repo: '/repo with space', target: 'editor', path, command: 'code' },
      },
    ])
  })

  it('sends no command for the file manager and the default app', async () => {
    settings.editorCommand = 'code'
    settings.terminalCommand = 'kitty'
    const calls = mockBackend()
    const actions = new RepoActions('/repo')
    await actions.openIn('fileManager', 'a.txt')
    await actions.openIn('defaultApp', 'a.txt')
    expect(calls.map((c) => c.args.command)).toEqual([null, null])
  })

  it('sends the terminal command, or null for the OS default', async () => {
    const calls = mockBackend()
    const actions = new RepoActions('/repo')
    await actions.openIn('terminal')
    settings.terminalCommand = 'wezterm start --cwd .'
    await actions.openIn('terminal')
    expect(calls.map((c) => c.args.command)).toEqual([null, 'wezterm start --cwd .'])
    expect(calls[0].args.path).toBeNull()
  })

  it('opens another folder for a worktree', async () => {
    const calls = mockBackend()
    await new RepoActions('/repo').openIn('terminal', null, '/work/feature')
    expect(calls[0].args.repo).toBe('/work/feature')
  })

  it('shows the full message of the backend when it fails', async () => {
    mockIPC(() => {
      throw { message: 'The editor command "nope" was not found.\nTried: /usr/bin' }
    })
    const actions = new RepoActions('/repo')
    await actions.openIn('editor', 'a.ts')
    expect(actions.error).toEqual({
      title: 'Could not open',
      message: 'The editor command "nope" was not found.\nTried: /usr/bin',
      hint: null,
    })
  })

  it('does not block other actions and clears only its own old error', async () => {
    mockBackend()
    const actions = new RepoActions('/repo')
    actions.error = { title: 'Could not open', message: 'old', hint: null }
    await actions.openIn('fileManager')
    expect(actions.error).toBeNull()
    expect(actions.busy).toBe(false)

    actions.error = { title: 'Fetch failed', message: 'network', hint: null }
    await actions.openIn('fileManager')
    expect(actions.error?.title).toBe('Fetch failed')
  })
})
