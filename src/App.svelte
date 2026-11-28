<script lang="ts">
  import { onMount } from 'svelte'
  import RepositoryManager from './lib/components/RepositoryManager.svelte'
  import RepositoryView from './lib/components/RepositoryView.svelte'
  import StatusBar from './lib/components/StatusBar.svelte'
  import TabBar from './lib/components/TabBar.svelte'
  import { loadGitInfo } from './lib/stores/git.svelte'
  import { repos } from './lib/stores/repos.svelte'

  const isMac = navigator.userAgent.includes('Mac')
  const activeEntry = $derived(repos.tabs.active ? repos.entry(repos.tabs.active) : undefined)

  onMount(() => {
    loadGitInfo()
    repos.init()
  })

  /** Cmd/Ctrl+O opens a repository, Cmd/Ctrl+T shows the repository manager. */
  function onKeydown(event: KeyboardEvent) {
    const mod = isMac ? event.metaKey : event.ctrlKey
    if (!mod || event.shiftKey || event.altKey) return
    const key = event.key.toLowerCase()
    if (key === 'o') {
      event.preventDefault()
      repos.addWithDialog()
    } else if (key === 't') {
      event.preventDefault()
      repos.showManager()
    }
  }
</script>

<svelte:window onkeydown={onKeydown} onfocus={() => repos.refresh()} />

<div class="shell">
  <TabBar />
  <main class="content">
    <div id="tab-panel" role="tabpanel">
      {#if activeEntry}
        <RepositoryView entry={activeEntry} />
      {:else}
        <RepositoryManager />
      {/if}
    </div>
  </main>
  <StatusBar />
</div>

<style>
  .shell {
    height: 100vh;
    display: grid;
    grid-template-rows: auto 1fr 24px;
    grid-template-areas:
      'tabs'
      'content'
      'status';
  }

  .content {
    grid-area: content;
    overflow: auto;
  }
</style>
