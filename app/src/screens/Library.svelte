<script lang="ts">
  import { onMount } from 'svelte'
  import { open as openDialog } from '@tauri-apps/plugin-dialog'
  import { api, toBase64, type Assistant, type Entry, type Opened } from '../lib/api'
  import { i18n, t } from '../lib/i18n.svelte'
  import { canShare, confirmAsk, pickFile, safeFileName, shareOrSave, showError, ui } from '../lib/ui.svelte'
  import Icon from '../lib/Icon.svelte'
  import Viewer from './Viewer.svelte'

  let {
    pinSet,
    assistants,
    onOpened,
    onLock,
  }: { pinSet: boolean; assistants: Assistant[]; onOpened: (o: Opened) => void; onLock: () => void } = $props()

  type Filter = 'all' | 'pdf' | 'word' | 'scan' | 'image'
  const filters: { id: Filter; key: 'all' | 'pdf' | 'word' | 'scans' | 'images' }[] = [
    { id: 'all', key: 'all' },
    { id: 'pdf', key: 'pdf' },
    { id: 'word', key: 'word' },
    { id: 'scan', key: 'scans' },
    { id: 'image', key: 'images' },
  ]

  let entries = $state<Entry[]>([])
  let query = $state('')
  let filter = $state<Filter>('all')
  let loading = $state<'' | 'open'>('')
  let selected = $state<Entry | null>(null)
  let viewing = $state<Entry | null>(null)
  let renaming = $state(false)
  let scanPages = $state<File[]>([])
  // Per photo: turn in degrees (clockwise) and a small picture to show it.
  let scanRotations = $state<number[]>([])
  let scanThumbs = $state<string[]>([])
  let scanning = $state(false)
  let newName = $state('')

  const visible = $derived(
    entries.filter(
      (e) =>
        (filter === 'all' || e.source === filter) &&
        e.name.toLowerCase().includes(query.trim().toLowerCase()),
    ),
  )

  async function load() {
    try {
      entries = await api.libraryList()
    } catch (e) {
      showError(e)
    }
  }

  onMount(load)

  const EXTENSIONS = ['pdf', 'docx', 'png', 'jpg', 'jpeg', 'tif', 'tiff', 'webp', 'bmp', 'gif']

  async function choose() {
    // Desktop: native dialog, the file is read by the app. Android: the
    // system picker hands the bytes to the page.
    let opening: () => Promise<Opened>
    if (ui.platform === 'android') {
      const file = await pickFile('.pdf,.docx,image/*')
      if (!file) return
      opening = () => api.openDocument(file)
    } else {
      const path = await openDialog({ multiple: false, directory: false, filters: [{ name: 'Documents', extensions: EXTENSIONS }] })
      if (typeof path !== 'string') return
      opening = () => api.openDocumentPath(path)
    }
    loading = 'open'
    try {
      const opened = await opening()
      onOpened(opened)
    } catch (e) {
      showError(e)
    } finally {
      loading = ''
    }
  }

  // Camera scan (Android): one photo per page, then all pages go to OCR together.
  async function shootPage() {
    const file = await pickFile('image/*', true)
    if (file) {
      scanPages = [...scanPages, file]
      scanRotations = [...scanRotations, 0]
      scanThumbs = [...scanThumbs, `data:${file.type || 'image/jpeg'};base64,${await toBase64(file)}`]
    }
    scanning = scanPages.length > 0
  }

  function rotatePage(i: number, by: number) {
    scanRotations = scanRotations.map((r, k) => (k === i ? (r + by + 360) % 360 : r))
  }

  function resetScan() {
    scanning = false
    scanPages = []
    scanRotations = []
    scanThumbs = []
  }

  async function startScan() {
    resetScan()
    await shootPage()
  }

  async function finishScan() {
    const pages = scanPages
    const rotations = scanRotations
    resetScan()
    loading = 'open'
    try {
      const opened = await api.openScan(pages, rotations)
      opened.name = `${t('scan')} ${new Intl.DateTimeFormat(i18n.lang, { dateStyle: 'short', timeStyle: 'short' }).format(new Date())}`
      onOpened(opened)
    } catch (e) {
      showError(e)
    } finally {
      loading = ''
    }
  }

  function meta(e: Entry): string {
    const kind = { pdf: t('pdf'), word: t('word'), scan: t('scans'), image: t('images') }[e.source]
    const pages = e.pages === 1 ? t('page') : t('pages', { n: e.pages })
    const date = new Intl.DateTimeFormat(i18n.lang, { dateStyle: 'medium' }).format(new Date(e.created * 1000))
    return `${kind} · ${pages} · ${t('redactions', { n: e.redactions })} · ${date}`
  }

  async function share(e: Entry, forceSave = false) {
    selected = null
    try {
      await shareOrSave((dest) => api.exportDocument(e.id, dest), safeFileName(e.name, 'pdf'), 'application/pdf', forceSave)
    } catch (err) {
      showError(err)
    }
  }

  function startRename(e: Entry) {
    newName = e.name
    renaming = true
  }

  async function confirmRename() {
    if (!selected || !newName.trim()) return
    try {
      await api.libraryRename(selected.id, newName.trim())
      await load()
      if (viewing) viewing = entries.find((x) => x.id === viewing!.id) ?? null
    } catch (e) {
      showError(e)
    }
    renaming = false
    selected = null
  }

  async function remove(e: Entry) {
    if (!(await confirmAsk(t('confirmDelete', { name: e.name })))) return
    selected = null
    try {
      await api.libraryDelete(e.id)
      if (viewing?.id === e.id) viewing = null
      await load()
    } catch (err) {
      showError(err)
    }
  }

  function closeSheet() {
    selected = null
    renaming = false
  }
