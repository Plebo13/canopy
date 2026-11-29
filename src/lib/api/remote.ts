import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type { RepoEntry } from './repos'

export type PushMode =
  | { kind: 'upstream' }
  | { kind: 'setUpstream'; remote: string }
  /** `expected` is the commit of the upstream branch that the user saw. */
  | { kind: 'forceWithLease'; expected: string }

export type PromptKind = 'secret' | 'text' | 'confirm'

/** A question from Git or ssh (see `Prompt` in Rust). */
export interface GitPrompt {
  id: number
  repo: string
  /** For example "Push to origin". */
  operation: string
  /** Git's prompt text, verbatim. */
  text: string
  kind: PromptKind
}

export interface ProgressEvent {
  opId: number
  line: string
}

/** `remote: null` fetches from all remotes. */
export const fetchRemote = (repo: string, remote: string | null, opId: number) =>
  invoke<void>('fetch', { repo, remote, opId })

export const pull = (repo: string, opId: number) => invoke<void>('pull', { repo, opId })

export const push = (repo: string, mode: PushMode, opId: number) =>
  invoke<void>('push', { repo, mode, opId })

export const cloneRepository = (url: string, target: string, opId: number) =>
  invoke<RepoEntry>('clone_repository', { url, target, opId })

export const initRepository = (path: string) => invoke<RepoEntry>('init_repository', { path })

/** Answers a prompt once. `null` cancels it. */
export const answerPrompt = (id: number, answer: string | null) =>
  invoke<void>('answer_prompt', { id, answer })

export const onProgress = (handler: (event: ProgressEvent) => void): Promise<UnlistenFn> =>
  listen<ProgressEvent>('git-progress', (e) => handler(e.payload))

export const onPrompt = (handler: (prompt: GitPrompt) => void): Promise<UnlistenFn> =>
  listen<GitPrompt>('git-prompt', (e) => handler(e.payload))

/** The prompt ended without an answer (the operation was cancelled or timed out). */
export const onPromptClosed = (handler: (id: number) => void): Promise<UnlistenFn> =>
  listen<number>('git-prompt-closed', (e) => handler(e.payload))
