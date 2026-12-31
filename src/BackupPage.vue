<script setup lang="ts">
import { nextTick, onMounted, ref } from 'vue'
import { call, dropTyped, type Copy, type Page, type Restored } from './core'
import { day, t } from './words'

/** `page`: opened from the ledger. `broken`: the records will not open. `first`: nothing here yet. */
const props = defineProps<{ mode: 'page' | 'broken' | 'first'; last?: string | null }>()
const emit = defineEmits<{ saved: [Page]; restored: [Restored]; close: [] }>()

const kept = ref<Copy[]>()
const picked = ref<Copy>()
const problem = ref('')
const busy = ref(false)
const box = ref<HTMLElement>()
const focus = (q: string) => nextTick(() => box.value?.querySelector<HTMLElement>(q)?.focus())

onMounted(async () => {
  kept.value = await call<Copy[]>('kept_copies').catch(() => [])
  focus('button')
})
async function run<T>(work: () => Promise<T>) {
  if (busy.value) return
  busy.value = true
  problem.value = ''
  try {
    return await work()
  } catch (e) {
    problem.value = t.value.errors[String(e)] ?? t.value.errors.other
  } finally {
    busy.value = false
  }
}
async function save() {
  const page = await run(() => call<Page | null>('save_copy'))
  if (page) emit('saved', page)
}
async function look(name?: string) {
  const copy = await run(() => (name ? call<Copy>('look_at', { name }) : call<Copy | null>('find_copy')))
  if (!copy) return
  picked.value = copy
  focus('.main')
}
async function restore() {
  const done = await run(() => call<Restored>('restore'))
  if (!done) return
  dropTyped('check') // it was about other records
  emit('restored', done)
}
function back() {
  if (!picked.value) return emit('close')
  picked.value = undefined
  problem.value = ''
  focus('.copies button, button')
}
const title = (c: Copy) => (c.kind === 'daily' ? t.value.copy.daily(day(c.day!, { week: true })) : t.value.copy[c.kind])
const holds = (c: Copy) => t.value.copy.holds(c.entries, c.last_entry ? day(c.last_entry, { year: true }) : '')
</script>

<template>
  <main ref="box" class="backup" @keydown.esc="back">
    <div class="sheet">
      <template v-if="picked">
        <h2>{{ title(picked) }}</h2>
        <dl>
          <div><dt>{{ holds(picked) }}</dt><dd /></div>
          <div class="sum"><dt>{{ t.copy.total }}</dt><dd class="money" :class="{ short: picked.total.negative }">₱{{ picked.total.text }}</dd></div>
        </dl>
        <p>{{ mode === 'page' ? t.copy.replace : t.copy.replaceBroken }}</p>
        <div class="go">
          <button class="main" :aria-busy="busy" @click="restore">{{ t.copy.use }}</button>
          <button class="quiet" @click="back">{{ t.cancel }}</button>
        </div>
      </template>
      <template v-else>
        <template v-if="mode === 'page'">
          <h2>{{ t.copy.title }}</h2>
          <p>{{ last ? t.copy.last(day(last, { week: true, year: true })) : t.copy.never }}</p>
          <p class="soft">{{ t.copy.where }}</p>
          <div class="go">
            <button class="main" :aria-busy="busy" @click="save">{{ t.copy.save }}</button>
            <button class="quiet" @click="back">{{ t.copy.close }}</button>
          </div>
        </template>
        <h2 :class="{ next: mode === 'page' }">{{ t.copy.back }}</h2>
        <p v-if="kept?.length || mode === 'page'" class="soft">{{ mode === 'broken' ? t.copy.broken : t.copy.backHint }}</p>
        <ul v-if="kept?.length" class="copies">
          <li v-for="c in kept" :key="c.name">
            <button @click="look(c.name)"><span>{{ title(c) }}</span><span class="soft">{{ holds(c) }}</span></button>
          </li>
        </ul>
        <p v-else-if="kept && mode !== 'page'" class="soft">{{ t.copy.noneKept }}</p>
        <div class="go">
          <button class="quiet" :aria-busy="busy" @click="look()">{{ t.copy.choose }}</button>
          <button v-if="mode === 'first'" class="quiet" @click="back">{{ t.cancel }}</button>
          <slot />
        </div>
      </template>
      <strong class="wrong" role="alert">{{ problem }}</strong>
    </div>
  </main>
</template>

<style scoped>
.backup {
  overflow-y: auto;
  scrollbar-gutter: stable;
  padding: var(--s6) var(--margin);
}
.sheet {
  max-width: 40rem;
}
h2 {
  margin: 0 0 var(--s1);
  font-size: var(--text-large);
  font-weight: var(--strong);
}
.next {
  margin-top: var(--s8);
}
p {
  margin: 0 0 var(--s2);
}
.soft {
  color: var(--ink-soft);
}
.copies {
  list-style: none;
  margin: var(--s3) 0 0;
  padding: 0;
  border-top: var(--line-ink) solid var(--rule-ink);
}
.copies li {
  border-bottom: var(--line) solid var(--rule);
}
.copies button {
  display: flex;
  flex-wrap: wrap;
  justify-content: space-between;
  align-items: center;
  gap: 0 var(--s4);
  width: 100%;
  min-height: var(--row);
  padding: var(--s1) var(--s2);
  background: none;
  border: 0;
  text-align: left;
  cursor: pointer;
}
.copies button:hover {
  background: var(--paper-press);
}
dl {
  margin: var(--s3) 0 var(--s4);
  border-top: var(--line-ink) solid var(--rule-ink);
}
dl > div {
  display: flex;
  justify-content: space-between;
  align-items: center;
  min-height: var(--row);
}
.sum {
  border-top: var(--line) solid var(--rule);
  border-bottom: 6px double var(--rule-ink);
  font-weight: var(--strong);
}
dd {
  margin: 0;
}
.go {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--s2) var(--s4);
  margin-top: var(--s3);
}
.go > .quiet:first-child {
  margin-left: calc(-1 * var(--s2));
}
.wrong {
  display: block;
  margin-top: var(--s3);
}
</style>
