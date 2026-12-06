<script lang="ts">
  import { api, newId, type Finding, type Opened, type RectF, type RenderedPage } from '../lib/api'
  import { KINDS, kindName, t } from '../lib/i18n.svelte'
  import { confirmAsk, showError, toast } from '../lib/ui.svelte'
  import Icon from '../lib/Icon.svelte'

  let { opened, onClose }: { opened: Opened; onClose: () => void } = $props()

  // The review starts from what was found; later edits live here only.
  // svelte-ignore state_referenced_locally
  let findings = $state<Finding[]>($state.snapshot(opened.findings) as Finding[])
  // svelte-ignore state_referenced_locally
  let name = $state(opened.name)
  let page = $state(0)
  let pages = $state<Record<number, RenderedPage>>({})
  let drawMode = $state(false)
  let draft = $state<RectF | null>(null)
  let pendingArea = $state<RectF | null>(null)
  let areaKind = $state<string>('OTHER')
  let wordText = $state('')
  let wordKind = $state<string>('PERSON')
  let customKind = $state('')
  let alsoToList = $state(true)
  let saving = $state(false)
  let leftovers = $state<string[]>([])
  let overlay = $state<HTMLDivElement | null>(null)

  const current = $derived(pages[page])
  const onPage = $derived(findings.filter((f) => f.page === page))

  /** One line per label and text, so "PERSON_1 Mario Rossi ×3" toggles all three. */
  const groups = $derived.by(() => {
    const map = new Map<string, { label: string; text: string; items: Finding[] }>()
    for (const f of findings) {
      const key = `${f.label}|${f.text.toLowerCase()}`
      if (!map.has(key)) map.set(key, { label: f.label, text: f.text, items: [] })
      map.get(key)!.items.push(f)
    }
    return [...map.values()]
  })

  async function loadPage(n: number) {
    if (pages[n]) return
    try {
      pages[n] = await api.renderPage(opened.session, n, 2)
    } catch (e) {
      showError(e)
    }
  }

  $effect(() => {
    loadPage(page)
  })

  function pct(v: number, total: number) {
    return `${(v / total) * 100}%`
  }

  function toggle(ids: string[], on?: boolean) {
    const value = on ?? !findings.find((f) => f.id === ids[0])?.enabled
    for (const f of findings) if (ids.includes(f.id)) f.enabled = value
  }

  function kindValue(kind: string, custom: string): string {
    return kind === 'CUSTOM' ? custom.trim().toUpperCase() || 'OTHER' : kind
  }

  async function addWord(e: Event) {
    e.preventDefault()
    const text = wordText.trim()
    if (!text) return
    const kind = kindValue(wordKind, customKind)
    try {
      const added = await api.addText(opened.session, text, kind, findings)
      if (!added.length) {
        toast(t('notFound', { text }))
        return
      }
      findings.push(...added)
      if (alsoToList) {
        const settings = await api.getSettings()
        if (!settings.rules.some((r) => r.text.toLowerCase() === text.toLowerCase())) {
          settings.rules.push({ id: newId(), text, label: kind, enabled: true })
          await api.saveSettings(settings)
        }
      }
      wordText = ''
      page = added[0].page
    } catch (err) {
      showError(err)
    }
  }

  // Drawing a box: positions are converted from screen pixels to PDF points.
  let start: { x: number; y: number } | null = null

  function toPoints(ev: PointerEvent) {
    const box = overlay!.getBoundingClientRect()
    const x = ((ev.clientX - box.left) / box.width) * current.width
    const y = ((ev.clientY - box.top) / box.height) * current.height
    return { x: Math.max(0, Math.min(current.width, x)), y: Math.max(0, Math.min(current.height, y)) }
  }

  function down(ev: PointerEvent) {
    if (!drawMode || !current) return
    ev.preventDefault()
    overlay!.setPointerCapture(ev.pointerId)
    start = toPoints(ev)
    draft = { x0: start.x, y0: start.y, x1: start.x, y1: start.y }
  }

  function move(ev: PointerEvent) {
    if (!start || !draft) return
    const p = toPoints(ev)
    draft = {
      x0: Math.min(start.x, p.x),
      y0: Math.min(start.y, p.y),
      x1: Math.max(start.x, p.x),
      y1: Math.max(start.y, p.y),
    }
  }

  function up() {
    if (!start || !draft) return
    start = null
    if (draft.x1 - draft.x0 > 3 && draft.y1 - draft.y0 > 3) pendingArea = draft
    draft = null
  }

  async function confirmArea() {
    if (!pendingArea) return
    try {
      const f = await api.addArea(page, pendingArea, kindValue(areaKind, customKind), findings)
      findings.push(f)
    } catch (e) {
      showError(e)
    }
    pendingArea = null
    drawMode = false
  }

  async function finish() {
    saving = true
    try {
      const result = await api.finalize(opened.session, $state.snapshot(findings), name)
      if (result.entry) {
        toast(t('saved'))
        onClose()
      } else {
        leftovers = result.leftovers
      }
    } catch (e) {
      showError(e)
    } finally {
      saving = false
    }
  }

  async function back() {
    if (!(await confirmAsk(t('discard')))) return
    await api.closeSession(opened.session).catch(() => {})
    onClose()
  }
