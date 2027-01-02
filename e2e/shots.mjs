// Screenshots of every state: node e2e/shots.mjs [name...]
import { open, folder, clean } from './drive.mjs'
const check = async (a) => {
  await a.click('.tools button')
  await a.until(`document.querySelector('.real')`)
  await a.type('1072'); await a.key('Enter'); await a.type('1200')
  await a.until(`document.querySelector('.ask')`)
}
const line = (name) => async (a) => {
  await a.click('.name', name)
  await a.until(`document.querySelector('.editor')`)
  await a.js('await new Promise((r) => setTimeout(r, 150))')
}
const backup = async (a) => {
  await a.click('.tools button:last-child')
  await a.until(`document.querySelector('.backup')`)
  await a.js('await new Promise((r) => setTimeout(r, 400))')
}
const accounts = (what) => async (a) => {
  await a.click('.tools button:nth-child(2)')
  await a.until(`document.querySelector('.accounts')`)
  if (what) await a.click(what)
  await a.js('await new Promise((r) => setTimeout(r, 300))')
}
const caught = async (a) => {
  await a.click('.tools button'); await a.until(`document.querySelector('.real')`)
  await a.js(`document.querySelectorAll('.real')[2].focus()`); await a.type('13045'); await a.key('Enter')
  await a.until(`!document.querySelector('.check')`)
  await a.js(`document.querySelector('.coming .act .quiet').click()`)
  await a.until(`document.querySelector('.caught')`)
  await a.js('await new Promise((r) => setTimeout(r, 600))')
}
const states = {
  'caught-dark-narrow': ['normal', { dark: true, width: 400 }, caught], 'caught-200': ['normal', { zoom: 2 }, caught], 'caught-filipino': ['normal', { lang: 'fil' }, caught], 'caught-long': ['long', {}, caught],
  'accounts-dark': ['normal', { dark: true }, accounts('.add')], 'accounts-narrow': ['normal', { width: 400 }, accounts('.list .name')], 'accounts-200': ['normal', { zoom: 2 }, accounts()],
  'accounts-filipino': ['normal', { lang: 'fil', width: 400 }, accounts('.payday-change')], 'accounts-long': ['long', {}, accounts()], 'accounts-huge': ['huge', { width: 400 }, accounts()],
  'backup-dark': ['normal', { dark: true }, backup], 'backup-narrow': ['normal', { width: 400 }, backup], 'backup-200': ['normal', { zoom: 2 }, backup], 'backup-filipino': ['normal', { lang: 'fil' }, backup],
  'edit-dark': ['normal', { dark: true }, line('Tricycle')], 'edit-narrow': ['normal', { width: 400 }, line('Sweldo')], 'edit-200': ['normal', { zoom: 2 }, line('Sweldo')],
  'edit-long': ['long', {}, line('Association')], 'edit-filipino': ['normal', { lang: 'fil' }, line('Gastos na di')], 'edit-bill-narrow': ['normal', { width: 400, dark: true }, line('Meralco')],
  'check-dark': ['normal', { dark: true }, check], 'check-narrow': ['normal', { width: 400 }, check], 'check-200': ['normal', { zoom: 2 }, check],
  'check-long': ['long', {}, check], 'check-filipino': ['normal', { lang: 'fil' }, check], 'check-huge': ['huge', {}, check], 'check-short': ['short', { dark: true }, async (a) => { await a.click('.tools button') }],
  normal: ['normal'], 'normal-dark': ['normal', { dark: true }], short: ['short'], 'short-dark': ['short', { dark: true }],
  'first-use': [null], 'first-use-dark': [null, { dark: true }], full: ['full'], long: ['long'], huge: ['huge'],
  damaged: ['damaged'], stale: ['normal', { date: '2027-01-11T10:00:00' }], 'first-use-narrow': [null, { width: 400 }], 'short-narrow-dark': ['short', { width: 400, dark: true }],
  late: ['late', { date: '2027-01-02T10:00:00' }], filipino: ['short', { lang: 'fil' }], narrow: ['normal', { width: 400, height: 760 }],
  'text-200': ['normal', { zoom: 2 }], 'small-window': ['normal', { width: 760, height: 520 }],
}
const pick = process.argv.slice(2)
const jobs = Object.entries(states).filter(([k]) => !pick.length || pick.some((n) => k.includes(n)))
await Promise.all([0, 1, 2].map(async (lane) => {
  for (const [name, [kind, options, act]] of jobs.filter((_, i) => i % 3 === lane)) {
    const dir = folder(kind)
    const a = await open(dir, options).catch((e) => { throw Error(name + ': ' + e.message) })
    await act?.(a)
    await a.shot(name)
    if (a.errors.length) console.log(name, 'ERRORS', a.errors)
    await a.close()
    await clean(dir)
  }
}))
console.log('done', jobs.length)
