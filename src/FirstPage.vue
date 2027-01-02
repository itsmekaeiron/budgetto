<script setup lang="ts">
import { nextTick, onMounted, ref } from 'vue'
import { call, dropTyped, keepTyped, type Page, type Payday } from './core'
import PaydayChoice from './PaydayChoice.vue'
import { lang, setLang, t, today } from './words'

const emit = defineEmits<{ done: [Page]; find: [] }>()
const rows = ref<{ name: string; kind: string; amount: string; fixed: boolean }[]>([
  { name: 'Cash', kind: 'cash', amount: '', fixed: true },
  { name: 'GCash', kind: 'ewallet', amount: '', fixed: true },
  { name: 'Maya', kind: 'ewallet', amount: '', fixed: true },
  { name: '', kind: 'bank', amount: '', fixed: false },
])
const payday = ref<Payday>({ rule: '15_last', from: null, day: 30, shift: 'earlier' })
const paidToday = ref(false)
keepTyped('setup', rows)
const next = ref('')
const problem = ref('')
const badRow = ref(-1)
const firstBox = ref<HTMLInputElement[]>()

onMounted(async () => {
  await nextTick()
  firstBox.value?.[0]?.focus()
})

async function begin() {
  badRow.value = -1
  const accounts = rows.value.filter((r) => r.amount.trim()).map((r) => ({ name: r.name.trim() || t.value.bank, kind: r.kind, amount: r.amount }))
  if (!accounts.length) {
    problem.value = t.value.needOne
    return firstBox.value?.[0]?.focus()
  }
  if (!next.value) return (problem.value = t.value.errors.bad_date)
  try {
    const page = await call('set_up', { accounts, payday: payday.value, paidToday: paidToday.value && next.value === today() })
    dropTyped('setup')
    emit('done', page)
  } catch (e) {
    problem.value = t.value.errors[String(e)] ?? t.value.errors.other
  }
}
</script>

<template>
  <main class="start">
    <form @submit.prevent="begin">
      <h1>{{ t.startTitle }}</h1>
      <p class="soft">{{ t.startHint }}</p>
      <div class="sheet">
        <div v-for="(r, i) in rows" :key="i" class="account">
          <label v-if="r.fixed" :for="`a${i}`">{{ r.name }}</label>
          <input v-else v-model="r.name" class="field" maxlength="40" :placeholder="t.bankHint" :aria-label="t.accountName" />
          <input :id="`a${i}`" ref="firstBox" v-model="r.amount" class="field money" inputmode="decimal" autocomplete="off" maxlength="24" placeholder="0.00" :aria-label="`${r.name || t.bank}, ${t.amount}`" @input="problem = ''" />
        </div>
      </div>

      <fieldset>
        <legend>{{ t.paydayQ }}</legend>
        <PaydayChoice v-model:payday="payday" v-model:paid="paidToday" v-model:next="next" :paid-label="t.paidToday" />
      </fieldset>

      <div class="go">
        <button class="main">{{ t.begin }}</button>
        <button type="button" class="quiet" @click="setLang(lang === 'en' ? 'fil' : 'en')">{{ lang === 'en' ? 'Filipino' : 'English' }}</button>
      </div>
      <p class="problem" role="alert">{{ problem }}</p>
      <button type="button" class="quiet find" @click="emit('find')">{{ t.copy.first }}</button>
    </form>
  </main>
</template>

<style scoped>
.find {
  margin-left: calc(-1 * var(--s2));
}
.start {
  height: 100%;
  overflow-y: auto;
  padding: var(--s8) var(--margin);
}
form {
  max-width: 32rem;
  margin: 0 auto;
}
h1,
legend {
  font-size: var(--text-large);
  font-weight: var(--strong);
  margin: 0;
  padding: 0;
}
.soft {
  color: var(--ink-soft);
  margin: var(--s1) 0 var(--s4);
}
.sheet {
  border-top: var(--line-ink) solid var(--rule-ink);
  border-bottom: 6px double var(--rule-ink);
}
.account {
  display: grid;
  grid-template-columns: 1fr 11rem;
  gap: var(--s4);
  align-items: center;
  min-height: 3rem;
  border-bottom: var(--line) solid var(--rule);
}
.account:last-child {
  border: 0;
}
fieldset {
  border: 0;
  margin: var(--s8) 0 0;
  padding: 0;
}
.problem {
  font-weight: var(--strong);
}
.go {
  display: flex;
  gap: var(--s4);
  align-items: center;
  margin-top: var(--s6);
}
</style>
