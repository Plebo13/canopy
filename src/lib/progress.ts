import { onProgress } from './api/remote'

/** Progress lines by operation ID. */
const progressHandlers = new Map<number, (line: string) => void>()

/** Listens for progress events. Call once at app start. */
export function startProgress(): () => void {
  const stop = onProgress(({ opId, line }) => progressHandlers.get(opId)?.(line))
  return () => void stop.then((unlisten) => unlisten())
}

/** Calls `handler` with the progress lines of operation `opId` until the returned function runs. */
export function watchProgress(opId: number, handler: (line: string) => void): () => void {
  progressHandlers.set(opId, handler)
  return () => progressHandlers.delete(opId)
}
