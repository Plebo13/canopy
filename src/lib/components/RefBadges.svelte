<script lang="ts">
  import type { RefLabel } from '../api/history'

  let { refs }: { refs: RefLabel[] } = $props()

  const titles: Record<RefLabel['kind'], string> = {
    head: 'Detached HEAD',
    branch: 'Branch',
    remote: 'Remote branch',
    tag: 'Tag',
    other: 'Ref',
  }
</script>

{#each refs as ref (ref.kind + ref.name)}
  <span
    class="ref {ref.kind}"
    class:current={ref.current}
    title="{titles[ref.kind]}{ref.current && ref.kind === 'branch' ? ' (checked out)' : ''}"
  >
    {ref.name}
  </span>
{/each}

<style>
  .ref {
    flex-shrink: 0;
    max-width: 180px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    padding: 0 6px;
    font-size: var(--font-size-sm);
    line-height: 18px;
    border: 1px solid var(--ref-color);
    border-radius: 9px;
    color: var(--ref-color);
    --ref-color: var(--color-text-muted);
  }

  .branch {
    --ref-color: var(--color-ref-branch);
  }

  .remote {
    --ref-color: var(--color-ref-remote);
  }

  .tag {
    --ref-color: var(--color-ref-tag);
  }

  .head {
    --ref-color: var(--color-danger);
  }

  .current {
    font-weight: 600;
  }

  .current::before {
    content: '● ';
  }
</style>