</script>

<main class="review">
  <header class="top">
    <button class="icon-btn" aria-label={t('cancel')} onclick={back}><Icon name="back" /></button>
    <div class="top-text">
      <div class="eyebrow">{t('reviewTitle')}</div>
      <input class="name" aria-label={t('docName')} bind:value={name} />
    </div>
  </header>

  <div class="layout">
    <section class="viewer">
      <div class="pager">
        <button class="icon-btn" aria-label="‹" disabled={page === 0} onclick={() => page--}>
          <Icon name="chevron-left" />
        </button>
        <span class="muted">{t('pageOf', { p: page + 1, n: opened.pages })}</span>
        <button class="icon-btn" aria-label="›" disabled={page >= opened.pages - 1} onclick={() => page++}>
          <Icon name="chevron-right" />
        </button>
        <button class="btn ghost draw" class:on={drawMode} aria-pressed={drawMode} onclick={() => (drawMode = !drawMode)}>
          <Icon name="box" size={18} /> {t('drawBox')}
        </button>
      </div>
      {#if drawMode}<p class="hint">{t('drawing')}</p>{/if}

      <div class="page">
        {#if current}
          <img src={`data:image/png;base64,${current.png}`} alt={t('pageOf', { p: page + 1, n: opened.pages })} />
          <div
            class="overlay"
            class:drawing={drawMode}
            bind:this={overlay}
            role="presentation"
            onpointerdown={down}
            onpointermove={move}
            onpointerup={up}
          >
            {#each onPage as f (f.id)}
              {#each f.rects as r, i}
                <button
                  class="mark"
                  class:off={!f.enabled}
                  style:left={pct(r.x0, current.width)}
                  style:top={pct(r.y0, current.height)}
                  style:width={pct(r.x1 - r.x0, current.width)}
                  style:height={pct(r.y1 - r.y0, current.height)}
                  aria-pressed={f.enabled}
                  aria-label={`${f.label} ${f.text}`}
                  onclick={() => !drawMode && toggle([f.id])}
                >{#if i === 0 && f.enabled}<span>{f.label}</span>{/if}</button>
              {/each}
            {/each}
            {#if draft}
              <div
                class="draft"
                style:left={pct(draft.x0, current.width)}
                style:top={pct(draft.y0, current.height)}
                style:width={pct(draft.x1 - draft.x0, current.width)}
                style:height={pct(draft.y1 - draft.y0, current.height)}
              ></div>
            {/if}
          </div>
        {:else}
          <div class="placeholder"></div>
        {/if}
      </div>
    </section>

    <section class="panel">
      {#if opened.ocr}<p class="card note">{t('ocrNote')}</p>{/if}

      <h2 class="section-title">{t('found')} · {findings.filter((f) => f.enabled).length}</h2>
      <p class="muted">{findings.length ? t('tapToToggle') : t('foundNone')}</p>
      <div>
        {#each groups as g}
          {@const on = g.items.every((f) => f.enabled)}
          <div class="row">
            <button class="group" onclick={() => (page = g.items[0].page)}>
              <span class="chip">{g.label}</span>
              <span class="row-title">{g.text || '▭'}</span>
              {#if g.items.length > 1}<span class="muted">{t('times', { n: g.items.length })}</span>{/if}
            </button>
            <button
              class="switch"
              role="switch"
              aria-checked={on}
              aria-label={`${g.label} ${g.text}`}
              onclick={() => toggle(g.items.map((f) => f.id), !on)}
            ></button>
          </div>
        {/each}
      </div>

      <form class="card add" onsubmit={addWord}>
        <h3 class="add-title">{t('addWord')}</h3>
        <input class="input" placeholder={t('addWordPlaceholder')} aria-label={t('addWordPlaceholder')} bind:value={wordText} />
        <div class="add-row">
          <select class="input" aria-label={t('label')} bind:value={wordKind}>
            {#each KINDS as k}<option value={k}>{kindName(k)}</option>{/each}
            <option value="CUSTOM">{t('customLabel')}</option>
          </select>
          {#if wordKind === 'CUSTOM'}
            <input class="input" aria-label={t('customLabel')} placeholder="PROJECT" bind:value={customKind} />
          {/if}
        </div>
        <label class="check"><input type="checkbox" bind:checked={alsoToList} /> {t('alsoToList')}</label>
        <button class="btn" type="submit" disabled={!wordText.trim()}>{t('add')}</button>
      </form>
    </section>
  </div>

  <footer class="savebar">
    <button class="btn save" onclick={finish} disabled={saving}>
      {saving ? t('savingDoc') : t('saveRedacted')}
    </button>
  </footer>
</main>

{#if pendingArea}
  <div class="sheet-backdrop" role="presentation">
    <div class="sheet" role="dialog" aria-modal="true" aria-label={t('label')}>
      <label class="muted" for="area-kind">{t('label')}</label>
      <select id="area-kind" class="input" bind:value={areaKind}>
        {#each KINDS as k}<option value={k}>{kindName(k)}</option>{/each}
        <option value="CUSTOM">{t('customLabel')}</option>
      </select>
      {#if areaKind === 'CUSTOM'}
        <input class="input" aria-label={t('customLabel')} placeholder="SIGNATURE" bind:value={customKind} />
      {/if}
      <div class="actions">
        <button class="btn ghost" onclick={() => (pendingArea = null)}>{t('cancel')}</button>
        <button class="btn" onclick={confirmArea}>{t('add')}</button>
      </div>
    </div>
  </div>
{/if}

{#if leftovers.length}
  <div class="sheet-backdrop" role="presentation">
    <div class="sheet" role="alertdialog" aria-modal="true" aria-label={t('leftoversTitle')}>
      <h2 class="warn">{t('leftoversTitle')}</h2>
      <p>{t('leftoversBody', { list: leftovers.join(', ') })}</p>
      <button class="btn" onclick={() => (leftovers = [])}>{t('close')}</button>
    </div>
  </div>
{/if}

<style>
  .review {
    max-width: 1200px;
    margin: 0 auto;
    padding: calc(env(safe-area-inset-top) + 16px) 20px calc(env(safe-area-inset-bottom) + 96px);
  }
  .top {
    display: flex;
    align-items: center;
    gap: 14px;
    margin-bottom: 16px;
  }
  .top-text {
    flex: 1;
    min-width: 0;
  }
  .name {
    width: 100%;
    border: 0;
    border-bottom: 1px solid var(--line);
    background: transparent;
    font-size: 22px;
    font-weight: 600;
    padding: 4px 0;
    outline: 0;
  }
  .layout {
    display: flex;
    flex-wrap: wrap;
    gap: 24px;
    align-items: flex-start;
  }
  .viewer {
    flex: 999 1 420px;
    min-width: 0;
  }
  .panel {
    flex: 1 1 320px;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .pager {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
    margin-bottom: 10px;
  }
  .draw {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }
  .draw.on {
    border-color: var(--accent);
    color: var(--accent-soft);
  }
  .hint {
    color: var(--accent-soft);
    font-size: 13px;
    margin: 0 0 8px;
  }
  .page {
    position: relative;
    border-radius: 8px;
    overflow: hidden;
    background: #fff;
  }
  .page img {
    display: block;
    width: 100%;
    height: auto;
    user-select: none;
    -webkit-user-drag: none;
  }
  .placeholder {
    aspect-ratio: 1 / 1.414;
    background: var(--surface-2);
  }
  .overlay {
    position: absolute;
    inset: 0;
  }
  .overlay.drawing {
    cursor: crosshair;
    touch-action: none;
  }
  .mark {
    position: absolute;
    padding: 0 2px;
    border: 0;
    background: rgba(0, 0, 0, 0.88);
    color: #fff;
    font-size: 9px;
    line-height: 1;
    display: flex;
    align-items: center;
    overflow: hidden;
    white-space: nowrap;
    border-radius: 2px;
  }
  .mark.off {
    background: rgba(45, 212, 191, 0.12);
    outline: 1.5px dashed var(--accent);
  }
  .draft {
    position: absolute;
    background: rgba(0, 0, 0, 0.5);
    outline: 2px solid var(--accent);
  }
  .note {
    margin: 0;
    font-size: 13px;
    color: var(--accent-soft);
  }
  .panel > .muted {
    margin: 0;
  }
  .group {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 10px;
    border: 0;
    background: transparent;
    padding: 0;
    text-align: left;
  }
  .group .row-title {
    flex: 1;
    min-width: 0;
  }
  .add {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin-top: 8px;
  }
  .add-title {
    font-size: 15px;
  }
  .add-row {
    display: flex;
    gap: 10px;
  }
  .add-row > * {
    flex: 1;
  }
  .check {
    display: flex;
    gap: 8px;
    align-items: center;
    font-size: 14px;
    color: var(--muted);
    min-height: 44px;
  }
  .check input {
    width: 20px;
    height: 20px;
    accent-color: var(--accent);
  }
  .savebar {
    position: fixed;
    left: 0;
    right: 0;
    bottom: 0;
    padding: 12px 20px calc(env(safe-area-inset-bottom) + 12px);
    background: var(--bg);
    border-top: 1px solid #1c2130;
    display: flex;
    justify-content: center;
    z-index: 20;
  }
  .save {
    width: 100%;
    max-width: 560px;
    height: 50px;
    font-size: 15px;
  }
  .actions {
    display: flex;
    gap: 10px;
    justify-content: flex-end;
  }
  .warn {
    color: var(--danger);
    font-size: 18px;
  }
  .sheet p {
    margin: 0;
    overflow-wrap: anywhere;
  }
</style>
