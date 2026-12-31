<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from 'vue'
import { call, dropTyped, keepTyped, type AccountView, type Ask, type Finding, type Real } from './core'
import { day, lang, setLang, t, today } from './words'

const props = defineProps<{ accounts: AccountView[]; problem: string; save: (reals: Real[]) => Promise<boolean> }>()
const emit = defineEmits<{ close: [] }>()

// Kept if this closes halfway, but only today: last week's balances are wrong now.
const draft = ref({ day: today(), rows: {} as Record<number, Real> })
keepTyped('check', draft)
if (draft.value.day !== today()) draft.value = { day: today(), rows: {} }
const typed = computed(() => draft.value.rows)
for (const a of props.accounts) typed.value[a.id] ??= { account: a.id, actual: '', paid: [], salary: false, moved: null }
const filled = computed(() => props.accounts.map((a) => typed.value[a.id]).filter((r) => r.actual.trim()))

const found = ref(new Map<number, Finding>())
let asked = 0
watch(
  filled,
  async (reals) => {
    const mine = ++asked
    const list = reals.length ? await call<Finding[]>('look_into', { reals }).catch(() => []) : []
    // A slower answer to an older amount must not replace a newer one.
    if (mine === asked) found.value = new Map(list.map((f) => [f.account, f]))
  },
  { deep: true, immediate: true },
)

function answer(account: number, ask: Ask) {
  const r = typed.value[account]
  if (ask.kind === 'salary') r.salary = !ask.yes
  else if (ask.kind === 'bill') r.paid = ask.yes ? r.paid.filter((id) => id !== ask.id) : [...r.paid, ask.id]
  else r.moved = ask.yes ? null : ask.id
}

const form = ref<HTMLFormElement>()
const own = ref('')
const boxes = () => [...form.value!.querySelectorAll<HTMLInputElement>('.real')]
onMounted(async () => {
  await nextTick()
  boxes()[0]?.focus()
})
/** Enter goes to the next account, and saves from the last one. */
function next(e: Event) {
  const all = boxes()
  const after = all[all.indexOf(e.target as HTMLInputElement) + 1]
  if (after) after.focus()
  else submit()
}
async function submit() {
  own.value = ''
  if (!filled.value.length) {
    own.value = t.value.check.needOne
    return boxes()[0]?.focus()
  }
  // Point at the first amount that cannot be read.
  // Asked afresh, because the shown findings may still be a keystroke behind.
  const read = await call<Finding[]>('look_into', { reals: filled.value }).catch(() => null)
  const bad = read && filled.value.find((r) => !read.some((f) => f.account === r.account))
  if (bad) {
    own.value = t.value.errors.bad_amount
    return document.getElementById(`real-${bad.account}`)?.focus()
  }
  if (await props.save(filled.value)) {
    dropTyped('check')
    emit('close')
  }
}
const isBad = (id: number) => !!own.value && !!typed.value[id].actual.trim() && !found.value.has(id)
</script>

<template>
  <main class="check" @keydown.esc="emit('close')">
    <form ref="form" @submit.prevent="submit">
      <h2>{{ t.check.title }}</h2>
      <p class="soft">{{ t.check.hint }}</p>
      <div class="heads row" aria-hidden="true">
        <span>{{ t.check.last }}</span><span>{{ t.account }}</span><span class="money">{{ t.check.listed }}</span>
        <span class="money">{{ t.check.real }}</span><span class="money gap">{{ t.check.gap }}</span>
      </div>
      <div v-for="a in accounts" :key="a.id" class="account" role="group" :aria-label="a.name">
        <div class="row">
          <span class="soft last">{{ a.checked && day(a.checked) }}</span>
          <label :for="`real-${a.id}`" class="name">{{ a.name }}</label>
          <span class="money listed" :class="{ short: a.balance.negative }">{{ a.balance.text }}</span>
          <input
            :id="`real-${a.id}`" v-model="typed[a.id].actual" class="field money real" inputmode="decimal" autocomplete="off" maxlength="24"
            :aria-label="`${a.name}, ${t.check.real}`" :aria-invalid="isBad(a.id)" @input="own = ''" @keydown.enter.prevent="next"
          />
          <span class="money gap">
            <template v-if="found.get(a.id)">{{ found.get(a.id)!.difference.text === '0.00' ? t.check.matches : (found.get(a.id)!.difference.negative ? '' : '+') + found.get(a.id)!.difference.text }}</template>
          </span>
        </div>
        <div v-if="found.get(a.id)?.asks.length || found.get(a.id)?.unlisted" class="why" role="status">
          <label v-for="q in found.get(a.id)!.asks" :key="q.kind + q.id" class="ask">
            <input type="checkbox" :checked="q.yes" @change="answer(a.id, q)" /> {{ t.check.asks[q.kind](q.name, q.amount) }}
          </label>
          <p v-if="found.get(a.id)!.unlisted" class="soft">
            {{ found.get(a.id)!.unlisted!.negative ? t.check.out(found.get(a.id)!.unlisted!.text.replace('-', '')) : t.check.in(found.get(a.id)!.unlisted!.text) }}
          </p>
        </div>
      </div>
      <div class="go">
        <button class="main">{{ t.check.save }}</button>
        <button type="button" class="quiet" @click="emit('close')">{{ t.cancel }}</button>
        <strong role="alert">{{ own || problem }}</strong>
        <button type="button" class="quiet lang" :lang="lang === 'en' ? 'fil' : 'en'" @click="setLang(lang === 'en' ? 'fil' : 'en')">{{ lang === 'en' ? 'Filipino' : 'English' }}</button>
      </div>
    </form>
  </main>
</template>

<style scoped>
.check {
  overflow-y: auto;
  scrollbar-gutter: stable;
  padding: var(--s6) var(--margin);
}
h2 {
  margin: 0;
  font-size: var(--text-large);
  font-weight: var(--strong);
}
p {
  margin: 0;
}
.soft {
  color: var(--ink-soft);
}
.row {
  display: grid;
  grid-template-columns: 5.25rem minmax(6rem, 1fr) minmax(7rem, auto) 10rem 8.5rem;
  column-gap: var(--s4);
  align-items: center;
}
.heads {
  margin-top: var(--s4);
  padding-block: var(--s2);
  color: var(--ink-soft);
  font: var(--strong) var(--text-small) / 1.2 var(--font-narrow);
  border-bottom: var(--line-ink) solid var(--rule-ink);
}
.account {
  border-bottom: var(--line) solid var(--rule);
}
.account .row {
  min-height: 3rem;
}
.name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.why {
  padding: 0 0 var(--s3) calc(5.25rem + var(--s4));
}
.ask {
  display: flex;
  align-items: center;
  gap: var(--s2);
  min-height: 2rem;
}
.ask input {
  flex: none;
  width: 1.125rem;
  height: 1.125rem;
}
.go {
  display: flex;
  flex-wrap: wrap;
  gap: var(--s2) var(--s4);
  align-items: center;
  padding-top: var(--s6);
}
.lang {
  margin-left: auto;
}
@container app (max-width: 47.5rem) {
  .row {
    grid-template-columns: minmax(0, 1fr) minmax(6rem, auto) minmax(7rem, 9rem);
    column-gap: var(--s2);
  }
  .last,
  .heads span:first-child,
  .heads .gap {
    display: none;
  }
  .row .gap {
    grid-column: 1 / -1;
    padding-top: var(--s1);
  }
  .row .gap:empty {
    display: none;
  }
  .account {
    padding-block: var(--s2);
  }
  .account .row {
    min-height: 0;
  }
  .why {
    padding: var(--s1) 0 0;
  }
}
</style>
