<script setup lang="ts">
import { computed, nextTick, onMounted, ref } from 'vue'
import type { AccountView, AheadRow, Entry } from './core'
import { t, today } from './words'

/** Opens one line of the ledger to be changed, right where it is written. */
const props = defineProps<{ entry?: Entry; bill?: AheadRow; accounts: AccountView[]; problem: string }>()
const emit = defineEmits<{ save: [command: string, args: Record<string, unknown>]; remove: []; close: []; check: [] }>()

const e = props.entry
const kind = e?.kind ?? 'bill'
const unlisted = kind === 'unlisted_out' || kind === 'unlisted_in'
const form = ref({
  day: e?.day ?? props.bill!.day,
  note: e?.note ?? props.bill!.name,
  account: e?.from ?? e?.to ?? 0,
  to: e?.to ?? 0,
  amount: e?.amount ?? props.bill!.out,
  fee: e?.fee ?? '',
  was: 0,
})
const options = computed(() => [...props.accounts.map((a) => [a.id, a.name] as const), ...(e?.others ?? [])])
const box = ref<HTMLElement>()
onMounted(async () => {
  await nextTick()
  const find = (q: string) => box.value?.querySelector<HTMLInputElement>(q)
  const first = find('.bills input:checked') ?? find('.w-amount') ?? find('button')
  first?.focus({ preventScroll: true })
  if (first?.matches('.w-amount')) first.select()
  box.value?.scrollIntoView({ block: 'nearest' })
})
function save() {
  const { day, note, account, to, amount, fee, was } = form.value
  if (kind === 'opening') emit('check')
  else if (kind === 'bill') emit('save', 'change_bill', { id: props.bill!.id, amount, note, due: day })
  else if (unlisted) emit('save', 'explain', { id: e!.id, amount, note, bill: was || null })
  else emit('save', 'change_entry', { id: e!.id, changed: { day, amount, note, account, to: kind === 'transfer' ? to : null, fee } })
}
</script>

<template>
  <form ref="box" class="editor" novalidate role="group" :aria-label="t.edit.open(form.note || '')" @submit.prevent="save" @keydown.esc.stop="emit('close')">
    <p v-if="kind === 'opening'" class="full">{{ t.edit.opening }}</p>
    <template v-else-if="unlisted">
      <p class="full">{{ t.edit.unlisted(e!.amount) }}</p>
      <div v-if="e!.bills.length" class="full bills">
        <label v-for="[id, name, amount] in e!.bills" :key="id"><input v-model="form.was" type="radio" name="was" :value="id" /> {{ name }}, ₱{{ amount }}</label>
        <label><input v-model="form.was" type="radio" name="was" :value="0" /> {{ t.edit.other }}</label>
      </div>
    </template>
    <label v-if="!unlisted && kind !== 'opening'" class="f-day"><span>{{ kind === 'bill' ? t.due : t.date }}</span>
      <input v-model="form.day" class="field" type="date" :max="kind === 'bill' ? undefined : today()" required />
    </label>
    <template v-if="kind === 'transfer'">
      <label class="f-note"><span>{{ t.fromLabel }}</span><select v-model="form.account" class="field"><option v-for="[id, name] in options" :key="id" :value="id">{{ name }}</option></select></label>
      <label class="f-acct"><span>{{ t.toLabel }}</span><select v-model="form.to" class="field"><option v-for="[id, name] in options" :key="id" :value="id">{{ name }}</option></select></label>
      <label class="f-fee"><span>{{ t.fee }}</span><input v-model="form.fee" class="field money" inputmode="decimal" autocomplete="off" maxlength="24" /></label>
    </template>
    <template v-else-if="kind !== 'opening' && !form.was">
      <label class="f-note" :class="{ long: kind === 'bill' || unlisted }"><span>{{ t.entry }}</span><input v-model="form.note" class="field" autocomplete="off" maxlength="120" /></label>
      <label v-if="kind !== 'bill' && !unlisted" class="f-acct"><span>{{ t.account }}</span><select v-model="form.account" class="field"><option v-for="[id, name] in options" :key="id" :value="id">{{ name }}</option></select></label>
    </template>
    <label v-if="kind !== 'opening' && !form.was" class="f-amount"><span>{{ t.amount }}</span>
      <input v-model="form.amount" class="field money w-amount" inputmode="decimal" autocomplete="off" maxlength="24" :aria-invalid="!!problem" />
    </label>
    <div class="full go">
      <button class="main">{{ kind === 'opening' ? t.check.open : unlisted ? t.edit.name : t.edit.save }}</button>
      <button v-if="!unlisted && kind !== 'opening'" type="button" class="quiet" @click="emit('remove')">{{ t.edit.remove }}</button>
      <button type="button" class="quiet" @click="emit('close')">{{ t.cancel }}</button>
      <strong role="alert">{{ problem }}</strong>
    </div>
  </form>
</template>

<style scoped>
.editor {
  display: grid;
  grid-template-columns: 9.5rem minmax(0, 1fr) 11rem 6rem 9rem;
  gap: var(--s2) var(--s3);
  align-items: end;
  padding: var(--s3);
  margin-inline: calc(-1 * var(--s3));
  background: var(--paper-lit);
  border: var(--line-ink) solid var(--rule-ink);
  border-radius: var(--corner);
}
label > span {
  display: block;
  margin-bottom: var(--s1);
  font: var(--strong) var(--text-small) / 1.2 var(--font-narrow);
  color: var(--ink-soft);
}
p {
  margin: 0;
}
.full {
  grid-column: 1 / -1;
}
.f-note {
  grid-column: 2;
}
.f-note.long {
  grid-column-end: 5;
}
.f-acct {
  grid-column: 3;
}
.f-acct:not(:has(+ .f-fee)) {
  grid-column-end: 5;
}
.f-amount {
  grid-column: 5;
}
p + .f-note,
.bills + .f-note {
  grid-column-start: 1;
}
.bills {
  display: flex;
  flex-wrap: wrap;
  gap: 0 var(--s6);
}
.bills label {
  display: flex;
  align-items: center;
  gap: var(--s2);
  min-height: 2rem;
}
.bills input {
  flex: none;
  width: 1.125rem;
  height: 1.125rem;
  margin: 0;
}
.go {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--s2) var(--s4);
}
@container app (max-width: 47.5rem) {
  .editor {
    grid-template-columns: 1fr 1fr;
    margin-inline: 0;
  }
  .f-day,
  .f-note,
  .f-note.long,
  .f-acct,
  .f-acct:not(:has(+ .f-fee)),
  .f-fee,
  .f-amount {
    grid-column: auto;
  }
  .f-note.long {
    grid-column: 1 / -1;
  }
}
</style>
