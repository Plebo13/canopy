import { describe, expect, it } from 'vitest'
import type { CommandRecord } from '../api/commandLog'
import { commandLog, MAX_LOG_ENTRIES } from './commandLog.svelte'

const record = (id: number, mutation = false): CommandRecord => ({
  id,
  startedAtMs: 0,
  durationMs: 1,
  cwd: '/repo',
  args: ['status'],
  mutation,
  outcome: 'ok',
  exitCode: 0,
  stderr: '',
})

describe('commandLog', () => {
  it('keeps the newest entries first, up to the limit', () => {
    commandLog.clear()
    for (let i = 1; i <= MAX_LOG_ENTRIES + 5; i++) commandLog.add(record(i))
    expect(commandLog.entries).toHaveLength(MAX_LOG_ENTRIES)
    expect(commandLog.entries[0].id).toBe(MAX_LOG_ENTRIES + 5)
  })

  it('filters to changes only', () => {
    commandLog.clear()
    commandLog.add(record(1))
    commandLog.add(record(2, true))
    commandLog.changesOnly = true
    expect(commandLog.visible.map((e) => e.id)).toEqual([2])
    commandLog.changesOnly = false
    expect(commandLog.visible).toHaveLength(2)
  })
})
