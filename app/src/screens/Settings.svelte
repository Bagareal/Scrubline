<script lang="ts">
  import { onMount } from 'svelte'
  import { getVersion } from '@tauri-apps/api/app'
  import { openUrl } from '@tauri-apps/plugin-opener'
  import { api, newId, type Assistant, type Prefs } from '../lib/api'
  import { i18n, LANGUAGES, t } from '../lib/i18n.svelte'
  import { ASSISTANT_PRESETS, pickFile, shareOrSave, showError, toast, ui } from '../lib/ui.svelte'

  let { prefs, onChanged }: { prefs: Prefs; onChanged: () => void } = $props()

  type Mode = 'pin' | 'export-backup' | 'import-backup' | 'export-words' | 'import-words'
  let mode = $state<Mode | null>(null)
  let first = $state('')
  let second = $state('')
  let error = $state('')
  let busy = $state(false)
  let importFile = $state<File | null>(null)

  const REPO = 'https://github.com/Bagareal/scrubline'
  let version = $state('')
  onMount(() => {
    getVersion().then((v) => (version = v)).catch(() => {})
  })
  const needsRepeat = $derived(mode === 'pin' || mode === 'export-backup' || mode === 'export-words')
  const isPin = $derived(mode === 'pin')

  async function setLanguage(code: string) {
    i18n.lang = code
    try {
      await api.setLanguage(code)
      onChanged()
    } catch (e) {
      showError(e)
    }
  }

  function open(m: Mode, file: File | null = null) {
    mode = m
    first = ''
    second = ''
    error = ''
    importFile = file
  }

  async function startImport(m: 'import-backup' | 'import-words') {
    const file = await pickFile(m === 'import-backup' ? '.scrubline' : '.scrubline-words')
    if (file) open(m, file)
  }

  const assistants = $derived(prefs.assistants ?? [])
  const customAssistants = $derived(
    assistants.filter((a) => !ASSISTANT_PRESETS.some((p) => p.id === a.id)),
  )
  let customName = $state('')
  let customLink = $state('')
  let customError = $state('')

  async function saveAssistants(next: Assistant[]) {
    try {
      await api.setAssistants(next)
      onChanged()
    } catch (e) {
      showError(e)
    }
  }

  function togglePreset(preset: Assistant) {
    const on = assistants.some((a) => a.id === preset.id)
    saveAssistants(on ? assistants.filter((a) => a.id !== preset.id) : [...assistants, preset])
  }

  async function addCustom() {
    customError = ''
    const name = customName.trim()
    const url = customLink.trim()
    if (!name || !/^https:\/\/\S+$/.test(url) || !url.includes('{text}')) {
      customError = t('assistantBadLink')
      return
    }
    await saveAssistants([...assistants, { id: newId(), name, url }])
    customName = ''
    customLink = ''
  }

  async function removePin() {
    try {
      await api.setPin('')
      onChanged()
    } catch (e) {
      showError(e)
    }
  }

  async function toggleBiometric() {
    try {
      await api.setBiometric(!prefs.biometric)
      onChanged()
    } catch (e) {
      showError(e)
    }
  }

  async function submit(e: Event) {
    e.preventDefault()
    error = ''
    if (isPin && !/^\d{4,}$/.test(first)) return (error = t('pinShort'))
    if (!isPin && first.length < 6) return (error = t('passwordShort'))
    if (needsRepeat && first !== second) return (error = isPin ? t('pinMismatch') : t('passwordMismatch'))
    busy = true
    try {
      if (mode === 'pin') {
        await api.setPin(first)
        onChanged()
      } else if (mode === 'export-backup') {
        const pw = first
        await shareOrSave((dest) => api.backupExport(pw, dest), 'Scrubline backup.scrubline', 'application/octet-stream')
      } else if (mode === 'export-words') {
        const pw = first
        await shareOrSave((dest) => api.settingsExport(pw, dest), 'Scrubline word list.scrubline-words', 'application/octet-stream')
      } else if (mode === 'import-backup' && importFile) {
        const n = await api.backupImport(importFile, first)
        toast(t('imported', { n }))
      } else if (mode === 'import-words' && importFile) {
        await api.settingsImport(importFile, first)
        toast(t('wordsImported'))
      }
      mode = null
    } catch (err) {
      error = String(err)
    } finally {
      busy = false
    }
  }
