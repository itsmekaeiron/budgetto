<script setup lang="ts">
import { nextTick, onMounted, ref } from 'vue'
import type { AccountView, Payday, Ready } from './core'
import PaydayChoice from './PaydayChoice.vue'
import { day, lang, setLang, t, today, type Lang } from './words'

const props = defineProps<{
  page: Ready; problem: string; said: string; undoable: boolean
  run: (command: string, args: Record<string, unknown>, message: string) => Promise<boolean>
}>()
const emit = defineEmits<{ close: []; undo: []; clear: [] }>()

/** What is open: an account, the form for a new one, or the payday. One at a time. */
const open = ref<number | 'new' | 'payday'>()
const name = ref('')
const removing = ref(false)
const fresh = ref({ name: '', kind: 'bank', amount: '' })
const payday = ref<Payday>({ ...props.page.schedule })
const paid = ref(false)
const next = ref('')
const box = ref<HTMLElement>()
const focus = (q: string) => nextTick(() => box.value?.querySelector<HTMLElement>(q)?.focus())
onMounted(() => focus('.name'))

function show(what: number | 'new' | 'payday') {
  open.value = what
  emit('clear')
}
function openAccount(a: AccountView) {
  name.value = a.name
  show(a.id)
  nextTick(() => box.value?.querySelector<HTMLInputElement>('.editor input')?.select())
}
function openPayday() {
  payday.value = { ...props.page.schedule, day: props.page.schedule.day ?? 30 }
  // Recorded today already means today's payday is over.
  paid.value = props.page.past.some((r) => r.kind === 'salary' && r.day === today())
  show('payday')
  focus('.editor input:checked')
}
/** Goes back to the button that opened it. */
function close() {
  if (open.value === undefined) return emit('close')
  const from = open.value
  open.value = undefined
  emit('clear')
  back(from)
}
const back = (from: number | 'new' | 'payday') => focus(typeof from === 'number' && props.page.accounts.some((a) => a.id === from) ? `[data-id="${from}"]` : from === 'payday' ? '.payday-change' : '.add')
async function save(command: string, args: Record<string, unknown>, message: string) {
  const from = open.value!
  removing.value = command === 'remove_account'
  if (!(await props.run(command, args, message))) return
  open.value = undefined
  if (from === 'new') fresh.value = { name: '', kind: 'bank', amount: '' }
  back(from)
}
function savePayday() {
  if (next.value) save('change_payday', { payday: payday.value, paidToday: paid.value && next.value === today() }, t.value.accounts.paydaySaved)
}
const rule = (p: Payday) => (p.rule === 'monthly' ? t.value.accounts.monthly(p.day!) : t.value.rules[p.rule as keyof typeof t.value.rules])
function keys(e: KeyboardEvent) {
  if ((e.ctrlKey || e.metaKey) && e.key === 'z' && open.value === undefined && props.undoable) {
    e.preventDefault()
    emit('undo')
  }
}
</script>

<template>
  <main ref="box" class="accounts" @keydown.esc="close" @keydown="keys">
    <div class="sheet">
      <div class="top">
        <h2>{{ t.accounts.title }}</h2>
        <button class="quiet" @click="emit('close')">{{ t.accounts.close }}</button>
      </div>
      <ul class="list">
        <li v-for="a in page.accounts" :key="a.id">
          <form v-if="open === a.id" class="editor" novalidate @submit.prevent="save('rename_account', { id: a.id, name }, t.accounts.renamed)">
            <label class="wide"><span>{{ t.accounts.name }}</span><input v-model="name" class="field" autocomplete="off" maxlength="40" :aria-invalid="!!problem && !removing" /></label>
            <div class="wide go">
              <button class="main">{{ t.accounts.rename }}</button>
              <button type="button" class="quiet" @click="save('remove_account', { id: a.id }, t.accounts.removed)">{{ t.accounts.remove }}</button>
              <button type="button" class="quiet" @click="close">{{ t.cancel }}</button>
              <strong role="alert">{{ problem }}</strong>
            </div>
          </form>
          <button v-else class="row name" :data-id="a.id" :aria-label="`${t.edit.open(a.name)}, ₱${a.balance.text}`" @click="openAccount(a)">
            <span class="who">{{ a.name }}</span>
            <span class="soft when">{{ a.checked && t.accounts.checked(day(a.checked)) }}</span>
            <span class="money" :class="{ short: a.balance.negative }">{{ a.balance.text }}</span>
          </button>
        </li>
      </ul>
      <p class="row sum"><span>{{ t.accounts.total }}</span><span class="money" :class="{ short: page.now.negative }">₱{{ page.now.text }}</span></p>

      <form v-if="open === 'new'" class="editor" novalidate @submit.prevent="save('add_account', { account: fresh }, t.accounts.added)">
        <label><span>{{ t.accounts.name }}</span><input v-model="fresh.name" class="field" autocomplete="off" maxlength="40" /></label>
        <label><span>{{ t.accounts.type }}</span><select v-model="fresh.kind" class="field"><option v-for="(text, key) in t.accounts.kinds" :key="key" :value="key">{{ text }}</option></select></label>
        <label><span>{{ t.accounts.now }}</span><input v-model="fresh.amount" class="field money" inputmode="decimal" autocomplete="off" maxlength="24" placeholder="0.00" /></label>
        <p class="wide soft">{{ t.accounts.hint }}</p>
        <div class="wide go">
          <button class="main">{{ t.accounts.save }}</button>
          <button type="button" class="quiet" @click="close">{{ t.cancel }}</button>
          <strong role="alert">{{ problem }}</strong>
        </div>
      </form>
      <button v-else class="quiet add" @click="show('new'), focus('.editor input')">{{ t.accounts.add }}</button>
      <p class="message" role="status">
        <template v-if="open === undefined && (problem || said)">{{ problem || said }} <button v-if="undoable && !problem" class="quiet" @click="emit('undo')">{{ t.undo }}</button></template>
      </p>

      <h2>{{ t.accounts.payday }}</h2>
      <form v-if="open === 'payday'" class="editor plain" novalidate @submit.prevent="savePayday">
        <PaydayChoice v-model:payday="payday" v-model:paid="paid" v-model:next="next" :paid-label="t.accounts.paidToday" />
        <div class="go">
          <button class="main">{{ t.accounts.savePayday }}</button>
          <button type="button" class="quiet" @click="close">{{ t.cancel }}</button>
          <strong role="alert">{{ problem || (next ? '' : t.errors.bad_date) }}</strong>
        </div>
      </form>
      <template v-else>
        <p>{{ rule(page.schedule) }}. {{ t.next(day(page.payday, { week: true })) }}</p>
        <button class="quiet payday-change" @click="openPayday">{{ t.accounts.change }}</button>
      </template>

      <fieldset>
        <legend>{{ t.accounts.language }}</legend>
        <label v-for="[key, text] in [['en', 'English'], ['fil', 'Filipino']] as [Lang, string][]" :key="key"><input type="radio" name="lang" :checked="lang === key" @change="setLang(key)" /> {{ text }}</label>
      </fieldset>
    </div>
  </main>
