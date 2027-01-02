<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { call, keepTyped, type AheadRow, type Caught, type Entry, type Page, type PastRow, type Ready, type Real, type Restored } from './core'
import AccountsPage from './AccountsPage.vue'
import BackupPage from './BackupPage.vue'
import BalanceCheck from './BalanceCheck.vue'
import LineEditor from './LineEditor.vue'
import { day, daysBetween, t, today } from './words'

const props = defineProps<{ page: Ready }>()
const emit = defineEmits<{ change: [Page] }>()

// ---- Past: only the rows in view are drawn, so years of entries stay smooth.
type Line = { key: string; forward?: string; row?: PastRow; date?: string }
const lines = computed<Line[]>(() => {
  const out: Line[] = []
  let last = ''
  props.page.past.forEach((row, i, all) => {
    // Each salary starts a new page of the book, as on paper.
    if (row.kind === 'salary' && i > 0) out.push({ key: `f${row.id}`, forward: all[i - 1].balance.text })
    out.push({ key: `e${row.id}`, row, date: row.day === last ? '' : row.day })
    last = row.day
  })
  return out
})
const scroller = ref<HTMLElement>()
const probe = ref<HTMLElement>()
const now = ref<HTMLElement>()
const rowHeight = ref(40)
const top = ref(0)
const height = ref(800)
const first = computed(() => Math.max(0, Math.floor(top.value / rowHeight.value) - 8))
const shown = computed(() => lines.value.slice(first.value, first.value + Math.ceil(height.value / rowHeight.value) + 16))
const year = today().slice(0, 4)
const dateText = (iso: string) => day(iso, { year: iso.slice(0, 4) !== year && iso.slice(5, 7) === '01' && iso.slice(8) < '08' })

function measure() {
  if (!scroller.value || !probe.value) return
  rowHeight.value = probe.value.getBoundingClientRect().height
  height.value = scroller.value.clientHeight
}
/** Shows as much of what is coming as fits, but never pushes today out of view. */
function toToday() {
  const s = scroller.value, n = now.value
  if (s && n) s.scrollTop = Math.min(s.scrollHeight - s.clientHeight, n.offsetTop - rowHeight.value * 2)
}
let sizes: ResizeObserver
onMounted(async () => {
  measure()
  await nextTick()
  toToday()
  sizes = new ResizeObserver(() => {
    measure()
    nextTick(toToday)
  })
  sizes.observe(scroller.value!)
  amountBox.value?.focus({ preventScroll: true })
  addEventListener('keydown', keys)
})
onBeforeUnmount(() => {
  sizes.disconnect()
  removeEventListener('keydown', keys)
})

const names = computed(() => new Map(props.page.names))
const name = (id: number | null) => (id == null ? '' : (names.value.get(id) ?? ''))
const accountOf = (r: PastRow) => (r.kind === 'transfer' ? [name(r.from), name(r.to)].filter(Boolean).join(' → ') : name(r.from ?? r.to))
const label = (r: PastRow) => r.note || (r.kind === 'salary' ? t.value.salary : t.value[r.kind])
const aheadLabel = (r: AheadRow) => (r.kind === 'card' ? `${t.value.card}: ${r.name}` : r.name)

// ---- Writing a line. What is typed is kept until it is saved, even if the app closes.
type Kind = 'spent' | 'moneyIn' | 'moved' | 'bill' | 'salary'
const draft = ref({ kind: 'spent' as Kind, amount: '', note: '', account: 0, to: 0, fee: '', due: '' })
keepTyped('entry', draft)
watch(
  () => props.page.accounts,
  (list) => {
    if (!list.some((a) => a.id === draft.value.account)) draft.value.account = list[0]?.id ?? 0
  },
  { immediate: true },
)
// Money cannot move to the account it is leaving, so offer the next one.
watch(
  () => [draft.value.account, draft.value.to, props.page.accounts],
  () => {
    const d = draft.value, others = props.page.accounts.filter((a) => a.id !== d.account)
    if (!others.some((a) => a.id === d.to)) d.to = others[0]?.id ?? 0
    if (d.kind === 'moved' && !others.length) d.kind = 'spent'
  },
  { immediate: true },
)
const amountBox = ref<HTMLInputElement>()
const problem = ref('')
const said = ref('')
const fresh = ref('')
const busy = ref(false)

