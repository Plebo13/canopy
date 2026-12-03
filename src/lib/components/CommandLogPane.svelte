<script lang="ts">
  import type { CommandRecord } from '../api/commandLog'
  import { commandLine, folderName, timeOfDay } from '../commandLog'
  import { commandLog } from '../stores/commandLog.svelte'

  let expanded = $state<number | null>(null)
  let copied = $state<number | null>(null)

  const outcomeLabel: Record<CommandRecord['outcome'], string> = {
    ok: 'OK',
    failed: 'Failed',
    stopped: 'Stopped',
    notStarted: 'Not started',
  }

  async function copy(entry: CommandRecord) {
    try {
      await navigator.clipboard.writeText(commandLine(entry.args, entry.program))
      copied = entry.id
      setTimeout(() => {
        if (copied === entry.id) copied = null
      }, 1500)
    } catch {
      // The clipboard can be unavailable; the command is still visible.
    }
  }
</script>

<section class="command-log" aria-labelledby="command-log-title">
  <header>
    <h2 id="command-log-title">Command log</h2>
    <label>
      <input type="checkbox" bind:checked={commandLog.changesOnly} />
      Changes only
    </label>
    <span class="count">{commandLog.visible.length} commands</span>
    <button onclick={() => commandLog.clear()}>Clear</button>
    <button aria-label="Close command log" onclick={() => (commandLog.open = false)}>×</button>
  </header>

  <ol class="entries" aria-live="off">
    {#each commandLog.visible as entry (entry.id)}
      {@const open = expanded === entry.id}
      <li class:failed={entry.outcome === 'failed' || entry.outcome === 'notStarted'}>
        <div class="row">
          <button
            class="summary"
            aria-expanded={open}
            onclick={() => (expanded = open ? null : entry.id)}
          >
            <span class="time">{timeOfDay(entry.startedAtMs)}</span>
            <span class="repo" title={entry.cwd ?? ''}>
              {entry.cwd ? folderName(entry.cwd) : '–'}
            </span>
            <code class="cmd">{commandLine(entry.args, entry.program)}</code>
            <span class="outcome">
              {outcomeLabel[entry.outcome]}{entry.exitCode !== null && entry.outcome === 'failed'
                ? ` (${entry.exitCode})`
                : ''}
            </span>
            <span class="duration">{entry.durationMs} ms</span>
          </button>
          <button class="copy" onclick={() => copy(entry)}>
            {copied === entry.id ? 'Copied' : 'Copy'}
          </button>
        </div>
        {#if open}
          <div class="details">
            {#if entry.cwd}<p>Folder: <code>{entry.cwd}</code></p>{/if}
            {#if entry.mutation}<p>Part of a change to the repository.</p>{/if}
            {#if entry.stderr}
              <pre>{entry.stderr}</pre>
            {:else}
              <p class="muted">No error output.</p>
            {/if}
          </div>
        {/if}
      </li>
    {:else}
      <li class="muted empty">No commands yet.</li>
    {/each}
  </ol>
</section>

<style>
  .command-log {
    display: flex;
    flex-direction: column;
    min-height: 0;
    height: 100%;
    border-top: 1px solid var(--color-border);
    background: var(--color-bg);
    font-size: var(--font-size-sm);
  }

  header {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-1) var(--space-3);
    background: var(--color-surface);
    border-bottom: 1px solid var(--color-border);
  }

  h2 {
    margin: 0;
    font-size: var(--font-size-md);
  }

  .count {
    flex: 1;
    color: var(--color-text-muted);
  }

  button {
    font: inherit;
    color: inherit;
    background: none;
    border: 1px solid transparent;
    border-radius: 4px;
    cursor: pointer;
  }

  header button:hover,
  .copy:hover {
    border-color: var(--color-border);
  }

  .entries {
    flex: 1;
    min-height: 0;
    overflow: auto;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    border-bottom: 1px solid var(--color-border);
  }

  .row {
    display: flex;
    align-items: center;
  }

  .summary {
    flex: 1;
    min-width: 0;
    display: grid;
    grid-template-columns: 64px 120px 1fr auto 64px;
    gap: var(--space-2);
    padding: 2px var(--space-3);
    text-align: left;
  }

  .summary > * {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .time,
  .duration,
  .repo {
    color: var(--color-text-muted);
  }

  .duration {
    text-align: right;
  }

  .failed .outcome,
  .failed .cmd {
    color: var(--color-danger);
  }

  .copy {
    margin-right: var(--space-2);
    padding: 0 var(--space-1);
  }

  .details {
    padding: var(--space-1) var(--space-3) var(--space-2);
    user-select: text;
  }

  .details p {
    margin: 0 0 var(--space-1);
  }

  pre {
    margin: 0;
    padding: var(--space-2);
    max-height: 240px;
    overflow: auto;
    font-family: var(--font-mono);
    white-space: pre-wrap;
    background: var(--color-surface);
    border-radius: 4px;
  }

  .muted {
    color: var(--color-text-muted);
  }

  .empty {
    padding: var(--space-2) var(--space-3);
    border: 0;
  }
</style>
