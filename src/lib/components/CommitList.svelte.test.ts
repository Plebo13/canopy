import { flushSync, mount, unmount } from 'svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Commit, LogScope } from '../api/history'
import { emptyGraph, layoutPage } from '../graph'
import CommitList from './CommitList.svelte'

let target: HTMLElement
let component: ReturnType<typeof mount> | undefined

const commit = (hash: string, parents: string[]): Commit => ({
  hash: hash.padEnd(40, '0'),
  parents: parents.map((p) => p.padEnd(40, '0')),
  authorName: 'Ana',
  authorEmail: 'ana@example.invalid',
  authorTime: 1_700_000_000,
  committerName: 'Ana',
  committerEmail: 'ana@example.invalid',
  commitTime: 1_700_000_000,
  subject: `subject ${hash}`,
  refs: [],
})

function source(withGraph: boolean) {
  const commits = [commit('a', ['b', 'c']), commit('c', ['d']), commit('b', ['d']), commit('d', [])]
  const laid = layoutPage(emptyGraph, commits)
  return {
    commits,
    selected: 0,
    done: true,
    loading: false,
    error: null,
    loadMore: async () => {},
    select: vi.fn(),
    ...(withGraph ? { graph: laid.rows, graphWidth: 2 } : {}),
  }
}

function mountList(props: Record<string, unknown>) {
  component = mount(CommitList, { target, props: { label: 'History', ...props } as never })
  flushSync()
}

beforeEach(() => {
  // jsdom has no ResizeObserver, and `bind:clientHeight` needs one.
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  )
  target = document.createElement('div')
  document.body.append(target)
})

afterEach(() => {
  vi.unstubAllGlobals()
  if (component) unmount(component)
  component = undefined
  target.remove()
})

describe('CommitList', () => {
  it('shows the column headers in the order of the cells', () => {
    mountList({ history: source(true) })

    const headers = [...target.querySelectorAll('.columns span')].map((s) => s.textContent?.trim())
    expect(headers).toEqual(['', 'Subject', 'Author', 'Hash', 'Date'])
    const cells = [...target.querySelectorAll('.row')[0].children].map((c) => c.classList[0])
    expect(cells).toEqual(['lanes', 'subject', 'author', 'hash', 'date'])
  })

  it('draws a graph in every row and a ring for the merge', () => {
    mountList({ history: source(true) })

    const rows = [...target.querySelectorAll('.row')]
    expect(rows).toHaveLength(4)
    for (const row of rows) expect(row.querySelectorAll('svg path').length).toBeGreaterThan(0)
    expect(rows[0].querySelector('circle.merge')).not.toBeNull()
    expect(rows[1].querySelector('circle.commit')).not.toBeNull()
    // The lane colour comes from the palette.
    expect(rows[1].querySelector('circle.commit')?.getAttribute('fill')).toMatch(
      /^var\(--lane-[1-8]\)$/,
    )
    expect(rows[0].querySelector('svg')?.getAttribute('aria-hidden')).toBe('true')
  })

  it('has no graph column for a history without a graph', () => {
    mountList({ history: source(false) })

    expect(target.querySelector('svg')).toBeNull()
    expect(target.querySelectorAll('.columns span')).toHaveLength(4)
  })

  it('shows no scope toggle unless a handler is given', () => {
    mountList({ history: source(true) })

    expect(target.querySelector('.scope')).toBeNull()
  })

  it('marks the scope that is shown and reports the other one', () => {
    const onscope = vi.fn<(scope: LogScope) => void>()
    mountList({ history: source(true), scope: 'all', onscope })

    const [all, head] = [...target.querySelectorAll<HTMLButtonElement>('.scope button')]
    expect(all.textContent?.trim()).toBe('All branches')
    expect(all.getAttribute('aria-pressed')).toBe('true')
    expect(head.textContent?.trim()).toBe('Current branch')
    expect(head.getAttribute('aria-pressed')).toBe('false')

    head.click()

    expect(onscope).toHaveBeenCalledWith('head')
  })

  it('keeps the listbox as the one place for the arrow keys', () => {
    const history = source(true)
    mountList({ history })

    const list = target.querySelector<HTMLElement>('[role="listbox"]')!
    list.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true }))

    expect(history.select).toHaveBeenCalledWith(1)
  })
})
