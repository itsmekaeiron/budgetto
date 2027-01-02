import { invoke } from '@tauri-apps/api/core'
import { watch, type Ref } from 'vue'
import { today } from './words'

export interface Amount { text: string; negative: boolean }
export interface AccountView { id: number; name: string; balance: Amount; checked: string | null }
export interface Real { account: number; actual: string; paid: number[]; salary: boolean; moved: number | null }
export interface Ask { kind: 'bill' | 'salary' | 'to' | 'from'; id: number; name: string; amount: string; yes: boolean }
export interface Finding { account: number; difference: Amount; asks: Ask[]; unlisted: Amount | null }
export interface PastRow {
  id: number
  kind: 'opening' | 'expense' | 'fee' | 'income' | 'salary' | 'transfer' | 'unlisted_out' | 'unlisted_in'
  day: string; note: string; from: number | null; to: number | null; out: string | null; in: string | null; balance: Amount
}
export interface AheadRow {
  id: number; kind: 'bill' | 'set_aside' | 'card'; name: string; day: string; overdue: boolean; out: string; balance: Amount; short: boolean
}
export interface Ready {
  state: 'ready'
  past: PastRow[]; now: Amount; accounts: AccountView[]; names: [number, string][]; schedule: Payday; ahead: AheadRow[]
  left: Amount; per_day: Amount; days: number; payday: string; payday_overdue: boolean
  short: { day: string; name: string | null; by: string } | null
  date_warning: boolean; can_undo: boolean; last_copy: string | null
}
export interface Copy {
  name: string; kind: 'daily' | 'before_restore' | 'before_update' | 'own'; day: string | null; entries: number; last_entry: string | null; total: Amount
}
export interface Restored { page: Page; before: string | null }
export interface Entry {
  id: number; kind: PastRow['kind']; day: string; note: string; from: number | null; to: number | null; amount: string; fee: string
  others: [number, string][]; bills: [number, string, string][]
}
export interface Caught { unlisted: number; account: string; day: string; amount: string }
export type Page = { state: 'new' } | Ready
export interface Payday { rule: string; from: string | null; day: number | null; shift: string }

/** All money work happens in Rust. This only passes on what was typed. */
export const call = <T = Page>(name: string, args: Record<string, unknown> = {}) => invoke<T>(name, { today: today(), ...args })

let kept: Record<string, unknown> = {}
let writing: Promise<unknown> = Promise.resolve()
export async function loadDrafts() {
  try {
    kept = JSON.parse(await invoke<string>('draft')) ?? {}
  } catch {
    kept = {} // no draft, or one that cannot be read
  }
}
/** Fills a form with what was typed before, then keeps every change to it, in order. */
export function keepTyped<T extends object>(name: string, form: Ref<T>) {
  const old = kept[name]
  if (old && typeof old === 'object') Object.assign(form.value, old)
  watch(form, (value) => {
    kept[name] = value
    const text = JSON.stringify(kept)
    writing = writing.then(() => invoke('keep_draft', { text })).catch(() => {})
  }, { deep: true })
}
/** Forgets a form that has been saved. */
export function dropTyped(name: string) {
  delete kept[name]
  const text = JSON.stringify(kept)
  writing = writing.then(() => invoke('keep_draft', { text })).catch(() => {})
}
