// App-wide state and helpers shared by the screens.
import { ask, save } from '@tauri-apps/plugin-dialog'
import { openUrl, revealItemInDir } from '@tauri-apps/plugin-opener'
import { shareFile } from '@choochmeque/tauri-plugin-sharekit-api'
import type { Assistant, Platform } from './api'
import { t } from './i18n.svelte'

export type Screen = 'library' | 'words' | 'settings'

export const ui = $state({
  platform: 'linux' as Platform,
  screen: 'library' as Screen,
  toast: '',
})

let toastTimer: ReturnType<typeof setTimeout> | undefined

export function toast(message: string) {
  ui.toast = message
  clearTimeout(toastTimer)
  toastTimer = setTimeout(() => (ui.toast = ''), 3500)
}

export function showError(e: unknown) {
  toast(t('errorPrefix', { msg: String(e) }))
}

/** The system share sheet exists on Android, macOS and Windows. */
export function canShare(): boolean {
  return ui.platform !== 'linux'
}

/**
 * Sends a file out of the app. With the share sheet, `write(null)` writes a
 * temporary copy and the sheet takes it from there. Otherwise a save dialog
 * picks where to write it.
 */
export async function shareOrSave(
  write: (dest: string | null) => Promise<string>,
  fileName: string,
  mimeType: string,
  forceSaveDialog = false,
) {
  if (canShare() && !forceSaveDialog) {
    const path = await write(null)
    try {
      await shareFile(path, { mimeType, title: fileName })
    } catch (e) {
      toast(t('shareFailed'))
    }
    return
  }
  const dest = await save({ defaultPath: fileName })
  if (!dest) return
  const written = await write(dest)
  toast(t('savedTo', { path: written }))
  if (ui.platform !== 'android') {
    revealItemInDir(written).catch(() => {})
  }
}

/** `camera` opens the back camera directly instead of the file picker (phones). */
export function pickFile(accept: string, camera = false): Promise<File | null> {
  return new Promise((resolve) => {
    const input = document.createElement('input')
    input.type = 'file'
    input.accept = accept
    if (camera) input.setAttribute('capture', 'environment')
    input.onchange = () => resolve(input.files?.[0] ?? null)
    input.oncancel = () => resolve(null)
    input.click()
  })
}

export function safeFileName(name: string, ext: string): string {
  const cleaned = name.replace(/[^\p{L}\p{N} ._-]/gu, '_').trim()
  return `${cleaned || 'Document'}.${ext}`
}

/** Yes/no question in a native dialog (window.confirm is not reliable in app webviews). */
export function confirmAsk(message: string): Promise<boolean> {
  return ask(message, { title: 'Scrubline', kind: 'warning' }).catch(() => false)
}

/** Longer documents can only be copied: their text would not fit in a link. */
export const MAX_OPEN_PAGES = 3
/** Above this the link is not used (some systems refuse very long links): the text is copied instead. */
const MAX_LINK_LENGTH = 12000

export const CLAUDE: Assistant = { id: 'claude', name: 'Claude', url: 'https://claude.ai/new?q={text}' }

/** Assistants that can be switched on in Settings. Others can be added with their own link. */
export const ASSISTANT_PRESETS: Assistant[] = [
  { id: 'chatgpt', name: 'ChatGPT', url: 'https://chatgpt.com/?q={text}' },
  { id: 'perplexity', name: 'Perplexity', url: 'https://www.perplexity.ai/search?q={text}' },
]

export async function copyText(text: string) {
  try {
    await navigator.clipboard.writeText(text)
  } catch {
    // Some webviews refuse the clipboard API: fall back to a hidden text box.
    const box = document.createElement('textarea')
    box.value = text
    box.style.cssText = 'position:fixed;opacity:0'
    document.body.appendChild(box)
    box.select()
    const ok = document.execCommand('copy')
    box.remove()
    if (!ok) throw new Error('copy failed')
  }
}

/** Opens the assistant with the text already in the message box; the user only presses send. */
export async function openInAssistant(assistant: Assistant, text: string) {
  const link = assistant.url.replace('{text}', encodeURIComponent(text))
  if (link.length <= MAX_LINK_LENGTH) {
    await openUrl(link)
    return
  }
  await copyText(text)
  await openUrl(assistant.url.replace('{text}', ''))
  toast(t('copiedPaste'))
}
