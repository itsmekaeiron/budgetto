<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import { call, type Payday } from './core'
import { day, t, today } from './words'

/** Choosing when salary comes. Used on first use and when it changes. */
defineProps<{ paidLabel: string }>()
const payday = defineModel<Payday>('payday', { required: true })
/** Today's salary is already counted. Only means something when today is a payday. */
const paid = defineModel<boolean>('paid', { required: true })
/** The payday this choice gives, or empty when it is not complete. */
const next = defineModel<string>('next', { required: true })
const isToday = computed(() => next.value === today())

/** The one after today's, shown once today's is counted. */
const after = ref('')
const form = ref<HTMLElement>()

let asked = 0
watch(
  payday,
  async (p) => {
    const mine = ++asked
    const found = p.rule === 'two_weeks' && !p.from ? '' : await call<string>('payday_preview', { payday: p }).catch(() => '')
    let later = ''
    if (found === today()) {
      const d = new Date()
      d.setDate(d.getDate() + 1)
      later = await call<string>('payday_preview', { payday: p, today: today(d) }).catch(() => '')
    }
    if (mine !== asked) return
    next.value = found
    after.value = later
    await nextTick()
    // Choices add lines below; keep the button that saves them in sight.
    form.value?.closest('.editor')?.scrollIntoView({ block: 'nearest' })
  },
  { deep: true, immediate: true },
)
</script>

<template>
  <div ref="form" class="choices">
    <label v-for="(text, key) in t.rules" :key="key"><input v-model="payday.rule" type="radio" name="rule" :value="key" /> {{ text }}</label>
  </div>
  <label v-if="payday.rule === 'two_weeks'" class="more">{{ t.firstDay }} <input v-model="payday.from" class="field" type="date" /></label>
  <label v-if="payday.rule === 'monthly'" class="more">{{ t.dayOfMonth }} <input v-model.number="payday.day" class="field" type="number" min="1" max="31" /></label>
  <label class="more">{{ t.shiftQ }}
    <select v-model="payday.shift" class="field"><option v-for="(text, key) in t.shifts" :key="key" :value="key">{{ text }}</option></select>
  </label>
  <p v-if="next" class="next" role="status">{{ t.next(day((isToday && paid && after) || next, { week: true })) }}</p>
  <label v-if="isToday" class="paid"><input v-model="paid" type="checkbox" /> {{ paidLabel }}</label>
</template>

<style scoped>
.choices {
  display: grid;
  grid-template-columns: 1fr 1fr;
  column-gap: var(--s4);
  margin: 0 0 var(--s2);
}
.choices label,
.paid {
  display: flex;
  align-items: center;
  gap: var(--s2);
  min-height: var(--row);
}
input[type='radio'],
input[type='checkbox'] {
  flex: none;
  width: 1.125rem;
  height: 1.125rem;
}
.more {
  display: grid;
  grid-template-columns: 1fr 11rem;
  gap: var(--s4);
  align-items: center;
  min-height: 3rem;
}
.next {
  font-weight: var(--strong);
}
</style>