async function run(command: string, args: Record<string, unknown>, message: string, stay = false) {
  if (busy.value) return false
  busy.value = true
  const before = new Set([...props.page.past.map((r) => `e${r.id}`), ...props.page.ahead.map((r) => r.kind + r.id)])
  try {
    const next = await call(command, args)
    beforeRestore.value = ''
    problem.value = ''
    said.value = message
    emit('change', next)
    if (next.state === 'ready') {
      fresh.value = [...next.past.map((r) => `e${r.id}`), ...next.ahead.map((r) => r.kind + r.id)].find((k) => !before.has(k)) ?? ''
    }
    await nextTick()
    if (!stay) toToday()
    return true
  } catch (e) {
    problem.value = t.value.errors[String(e)] ?? t.value.errors.other
    said.value = ''
    return false
  } finally {
    busy.value = false
  }
}
async function save() {
  const { kind, amount, note, account, to, fee, due } = draft.value
  const [command, args] = {
    spent: ['spend', { amount, note, account }],
    moneyIn: ['receive', { amount, note, account }],
    moved: ['move_money', { amount, fee, from: account, to }],
    bill: ['add_bill', { amount, note, due: due || props.page.payday }],
    salary: ['salary', { amount, note, account }],
  }[kind] as [string, Record<string, unknown>]
  const ok = await run(command, args, t.value.saved[kind])
  if (ok) Object.assign(draft.value, { kind: 'spent', amount: '', note: '', fee: '', due: '' })
  await nextTick()
  amountBox.value?.focus({ preventScroll: true })
}
const undo = () => (beforeRestore.value ? putBack() : run('undo', {}, t.value.undone))

const paying = ref(0)
const payFrom = ref(0)
/** Unlisted spending a balance check found, which may already be this bill. */
const caught = ref<{ bill: number; list: Caught[] }>()
async function askPaying(bill: number) {
  paying.value = 0
  open.value = caught.value = undefined
  try {
    const list = await call<Caught[]>('caught_by_check', { bill })
    if (!list.length) return startPaying(bill)
    problem.value = said.value = ''
    caught.value = { bill, list }
    await nextTick()
    const box = document.querySelector<HTMLElement>('.caught')
    box?.querySelector('button')?.focus({ preventScroll: true })
    box?.scrollIntoView({ block: 'nearest' })
  } catch (e) {
    problem.value = t.value.errors[String(e)] ?? t.value.errors.other
  }
}
async function wasCaught(unlisted: number) {
  if (await run('explain', { id: unlisted, amount: '', note: '', bill: caught.value!.bill }, t.value.saved.paid)) caught.value = undefined
}
function notCaught() {
  const { bill } = caught.value!
  caught.value = undefined
  startPaying(bill)
}
async function dropCaught() {
  const { bill } = caught.value!
  caught.value = undefined
  await nextTick()
  document.querySelector<HTMLElement>(`[data-key="bill${bill}"] .act button`)?.focus({ preventScroll: true })
}
async function startPaying(bill: number) {
  payFrom.value = draft.value.account
  if (props.page.accounts.length === 1) return pay(bill)
  paying.value = bill
  await nextTick()
  document.getElementById('pay-from')?.focus()
}
async function pay(bill: number) {
  if (await run('pay_bill', { bill, account: payFrom.value || props.page.accounts[0].id }, t.value.saved.paid)) paying.value = 0
}

