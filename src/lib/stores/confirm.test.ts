import { describe, expect, it } from 'vitest'
import { confirm } from './confirm.svelte'

describe('confirm', () => {
  it('resolves with the answer', async () => {
    const answer = confirm.ask({ title: 't', message: 'm', confirmLabel: 'Delete' })
    expect(confirm.pending?.title).toBe('t')
    confirm.answer(true)
    await expect(answer).resolves.toBe(true)
    expect(confirm.pending).toBeNull()
  })

  it('cancels an open question when a new one comes', async () => {
    const first = confirm.ask({ title: 'a', message: '', confirmLabel: 'x' })
    const second = confirm.ask({ title: 'b', message: '', confirmLabel: 'x' })
    await expect(first).resolves.toBe(false)
    confirm.answer(false)
    await expect(second).resolves.toBe(false)
  })
})
