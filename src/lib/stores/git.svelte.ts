import { errorMessage, gitInfo as fetchGitInfo, type GitInfo } from '../api/git'

/** App-wide state about the Git installation. */
export const gitInfo = $state({
  info: null as GitInfo | null,
  /** Git could not be started at all. */
  error: null as string | null,
})

export async function loadGitInfo(): Promise<void> {
  try {
    gitInfo.info = await fetchGitInfo()
    gitInfo.error = null
  } catch (err) {
    gitInfo.info = null
    gitInfo.error = errorMessage(err)
  }
}
