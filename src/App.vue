<script setup lang="ts">
import { nextTick, onMounted, ref } from 'vue'
import { call, loadDrafts, type Page } from './core'
import BackupPage from './BackupPage.vue'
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
  // After the page is up, and only as a safety net, so a failure here is not worth a message.
  if (page.value?.state === 'ready' && !problem.value) call('daily_copy').catch(() => {})
}
onMounted(() => loadDrafts().then(load))
const finding = ref(false)
function restored(p: Page) {
  page.value = p
  problem.value = ''
  finding.value = false
}
// The page may stay open past midnight.
addEventListener('focus', () => today() !== drawnFor && load())
</script>

<template>
  <div v-if="problem === 'damaged'" class="broken">
    <div class="problem">
      <h1>{{ t.cannotOpen }}</h1>
      <p>{{ t.errors.damaged }}</p>
    </div>
    <BackupPage mode="broken" @restored="restored($event.page)"><button class="quiet" @click="load">{{ t.retry }}</button></BackupPage>
  </div>
  <main v-else-if="problem" class="problem">
    <h1>{{ t.cannotOpen }}</h1>
    <p>{{ t.errors[problem] ?? t.errors.other }}</p>
    <button class="main" @click="load">{{ t.retry }}</button>
  </main>
  <BackupPage v-else-if="page?.state === 'new' && finding" class="whole" mode="first" @restored="restored($event.page)" @close="finding = false" />
  <FirstPage v-else-if="page?.state === 'new'" @done="page = $event" @find="finding = true" />
  <PaydayPage v-else-if="page" :page="page" @change="page = $event" />
</template>

<style scoped>
.broken,
.whole {
  height: 100%;
  overflow-y: auto;
}
.broken .problem {
  padding-bottom: 0;
}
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