// ---- Changing a line that is already written.
const open = ref<{ key: string; entry?: Entry; bill?: AheadRow }>()
const openProblem = ref('')
const openTop = computed(() => {
  const i = lines.value.findIndex((l) => l.key === open.value?.key)
  return i < 0 ? undefined : i * rowHeight.value
})
async function openRow(row: PastRow) {
  if (open.value?.key === `e${row.id}`) return
  try {
    const entry = await call<Entry>('entry', { id: row.id })
    paying.value = 0
    caught.value = undefined
    openProblem.value = said.value = ''
    // A fee opens the transfer it belongs to.
    open.value = { key: `e${row.id}`, entry }
  } catch (e) {
    problem.value = t.value.errors[String(e)] ?? t.value.errors.other
  }
}
function openBill(bill: AheadRow) {
  caught.value = undefined
  paying.value = 0
  openProblem.value = said.value = ''
  open.value = { key: `bill${bill.id}`, bill }
}
async function closeRow() {
  const key = open.value?.key
  open.value = undefined
  await nextTick()
  const back = document.querySelector<HTMLElement>(`[data-key="${key}"] .name`)
  if (back) back.focus({ preventScroll: true })
  else amountBox.value?.focus({ preventScroll: true })
}
async function change(command: string, args: Record<string, unknown>, message: string) {
  const { key, entry } = open.value!
  const was = props.page.now.text, had = new Set(props.page.accounts.map((a) => a.id))
  const typed = (args.changed as { amount?: string } | undefined)?.amount
  const ok = await run(command, args, message, true)
  if (!ok) {
    openProblem.value = problem.value
    problem.value = ''
    return
  }
  await nextTick()
  // The money is what the check said it was, whatever the lines say. Without a word this looks broken.
  const same = props.page.now.text === was && entry && entry.kind !== 'transfer'
  if (same && (command === 'delete_entry' || (typed !== undefined && typed !== entry.amount))) said.value = t.value.edit.held
  const returned = props.page.accounts.find((a) => !had.has(a.id))
  if (returned) said.value = t.value.accounts.back(returned.name)
  if (command !== 'explain' && !command.startsWith('delete')) fresh.value = key
  // A new date moves the line; follow it.
  const i = lines.value.findIndex((l) => l.key === key), s = scroller.value!
  const y = i * rowHeight.value + s.querySelector<HTMLElement>('.past')!.offsetTop
  if (i >= 0 && (y < s.scrollTop || y > s.scrollTop + s.clientHeight - rowHeight.value * 2)) {
    s.scrollTop = y - s.clientHeight / 2
    top.value = s.scrollTop // draw the rows there now, not after the next scroll event
  }
  await nextTick()
  closeRow()
}
const saveRow = (command: string, args: Record<string, unknown>) => change(command, args, command === 'explain' ? t.value.edit.listed : t.value.edit.changed)
const removeRow = () => {
  const { entry, bill } = open.value!
  change(entry ? 'delete_entry' : 'delete_bill', { id: (entry ?? bill!).id }, t.value.edit.removed)
}

/** Typing a number anywhere starts an entry; Ctrl+Z takes the last one back. */
function keys(e: KeyboardEvent) {
  if (over.value || open.value) return
  const typing = (e.target as HTMLElement).matches('input, select')
  if ((e.ctrlKey || e.metaKey) && e.key === 'z') {
    const box = e.target as HTMLInputElement
    if (typing && box.value && box.tagName === 'INPUT') return
    e.preventDefault()
    if (props.page.can_undo || beforeRestore.value) undo()
  } else if (!typing && !e.ctrlKey && !e.altKey && !e.metaKey && /^[0-9.]$/.test(e.key)) {
    toToday()
    amountBox.value?.focus({ preventScroll: true })
  } else if (e.key === 'Escape') paying.value = 0
}
/** Today's line, with its messages, is below what can be seen. */
const away = computed(() => !!now.value && lines.value.length > 0 && top.value + height.value < now.value.offsetTop + rowHeight.value / 2)
/** What covers the ledger, if anything. */
type Cover = 'check' | 'backup' | 'accounts'
const over = ref<'' | Cover>('')
const checking = computed(() => over.value === 'check')
const checkButton = ref<HTMLButtonElement>()
const backupButton = ref<HTMLButtonElement>()
const accountsButton = ref<HTMLButtonElement>()
const quietly = (command: string, args: Record<string, unknown>, message: string) => run(command, args, message, true)
const saveCheck = (reals: Real[]) => run('check_balances', { reals }, t.value.check.saved)
function cover(what: Cover) {
  open.value = caught.value = undefined
  problem.value = said.value = ''
  over.value = what
}
const openCheck = () => cover('check')
async function closeOver() {
  const button = { check: checkButton, backup: backupButton, accounts: accountsButton }[over.value as Cover]
  over.value = ''
  problem.value = ''
  await nextTick()
  measure()
  toToday()
  if (said.value) amountBox.value?.focus({ preventScroll: true })
  else button.value?.focus()
}
function copySaved(page: Page) {
  emit('change', page)
  said.value = t.value.copy.saved
  closeOver()
}
/** After a restore, Undo brings back what was here, not the last entry inside the copy. */
const beforeRestore = ref('')
function restored({ page, before }: Restored) {
  emit('change', page)
  beforeRestore.value = before ?? ''
  fresh.value = ''
  said.value = t.value.copy.restored
  closeOver()
}
async function putBack() {
  try {
    await call('look_at', { name: beforeRestore.value })
    restored(await call<Restored>('restore'))
    beforeRestore.value = ''
    said.value = t.value.copy.putBack
  } catch (e) {
    problem.value = t.value.errors[String(e)] ?? t.value.errors.other
  }
}
const copyAge = computed(() => (props.page.last_copy ? daysBetween(props.page.last_copy, today()) : -1))
const backupLabel = computed(() => (copyAge.value < 0 ? t.value.copy.none : copyAge.value > 30 ? t.value.copy.old(copyAge.value) : t.value.copy.open))
const undoable = computed(() => said.value && ![t.value.undone, t.value.copy.saved, t.value.copy.putBack].includes(said.value) && (props.page.can_undo || !!beforeRestore.value))
const stale = computed(() => {
  const age = (d: string | null) => (d ? daysBetween(d, today()) : 0)
  const old = props.page.accounts.filter((a) => age(a.checked) >= 7)
  if (!old.length) return ''
  const days = Math.max(...old.map((a) => age(a.checked)))
  return old.length === props.page.accounts.length ? t.value.stale(days) : t.value.staleSome(old.map((a) => a.name).join(', '), days)
})
/** Money columns widen together when an amount needs it, so nothing spills or is cut. */
const widths = computed(() => {
  let move = 0, balance = 0
  for (const r of [...props.page.past, ...props.page.ahead]) {
    move = Math.max(move, r.out?.length ?? 0, ('in' in r && r.in?.length) || 0)
    balance = Math.max(balance, r.balance.text.length)
  }
  return { '--w-move': `${move}ch`, '--w-balance': `${balance + 1}ch` }
})
</script>

