<script lang="ts">
  import { onMount } from 'svelte'
  import { authenticate } from '@tauri-apps/plugin-biometric'
  import { api, type Prefs } from '../lib/api'
  import { t } from '../lib/i18n.svelte'
  import { ui } from '../lib/ui.svelte'
  import Icon from '../lib/Icon.svelte'

  let { prefs, onUnlocked }: { prefs: Prefs; onUnlocked: () => void } = $props()

  let pin = $state('')
  let error = $state('')
  let busy = $state(false)
  const useBio = $derived(prefs.biometric && ui.platform === 'android')

  async function submit(e: Event) {
    e.preventDefault()
    if (!pin) return
    busy = true
    error = ''
    try {
      await api.unlock(pin)
      onUnlocked()
    } catch {
      error = t('wrongPin')
      pin = ''
    } finally {
      busy = false
    }
  }

  async function fingerprint() {
    try {
      await authenticate(t('fingerprintReason'), { allowDeviceCredential: false })
      await api.unlockBiometric()
      onUnlocked()
    } catch {
      // Cancelled or not recognised: the PIN field stays available.
    }
  }

  onMount(() => {
    if (useBio) fingerprint()
  })
</script>

<main class="screen lock">
  <div class="eyebrow">Scrubline</div>
  <h1 class="title">{t('unlockTitle')}</h1>
  <form onsubmit={submit} class="form">
    <label class="muted" for="pin">{t('enterPin')}</label>
    <!-- svelte-ignore a11y_autofocus -->
    <input
      id="pin"
      class="input pin"
      type="password"
      inputmode="numeric"
      autocomplete="off"
      autofocus
      bind:value={pin}
    />
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <button class="btn" type="submit" disabled={busy || !pin}>{t('unlock')}</button>
    {#if useBio}
      <button class="btn ghost" type="button" onclick={fingerprint}>
        <Icon name="fingerprint" size={18} /> {t('useFingerprint')}
      </button>
    {/if}
  </form>
</main>

<style>
  .lock {
    padding-top: calc(env(safe-area-inset-top) + 18vh);
  }
  .form {
    display: flex;
    flex-direction: column;
    gap: 12px;
    max-width: 320px;
    margin-top: 12px;
  }
  .pin {
    font-size: 24px;
    letter-spacing: 0.4em;
    text-align: center;
    height: 56px;
  }
  .error {
    color: var(--danger);
    margin: 0;
    font-size: 14px;
  }
  .btn.ghost {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
  }
</style>