</template>

<style scoped>
.accounts {
  overflow-y: auto;
  scrollbar-gutter: stable;
  padding: var(--s6) var(--margin);
}
.sheet {
  max-width: 40rem;
}
.top {
  display: flex;
  justify-content: space-between;
  align-items: baseline;
}
.top .quiet {
  margin-right: calc(-1 * var(--s2));
}
h2,
legend {
  margin: 0 0 var(--s1);
  padding: 0;
  font-size: var(--text-large);
  font-weight: var(--strong);
}
p {
  margin: 0;
}
.soft {
  color: var(--ink-soft);
}
.list {
  list-style: none;
  margin: 0;
  padding: 0;
  border-top: var(--line-ink) solid var(--rule-ink);
}
.list li {
  border-bottom: var(--line) solid var(--rule);
}
.row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto minmax(8rem, auto);
  gap: 0 var(--s4);
  align-items: center;
  width: 100%;
  min-height: var(--row);
  padding: 0;
}
.name {
  background: none;
  border: 0;
  text-align: left;
  cursor: pointer;
}
.name:hover {
  background: var(--paper-press);
}
.who {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.name:hover .who,
.name:focus-visible .who {
  text-decoration: underline;
}
.sum {
  grid-template-columns: 1fr auto;
  border-bottom: 6px double var(--rule-ink);
  font-weight: var(--strong);
}
.editor {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 8rem 9rem;
  gap: var(--s2) var(--s3);
  align-items: end;
  margin: var(--s3) 0;
  padding: var(--s3);
  background: var(--paper-lit);
  border: var(--line-ink) solid var(--rule-ink);
  border-radius: var(--corner);
}
.editor.plain {
  display: block;
}
.editor label > span {
  display: block;
  margin-bottom: var(--s1);
  font: var(--strong) var(--text-small) / 1.2 var(--font-narrow);
  color: var(--ink-soft);
}
.wide {
  grid-column: 1 / -1;
}
.go {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--s2) var(--s4);
}
.plain .go {
  margin-top: var(--s3);
}
.add,
.payday-change {
  margin: var(--s2) 0 0 calc(-1 * var(--s2));
}
.message {
  min-height: 2rem;
  margin: var(--s1) 0 var(--s4);
}
fieldset {
  display: flex;
  flex-wrap: wrap;
  gap: 0 var(--s6);
  margin: var(--s8) 0 0;
  padding: 0;
  border: 0;
}
fieldset label {
  display: flex;
  align-items: center;
  gap: var(--s2);
  min-height: var(--row);
}
fieldset input {
  width: 1.125rem;
  height: 1.125rem;
}
@container app (max-width: 47.5rem) {
  .editor {
    grid-template-columns: 1fr 1fr;
  }
  .editor > label:first-child {
    grid-column: 1 / -1;
  }
  .name {
    grid-template-columns: minmax(0, 1fr) auto;
    padding-block: var(--s1);
  }
  .when {
    grid-row: 2;
    grid-column: 1;
    font-size: var(--text-small);
  }
}
</style>
