/** Install advice for Git, per operating system. */

export type Platform = 'macos' | 'windows' | 'linux'

export interface InstallHint {
  /** One short instruction. */
  text: string
  /** A command the user can copy, if there is one. */
  command: string | null
  url: string
}

/** Detects the platform from a user agent string. Unknown platforms count as Linux. */
export function detectPlatform(userAgent: string): Platform {
  if (userAgent.includes('Mac')) return 'macos'
  if (userAgent.includes('Windows')) return 'windows'
  return 'linux'
}

export function installHint(platform: Platform): InstallHint {
  switch (platform) {
    case 'macos':
      return {
        text: 'Install the Xcode Command Line Tools, or install Git with Homebrew.',
        command: 'xcode-select --install',
        url: 'https://git-scm.com/downloads/mac',
      }
    case 'windows':
      return {
        text: 'Install Git for Windows. Then start Canopy again.',
        command: 'winget install --id Git.Git -e',
        url: 'https://git-scm.com/downloads/win',
      }
    case 'linux':
      return {
        text: 'Install Git with the package manager of your distribution.',
        command: null,
        url: 'https://git-scm.com/downloads/linux',
      }
  }
}
