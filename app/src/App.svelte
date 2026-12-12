<script lang="ts">
  import { onMount } from 'svelte'
  import { api, type AppInfo, type Opened } from './lib/api'
  import { i18n, t } from './lib/i18n.svelte'
  import { ui, showError } from './lib/ui.svelte'
  import Icon from './lib/Icon.svelte'
  import Lock from './screens/Lock.svelte'
  import Library from './screens/Library.svelte'
  import Review from './screens/Review.svelte'
  import Words from './screens/Words.svelte'
  import SettingsScreen from './screens/Settings.svelte'

  let info = $state<AppInfo | null>(null)
  let review = $state<Opened | null>(null)

  async function refresh() {
    try {
      info = await api.appInfo()
      i18n.lang = info.prefs.language
      ui.platform = info.platform
      document.documentElement.lang = info.prefs.language
    } catch (e) {
      showError(e)
    }
  }

  async function lockNow() {
    review = null
    await api.lock()
    await refresh()
  }

  onMount(refresh)

  const tabs = [
    { id: 'library', icon: 'grid', key: 'library' },
    { id: 'words', icon: 'list', key: 'wordList' },
    { id: 'settings', icon: 'settings', key: 'settings' },
  ] as const
</script>

{#if info && !info.unlocked}
  <Lock prefs={info.prefs} onUnlocked={refresh} />
{:else if info}
  {#if review}
    <Review opened={review} onClose={() => (review = null)} />
  {:else}
    {#if ui.screen === 'library'}
      <Library pinSet={info.prefs.pin_set} assistants={info.prefs.assistants ?? []} onOpened={(o) => (review = o)} onLock={lockNow} />
    {:else if ui.screen === 'words'}
      <Words />
    {:else}
      <SettingsScreen prefs={info.prefs} onChanged={refresh} />
    {/if}

    <nav class="tabbar">
      {#each tabs as tab}
        <button
          class="tab"
          class:active={ui.screen === tab.id}
          aria-current={ui.screen === tab.id ? 'page' : undefined}
          onclick={() => (ui.screen = tab.id)}
        >
          <Icon name={tab.icon} size={22} />
          <span>{t(tab.key)}</span>
        </button>
      {/each}
    </nav>
  {/if}
{/if}

{#if ui.toast}
  <div class="toast" role="status">{ui.toast}</div>
{/if}

<style>
  .tabbar {
    position: fixed;
    left: 0;
    right: 0;
    bottom: 0;
    height: calc(76px + env(safe-area-inset-bottom));
    padding-bottom: calc(8px + env(safe-area-inset-bottom));
    border-top: 1px solid #1c2130;
    background: var(--bg);
    display: flex;
    align-items: center;
    justify-content: space-around;
    z-index: 20;
  }

  .tab {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    min-width: 72px;
    min-height: 48px;
    justify-content: center;
    border: 0;
    background: transparent;
    color: var(--muted);
    font-size: 11px;
  }

  .tab.active {
    color: var(--accent-soft);
  }
</style>