<template>
  <div class="book" :style="widths">
    <div ref="probe" class="probe" aria-hidden="true" />
    <div v-show="!over" class="heads line gutter" aria-hidden="true">
      <span>{{ t.date }}</span><span>{{ t.entry }}</span><span class="acct">{{ t.account }}</span>
      <span class="money out"><span class="full">{{ t.out }}</span><span class="slim">{{ t.amount }}</span></span><span class="money in">{{ t.in }}</span><span class="money bal">{{ t.balance }}</span>
    </div>

    <main v-show="!over" ref="scroller" class="pages gutter" tabindex="-1" @scroll.passive="top = scroller!.scrollTop">
      <div class="filler line" aria-hidden="true"><i class="out" /><i class="in" /><i class="bal" /></div>
      <div role="table" :aria-label="t.entry" :aria-rowcount="lines.length" class="past" :style="{ height: `${lines.length * rowHeight}px` }">
        <div
          v-for="(l, i) in shown" :key="l.key" role="row" :data-key="l.key" @click="l.row && openRow(l.row)" :aria-rowindex="first + i + 1" class="line row"
            :class="{ can: l.row, forward: l.forward, moved: l.row?.kind === 'transfer' && l.row.in, fresh: l.key === fresh }" :style="{ transform: `translateY(${(first + i) * rowHeight}px)` }"
        >
          <template v-if="l.row">
            <span role="cell" class="date">{{ l.date && dateText(l.date) }}</span>
            <span role="cell" class="what" :title="label(l.row)"><button class="name" :aria-label="t.edit.open(label(l.row))">{{ label(l.row) }}</button></span>
            <span role="cell" class="acct" :title="accountOf(l.row)">{{ accountOf(l.row) }}</span>
            <span role="cell" class="money out">{{ l.row.out }}</span>
            <span role="cell" class="money in">{{ l.row.in }}</span>
            <span role="cell" class="money bal" :class="{ short: l.row.balance.negative }">{{ l.row.balance.text }}</span>
          </template>
          <template v-else>
            <span role="cell" /><span role="cell" class="what">{{ t.forward }}</span><span role="cell" class="acct" /><span role="cell" class="out" /><span role="cell" class="in" />
            <span role="cell" class="money bal">{{ l.forward }}</span>
          </template>
        </div>
        <LineEditor
          v-if="open?.entry && openTop !== undefined" :key="open.key" class="over-row" :style="{ top: `${openTop}px` }" :entry="open.entry" :accounts="page.accounts"
          :problem="openProblem" @save="saveRow" @remove="removeRow" @close="closeRow" @check="openCheck"
        />
      </div>

      <section ref="now" class="now" :inert="!!open" :aria-label="t.today">
        <div class="line row have">
          <strong class="date">{{ t.today }}</strong>
          <span class="what">{{ day(today(), { week: true }) }}</span>
          <p id="line-message" class="message" role="status" :class="{ wrong: problem }">
            {{ problem || said }}
            <button v-if="!problem && undoable" type="button" class="quiet" @click="undo">{{ t.undo }}</button>
          </p>
          <span class="in money soft nowlabel">{{ t.now }}</span>
          <strong class="money bal" :class="{ short: page.now.negative }">{{ page.now.text }}</strong>
        </div>
        <form class="line write" @submit.prevent="save">
          <input
            ref="amountBox" v-model="draft.amount" class="field money w-amount" inputmode="decimal" autocomplete="off" maxlength="24"
            :placeholder="t.amount" :aria-label="t.amount" :aria-invalid="!!problem" aria-describedby="line-message" @input="problem = ''"
          />
          <select v-if="draft.kind === 'moved'" v-model="draft.account" class="field w-note" :aria-label="t.fromLabel">
            <option v-for="a in page.accounts" :key="a.id" :value="a.id">{{ t.from(a.name) }}</option>
          </select>
          <input v-else v-model="draft.note" class="field w-note" autocomplete="off" maxlength="120" :placeholder="t.note[draft.kind]" :aria-label="t.note[draft.kind]" />
          <input v-if="draft.kind === 'bill'" class="field w-acct" type="date" :aria-label="t.due" :value="draft.due || page.payday" @input="draft.due = ($event.target as HTMLInputElement).value" />
          <span v-else-if="draft.kind === 'moved'" class="w-acct two">
            <select v-model="draft.to" class="field" :aria-label="t.toLabel">
              <option v-for="a in page.accounts.filter((a) => a.id !== draft.account)" :key="a.id" :value="a.id">{{ t.to(a.name) }}</option>
            </select>
            <input v-model="draft.fee" class="field money" inputmode="decimal" autocomplete="off" maxlength="24" :placeholder="t.fee" :aria-label="t.fee" />
          </span>
          <select v-else v-model="draft.account" class="field w-acct" :aria-label="t.spentFrom">
            <option v-for="a in page.accounts" :key="a.id" :value="a.id">{{ a.name }}</option>
          </select>
          <button class="main w-save">{{ t.add }}</button>
          <select v-model="draft.kind" class="field w-kind" :aria-label="t.kind">
            <option value="spent">{{ t.spent }}</option><option value="moneyIn">{{ t.moneyIn }}</option><option v-if="page.accounts.length > 1" value="moved">{{ t.moved }}</option><option value="bill">{{ t.bill }}</option><option value="salary">{{ t.salary }}</option>
          </select>
        </form>
      </section>

      <div role="table" :aria-label="t.left" class="ahead">
        <template v-for="r in page.ahead" :key="r.kind + r.id">
        <LineEditor v-if="open?.key === r.kind + r.id" :bill="r" :accounts="page.accounts" :problem="openProblem" @save="saveRow" @remove="removeRow" @close="closeRow" />
        <div v-else-if="caught?.bill === r.id && r.kind === 'bill'" class="caught" role="group" aria-labelledby="caught-ask" @keydown.esc.stop="dropCaught">
          <p id="caught-ask">{{ t.caught.ask(r.name) }}</p>
          <button v-for="(c, i) in caught.list" :key="c.unlisted" :class="i ? 'quiet' : 'main'" @click="wasCaught(c.unlisted)">{{ t.caught[c.amount === r.out ? 'exact' : 'yes'](c.amount, c.account, day(c.day)) }}</button>
          <button class="quiet no" @click="notCaught">{{ t.caught.no }}</button>
          <button class="quiet" @click="dropCaught">{{ t.cancel }}</button>
        </div>
        <div v-else role="row" :data-key="r.kind + r.id" class="line row coming" :class="{ can: r.kind === 'bill', fresh: r.kind + r.id === fresh }" @click="r.kind === 'bill' && openBill(r)">
          <span role="cell" class="date">{{ r.kind === 'bill' ? day(r.day) : '' }}</span>
          <span role="cell" class="what" :title="aheadLabel(r)"><b v-if="r.overdue" class="tag">{{ t.overdue }}</b><button v-if="r.kind === 'bill'" class="name" :aria-label="t.edit.open(r.name)">{{ r.name }}</button><template v-else>{{ aheadLabel(r) }}</template></span>
          <span role="cell" class="acct act" @click.stop>
            <template v-if="paying === r.id && r.kind === 'bill'">
              <select id="pay-from" v-model="payFrom" class="field" :aria-label="t.paidFrom" @keydown.enter.prevent="pay(r.id)">
                <option v-for="a in page.accounts" :key="a.id" :value="a.id">{{ a.name }}</option>
              </select>
              <button class="quiet" @click="pay(r.id)">{{ t.paid }}</button>
            </template>
            <button v-else-if="r.kind === 'bill'" class="quiet" :aria-label="`${t.paid}: ${r.name}`" @click="askPaying(r.id)">{{ t.paid }}</button>
            <template v-else>{{ r.kind === 'set_aside' ? t.setAside : '' }}</template>
          </span>
          <span role="cell" class="money out">{{ r.out }}</span>
          <span role="cell" class="money in"><b v-if="r.short" class="tag short">{{ t.shortHere }}</b></span>
          <span role="cell" class="money bal" :class="{ short: r.short }">{{ r.balance.text }}</span>
        </div>
        </template>
        <p v-if="!page.ahead.length" class="line row hint"><span /><span class="wide">{{ t.noBills }}</span></p>
      </div>
      <p v-if="away && said && !open" class="away">
        {{ said }}
        <button v-if="undoable" type="button" class="quiet" @click="undo">{{ t.undo }}</button>
      </p>
    </main>

    <BalanceCheck v-if="checking" class="over" :accounts="page.accounts" :problem="problem" :save="saveCheck" @close="closeOver" />
    <BackupPage v-if="over === 'backup'" class="over" mode="page" :last="page.last_copy" @saved="copySaved" @restored="restored" @close="closeOver" />

    <AccountsPage
      v-if="over === 'accounts'" class="over" :page="page" :problem="problem" :said="said" :undoable="!!undoable" :run="quietly"
      @undo="undo" @clear="problem = said = ''" @close="closeOver"
    />

    <footer class="gutter" :class="{ brief: over }">
      <div class="total">
        <strong class="date" :title="t.payday(day(page.payday, { week: true }))">{{ day(page.payday) }}</strong>
        <div class="words">
          <h1>{{ page.left.negative ? t.shortBy : t.left }}</h1>
          <p v-if="page.payday_overdue">{{ page.payday === today() ? t.paydayToday : t.paydayLate(day(page.payday)) }}</p>
          <p v-if="page.short" class="short">{{ page.short.name ? t.runsOut(day(page.short.day), page.short.name) : t.alreadyOut }}</p>
          <p v-if="page.date_warning">{{ t.dateWarning }}</p>
          <p v-else-if="stale">{{ stale }}</p>
        </div>
        <div class="sum" aria-live="polite">
          <p class="answer money" :class="{ short: page.left.negative, long: page.left.text.length > 12 }">{{ page.left.negative ? '-' : '' }}₱{{ page.left.text.replace('-', '') }}</p>
          <p v-if="!page.left.negative && !page.payday_overdue" class="perday money"><strong>₱{{ page.per_day.text }}</strong> {{ t.aDay(page.days) }}</p>
        </div>
        <p v-if="!over" class="tools">
          <button ref="checkButton" class="quiet" @click="openCheck">{{ t.check.open }}</button>
          <button ref="accountsButton" class="quiet" @click="cover('accounts')">{{ t.accounts.open }}</button>
          <button ref="backupButton" class="quiet" @click="cover('backup')">{{ backupLabel }}</button>
        </p>
      </div>
    </footer>
  </div>
