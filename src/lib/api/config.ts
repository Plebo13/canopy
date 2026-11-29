import { invoke } from '@tauri-apps/api/core'

/** One config value with its source (see `ConfigEntry` in Rust). */
export interface ConfigEntry {
  /** Section and name in lower case, for example `user.email`. */
  key: string
  value: string
  /** `system`, `global`, `local`, `worktree`, `command` or `unknown`. */
  scope: string
  /** For example `file:/home/ana/.gitconfig` or `command line:`. */
  origin: string
}

export interface EnvValue {
  name: string
  value: string | null
}

export interface HookFile {
  name: string
  /** Git runs it. A hook without the executable bit does not run on macOS and Linux. */
  active: boolean
}

export interface EffectiveConfig {
  entries: ConfigEntry[]
  environment: EnvValue[]
  hooksDir: string
  hooks: HookFile[]
}

export const effectiveConfig = (repo: string) =>
  invoke<EffectiveConfig>('effective_config', { repo })
