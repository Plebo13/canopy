import { flushSync, mount, unmount } from 'svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import Toolbar from './Toolbar.svelte'

let target: HTMLElement
let component: ReturnType<typeof mount> | undefined

function setup(extra: Record<string, unknown> = {}) {
  const calls = {
    onfetch: vi.fn(),
    onpull: vi.fn(),
    onpush: vi.fn(),
    onstash: vi.fn(),
    onbranch: vi.fn(),
    onmore: vi.fn(),
    onbranchmenu: vi.fn(),
    onopenin: vi.fn(),
  }
  component = mount(Toolbar, {
    target,
    props: {
      name: 'canopy',
      path: '/home/ana/canopy',
      branch: 'main',
      detached: false,
      pull: null,
      push: null,
      busy: false,
      canBranch: true,
      ...calls,
      ...extra,
    },
  })
  flushSync()
  const button = (name: string) =>
    Array.from(target.querySelectorAll('button')).find(
      (b) => b.querySelector('.label')?.textContent === name,
    )!
  return { calls, button }
}

beforeEach(() => {
  target = document.body.appendChild(document.createElement('div'))
})

afterEach(() => {
  if (component) unmount(component)
  component = undefined
  target.remove()
})

describe('Toolbar', () => {
  it('has a text label on every action, so screen readers get a name', () => {
    const { button } = setup()
    for (const name of ['Fetch', 'Pull', 'Push', 'Stash', 'Branch', 'Open in', 'More']) {
      expect(button(name), name).toBeTruthy()
    }
  })

  it('calls the handler of each button', () => {
    const { calls, button } = setup()
    button('Fetch').click()
    button('Pull').click()
    button('Push').click()
    button('Stash').click()
    button('Branch').click()
    button('More').click()
    button('Open in').click()
    expect(calls.onfetch).toHaveBeenCalledOnce()
    expect(calls.onpull).toHaveBeenCalledOnce()
    expect(calls.onpush).toHaveBeenCalledOnce()
    expect(calls.onstash).toHaveBeenCalledOnce()
    expect(calls.onbranch).toHaveBeenCalledOnce()
    expect(calls.onmore).toHaveBeenCalledOnce()
    // The Open in menu opens below its own button.
    expect(calls.onopenin).toHaveBeenCalledExactlyOnceWith(button('Open in'))
  })

  it('keeps Open in on while busy: it does not change the repository', () => {
    const { button } = setup({ busy: true })
    expect(button('Open in').disabled).toBe(false)
    expect(button('Open in').getAttribute('aria-haspopup')).toBe('menu')
  })

  it('shows the repository name and opens the branch menu from the branch name', () => {
    const { calls } = setup({ branch: 'feature/x' })
    expect(target.querySelector('h1')?.textContent).toBe('canopy')
    const branch = target.querySelector<HTMLButtonElement>('.branch')!
    expect(branch.textContent).toContain('feature/x')
    expect(branch.getAttribute('aria-haspopup')).toBe('menu')
    branch.click()
    expect(calls.onbranchmenu).toHaveBeenCalledWith(branch)
  })

  it('gives the Pull and Push badges a spoken text', () => {
    const { button } = setup({
      pull: { text: '3', label: '3 commits behind origin/main' },
      push: { text: '1', label: '1 commit ahead of origin/main' },
    })
    expect(button('Pull').textContent).toContain('3 commits behind origin/main')
    expect(button('Push').textContent).toContain('1 commit ahead of origin/main')
    // The visible number is hidden from screen readers: the spoken text says it.
    expect(button('Pull').querySelector('.badge')?.getAttribute('aria-hidden')).toBe('true')
  })

  it('shows no badge when in sync', () => {
    setup()
    expect(target.querySelector('.badge')).toBeNull()
  })

  it('turns the actions that change the repository off while busy, but not More', () => {
    const { button } = setup({ busy: true })
    for (const name of ['Fetch', 'Pull', 'Push', 'Stash', 'Branch']) {
      expect(button(name).disabled, name).toBe(true)
    }
    expect(button('More').disabled).toBe(false)
  })

  it('turns Branch off when the repository has no commit', () => {
    const { button } = setup({ canBranch: false })
    expect(button('Branch').disabled).toBe(true)
    expect(button('Fetch').disabled).toBe(false)
  })

  it('exports the Push button, so the remote menu can open below it', () => {
    setup()
    // `pushAnchor` is exported, so the view can open the menu below the Push button.
    expect(component && 'pushAnchor' in (component as object)).toBe(true)
  })
})
