// Typed wrappers around the Rust commands.
import { invoke } from '@tauri-apps/api/core'

export type AutoKind = 'email' | 'phone' | 'iban' | 'card' | 'it_tax_code' | 'fr_social_security'
export const AUTO_KINDS: AutoKind[] = ['email', 'phone', 'iban', 'card', 'it_tax_code', 'fr_social_security']

export interface Rule {
  id: string
  text: string
  label: string
  enabled: boolean
}

export interface Settings {
  rules: Rule[]
  auto: AutoKind[]
}

export interface RectF {
  x0: number
  y0: number
  x1: number
  y1: number
}

export type Source =
  | { type: 'rule'; rule_id: string }
  | { type: 'auto'; kind: AutoKind }
  | { type: 'manual' }

export interface Finding {
  id: string
  page: number
  text: string
  kind: string
  label: string
  source: Source
  rects: RectF[]
  enabled: boolean
}

export interface Entry {
  id: string
  name: string
  created: number
  pages: number
  redactions: number
  source: 'pdf' | 'word' | 'scan' | 'image'
  size: number
}

export interface Prefs {
  language: string
  pin_set: boolean
  biometric: boolean
}

export type Platform = 'android' | 'macos' | 'windows' | 'linux'

export interface AppInfo {
  unlocked: boolean
  prefs: Prefs
  platform: Platform
}

export interface Opened {
  session: string
  name: string
  pages: number
  ocr: boolean
  findings: Finding[]
}

export interface RenderedPage {
  png: string
  width: number
  height: number
}

export interface Finalized {
  entry: Entry | null
  leftovers: string[]
}

const enc = (s: string) => encodeURIComponent(s)

export const api = {
  appInfo: () => invoke<AppInfo>('app_info'),
  unlock: (pin: string) => invoke<void>('unlock', { pin }),
  unlockBiometric: () => invoke<void>('unlock_biometric'),
  lock: () => invoke<void>('lock'),
  setPin: (pin: string) => invoke<void>('set_pin', { pin }),
  setBiometric: (on: boolean) => invoke<void>('set_biometric', { on }),
  setLanguage: (language: string) => invoke<void>('set_language', { language }),
  getSettings: () => invoke<Settings>('get_settings'),
  saveSettings: (settings: Settings) => invoke<void>('save_settings', { settings }),

  openDocument: (bytes: Uint8Array, fileName: string) =>
    invoke<Opened>('open_document', bytes, { headers: { 'x-file-name': enc(fileName) } }),
  openScan: (pages: Uint8Array[]) => {
    const total = pages.reduce((n, p) => n + p.length, 0)
    const body = new Uint8Array(total)
    let at = 0
    for (const p of pages) {
      body.set(p, at)
      at += p.length
    }
    return invoke<Opened>('open_scan', body, { headers: { 'x-sizes': pages.map((p) => p.length).join(',') } })
  },
  openDocumentPath: (path: string) => invoke<Opened>('open_document_path', { path }),
  renderPage: (session: string, page: number, scale: number) =>
    invoke<RenderedPage>('render_page', { session, page, scale }),
  addText: (session: string, text: string, kind: string, existing: Finding[]) =>
    invoke<Finding[]>('add_text', { session, text, kind, existing }),
  addArea: (page: number, rect: RectF, kind: string, existing: Finding[]) =>
    invoke<Finding>('add_area', { page, rect, kind, existing }),
  finalize: (session: string, findings: Finding[], name: string) =>
    invoke<Finalized>('finalize', { session, findings, name }),
  closeSession: (session: string) => invoke<void>('close_session', { session }),

  libraryList: () => invoke<Entry[]>('library_list'),
  libraryRename: (id: string, name: string) => invoke<void>('library_rename', { id, name }),
  libraryDelete: (id: string) => invoke<void>('library_delete', { id }),
  exportDocument: (id: string, dest: string | null) => invoke<string>('export_document', { id, dest }),

  backupExport: (password: string, dest: string | null) => invoke<string>('backup_export', { password, dest }),
  backupImport: (bytes: Uint8Array, password: string) =>
    invoke<number>('backup_import', bytes, { headers: { 'x-password': enc(password) } }),
  settingsExport: (password: string, dest: string | null) =>
    invoke<string>('settings_export', { password, dest }),
  settingsImport: (bytes: Uint8Array, password: string) =>
    invoke<void>('settings_import', bytes, { headers: { 'x-password': enc(password) } }),
}

export function newId(): string {
  return crypto.randomUUID()
}
