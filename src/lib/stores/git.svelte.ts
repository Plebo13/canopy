import { errorMessage, gitVersion } from '../api/git'

/** App-wide state about the Git installation. */
export const gitInfo = $state({
  version: null as string | null,
  error: null as string | null,
})

export async function loadGitInfo(): Promise<void> {
  try {
    gitInfo.version = await gitVersion()
    gitInfo.error = null
  } catch (err) {
    gitInfo.error = errorMessage(err)
  }
}