</script>

<main class="screen">
  <header>
    <div class="eyebrow">Scrubline</div>
    <h1 class="title">{t('settings')}</h1>
  </header>

  <section>
    <h2 class="section-title">{t('language')}</h2>
    <div class="langs" role="radiogroup" aria-label={t('language')}>
      {#each LANGUAGES as l}
        <button
          role="radio"
          aria-checked={i18n.lang === l.code}
          class="lang"
          class:active={i18n.lang === l.code}
          onclick={() => setLanguage(l.code)}>{l.name}</button
        >
      {/each}
    </div>
  </section>

  <section class="block">
    <h2 class="section-title">{t('assistants')}</h2>
    <p class="muted">{t('assistantsHint')}</p>
    {#each ASSISTANT_PRESETS as preset (preset.id)}
      {@const on = assistants.some((a) => a.id === preset.id)}
      <div class="row">
        <div class="row-main"><div class="row-title">{preset.name}</div></div>
        <button class="switch" role="switch" aria-checked={on} aria-label={preset.name} onclick={() => togglePreset(preset)}
        ></button>
      </div>
    {/each}
    {#each customAssistants as a (a.id)}
      <div class="row">
        <div class="row-main"><div class="row-title">{a.name}</div></div>
        <button class="btn ghost danger" onclick={() => saveAssistants(assistants.filter((x) => x.id !== a.id))}>{t('delete')}</button>
      </div>
    {/each}
    <form class="custom" onsubmit={(ev) => { ev.preventDefault(); addCustom() }}>
      <input class="input" type="text" placeholder={t('assistantName')} aria-label={t('assistantName')} autocomplete="off" bind:value={customName} />
      <input class="input" type="text" inputmode="url" placeholder="https://…?q={'{text}'}" aria-label={t('assistantLink')} autocomplete="off" bind:value={customLink} />
      <p class="muted">{t('assistantLink')}</p>
      {#if customError}<p class="error" role="alert">{customError}</p>{/if}
      <button class="btn ghost" type="submit" disabled={!customName.trim() || !customLink.trim()}>{t('assistantAdd')}</button>
    </form>
  </section>

  <section class="block">
    <h2 class="section-title">{t('security')}</h2>
    <p class="muted">{prefs.pin_set ? t('pinOn') : t('pinOff')}</p>
    <div class="buttons">
      <button class="btn" onclick={() => open('pin')}>{prefs.pin_set ? t('changePin') : t('setPin')}</button>
      {#if prefs.pin_set}<button class="btn danger" onclick={removePin}>{t('removePin')}</button>{/if}
    </div>
    {#if prefs.pin_set && ui.platform === 'android'}
      <div class="row">
        <div class="row-main">
          <div class="row-title">{t('biometric')}</div>
          <div class="row-meta wrap">{t('biometricHint')}</div>
        </div>
        <button class="switch" role="switch" aria-checked={prefs.biometric} aria-label={t('biometric')} onclick={toggleBiometric}
        ></button>
      </div>
    {/if}
  </section>

  <section class="block">
    <h2 class="section-title">{t('backup')}</h2>
    <p class="muted">{t('backupHint')}</p>
    <div class="buttons">
      <button class="btn ghost" onclick={() => open('export-backup')}>{t('exportBackup')}</button>
      <button class="btn ghost" onclick={() => startImport('import-backup')}>{t('importBackup')}</button>
    </div>
  </section>

  <section class="block">
    <h2 class="section-title">{t('wordsTransfer')}</h2>
    <p class="muted">{t('wordsTransferHint')}</p>
    <div class="buttons">
      <button class="btn ghost" onclick={() => open('export-words')}>{t('exportWords')}</button>
      <button class="btn ghost" onclick={() => startImport('import-words')}>{t('importWords')}</button>
    </div>
  </section>

  <section class="block">
    <h2 class="section-title">{t('about')}</h2>
    <p class="muted">{t('aboutText')}</p>
    <p class="muted">{t('license')}</p>
    {#if version}<p class="muted">{t('version', { v: version })}</p>{/if}
    <button class="credit" onclick={() => openUrl(REPO)}>
      <svg aria-hidden="true" width="16" height="16" viewBox="0 0 24 24" fill="currentColor"
        ><path
          d="M12 2a10 10 0 0 0-3.16 19.49c.5.09.68-.22.68-.48v-1.7c-2.78.6-3.37-1.34-3.37-1.34-.45-1.16-1.11-1.47-1.11-1.47-.91-.62.07-.6.07-.6 1 .07 1.53 1.03 1.53 1.03.9 1.52 2.34 1.08 2.91.83.09-.65.35-1.08.63-1.33-2.22-.25-4.56-1.11-4.56-4.94 0-1.09.39-1.98 1.03-2.68-.1-.25-.45-1.27.1-2.65 0 0 .84-.27 2.75 1.02A9.6 9.6 0 0 1 12 6.84c.85 0 1.71.11 2.51.33 1.91-1.29 2.75-1.02 2.75-1.02.55 1.38.2 2.4.1 2.65.64.7 1.03 1.59 1.03 2.68 0 3.84-2.34 4.69-4.57 4.94.36.31.68.92.68 1.85v2.74c0 .27.18.58.69.48A10 10 0 0 0 12 2z"
        /></svg
      >
      © 2026 Bagareal
    </button>
  </section>
</main>

{#if mode}
  <div class="sheet-backdrop" role="presentation" onclick={(ev) => ev.target === ev.currentTarget && (mode = null)}>
    <div class="sheet" role="dialog" aria-modal="true"><form class="sheet-form" onsubmit={submit}>
      <label class="muted" for="first">{isPin ? t('newPin') : t('password')}</label>
      <!-- svelte-ignore a11y_autofocus -->
      <input id="first" class="input" type="password" inputmode={isPin ? 'numeric' : 'text'} autocomplete="off" autofocus bind:value={first} />
      {#if needsRepeat}
        <label class="muted" for="second">{isPin ? t('repeatPin') : t('repeatPassword')}</label>
        <input id="second" class="input" type="password" inputmode={isPin ? 'numeric' : 'text'} autocomplete="off" bind:value={second} />
      {/if}
      {#if isPin}<p class="muted">{t('pinWarning')}</p>{/if}
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      <div class="actions">
        <button class="btn ghost" type="button" onclick={() => (mode = null)}>{t('cancel')}</button>
        <button class="btn" type="submit" disabled={busy || !first}>{t('save')}</button>
      </div>
    </form></div>
  </div>
{/if}

<style>
  .block {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .block p {
    margin: 0;
  }
  .langs {
    display: flex;
    gap: 8px;
    margin-top: 10px;
    flex-wrap: wrap;
  }
  .lang {
    height: 44px;
    padding: 0 16px;
    border-radius: 22px;
    border: 1px solid var(--line);
    background: transparent;
    color: var(--muted);
  }
  .lang.active {
    border-color: var(--accent);
    color: var(--text);
  }
  .buttons {
    display: flex;
    gap: 10px;
    flex-wrap: wrap;
  }
  .wrap {
    white-space: normal;
  }
  .credit {
    align-self: flex-start;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-height: 44px;
    border: 0;
    background: transparent;
    color: var(--muted);
    padding: 0;
    font-size: 13px;
  }
  .actions {
    display: flex;
    gap: 10px;
    justify-content: flex-end;
  }
  .custom {
    display: flex;
    flex-direction: column;
    gap: 10px;
    align-items: flex-start;
  }
  .custom .input {
    width: 100%;
  }
  .error {
    color: var(--danger);
    margin: 0;
    font-size: 14px;
  }
  .sheet p {
    margin: 0;
  }
  .sheet-form {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
</style>
