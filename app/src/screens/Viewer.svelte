<script lang="ts">
  import { onMount } from 'svelte'
  import { api, type Entry, type RenderedPage } from '../lib/api'
  import { t } from '../lib/i18n.svelte'
  import { canShare, showError } from '../lib/ui.svelte'
  import Icon from '../lib/Icon.svelte'

  let {
    entry,
    onBack,
    onShare,
    onMore,
  }: { entry: Entry; onBack: () => void; onShare: () => void; onMore: () => void } = $props()

  let pages = $state<RenderedPage[]>([])

  // Pages load one after the other, so the first one shows quickly.
  onMount(async () => {
    for (let p = 0; p < entry.pages; p++) {
      try {
        pages.push(await api.libraryRender(entry.id, p, 2))
      } catch (e) {
        showError(e)
        break
      }
    }
  })
</script>

<main class="viewer">
  <header class="top">
    <button class="icon-btn" aria-label={t('close')} onclick={onBack}><Icon name="back" /></button>
    <h1 class="name">{entry.name}</h1>
    <button class="icon-btn accent" aria-label={canShare() ? t('share') : t('saveCopy')} onclick={onShare}>
      <Icon name={canShare() ? 'share' : 'download'} size={18} />
    </button>
    <button class="icon-btn" aria-label={t('more')} onclick={onMore}><Icon name="more" /></button>
  </header>

  <div class="pages">
    {#each pages as p, i}
      <img src={`data:image/png;base64,${p.png}`} alt={t('pageOf', { p: i + 1, n: entry.pages })} />
    {/each}
    {#if pages.length < entry.pages}
      <div class="placeholder" aria-busy="true"></div>
    {/if}
  </div>
</main>

<style>
  .viewer {
    max-width: 900px;
    margin: 0 auto;
    padding: calc(env(safe-area-inset-top) + 16px) 16px calc(env(safe-area-inset-bottom) + 110px);
  }
  .top {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 16px;
  }
  .name {
    flex: 1;
    min-width: 0;
    font-size: 20px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pages {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .pages img {
    width: 100%;
    height: auto;
    display: block;
    border-radius: 6px;
    background: #fff;
  }
  .placeholder {
    aspect-ratio: 1 / 1.414;
    border-radius: 6px;
    background: var(--surface-2);
  }
</style>
