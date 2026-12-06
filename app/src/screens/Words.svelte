<script lang="ts">
  import { onMount } from 'svelte'
  import { api, AUTO_KINDS, newId, type Settings } from '../lib/api'
  import { KINDS, kindName, t, type Key } from '../lib/i18n.svelte'
  import { showError } from '../lib/ui.svelte'
  import Icon from '../lib/Icon.svelte'

  let settings = $state<Settings | null>(null)
  let text = $state('')
  let kind = $state('PERSON')
  let custom = $state('')

  onMount(async () => {
    try {
      settings = await api.getSettings()
    } catch (e) {
      showError(e)
    }
  })

  async function persist() {
    if (!settings) return
    try {
      await api.saveSettings($state.snapshot(settings))
    } catch (e) {
      showError(e)
    }
  }

  function add(e: Event) {
    e.preventDefault()
    if (!settings || !text.trim()) return
    const label = kind === 'CUSTOM' ? custom.trim().toUpperCase() || 'OTHER' : kind
    settings.rules.unshift({ id: newId(), text: text.trim(), label, enabled: true })
    text = ''
    persist()
  }

  function remove(id: string) {
    if (!settings) return
    settings.rules = settings.rules.filter((r) => r.id !== id)
    persist()
  }

  function toggleAuto(k: (typeof AUTO_KINDS)[number]) {
    if (!settings) return
    settings.auto = settings.auto.includes(k) ? settings.auto.filter((a) => a !== k) : [...settings.auto, k]
    persist()
  }
</script>

<main class="screen">
  <header>
    <div class="eyebrow">Scrubline</div>
    <h1 class="title">{t('wordsTitle')}</h1>
    <p class="muted">{t('wordsHint')}</p>
  </header>

  {#if settings}
    <form class="card add" onsubmit={add}>
      <input class="input" placeholder={t('newWord')} aria-label={t('newWord')} bind:value={text} />
      <div class="add-row">
        <select class="input" aria-label={t('label')} bind:value={kind}>
          {#each KINDS as k}<option value={k}>{kindName(k)}</option>{/each}
          <option value="CUSTOM">{t('customLabel')}</option>
        </select>
        {#if kind === 'CUSTOM'}
          <input class="input" aria-label={t('customLabel')} placeholder="PROJECT" bind:value={custom} />
        {/if}
        <button class="btn" type="submit" disabled={!text.trim()}>{t('add')}</button>
      </div>
    </form>

    <section>
      {#each settings.rules as rule (rule.id)}
        <div class="row">
          <div class="row-main">
            <div class="row-title">{rule.text}</div>
            <div class="row-meta"><span class="chip">{rule.label}</span></div>
          </div>
          <button
            class="switch"
            role="switch"
            aria-checked={rule.enabled}
            aria-label={rule.text}
            onclick={() => {
              rule.enabled = !rule.enabled
              persist()
            }}
          ></button>
          <button class="icon-btn" aria-label={`${t('delete')}: ${rule.text}`} onclick={() => remove(rule.id)}>
            <Icon name="trash" size={18} />
          </button>
        </div>
      {:else}
        <p class="muted">{t('noWords')}</p>
      {/each}
    </section>

    <section>
      <h2 class="section-title">{t('autoTitle')}</h2>
      <p class="muted">{t('autoHint')}</p>
      {#each AUTO_KINDS as k}
        <div class="row">
          <div class="row-main row-title">{t(`auto_${k}` as Key)}</div>
          <button
            class="switch"
            role="switch"
            aria-checked={settings.auto.includes(k)}
            aria-label={t(`auto_${k}` as Key)}
            onclick={() => toggleAuto(k)}
          ></button>
        </div>
      {/each}
    </section>
  {/if}
</main>

<style>
  header p {
    margin: 8px 0 0;
  }
  .add {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .add-row {
    display: flex;
    gap: 10px;
    flex-wrap: wrap;
  }
  .add-row select,
  .add-row input {
    flex: 1 1 140px;
  }
  .section-title + .muted {
    margin: 4px 0 0;
  }
</style>
