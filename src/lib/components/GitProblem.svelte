<script lang="ts">
  import { onMount } from 'svelte'
  import { detectPlatform, installHint } from '../gitInstall'
  import { gitInfo, loadGitInfo } from '../stores/git.svelte'

  const hint = installHint(detectPlatform(navigator.userAgent))
  let retry: HTMLButtonElement | undefined = $state()
  let checking = $state(false)

  onMount(() => retry?.focus())

  async function checkAgain() {
    checking = true
    await loadGitInfo()
    checking = false
  }
</script>

<div class="backdrop">
  <div
    class="problem"
    role="alertdialog"
    aria-modal="true"
    aria-labelledby="git-problem-title"
    aria-describedby="git-problem-text"
  >
    {#if gitInfo.error}
      <h2 id="git-problem-title">Git was not found</h2>
      <p id="git-problem-text">
        Canopy uses the Git that is installed on your computer. It could not start
        <code>git</code>.
      </p>
      <pre class="detail">{gitInfo.error}</pre>
    {:else if gitInfo.info}
      <h2 id="git-problem-title">This Git version is too old</h2>
      <p id="git-problem-text">
        Canopy needs Git {gitInfo.info.minimum} or later. Update Git, then select
        <strong>Check again</strong>.
      </p>
      <dl>
        <dt>Found</dt>
        <dd><code>{gitInfo.info.versionText}</code></dd>
        <dt>Path</dt>
        <dd><code>{gitInfo.info.path ?? 'unknown'}</code></dd>
        <dt>Minimum</dt>
        <dd><code>{gitInfo.info.minimum}</code></dd>
      </dl>
    {/if}
    <p>{hint.text}</p>
    {#if hint.command}
      <pre class="detail">{hint.command}</pre>
    {/if}
    <p class="url">More information: <code>{hint.url}</code></p>
    <button bind:this={retry} onclick={checkAgain} disabled={checking}>
      {checking ? 'Checking…' : 'Check again'}
    </button>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    display: grid;
    place-items: center;
    background: color-mix(in srgb, var(--color-bg) 70%, transparent);
    z-index: 10;
  }

  .problem {
    max-width: 520px;
    padding: var(--space-4);
    background: var(--color-bg);
    border: 1px solid var(--color-border);
    border-radius: 8px;
    box-shadow: 0 8px 32px rgb(0 0 0 / 25%);
  }

  h2 {
    margin: 0 0 var(--space-2);
    font-size: 15px;
  }

  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: var(--space-1) var(--space-3);
  }

  dt {
    color: var(--color-text-muted);
  }

  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .detail {
    padding: var(--space-2);
    font-family: var(--font-mono);
    font-size: var(--font-size-sm);
    white-space: pre-wrap;
    background: var(--color-surface);
    border-radius: 6px;
    user-select: text;
  }

  .url code {
    user-select: text;
  }

  button {
    padding: var(--space-1) var(--space-3);
    font: inherit;
    color: inherit;
    background: var(--color-surface);
    border: 1px solid var(--color-border);
    border-radius: 6px;
    cursor: pointer;
  }
</style>
