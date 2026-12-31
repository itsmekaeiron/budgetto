// Screenshots of every state: node e2e/shots.mjs [name...]
import { open, folder, clean } from './drive.mjs'
const states = {
  normal: ['normal'], 'normal-dark': ['normal', { dark: true }], short: ['short'], 'short-dark': ['short', { dark: true }],
  'first-use': [null], 'first-use-dark': [null, { dark: true }], full: ['full'], long: ['long'], huge: ['huge'],
  damaged: ['damaged'], stale: ['normal', { date: '2027-01-11T10:00:00' }], 'first-use-narrow': [null, { width: 400 }], 'short-narrow-dark': ['short', { width: 400, dark: true }],
  late: ['late', { date: '2027-01-02T10:00:00' }], filipino: ['short', { lang: 'fil' }], narrow: ['normal', { width: 400, height: 760 }],
  'text-200': ['normal', { zoom: 2 }], 'small-window': ['normal', { width: 760, height: 520 }],
}
const pick = process.argv.slice(2)
const jobs = Object.entries(states).filter(([k]) => !pick.length || pick.includes(k))
await Promise.all([0, 1, 2].map(async (lane) => {
  for (const [name, [kind, options]] of jobs.filter((_, i) => i % 3 === lane)) {
    const dir = folder(kind)
    const a = await open(dir, options).catch((e) => { throw Error(name + ': ' + e.message) })
    await a.shot(name)
    if (a.errors.length) console.log(name, 'ERRORS', a.errors)
    await a.close()
    await clean(dir)
  }
}))
console.log('done', jobs.length)