</template>

<style scoped>
.book {
  --move: max(7rem, var(--w-move));
  --cols: 5.25rem minmax(8rem, 1fr) minmax(8rem, 13rem) var(--move) var(--move) max(8.5rem, var(--w-balance));
  height: 100%;
  display: grid;
  grid-template-rows: auto minmax(0, 1fr) auto;
}
.gutter {
  scrollbar-gutter: stable;
  padding-inline: var(--margin);
}
.line {
  display: grid;
  grid-template-columns: var(--cols);
  column-gap: var(--s4);
  align-items: center;
}
.heads {
  overflow-y: hidden;
  padding-block: var(--s2);
  color: var(--ink-soft);
  border-bottom: var(--line-ink) solid var(--rule-ink);
}
.heads > span {
  font: var(--strong) var(--text-small) / 1.2 var(--font-narrow);
}
.pages {
  position: relative;
  overflow-y: auto;
  overflow-anchor: none;
  display: flex;
  flex-direction: column;
}
.pages:focus {
  outline: none;
}
/* Unused lines above a new ledger stay ruled, like any fresh page. */
.filler {
  flex: 1;
  background: repeating-linear-gradient(to top, var(--rule) 0 var(--line), transparent var(--line) var(--row));
}
/* The pad's printed money columns. */
.filler > *,
.row > .out,
.row > .in,
.row > .bal {
  align-self: stretch;
  line-height: calc(var(--row) - var(--line));
  border-left: var(--line) solid var(--rule);
}
.filler > .out {
  grid-area: 1 / 4;
}
.filler > .in {
  grid-area: 1 / 5;
}
.filler > .bal {
  grid-area: 1 / 6;
}
.forward > span {
  line-height: calc(var(--row) - 3px) !important;
}
.have > .in,
.have > .bal {
  border-color: transparent !important;
}
.slim {
  display: none;
}
.probe {
  position: absolute;
  visibility: hidden;
  height: var(--row);
}
.past {
  position: relative;
  flex: none;
}
.row {
  height: var(--row);
  border-bottom: var(--line) solid var(--rule);
}
.past .row {
  position: absolute;
  inset-inline: 0;
}
.date {
  white-space: nowrap;
}
.what,
.acct {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.date,
.acct,
.soft {
  color: var(--ink-soft);
}
strong.date {
  color: var(--ink);
}
.forward {
  color: var(--ink-soft);
  border-bottom: 3px double var(--rule-ink);
}
.now {
  background: var(--paper-lit);
  margin-inline: calc(-1 * var(--margin));
  padding-inline: var(--margin);
  border-block: var(--line) solid var(--rule-field);
}
.now[inert] > * {
  opacity: 0.4;
}
.away {
  position: sticky;
  bottom: 0;
  display: flex;
  align-items: center;
  gap: var(--s2);
  min-height: var(--row);
  margin: 0 calc(-1 * var(--margin));
  padding-inline: var(--margin);
  background: var(--paper-lit);
  border-top: var(--line) solid var(--rule-field);
}
.have {
  border: 0;
  height: auto;
  min-height: var(--row);
}
.write {
  padding-block: var(--s1);
}
.w-kind { grid-area: 1 / 1; padding: 0 0 0 var(--s1); }
.w-note { grid-area: 1 / 2; }
.w-acct { grid-area: 1 / 3; }
.w-amount { grid-area: 1 / 4 / 2 / 6; font-size: var(--text-large); font-weight: var(--strong); }
.w-save { grid-area: 1 / 6; }
.message {
  grid-column: 3 / 5;
  margin: 0;
  display: flex;
  align-items: center;
  gap: var(--s2);
}
.wrong {
  font-weight: var(--strong);
}
/* What has not happened yet is pencilled in: softer ink on dotted lines. */
.coming,
.hint {
  color: var(--ink-soft);
  border-bottom-style: dotted;
  border-bottom-color: var(--rule-field);
}
.coming .bal {
  color: var(--ink);
}
.coming .short {
  color: var(--short);
}
.tag {
  margin-right: var(--s2);
  font: var(--strong) var(--text-small) / 1 var(--font-narrow);
}
.tag {
  color: var(--ink);
}
.act {
  overflow: visible;
  display: flex;
  gap: var(--s1);
}
.act > .quiet:first-child {
  margin-left: calc(-1 * var(--s2));
}
.hint {
  margin: 0;
}
.wide {
  grid-column: 2 / -1;
}
footer {
  overflow-y: hidden;
  padding-block: var(--s3) var(--s4);
  border-top: var(--line-ink) solid var(--rule-ink);
}
.heads {
  grid-row: 1;
}
.pages {
  grid-row: 2;
}
.caught {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--s2) var(--s4);
  margin-inline: calc(-1 * var(--s3));
  padding: var(--s3);
  background: var(--paper-lit);
  border: var(--line-ink) solid var(--rule-ink);
  border-radius: var(--corner);
}
.caught p {
  width: 100%;
  margin: 0;
}
.caught button {
  height: auto;
  min-height: var(--control);
  text-align: left;
}
.over {
  grid-row: 1 / 3;
}
footer {
  grid-row: 3;
}
.sum {
  display: contents;
}
.total {
  display: grid;
  grid-template-columns: 5.25rem minmax(0, 1fr) auto;
  column-gap: var(--s4);
  align-items: first baseline;
}
.total p,
.total h1 {
  margin: 0;
}
h1 {
  font-size: var(--text-large);
  font-weight: var(--strong);
}
.tools {
  grid-area: 2 / 2;
  margin-left: calc(-1 * var(--s2)) !important;
  font-size: var(--text-small);
}
.answer {
  font-size: var(--text-answer);
  font-weight: var(--strong);
  line-height: 1.1;
  letter-spacing: -0.02em;
  border-bottom: 6px double var(--rule-ink);
}
.answer.long {
  font-size: calc(var(--text-answer) * 0.65);
}
.perday {
  grid-area: 2 / 3;
  padding-top: var(--s1);
}
.perday strong {
  font-size: var(--text-large);
}
.fresh {
  animation: write var(--settle) var(--ease);
}
@keyframes write {
  from {
    background: var(--paper-lit);
  }
}
/* A line that can be opened. The words are the button; the whole line is the target. */
.can {
  cursor: pointer;
}
.can:hover {
  background: var(--paper-press);
}
.name {
  max-width: 100%;
  padding: 0;
  background: none;
  border: 0;
  text-align: left;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  vertical-align: bottom;
  cursor: pointer;
}
.what:has(.name:focus-visible) {
  overflow: visible;
}
.over-row {
  position: absolute;
  inset-inline: 0;
  z-index: 1;
}
.two {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 4.5rem;
  gap: var(--s1);
}
/* Narrow, or very large text: date, entry, one amount, balance. */
@container app (max-width: 47.5rem) {
  .book {
    --cols: 3.5rem minmax(0, 1fr) max(5.25rem, var(--w-move)) max(6rem, var(--w-balance));
  }
  .line {
    column-gap: var(--s2);
  }
  .full,
  .heads .in,
  .heads .acct,
  .past .acct,
  .past .moved .in,
  .have .what {
    display: none;
  }
  .slim {
    display: inline;
  }
  .filler > .in,
  .forward .in,
  .forward .out {
    display: none;
  }
  .filler > .out {
    grid-area: 1 / 3;
  }
  .filler > .bal {
    grid-area: 1 / 4;
  }
  .forward .what {
    grid-column: 2 / 4;
  }
  .out,
  .in {
    grid-area: 1 / 3;
  }
  .bal {
    grid-area: 1 / 4;
  }
  .past .in:not(:empty)::before {
    content: '+';
  }
  .ahead .in:empty {
    display: none;
  }
  .have .in {
    grid-area: 1 / 2 / 2 / 4;
  }
  .message {
    grid-area: 2 / 1 / 3 / -1;
  }
  .write {
    grid-template-columns: 2fr 3fr 2fr;
    row-gap: var(--s1);
  }
  .w-amount { grid-area: 1 / 1 / 2 / 3; }
  .w-save { grid-area: 1 / 3; }
  .w-note { grid-area: 2 / 1 / 3 / 4; }
  .w-kind { grid-area: 3 / 1; }
  .w-acct { grid-area: 3 / 2 / 4 / 4; }
  .coming {
    height: auto;
    min-height: var(--row);
  }
  .coming .act {
    grid-area: 2 / 2 / 3 / -1;
  }
  .coming .in {
    grid-area: 2 / 4;
    border: 0;
  }
  .caught {
    margin-inline: 0;
  }
  footer {
    padding-block: var(--s2) var(--s1);
  }
  .total {
    grid-template-columns: 3.5rem auto minmax(0, 1fr);
    column-gap: var(--s2);
  }
  .words {
    grid-area: 1 / 2 / 2 / 4;
  }
  .tools {
    grid-area: 4 / 1 / 5 / 4;
  }
  .perday {
    grid-area: 3 / 1 / 4 / 4;
    white-space: normal;
  }
  .answer {
    grid-area: 2 / 1 / 3 / 4;
    font-size: calc(var(--text-answer) * 0.8);
  }
  .answer.long {
    font-size: calc(var(--text-answer) * 0.55);
  }
  .brief .words p,
  .brief .perday {
    display: none;
  }
  .brief .answer {
    font-size: var(--text-large);
  }
}
</style>
