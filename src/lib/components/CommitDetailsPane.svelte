<script lang="ts">
  import {
    changeLetter,
    formatTime,
    hasSeparateCommitter,
    shortHash,
    splitMessage,
  } from '../history'
  import type { History } from '../stores/history.svelte'
  import RefBadges from './RefBadges.svelte'

  let { history }: { history: History } = $props()

  const commit = $derived(history.selectedCommit)
  const details = $derived(
    history.details && history.details.hash === commit?.hash ? history.details : null,
  )
  const message = $derived(details ? splitMessage(details.message) : null)
</script>

<section class="details" aria-label="Commit details">
  {#if !commit}
    <p class="muted">Select a commit to see its details.</p>
  {:else}
    <header>
      <h2>{message?.subject ?? commit.subject}</h2>
      {#if commit.refs.length > 0}
        <div class="refs"><RefBadges refs={commit.refs} /></div>
      {/if}
    </header>

    <dl>
      <dt>Commit</dt>
      <dd><code class="selectable">{commit.hash}</code></dd>
      <dt>Author</dt>
      <dd>{commit.authorName} &lt;{commit.authorEmail}&gt; · {formatTime(commit.authorTime)}</dd>
      {#if hasSeparateCommitter(commit)}
        <dt>Committer</dt>
        <dd>
          {commit.committerName} &lt;{commit.committerEmail}&gt; · {formatTime(commit.commitTime)}
        </dd>
      {/if}
      {#if commit.parents.length > 0}
        <dt>{commit.parents.length > 1 ? 'Parents' : 'Parent'}</dt>
        <dd class="parents">
          {#each commit.parents as parent (parent)}
            <button
              class="link"
              title="Select parent commit {parent}"
              onclick={() => history.selectHash(parent)}
            >
              <code>{shortHash(parent)}</code>
            </button>
          {/each}
        </dd>
      {/if}
    </dl>

    {#if history.detailsError}
      <p class="error" role="alert">{history.detailsError}</p>
    {:else if !details}
      <p class="muted">Loading…</p>
    {:else}
      {#if message?.body}
        <pre class="body selectable">{message.body}</pre>
      {/if}

      <h3>
        {details.files.length}{details.filesTruncated ? '+' : ''}
        {details.files.length === 1 ? 'file' : 'files'} changed{commit.parents.length > 1
          ? ' (compared to the first parent)'
          : ''}
      </h3>
      <ul class="files">
        {#each details.files as file (file.path + (file.oldPath ?? ''))}
          <li>
            <button
              class="file"
              aria-current={history.selectedPath === file.path ? 'true' : undefined}
              onclick={() => history.selectFile(file)}
            >
              <span class="kind {file.kind}" title={file.kind}>{changeLetter(file.kind)}</span>
              <span class="path">
                {#if file.oldPath}<span class="muted">{file.oldPath} → </span>{/if}{file.path}
              </span>
            </button>
          </li>
        {/each}
      </ul>
      {#if details.filesTruncated}
        <p class="muted">Only the first {details.files.length} files are shown.</p>
      {/if}
    {/if}
  {/if}
</section>

<style>
  .details {
    height: 100%;
    overflow: auto;
    padding: var(--space-3) var(--space-4);
  }

  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }

  h2 {
    margin: 0;
    font-size: 15px;
  }

  .refs {
    display: flex;
    gap: var(--space-1);
  }

  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 2px var(--space-3);
    margin: var(--space-3) 0;
    font-size: var(--font-size-sm);
  }

  dt {
    color: var(--color-text-muted);
  }

  dd {
    margin: 0;
  }

  .parents {
    display: flex;
    gap: var(--space-2);
  }

  .link {
    padding: 0;
    font: inherit;
    color: var(--color-focus);
    background: none;
    border: 0;
    cursor: pointer;
  }

  .link:hover {
    text-decoration: underline;
  }

  .body {
    margin: 0 0 var(--space-3);
    font-family: inherit;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  h3 {
    margin: var(--space-3) 0 var(--space-1);
    font-size: var(--font-size-sm);
    font-weight: 600;
    color: var(--color-text-muted);
  }

  .files {
    margin: 0;
    padding: 0;
    list-style: none;
    font-family: var(--font-mono);
    font-size: var(--font-size-sm);
  }

  .file {
    display: flex;
    gap: var(--space-2);
    width: 100%;
    padding: 1px var(--space-1);
    font: inherit;
    color: inherit;
    text-align: left;
    background: none;
    border: 0;
    border-radius: 4px;
    cursor: pointer;
  }

  .file:hover {
    background: var(--color-surface);
  }

  .file[aria-current='true'] {
    background: var(--color-selection);
  }

  .kind {
    width: 1ch;
    font-weight: 700;
  }

  .added {
    color: var(--color-accent);
  }

  .deleted {
    color: var(--color-danger);
  }

  .modified,
  .typeChanged {
    color: var(--color-ref-tag);
  }

  .renamed,
  .copied {
    color: var(--color-ref-remote);
  }

  .path {
    overflow-wrap: anywhere;
  }

  .selectable {
    user-select: text;
  }

  .muted {
    color: var(--color-text-muted);
  }

  .error {
    color: var(--color-danger);
  }
</style>
