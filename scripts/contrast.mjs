// Checks the colour tokens against WCAG AA in both themes. Fails if any pair is too faint.
import { readFileSync } from 'node:fs'
const css = readFileSync(new URL('../src/styles/tokens.css', import.meta.url), 'utf8')
const [light, dark] = css.split('prefers-color-scheme: dark')
const read = (s) => Object.fromEntries([...s.matchAll(/--([\w-]+):\s*(#[0-9a-f]{6})/g)].map((m) => [m[1], m[2]]))
const lum = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255)
  .map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)).reduce((t, c, i) => t + c * [0.2126, 0.7152, 0.0722][i], 0)
const ratio = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05) }
const text = 4.5, edge = 3
const pairs = [
  ['ink', 'paper', text], ['ink', 'paper-lit', text], ['ink', 'paper-press', text],
  ['ink-soft', 'paper', text], ['ink-soft', 'paper-lit', text], ['ink-soft', 'paper-press', text],
  ['short', 'paper', text], ['short', 'paper-lit', text], ['on-accent', 'accent', text], ['on-accent', 'accent-press', text],
  ['accent', 'paper', edge], ['rule-field', 'paper', edge], ['rule-field', 'paper-lit', edge],
]
let bad = 0
for (const [name, t] of [['light', read(light)], ['dark', { ...read(light), ...read(dark) }]])
  for (const [a, b, min] of pairs) {
    const r = ratio(t[a], t[b])
    if (r < min) bad++
    console.log(`${r < min ? 'FAIL' : 'ok  '} ${name.padEnd(5)} ${a} on ${b}: ${r.toFixed(2)} (needs ${min})`)
  }
process.exit(bad ? 1 : 0)
