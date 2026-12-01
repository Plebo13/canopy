<script lang="ts">
  import { effectiveConfig, type EffectiveConfig } from '../api/config'
  import { errorMessage } from '../api/git'
  import { openModal } from '../focus'
  import { groupEntries, originLabel } from '../gitSetup'
  import { shortenPath } from '../repos'
  import { gitInfo } from '../stores/git.svelte'
  import { repos } from '../stores/repos.svelte'

  let { repo, name }: { repo: string; name: string } = $props()

  let dialog: HTMLDialogElement | undefined = $state()
  let config = $state.raw<EffectiveConfig | null>(null)
  let error = $state<string | null>(null)
  let loading = $state(false)

  const sections = $derived(config ? groupEntries(config.entries) : [])
  const environment = $derived(config?.environment.filter((e) => e.value !== null) ?? [])
  const unset = $derived(config?.environment.filter((e) => e.value === null) ?? [])

  /** Opens the dialog and reads the setup again. */
  export function show() {
    if (dialog) openModal(dialog)
    void load()
  }

  async function load() {
    loading = true
    error = null
    try {
      config = await effectiveConfig(repo)
    } catch (err) {
      error = errorMessage(err)
    } finally {
      loading = false
    }
  }

  const short = (path: string) => shortenPath(path, repos.home)
</script>

<dialog bind:this={dialog} aria-labelledby="git-setup-title">
  <header>
    <h2 id="git-setup-title">Git setup for {name}</h2>
    <button onclick={load} disabled={loading}>{loading ? 'Reading…' : 'Reload'}</button>
    <button onclick={() => dialog?.close()}>Close</button>
  </header>

  <div class="body">
    <p class="intro">
      These are the values Git uses in this repository, and the file each value comes from. Canopy
      only reads them. Change them in the files or with <code>git config</code>.
    </p>

    <h3>Git</h3>
    <dl>
      <dt>Version</dt>
      <dd>{gitInfo.info?.versionText ?? 'unknown'}</dd>
      <dt>Executable</dt>
      <dd><code>{gitInfo.info?.path ?? 'unknown'}</code></dd>
    </dl>

    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}

    {#if config}
      {#each sections as section (section.title)}
        <h3>{section.title}</h3>
        {#if section.entries.length === 0}
          <p class="muted">Not set.</p>
        {:else}
          <table>
            <thead>
              <tr><th>Key</th><th>Value</th><th>Scope</th><th>Source</th></tr>
            </thead>
            <tbody>
              {#each section.entries as entry, i (i)}
                <tr class:overridden={entry.overridden}>
                  <td><code>{entry.key}</code></td>
                  <td>
                    <code>{entry.value}</code>
                    {#if entry.overridden}<span class="note">(replaced by a later value)</span>{/if}
                  </td>
                  <td>{entry.scope}</td>
                  <td class="source" title={originLabel(entry.origin)}>
                    {short(originLabel(entry.origin))}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        {/if}
      {/each}

      <h3>Hooks</h3>
      <p>Folder: <code>{short(config.hooksDir)}</code></p>
      {#if config.hooks.length === 0}
        <p class="muted">No hooks.</p>
      {:else}
        <ul>
          {#each config.hooks as hook (hook.name)}
            <li>
              <code>{hook.name}</code>
              {#if !hook.active}
                <span class="warning">not executable, Git does not run it</span>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}

      <h3>Environment</h3>
      {#if environment.length > 0}
        <table>
          <tbody>
            {#each environment as env (env.name)}
              <tr><td><code>{env.name}</code></td><td><code>{env.value}</code></td></tr>
            {/each}
          </tbody>
        </table>
      {/if}
      <p class="muted">Not set: {unset.map((e) => e.name).join(', ') || 'none'}.</p>
    {/if}
  </div>
</dialog>

<style>
  dialog {
    width: min(860px, 90vw);
    max-height: 85vh;
    padding: 0;
    color: var(--color-text);
    background: var(--color-bg);
    border: 1px solid var(--color-border);
    border-radius: 8px;
    box-shadow: 0 8px 32px rgb(0 0 0 / 25%);
  }

  dialog[open] {
    display: flex;
    flex-direction: column;
  }

  dialog::backdrop {
    background: rgb(0 0 0 / 30%);
  }

  header {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border-bottom: 1px solid var(--color-border);
  }

  h2 {
    flex: 1;
    margin: 0;
    font-size: 15px;
  }

  header button {
    padding: 2px var(--space-2);
    font: inherit;
    color: inherit;
    background: var(--color-surface);
    border: 1px solid var(--color-border);
    border-radius: 6px;
    cursor: pointer;
  }

  .body {
    overflow: auto;
    padding: var(--space-2) var(--space-3) var(--space-3);
    user-select: text;
  }

  h3 {
    margin: var(--space-3) 0 var(--space-1);
    font-size: var(--font-size-md);
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--font-size-sm);
  }

  th {
    text-align: left;
    font-weight: 600;
    color: var(--color-text-muted);
  }

  th,
  td {
    padding: 2px var(--space-2) 2px 0;
    vertical-align: top;
    overflow-wrap: anywhere;
  }

  .source {
    color: var(--color-text-muted);
  }

  .overridden code {
    text-decoration: line-through;
    color: var(--color-text-muted);
  }

  .note,
  .muted {
    color: var(--color-text-muted);
  }

  .intro {
    margin-top: 0;
    color: var(--color-text-muted);
  }

  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 2px var(--space-3);
    margin: 0;
    font-size: var(--font-size-sm);
  }

  dt {
    color: var(--color-text-muted);
  }

  dd {
    margin: 0;
  }

  ul {
    margin: 0;
    padding-left: var(--space-4);
  }

  .warning,
  .error {
    color: var(--color-danger);
  }
</style>
