<script lang="ts">
  import { onMount } from 'svelte'
  import { listen } from '@tauri-apps/api/event'
  import RepositoryManager from './lib/components/RepositoryManager.svelte'
  import RepositoryView from './lib/components/RepositoryView.svelte'
  import CommandLogPane from './lib/components/CommandLogPane.svelte'
  import ConfirmDialog from './lib/components/ConfirmDialog.svelte'
  import CredentialDialog from './lib/components/CredentialDialog.svelte'
  import GitProblem from './lib/components/GitProblem.svelte'
  import PromptDialog from './lib/components/PromptDialog.svelte'
  import StatusBar from './lib/components/StatusBar.svelte'
  import TabBar from './lib/components/TabBar.svelte'
  import { commandLog } from './lib/stores/commandLog.svelte'
  import { startProgress } from './lib/progress'
  import { credentials } from './lib/stores/credentials.svelte'
  import { gitInfo, loadGitInfo } from './lib/stores/git.svelte'
  import { repos } from './lib/stores/repos.svelte'
  import { panelId } from './lib/tabs'

  const isMac = navigator.userAgent.includes('Mac')

  /** Git is missing or too old: the app cannot work, so only the problem dialog is usable. */
  const gitBlocked = $derived(gitInfo.error !== null || gitInfo.info?.supported === false)

  onMount(() => {
    // Listen first, so the commands of the first load are in the log.
    const stop = commandLog.start()
    const stopPrompts = credentials.start()
    const stopProgress = startProgress()
    // On macOS the app menu owns Cmd+W and sends `menu:close-tab`.
    const stopCloseTab = listen('menu:close-tab', () => repos.closeActive())
    loadGitInfo()
    repos.init()
    return () => {
      void stop.then((unlisten) => unlisten())
      void stopCloseTab.then((unlisten) => unlisten())
      stopPrompts()
      stopProgress()
    }
  })

  /**
   * Cmd/Ctrl+O opens a repository, Cmd/Ctrl+T shows the repository manager,
   * Cmd/Ctrl+Shift+L shows or hides the command log. Ctrl+W closes the active
   * tab on Windows and Linux; on macOS the app menu handles Cmd+W.
   */
  function onKeydown(event: KeyboardEvent) {
    const mod = isMac ? event.metaKey : event.ctrlKey
    if (!mod || event.altKey) return
    const key = event.key.toLowerCase()
    if (event.shiftKey) {
      if (key === 'l') {
        event.preventDefault()
        commandLog.open = !commandLog.open
      }
      return
    }
    if (key === 'o') {
      event.preventDefault()
      repos.addWithDialog()
    } else if (key === 't') {
      event.preventDefault()
      repos.showManager()
    } else if (key === 'w' && !isMac) {
      event.preventDefault()
      repos.closeActive()
    }
  }
</script>

<svelte:window onkeydown={onKeydown} onfocus={() => repos.refresh()} />

<div class="shell" inert={gitBlocked}>
  <TabBar />
  <main class="content">
    <div id={panelId(null)} class="panel" role="tabpanel" hidden={repos.tabs.active !== null}>
      <RepositoryManager />
    </div>
    <!-- Open tabs stay mounted, so scroll position and loaded history survive tab switches. -->
    {#each repos.tabs.open as path (path)}
      {@const entry = repos.entry(path)}
      {#if entry}
        <div id={panelId(path)} class="panel" role="tabpanel" hidden={repos.tabs.active !== path}>
          <RepositoryView {entry} visible={repos.tabs.active === path} />
        </div>
      {/if}
    {/each}
  </main>
  {#if commandLog.open}
    <div class="log"><CommandLogPane /></div>
  {/if}
  <StatusBar />
</div>

<ConfirmDialog />
<PromptDialog />
<CredentialDialog />

{#if gitBlocked}
  <GitProblem />
{/if}

<style>
  .shell {
    height: 100vh;
    display: grid;
    grid-template-rows: auto 1fr auto 24px;
    grid-template-areas:
      'tabs'
      'content'
      'log'
      'status';
  }

  .log {
    grid-area: log;
    height: 220px;
    min-height: 0;
  }

  .content {
    grid-area: content;
    min-height: 0;
  }

  .panel {
    height: 100%;
    overflow: auto;
  }

  .panel[hidden] {
    display: none;
  }
</style>
