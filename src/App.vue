<script setup lang="ts">
import { nextTick, onMounted, ref } from 'vue'
import { call, loadDrafts, type Page } from './core'
import FirstPage from './FirstPage.vue'
import PaydayPage from './PaydayPage.vue'
import { t, today } from './words'

const page = ref<Page>()
const problem = ref('')
let drawnFor = ''

async function load() {
  try {
    drawnFor = today()
    page.value = await call('page')
    problem.value = ''
  } catch (e) {
    problem.value = String(e)
  }
  await nextTick()
  call('ready').catch(() => {})
}
onMounted(() => loadDrafts().then(load))
// The page may stay open past midnight.
addEventListener('focus', () => today() !== drawnFor && load())
</script>

<template>
  <main v-if="problem" class="problem">
    <h1>{{ t.cannotOpen }}</h1>
    <p>{{ t.errors[problem] ?? t.errors.other }}</p>
    <button class="main" @click="load">{{ t.retry }}</button>
  </main>
  <FirstPage v-else-if="page?.state === 'new'" @done="page = $event" />
  <PaydayPage v-else-if="page" :page="page" @change="page = $event" />
</template>

<style scoped>
.problem {
  max-width: 34rem;
  padding: var(--s8) var(--margin);
}
h1 {
  font-size: var(--text-large);
  margin: 0 0 var(--s2);
}
p {
  margin: 0 0 var(--s6);
}
</style>
