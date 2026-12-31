// Uses the real window with real key presses. Every expected amount is worked out by hand here.
import assert from 'node:assert/strict'
import { open, folder, clean, sleep } from './drive.mjs'

const answer = (a) => a.text('.answer')
const tests = {
  async 'first use to first answer, keyboard only'() {
    const dir = folder(), a = await open(dir, { date: '2026-12-31T10:00:00' })
    await a.key('Enter')
    await a.until(`document.querySelector('[role=alert]').innerText.includes('at least one amount')`)
    await a.type('12.345'); await a.key('Enter')
    await a.until(`document.querySelector('[role=alert]').innerText.includes('1234.50')`)
    assert.equal(await a.js(`return document.querySelector('#a0').value`), '12.345', 'typing was lost')
    await a.js(`document.querySelector('#a0').select()`)
    await a.type('1,234.5'); await a.key('Tab'); await a.type('500')
    await a.click('.paid input')
    await a.shot('flow-setup')
    await a.js(`document.querySelector('#a0').focus()`); await a.key('Enter')
    await a.until(`document.querySelector('.answer')`)
    assert.equal(await answer(a), '₱1,734.50')
    assert.match(await a.text('.perday'), /₱115\.63 a day for 15 days/) // 1734.50 / 15 = 115.633
    assert.match(await a.text('.hint'), /No bills before payday/)
    await a.shot('empty')
    await a.key('z', 2); await sleep(150)
    assert.equal(await answer(a), '₱1,734.50', 'undo went past the setup')
    return [dir, a]
  },
  async 'spend, mistype, undo, bill, pay, salary'() {
    const dir = folder('normal'), a = await open(dir)
    assert.equal(await answer(a), '₱10,518.00')
    await a.type('abc'); await a.key('Enter')
    await a.until(`document.querySelector('.message').innerText.includes('1234.50')`)
    assert.equal(await a.js(`return document.querySelector('.w-amount').value`), 'abc')
    await a.shot('flow-mistype')
    await a.js(`document.querySelector('.w-amount').select()`)
    // Digits typed with nothing focused go to the amount box.
    await a.js(`document.querySelector('.w-amount').value='';document.querySelector('.w-amount').dispatchEvent(new Event('input'));document.activeElement.blur()`)
    const t0 = Date.now()
    await a.type('1,018.50'); await a.key('Tab'); await a.type('Lunch out'); await a.key('Enter')
    await a.until(`document.querySelector('.answer').innerText==='₱9,499.50'`)
    const ms = Date.now() - t0
    await a.shot('flow-saved')
    assert.equal(await a.js(`return document.activeElement.className.includes('w-amount')`), true)
    await a.key('z', 2)
    await a.until(`document.querySelector('.answer').innerText==='₱10,518.00'`)
    await a.js(`const k=document.querySelector('.w-kind');k.value='bill';k.dispatchEvent(new Event('change'))`)
    await a.type('300'); await a.key('Enter')
    await a.until(`document.querySelector('.message').innerText.includes('name')`)
    await a.key('Tab'); await a.type('Water'); await a.key('Enter')
    await a.until(`document.querySelector('.answer').innerText==='₱10,218.00'`)
    await a.click('[aria-label="Mark paid: Rent"]'); await a.until(`document.querySelector('#pay-from')`)
    await a.shot('flow-pay')
    await a.key('Enter')
    await a.until(`!document.querySelector('.ahead').innerText.includes('Rent')`)
    assert.equal(await answer(a), '₱10,218.00', 'paying a listed bill must not change what is left')
    await a.js(`const k=document.querySelector('.w-kind');k.value='salary';k.dispatchEvent(new Event('change'))`)
    await a.type('1000'); await a.key('Enter')
    await a.until(`document.querySelector('.message').innerText.includes('Salary')`)
    assert.equal(await a.text('.total .date'), 'Jan 29') // Jan 31 is a Sunday; paid earlier
    return [dir, a, `typed and saved in ${ms} ms`]
  },
  async 'force-close halfway through typing'() {
    const dir = folder('normal'), a = await open(dir)
    await a.type('77.25'); await a.key('Tab'); await a.type('Half wr'); await sleep(400)
    await a.close()
    const b = await open(dir)
    assert.equal(await b.js(`return document.querySelector('.w-amount').value+'|'+document.querySelector('.w-note').value`), '77.25|Half wr')
    assert.equal(await answer(b), '₱10,518.00')
    await b.key('Enter'); await b.until(`document.querySelector('.answer').innerText==='₱10,440.75'`)
    await b.close()
    const c = await open(dir)
    assert.equal(await answer(c), '₱10,440.75')
    await c.close()
    const fresh = folder(), d = await open(fresh)
    await d.type('4321'); await sleep(300); await d.close()
    const e = await open(fresh)
    assert.equal(await e.js(`return document.querySelector('#a0').value`), '4321', 'setup typing was lost')
    await clean(dir)
    return [fresh, e]
  },
  async 'wrong clock and time zones'() {
    const dir = folder('normal')
    let a = await open(dir, { date: '2026-12-20T10:00:00' })
    assert.match(await a.text('.words'), /Check this computer’s date/)
    await a.shot('wrong-date'); await a.close()
    for (const zone of ['Asia/Manila', 'Pacific/Honolulu', 'Pacific/Kiritimati'])
      for (const [clock, day] of [['2026-12-31T23:58:00', 'Thu, Dec 31'], ['2027-01-01T00:03:00', 'Fri, Jan 1']]) {
        a = await open(dir, { date: clock, zone })
        assert.equal(await a.text('.have .what'), day, zone + clock)
        assert.equal(await answer(a), '₱10,518.00')
        await a.close()
      }
    return [dir, a]
  },
  async 'balance check: forgotten bill, small leak, one undo'() {
    const dir = folder('normal'), a = await open(dir)
    // Listed: Cash 1,072, GCash 3,200, BPI 15,045. Really: Meralco (1,850) and 150 more left GCash.
    await a.click('.tools button')
    await a.until(`document.activeElement.className.includes('real')`)
    assert.equal(await a.text('.listed'), '1,072.00 | 3,200.00 | 15,045.00')
    await a.type('1072'); await a.key('Enter'); await a.type('12x'); await a.key('Enter'); await a.key('Enter')
    await a.until(`document.querySelector('.go [role=alert]').innerText.includes('1234.50')`)
    assert.equal(await a.js(`return document.activeElement.value`), '12x', 'should return to the wrong amount')
    await a.js(`document.activeElement.select()`); await a.type('1,200')
    await a.until(`document.querySelectorAll('.ask').length === 2`)
    assert.match(await a.text('.check'), /Matches/)
    assert.match(await a.text('.ask'), /I paid Meralco, ₱1,850\.00.*I paid Internet/s)
    assert.match(await a.text('.why'), /₱2,000\.00 will be listed as unlisted spending/)
    await a.shot('check-asks')
    await a.key('Tab'); await a.key(' ')
    await a.until(`document.querySelector('.why').innerText.includes('₱150.00')`)
    assert.doesNotMatch(await a.text('.ask'), /Internet/, 'it no longer fits in what is left')
    // Closing the app halfway keeps the amounts and the answer.
    await sleep(300); await a.close()
    const b = await open(dir)
    await b.click('.tools button')
    await b.until(`document.querySelector('.why')?.innerText.includes('₱150.00')`)
    await b.shot('check-answered')
    await b.click('.go .main')
    await b.until(`document.querySelector('.answer').innerText==='₱10,368.00' && !document.querySelector('.check')`)
    assert.match(await b.text('.message'), /Balances corrected/)
    assert.doesNotMatch(await b.text('.ahead'), /Meralco/)
    assert.match(await b.text('.words'), /^Left until payday\s+BPI not checked for 16 days/)
    await b.shot('check-saved')
    await b.key('z', 2)
    await b.until(`document.querySelector('.answer').innerText==='₱10,518.00'`)
    assert.match(await b.text('.ahead'), /Meralco/)
    // The next day starts blank; Esc closes and returns to the button.
    await b.click('.tools button'); await b.until(`document.querySelector('.real')`)
    assert.equal(await b.js(`return document.querySelector('.real').value`), '')
    await b.type('5'); await sleep(200); await b.key('Escape')
    await b.until(`!document.querySelector('.check') && document.activeElement.innerText==='Check balances'`)
    await b.close()
    const c = await open(dir, { date: '2027-01-01T09:00:00' })
    await c.click('.tools button'); await c.until(`document.querySelector('.real')`)
    assert.equal(await c.js(`return document.querySelector('.real').value`), '')
    const { nodes } = await c.send('Accessibility.getFullAXTree')
    assert.equal(nodes.filter((n) => !n.ignored && ['button', 'textbox', 'checkbox'].includes(n.role?.value) && !n.name?.value).length, 0)
    return [dir, c]
  },
  async 'balance check: money moved between accounts, all checked'() {
    const dir = folder('normal'), a = await open(dir)
    await a.click('.tools button'); await a.until(`document.querySelector('.real')`)
    await a.type('3072'); await a.key('Enter'); await a.type('3200'); await a.key('Enter'); await a.type('13045')
    await a.until(`document.querySelector('.check').innerText.includes('I moved ₱2,000.00 from here to Cash')`)
    await a.click('.ask', 'I moved')
    await a.until(`!document.querySelector('.check').innerText.includes('unlisted')`)
    await a.key('Enter')
    await a.until(`!document.querySelector('.check')`)
    assert.equal(await answer(a), '₱10,518.00', 'moving money changes nothing')
    assert.equal(await a.js(`return document.querySelector('.words').innerText.includes('not checked')`), false)
    return [dir, a]
  },
  async 'short before payday'() {
    const dir = folder('short'), a = await open(dir)
    assert.equal(await answer(a), '-₱832.00') // 768.00 left with 4,500 rent; rent here is 6,100
    assert.equal(await a.text('h1'), 'Short before payday')
    assert.match(await a.text('.words .short'), /Runs out around Jan 10, at Internet\. Estimate/)
    assert.equal(await a.text('.perday'), '')
    await a.close()
    // Cash and BPI were added Dec 15 and never checked: 27 days by Jan 11.
    const b = await open(dir, { date: '2027-01-11T10:00:00' })
    assert.match(await b.text('.words'), /not checked for 27 days/)
    return [dir, b]
  },
  async '10,000 entries'() {
    const dir = folder('full'), a = await open(dir)
    const before = await answer(a)
    const rows = await a.js(`return document.querySelectorAll('.past .row').length`)
    assert.ok(rows < 60, `${rows} rows drawn`)
    const t0 = Date.now()
    await a.type('1'); await a.key('Enter')
    await a.until(`document.querySelector('.answer').innerText!==${JSON.stringify(before)}`)
    const save = Date.now() - t0
    const worst = await a.js(`const s=document.querySelector('.pages');let w=0,p=performance.now();s.scrollTop=0;
      for(let i=0;i<120;i++){await new Promise(requestAnimationFrame);const n=performance.now();if(i>2)w=Math.max(w,n-p);p=n;s.scrollTop+=s.scrollHeight/130}return w`)
    return [dir, a, `save ${save} ms, slowest scroll frame ${worst.toFixed(0)} ms (debug build)`]
  },
  async 'screen reader names and keyboard reach'() {
    const dir = folder('normal'), a = await open(dir, { width: 400 })
    const { nodes } = await a.send('Accessibility.getFullAXTree')
    const bare = nodes.filter((n) => !n.ignored && ['button', 'textbox', 'combobox'].includes(n.role?.value) && !n.name?.value)
    assert.equal(bare.length, 0, JSON.stringify(bare.map((n) => n.role)))
    const seen = new Set()
    for (let i = 0; i < 14; i++) { seen.add(await a.js(`const e=document.activeElement;return e.getAttribute('aria-label')||e.innerText`)); await a.key('Tab') }
    for (const want of ['Amount', 'What was it for?', 'Account', 'Add', 'Kind of entry', 'Mark paid: Rent', 'Check balances']) assert.ok(seen.has(want), `Tab never reached ${want}`)
    assert.equal(await a.js(`const s=document.querySelector('.pages');return s.scrollWidth-s.clientWidth`), 0, 'sideways scrolling')
    return [dir, a]
  },
}
let failed = 0
// Name part of a test to run only that one.
const list = Object.entries(tests).filter(([name]) => name.includes(process.argv[2] ?? ''))
await Promise.all([0, 1, 2, 3].map(async (lane) => {
  for (const [name, run] of list.filter((_, i) => i % 4 === lane)) {
    try {
      const [dir, a, note = ''] = await run()
      assert.deepEqual(a.errors, [], 'errors in the window')
      await a.close(); await clean(dir)
      console.log('ok  ', name, note)
    } catch (e) { failed++; console.log('FAIL', name, '\n    ', String(e.message).slice(0, 700)) }
  }
}))
console.log(failed ? `${failed} failed` : `all ${list.length} passed`)
process.exit(failed ? 1 : 0)
