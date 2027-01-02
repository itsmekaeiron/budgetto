// Runs the real app window and controls it through WebView2's debugging port.
// Uses made-up data in a temporary folder. No extra packages.
import { spawn, execFileSync } from 'node:child_process'
import { mkdtempSync, rmSync, writeFileSync, mkdirSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

const root = join(import.meta.dirname, '..')
export const exe = (name) => join(root, 'target', 'debug', name + '.exe')
export const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
export const shots = join(root, 'e2e', 'shots')
mkdirSync(shots, { recursive: true })
let port = 9400 + (process.pid % 400)

export function folder(kind) {
  const dir = mkdtempSync(join(tmpdir(), 'payday-e2e-'))
  if (kind === 'damaged') {
    mkdirSync(join(dir, 'data'))
    writeFileSync(join(dir, 'data', 'data.db'), 'this is not a records file '.repeat(400))
  } else if (kind) execFileSync(exe('examples/sample_data'), [kind, join(dir, 'data')])
  return dir
}

export async function open(dir, { date = '2026-12-31T10:00:00', dark = false, width = 1040, height = 760, zoom = 1, lang = 'en', zone, pick } = {}) {
  const p = ++port
  const app = spawn(process.env.APP_EXE ?? exe('app'), [], {
    env: { ...process.env, BUDGETTO_DATA: join(dir, 'data'), ...(pick && { BUDGETTO_PICK: pick }), WEBVIEW2_USER_DATA_FOLDER: join(dir, 'web'), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${p}` },
  })
  let target
  for (let i = 0; i < 200 && !target; i++) {
    await sleep(50)
    target = await fetch(`http://127.0.0.1:${p}/json`).then((r) => r.json()).then((l) => l.find((x) => x.type === 'page')).catch(() => null)
  }
  const ws = new WebSocket(target.webSocketDebuggerUrl)
  await new Promise((r) => (ws.onopen = r))
  const waiting = new Map(), errors = []
  let n = 0
  ws.onmessage = (m) => {
    const d = JSON.parse(m.data)
    if (d.id) waiting.get(d.id)?.(d), waiting.delete(d.id)
    if (d.method === 'Runtime.exceptionThrown') errors.push(d.params.exceptionDetails.exception?.description ?? d.params.exceptionDetails.text)
    if (d.method === 'Log.entryAdded' && d.params.entry.level === 'error') errors.push(d.params.entry.text)
  }
  const send = (method, params = {}) => new Promise((ok, no) => {
    waiting.set(++n, (d) => (d.error ? no(Error(`${method}: ${d.error.message}`)) : ok(d.result)))
    ws.send(JSON.stringify({ id: n, method, params }))
  })
  const js = async (code) => {
    const r = await send('Runtime.evaluate', { expression: `(async()=>{${code}})()`, awaitPromise: true, returnByValue: true })
    if (r.exceptionDetails) throw Error(r.exceptionDetails.exception?.description)
    return r.result.value
  }
  await send('Runtime.enable'); await send('Log.enable'); await send('Page.enable')
  const until = async (code, what = code) => {
    for (let i = 0; i < 200; i++) { if (await js(`return !!(${code})`).catch(() => false)) return; await sleep(30) }
    throw Error('never happened: ' + what + ' | page says: ' + (await js('return document.fonts.status+" "+document.body.innerText.slice(0,300)').catch(String)) + ' | ' + errors.join(' ; ').slice(0, 400))
  }
  // Reloading before the window has reached the app would leave it blank.
  await until(`location.host.includes('localhost') && document.querySelector('#app *')`, 'first load')
  if (zone) await send('Emulation.setTimezoneOverride', { timezoneId: zone })
  await send('Emulation.setFocusEmulationEnabled', { enabled: true })
  await send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: dark ? 'dark' : 'light' }] })
  await send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false })
  await send('Page.addScriptToEvaluateOnNewDocument', { source: `{const D=Date,shift=new D(${JSON.stringify(date)})-D.now();globalThis.Date=class extends D{constructor(...a){a.length?super(...a):super(D.now()+shift)}};
    try{localStorage.setItem('lang',${JSON.stringify(lang)})}catch{};
    // Before anything is laid out, as on a computer already set to larger text.
    const big=()=>document.documentElement&&(document.documentElement.style.fontSize='${16 * zoom}px');big()||new MutationObserver((_,o)=>big()&&o.disconnect()).observe(document,{childList:true})}` })
  await js('window.beforeReload = true')
  await send('Page.reload')
  await until(`!window.beforeReload && document.querySelector('.book,.start,.problem') && document.fonts.status==='loaded'`, 'first page')
  await sleep(150)
  const key = async (k, mod = 0) => {
    const codes = { Shift: 16, Enter: 13, Tab: 9, Escape: 27, ArrowDown: 40, '.': 190, ',': 188, ' ': 32 }
    const text = k === 'Enter' ? '\r' : k.length === 1 && !mod ? k : undefined
    const base = { key: k, windowsVirtualKeyCode: codes[k] ?? k.toUpperCase().charCodeAt(0), modifiers: mod, code: k.length === 1 ? undefined : k }
    await send('Input.dispatchKeyEvent', { type: text ? 'keyDown' : 'rawKeyDown', text, ...base })
    await send('Input.dispatchKeyEvent', { type: 'keyUp', ...base })
  }
  // WebView2 drops test input until the window has been drawn once, so wait for a harmless key to arrive.
  await js(`addEventListener('keydown', () => (window.awake = true), { once: true, capture: true })`)
  for (let i = 0; i < 100 && !(await js('return !!window.awake')); i++) { await key('Shift'); await sleep(20) }
  return {
    js, until, key, errors, send, app,
    type: async (s) => { for (const c of s) await key(c) },
    text: (q) => js(`return [...document.querySelectorAll(${JSON.stringify(q)})].map(e=>e.innerText.trim()).join(' | ')`),
    click: (q, has = '') => js(`const e=[...document.querySelectorAll(${JSON.stringify(q)})].find(e=>e.innerText.includes(${JSON.stringify(has)}));if(!e)throw Error('no ${q} ${has}');e.click()`),
    shot: async (name) => writeFileSync(join(shots, name + '.png'), Buffer.from((await send('Page.captureScreenshot')).data, 'base64')),
    close: async () => { ws.close(); const gone = new Promise((r) => app.on('close', r)); try { execFileSync('taskkill', ['/F', '/T', '/PID', String(app.pid)], { stdio: 'ignore' }) } catch {} await Promise.race([gone, sleep(3000)]) },
  }
}
export const clean = async (dir) => { for (let i = 0; i < 10; i++) { try { return rmSync(dir, { recursive: true, force: true }) } catch { await sleep(200) } } }
