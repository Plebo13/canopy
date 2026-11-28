/** User preferences that are kept in local storage. */

export type DiffMode = 'inline' | 'split'

const DIFF_MODE_KEY = 'canopy.diffMode'

function loadDiffMode(): DiffMode {
  try {
    return localStorage.getItem(DIFF_MODE_KEY) === 'split' ? 'split' : 'inline'
  } catch {
    return 'inline'
  }
}

class Settings {
  #diffMode = $state<DiffMode>(loadDiffMode())

  get diffMode(): DiffMode {
    return this.#diffMode
  }

  set diffMode(mode: DiffMode) {
    this.#diffMode = mode
    try {
      localStorage.setItem(DIFF_MODE_KEY, mode)
    } catch {
      // Storage can be unavailable; the setting then lasts for this session.
    }
  }
}

export const settings = new Settings()
