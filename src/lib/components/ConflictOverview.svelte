<script lang="ts">
  import type { Side } from '../api/files'
  import { formatTime, shortHash } from '../history'
  import type { Resolution } from '../stores/resolution.svelte'
  import Icon from './Icon.svelte'

  let {
    resolution,
    onopen,
    onsetup,
  }: {
    resolution: Resolution
    /** Opens the merge editor of Canopy. */
    onopen: () => void
    /** Opens the Git setup, where the merge tool is chosen. */
    onsetup?: () => void
  } = $props()

  const file = $derived(resolution.file)
  const sides = $derived(resolution.sides)
  const waiting = $derived(resolution.externalOpId !== null)
  const locked = $derived(resolution.busy || resolution.taking !== null)

  /** The name of a side: the branch names, or the names from the markers in the file. */
  function nameOf(side: Side): string {
    const label = sides?.[side].label.join(', ')
    return label || resolution.labels[side]
  }
  const names = $derived({ ours: nameOf('ours'), theirs: nameOf('theirs') })

  const changeText = { modified: 'Modified', added: 'Added', deleted: 'Deleted' } as const
  const roles = $derived({
    ours: 'Current branch',
    theirs:
      sides?.operation === 'cherryPick'
        ? 'Cherry-picked commit'
        : sides?.operation === 'revert'
          ? 'Reverted commit'
          : 'Incoming branch',
  })

  const cards: Side[] = ['ours', 'theirs']
</script>

<section class="overview" aria-label="Conflict in {resolution.path.path}">
  <header>
    <Icon name="git-merge" />
    <strong class="path">{resolution.path.path}</strong>
  </header>

  {#if resolution.error}
    <pre class="error" role="alert">{resolution.error}</pre>
  {/if}

  {#if !file}
    {#if !resolution.error}<p class="hint">Loading…</p>{/if}
  {:else}
    {#if resolution.sideOnly}
      <div class="hint">
        {#if file.binary}
          <p>
            This file is binary, not UTF-8 text, or larger than 5 MB. Canopy cannot merge it line by
            line.
          </p>
        {:else if !file.hasOurs}
          <p>The current branch deleted this file. The incoming side changed it.</p>
        {:else if !file.hasTheirs}
          <p>The incoming side deleted this file. The current branch changed it.</p>
        {:else}
          <p>The file is missing in the working tree.</p>
        {/if}
        <p>Choose which side to keep.</p>
      </div>
    {:else}
      <p class="hint">
        {resolution.total === 0
          ? 'The file has no conflict markers left.'
          : `${resolution.total} ${resolution.total === 1 ? 'conflict' : 'conflicts'} in this file.`}
        Check a side to use the whole file from it, or merge the file by hand.
      </p>
    {/if}

    {#if resolution.sidesError}
      <pre class="error" role="alert">{resolution.sidesError}</pre>
    {/if}

    <div class="cards">
      {#each cards as side (side)}
        {@const info = sides?.[side]}
        {@const id = `side-${side}`}
        <article class="side" aria-labelledby="{id}-name">
          <span class="role">{roles[side]}</span>
          <h3 id="{id}-name" title={names[side]}>{names[side]}</h3>
          {#if info}
            <p class="change change-{info.change}">{changeText[info.change]}</p>
            {#if info.lastCommit}
              <p class="commit" title={info.lastCommit.subject}>
                <span class="subject">{info.lastCommit.subject}</span>
                <span class="meta">
                  {shortHash(info.lastCommit.hash)} · {info.lastCommit.author} · {formatTime(
                    info.lastCommit.time,
                  )}
                </span>
              </p>
            {:else}
              <p class="meta">No commit changed this file on this side.</p>
            {/if}
          {/if}
          <label class="take">
            <input
              type="checkbox"
              checked={resolution.taking === side}
              disabled={locked}
              onchange={(event) => {
                // The card stays checked while the confirmation is open.
                event.currentTarget.checked = resolution.taking === side
                void resolution.chooseSide(side, names)
              }}
            />
            {#if side === 'ours'}
              {file.hasOurs ? 'Use this version' : 'Keep the file deleted'}
            {:else}
              {file.hasTheirs ? 'Use this version' : 'Delete the file'}
            {/if}
          </label>
        </article>
      {/each}
    </div>

    <div class="buttons">
      {#if !resolution.sideOnly}
        <button class="primary" disabled={locked} onclick={onopen}>Merge in Canopy</button>
      {/if}
      <button disabled={locked} onclick={() => resolution.openExternal()}>
        Merge in external tool
      </button>
      {#if waiting}
        <button onclick={() => resolution.cancelExternal()}>Cancel</button>
      {/if}
    </div>

    {#if waiting}
      <p class="hint" role="status">Waiting for the merge tool. Close it to continue.</p>
    {:else if resolution.toolMissing}
      <p class="hint" role="alert">
        No merge tool is set up in Git. Choose one in the Git setup (<code>merge.tool</code>).
        {#if onsetup}
          <button class="link" onclick={onsetup}>Open the Git setup</button>
        {/if}
      </p>
    {/if}
  {/if}
</section>

<style>
  .overview {
    height: 100%;
    min-height: 0;
    overflow: auto;
  }

  header {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border-bottom: 1px solid var(--color-border);
  }

  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    gap: var(--space-3);
    padding: var(--space-3);
  }

  .side {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    min-width: 0;
    padding: var(--space-3);
    background: var(--color-surface);
    border: 1px solid var(--color-border);
    border-radius: 8px;
  }

  .side:has(input:checked) {
    border-color: var(--color-accent);
  }

  .side:focus-within {
    outline: 2px solid var(--color-accent);
    outline-offset: 1px;
  }

  .role {
    font-size: var(--font-size-sm);
    color: var(--color-text-muted);
  }

  h3 {
    margin: 0;
    font-size: inherit;
    overflow-wrap: anywhere;
  }

  .change,
  .commit,
  .meta {
    margin: 0;
  }

  .change {
    font-weight: 600;
  }

  .commit {
    display: flex;
    flex-direction: column;
  }

  .subject {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .meta {
    font-size: var(--font-size-sm);
    color: var(--color-text-muted);
  }

  .take {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    margin-top: var(--space-2);
    cursor: pointer;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    padding: 0 var(--space-3);
  }

  button {
    padding: 2px var(--space-3);
    font: inherit;
    color: inherit;
    background: var(--color-surface);
    border: 1px solid var(--color-border);
    border-radius: 6px;
    cursor: pointer;
  }

  button:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .primary {
    color: var(--color-on-accent);
    background: var(--color-accent);
    border-color: var(--color-accent);
  }

  .link {
    margin-left: var(--space-2);
  }

  .hint {
    margin: 0;
    padding: var(--space-3);
    color: var(--color-text-muted);
  }

  .hint p {
    margin: 0 0 var(--space-2);
  }

  .error {
    margin: var(--space-2) var(--space-3);
    font-family: var(--font-mono);
    font-size: var(--font-size-sm);
    color: var(--color-danger);
    white-space: pre-wrap;
    user-select: text;
  }
</style>
