import { describe, expect, it } from 'vitest'
import { prompt } from './prompt.svelte'

describe('prompt', () => {
  it('stays open with the error until submit succeeds', async () => {
    const tries: string[] = []
    const done = prompt.ask({
      title: 'New branch',
      label: 'Name',
      value: '',
      confirmLabel: 'Create',
      submit: async (value) => {
        tries.push(value)
        return value === 'ok' ? null : 'not valid'
      },
    })

    await prompt.submit('a b', false)
    expect(prompt.error).toBe('not valid')
    expect(prompt.pending).not.toBeNull()

    await prompt.submit('ok', false)
    expect(prompt.pending).toBeNull()
    expect(await done).toBe(true)
    expect(tries).toEqual(['a b', 'ok'])
  })

  it('resolves false on cancel', async () => {
    const done = prompt.ask({
      title: 'Rename',
      label: 'Name',
      value: 'x',
      confirmLabel: 'Rename',
      submit: async () => null,
    })
    prompt.cancel()
    expect(await done).toBe(false)
  })
})