</script>

{#if viewing}
  {@const v = viewing}
  <Viewer entry={v} {assistants} onBack={() => (viewing = null)} onShare={() => share(v)} onMore={() => (selected = v)} />
{:else}
<main class="screen">
  <header class="head">
    <div>
      <div class="eyebrow">Scrubline</div>
      <h1 class="title">{t('library')}</h1>
      <div class="muted count">
        {entries.length === 1 ? t('docCountOne') : t('docCount', { n: entries.length })}
      </div>
    </div>
    {#if pinSet}
      <button class="icon-btn" aria-label={t('lockApp')} onclick={onLock}><Icon name="lock" /></button>
    {/if}
  </header>

  <section class="card redact">
    <div class="redact-text">
      <h2 class="redact-title">{t('redactTitle')}</h2>
      <p class="muted">{t('redactHint')}</p>
    </div>
    <div class="redact-buttons">
      {#if ui.platform === 'android'}
        <button class="btn ghost scan-btn" onclick={startScan} disabled={loading !== ''}>
          <Icon name="camera" size={18} /> {t('scan')}
        </button>
      {/if}
      <button class="btn" onclick={choose} disabled={loading !== ''}>{t('chooseFile')}</button>
    </div>
  </section>

  <label class="field">
    <Icon name="search" size={18} />
    <input aria-label={t('search')} placeholder={t('search')} bind:value={query} />
  </label>

  <div class="filters" role="tablist">
    {#each filters as f}
      <button
        role="tab"
        aria-selected={filter === f.id}
        class="filter"
        class:active={filter === f.id}
        onclick={() => (filter = f.id)}>{t(f.key)}</button
      >
    {/each}
  </div>

  <section>
    {#each visible as e (e.id)}
      <div class="row">
        <button class="doc" onclick={() => (viewing = e)} aria-label={e.name}>
          <span class="thumb" aria-hidden="true">
            <span></span><span class="r" style="width:55%"></span><span></span><span class="r" style="width:40%"></span>
          </span>
          <span class="row-main">
            <span class="row-title">{e.name}</span>
            <span class="row-meta">{meta(e)}</span>
          </span>
        </button>
        <button
          class="icon-btn accent"
          aria-label={`${canShare() ? t('share') : t('saveCopy')}: ${e.name}`}
          onclick={() => share(e)}
        >
          <Icon name={canShare() ? 'share' : 'download'} size={18} />
        </button>
      </div>
    {:else}
      <p class="muted empty">{entries.length ? t('noResults') : t('emptyLibrary')}</p>
    {/each}
  </section>
</main>
{/if}

{#if loading}
  <div class="sheet-backdrop busy" role="alert" aria-busy="true">
    <div class="sheet">
      <div class="spinner" aria-hidden="true"></div>
      <p>{t('working')}</p>
      <p class="muted">{t('workingOcr')}</p>
    </div>
  </div>
{/if}

{#if scanning}
  <div class="sheet-backdrop" role="presentation">
    <div class="sheet" role="dialog" aria-modal="true" aria-label={t('scanTitle')}>
      <h2 class="sheet-title">{t('scanTitle')}</h2>
      <p class="muted">{scanPages.length === 1 ? t('scanCountOne') : t('scanCount', { n: scanPages.length })}</p>
      <p class="muted">{t('scanHint')}</p>
      <div class="thumbs">
        {#each scanThumbs as src, i}
          <div class="thumb">
            <div class="thumb-box">
              <img {src} alt={t('pageOf', { p: i + 1, n: scanPages.length })} style={`transform: rotate(${scanRotations[i]}deg)`} />
            </div>
            <div class="thumb-actions">
              <button class="icon-btn" aria-label={t('rotateLeft')} onclick={() => rotatePage(i, -90)}><Icon name="rotate-left" size={18} /></button>
              <button class="icon-btn" aria-label={t('rotateRight')} onclick={() => rotatePage(i, 90)}><Icon name="rotate-right" size={18} /></button>
            </div>
          </div>
        {/each}
      </div>
      <button class="btn ghost scan-btn" onclick={shootPage}><Icon name="camera" size={18} /> {t('addPage')}</button>
      <div class="actions">
        <button class="btn ghost" onclick={resetScan}>{t('cancel')}</button>
        <button class="btn" onclick={finishScan}>{t('done')}</button>
      </div>
    </div>
  </div>
{/if}

{#if selected}
  <div class="sheet-backdrop" role="presentation" onclick={(ev) => ev.target === ev.currentTarget && closeSheet()}>
    <div class="sheet" role="dialog" aria-modal="true" aria-label={selected.name}>
      {#if renaming}
        <label class="muted" for="rename">{t('rename')}</label>
        <!-- svelte-ignore a11y_autofocus -->
        <input id="rename" class="input" bind:value={newName} autofocus
          onkeydown={(ev) => ev.key === 'Enter' && confirmRename()} />
        <div class="actions">
          <button class="btn ghost" onclick={closeSheet}>{t('cancel')}</button>
          <button class="btn" onclick={confirmRename} disabled={!newName.trim()}>{t('save')}</button>
        </div>
      {:else}
        <h2 class="sheet-title">{selected.name}</h2>
        <p class="muted">{meta(selected)}</p>
        {#if canShare()}
          <button class="sheet-action" onclick={() => selected && share(selected)}><Icon name="share" />{t('share')}</button>
        {/if}
        {#if ui.platform !== 'android'}
          <button class="sheet-action" onclick={() => selected && share(selected, true)}><Icon name="download" />{t('saveCopy')}</button>
        {/if}
        <button class="sheet-action" onclick={() => selected && startRename(selected)}><Icon name="edit" />{t('rename')}</button>
        <button class="sheet-action danger" onclick={() => selected && remove(selected)}><Icon name="trash" />{t('delete')}</button>
        <button class="btn ghost" onclick={closeSheet}>{t('close')}</button>
      {/if}
    </div>
  </div>
{/if}

<style>
  .head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
  }
  .count {
    margin-top: 4px;
  }
  .redact {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 14px;
  }
  .redact-buttons {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    justify-content: flex-end;
  }
  .thumbs {
    display: flex;
    gap: 12px;
    overflow-x: auto;
    padding-bottom: 4px;
  }
  .thumb {
    flex: none;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
  }
  .thumb-box {
    width: 120px;
    height: 120px;
    border-radius: 8px;
    background: var(--surface-2);
    overflow: hidden;
  }
  .thumb-box img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
  }
  .thumb-actions {
    display: flex;
    gap: 8px;
  }
  .scan-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
  }
  .redact-text {
    flex: 1 1 200px;
    min-width: 0;
  }
  .redact-title {
    font-size: 15px;
  }
  .redact p {
    margin: 4px 0 0;
    font-size: 12px;
  }
  .filters {
    display: flex;
    gap: 20px;
    margin-top: -6px;
    overflow-x: auto;
  }
  .filter {
    height: 44px;
    padding: 0;
    border: 0;
    border-bottom: 2px solid transparent;
    background: transparent;
    color: var(--muted);
    font-size: 14px;
    white-space: nowrap;
  }
  .filter.active {
    border-bottom-color: var(--accent);
    color: var(--text);
    font-weight: 500;
  }
  .doc {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 14px;
    border: 0;
    background: transparent;
    padding: 0;
    text-align: left;
  }
  .doc .row-title,
  .doc .row-meta {
    display: block;
  }
  .thumb {
    width: 44px;
    height: 54px;
    flex-shrink: 0;
    border-radius: 8px;
    border: 1px solid var(--line);
    background: var(--surface-2);
    padding: 9px 7px;
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .thumb span {
    display: block;
    height: 3px;
    background: #3a4154;
  }
  .thumb span.r {
    background: var(--accent);
  }
  .empty {
    padding: 24px 0;
    text-align: center;
  }
  .sheet-title {
    font-size: 18px;
    overflow-wrap: anywhere;
  }
  .sheet p {
    margin: 0;
  }
  .actions {
    display: flex;
    gap: 10px;
    justify-content: flex-end;
  }
  .busy .sheet {
    align-items: center;
    text-align: center;
  }
  .spinner {
    width: 32px;
    height: 32px;
    border-radius: 50%;
    border: 3px solid var(--line);
    border-top-color: var(--accent);
    animation: spin 0.9s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
