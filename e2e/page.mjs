// Uses the real window with real key presses. Every expected amount is worked out by hand here.
import assert from 'node:assert/strict'
import { execFile } from 'node:child_process'
import { promisify } from 'node:util'
import { existsSync, readdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { open, folder, clean, sleep } from './drive.mjs'

const set = (a, q, value) => a.js(`const e=document.querySelector(${JSON.stringify(q)});if(!e)throw Error('no ${q}');e.value=${JSON.stringify(value)};e.dispatchEvent(new Event(e.tagName==='SELECT'?'change':'input'))`)
const total = (a, text) => a.until(`document.querySelector('.answer').innerText===${JSON.stringify(text)}`, 'total ' + text)
/** Opens the last ledger line with this name. */
const openLine = async (a, name) => {
  await a.js(`const e=[...document.querySelectorAll('.row .name')].filter(e=>e.innerText===${JSON.stringify(name)}).pop();if(!e)throw Error('no line ${name}');e.focus()`)
  await a.key('Enter')
  await a.until(`document.querySelector('.editor')`)
  await a.until(`document.querySelector('.editor').contains(document.activeElement)`)
}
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
    await a.until(`document.querySelector('.next').innerText.includes('Jan 15')`, 'with today counted, the next payday is the one after')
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
  async 'change and delete a past entry'() {
    const dir = folder('normal'), a = await open(dir)
    await openLine(a, 'Palengke') // Dec 28, Cash, 640
    await a.shot('edit-expense')
    await a.type('6x4'); await a.key('Enter')
    await a.until(`document.querySelector('.editor [role=alert]').innerText.includes('1234.50')`)
    await a.js(`document.querySelector('.editor .w-amount').select()`); await a.type('64'); await a.key('Enter')
    await total(a, '₱11,094.00') // 576 more
    await a.until(`document.activeElement.innerText==='Palengke'`, 'focus returns to the line')
    await a.key('z', 2); await total(a, '₱10,518.00')
    await openLine(a, 'Palengke')
    await set(a, '.editor [type=date]', '2027-01-03'); await a.key('Enter')
    await a.until(`document.querySelector('.editor [role=alert]').innerText.includes('up to today')`)
    await set(a, '.editor [type=date]', '2026-12-01'); await a.key('Enter'); await sleep(100)
    assert.match(await a.text('.editor [role=alert]'), /first day here/, 'before the ledger starts')
    await set(a, '.editor [type=date]', '2026-12-16'); await a.key('Enter')
    await a.until(`!document.querySelector('.editor')`)
    assert.equal(await answer(a), '₱10,518.00')
    await a.until(`document.activeElement.innerText==='Palengke'`, 'focus follows the moved line')
    assert.equal(await a.js(`const n=document.activeElement.closest('.row').getBoundingClientRect(),s=document.querySelector('.pages').getBoundingClientRect();return n.top>=s.top&&n.bottom<=s.bottom`), true, 'the moved line is in view')
    // Scrolled back, the message and Undo still have to be in sight.
    await a.until(`document.querySelector('.away')?.innerText.includes('Changed.')`)
    await a.shot('edit-away')
    await a.click('.away button'); await a.until(`!document.querySelector('.away')`)
    await openLine(a, 'Palengke'); await a.click('.editor .quiet', 'Delete')
    await total(a, '₱11,158.00')
    await a.key('z', 2); await total(a, '₱10,518.00')
    // Before the GCash check of Dec 29: the checked balance must stand, and the page says why.
    await openLine(a, 'Gamot ni Nanay'); await a.type('12.75'); await a.key('Enter')
    await a.until(`document.querySelector('.message').innerText.includes('still holds')`)
    assert.equal(await answer(a), '₱10,518.00')
    await a.shot('edit-held')
    assert.match(await a.text('.past'), /Unlisted spending\s+GCash\s+1,001\.00/) // 701 + 300
    await openLine(a, 'Unlisted spending'); await a.key('Escape')
    await a.until(`!document.querySelector('.editor') && document.activeElement.innerText==='Unlisted spending'`)
    return [dir, a]
  },
  async 'say what unlisted spending was'() {
    const dir = folder('normal'), a = await open(dir)
    await a.click('.tools button'); await a.until(`document.querySelector('.real')`)
    await a.key('Enter'); await a.type('1200'); await a.key('Enter'); await a.key('Enter')
    await total(a, '₱8,518.00') // 2,000 gone, and Meralco still held back
    await openLine(a, 'Unlisted spending')
    await a.shot('edit-unlisted')
    await a.click('.bills label', 'Meralco')
    await a.click('.editor .main')
    await total(a, '₱10,368.00') // only 150 is truly gone
    assert.doesNotMatch(await a.text('.ahead'), /Meralco/)
    await openLine(a, 'Unlisted spending')
    await a.js(`document.querySelector('.editor .f-note input').focus()`); await a.type('Pamasahe'); await a.key('Enter')
    await a.until(`document.querySelector('.past').innerText.includes('Pamasahe')`)
    assert.equal(await answer(a), '₱10,368.00')
    return [dir, a]
  },
  async 'move money, take money in, change bills'() {
    const dir = folder('normal'), a = await open(dir)
    await set(a, '.w-kind', 'moved')
    await set(a, 'select.w-note', '3'); await sleep(50); await set(a, '.two select', '1')
    assert.match(await a.text('.two select'), /To Cash/)
    await a.shot('moving')
    await a.js(`document.querySelector('.two input').focus()`); await a.type('15')
    await a.js(`document.querySelector('.write .w-amount').focus()`); await a.type('500'); await a.key('Enter')
    await total(a, '₱10,503.00') // only the fee is gone
    assert.match(await a.text('.past'), /BPI → Cash/)
    assert.match(await a.text('.past'), /Fee\s+BPI\s+15\.00/)
    await a.click('.past .name', 'Moved')
    await a.until(`document.querySelector('.editor')`)
    await a.key('Escape'); await a.until(`!document.querySelector('.editor')`)
    await openLine(a, 'Moved')
    assert.equal(await a.js(`return document.querySelector('.f-fee input').value`), '15.00')
    await a.shot('edit-moved')
    await set(a, '.f-fee input', ''); await a.key('Enter'); await total(a, '₱10,518.00')
    await set(a, '.w-kind', 'moneyIn'); await a.js(`document.querySelector('.write .w-amount').focus()`)
    await a.type('250'); await a.key('Enter'); await total(a, '₱10,768.00')
    assert.equal(await a.text('.total .date'), 'Jan 15', 'other money must not move payday')
    await openLine(a, 'Rent'); await a.shot('edit-bill'); await a.type('5000'); await a.key('Enter'); await total(a, '₱10,268.00')
    await openLine(a, 'Rent'); await a.click('.editor .quiet', 'Delete'); await total(a, '₱15,268.00')
    await a.key('z', 2); await total(a, '₱10,268.00')
    await openLine(a, 'Rent'); await a.key('Escape'); await a.until(`document.activeElement.innerText==='Rent'`)
    return [dir, a]
  },
  async 'save a copy, bring it back, undo that'() {
    const dir = folder('normal'), file = join(dir, 'my copy ñ.db'), a = await open(dir, { pick: file })
    assert.match(await a.text('.tools'), /Backup: none yet/)
    await a.click('.tools button', 'Backup'); await a.until(`document.querySelector('.copies button')`)
    await a.shot('backup')
    await a.click('.backup .main')
    await a.until(`document.querySelector('.message').innerText.includes('saved and checked')`)
    assert.ok(existsSync(file))
    assert.match(await a.text('.tools'), /Backup$/)
    await a.type('518'); await a.key('Enter'); await total(a, '₱10,000.00')
    await a.click('.tools button', 'Backup'); await a.until(`document.querySelector('.backup')`)
    await a.click('.backup .quiet', 'Choose a file'); await a.until(`document.querySelector('dl')`)
    assert.match(await a.text('dl'), /\d+ entries, the last on Dec 31, 2026/)
    assert.match(await a.text('dl'), /₱19,317\.00/)
    await a.shot('backup-look')
    await a.key('Enter')
    await total(a, '₱10,518.00')
    assert.match(await a.text('.tools'), /Backup$/)
    await a.shot('backup-restored')
    await a.key('z', 2)
    await total(a, '₱10,000.00')
    assert.match(await a.text('.message'), /back as it was/)
    await a.key('z', 2); await total(a, '₱10,518.00') // and ordinary undo works again
    return [dir, a]
  },
  async 'the real Windows file dialog'() {
    const dir = folder('normal'), file = join(dir, 'kopya ñ.db'), a = await open(dir)
    const answerDialog = async (path = '') => (await promisify(execFile)('pwsh', ['-NoProfile', '-File', join(import.meta.dirname, 'dialog.ps1'), '-App', String(a.app.pid), '-Path', path])).stdout.trim()
    await a.click('.tools button', 'Backup'); await a.until(`document.querySelector('.backup .main')`)
    await a.click('.backup .main')
    const offered = await answerDialog()
    assert.match(offered, /2026-12-31/)
    await sleep(200)
    assert.equal(await a.text('.backup [role=alert]'), '', 'changing your mind is not an error')
    await a.click('.backup .main'); await answerDialog(file)
    await a.until(`document.querySelector('.message').innerText.includes('saved and checked')`)
    assert.ok(existsSync(file))
    await a.click('.tools button', 'Backup'); await a.until(`document.querySelector('.backup')`)
    await a.click('.backup .quiet', 'Choose a file'); await answerDialog(file)
    await a.until(`document.querySelector('dl')`)
    await a.key('Enter'); await total(a, '₱10,518.00')
    return [dir, a]
  },
  async 'damaged records are recovered from the daily copy'() {
    const dir = folder('normal'), a = await open(dir)
    const kept = join(dir, 'data', 'backups')
    for (let i = 0; i < 50 && !(existsSync(kept) && readdirSync(kept).includes('daily-2026-12-31.db')); i++) await sleep(100)
    await a.close()
    writeFileSync(join(dir, 'data', 'data.db'), 'scrambled '.repeat(5000))
    const b = await open(dir)
    assert.match(await b.text('h1'), /did not open/)
    await b.until(`document.querySelector('.copies button')`)
    await b.shot('damaged-copies')
    await b.click('.copies button'); await b.until(`document.querySelector('dl')`)
    await b.key('Enter'); await total(b, '₱10,518.00')
    await b.until(`document.querySelector('.write')`)
    await b.js(`document.querySelector('.write .w-amount').focus()`); await b.type('18')
    await b.key('Enter'); await total(b, '₱10,500.00')
    await b.close()
    const c = await open(dir)
    assert.equal(await answer(c), '₱10,500.00')
    assert.ok(readdirSync(kept).some((f) => f.startsWith('damaged')), 'the damaged file is kept')
    return [dir, c]
  },
  async 'a new computer: wrong file, then the right one'() {
    const old = folder('normal'), dir = folder(), bad = join(dir, 'photo.db')
    writeFileSync(bad, 'just a picture '.repeat(300))
    const a = await open(dir, { pick: bad })
    await a.click('.find'); await a.until(`document.querySelector('.backup')`)
    await a.until(`document.querySelector('.backup').innerText.includes('no copies')`)
    await a.click('.backup .quiet', 'Choose a file')
    await a.until(`document.querySelector('.backup [role=alert]').innerText.includes('not a copy')`)
    await a.shot('backup-first')
    await a.key('Escape'); await a.until(`document.querySelector('.start')`); await a.close()
    const b = await open(dir, { pick: join(old, 'data', 'data.db') })
    await b.click('.find'); await b.until(`document.querySelector('.backup')`)
    await b.click('.backup .quiet', 'Choose a file'); await b.until(`document.querySelector('dl')`)
    await b.key('Enter'); await total(b, '₱10,518.00')
    await clean(old)
    return [dir, b]
  },
  async 'accounts: add, rename, remove, and one that comes back'() {
    const dir = folder('normal'), a = await open(dir)
    const said = (text) => a.until(`document.querySelector('.accounts .message').innerText.includes(${JSON.stringify(text)})`)
    const alert = (text) => a.until(`document.querySelector('.accounts [role=alert]').innerText.includes(${JSON.stringify(text)})`)
    const opened = () => a.until(`document.querySelector('.accounts .editor')?.contains(document.activeElement)`)
    await a.click('.tools button', 'Accounts'); await a.until(`document.activeElement.matches('.accounts .name')`)
    await a.shot('accounts')
    await a.click('.add'); await opened()
    await a.key('Enter'); await alert('Give the account a name')
    await a.type('gcash'); await a.key('Enter'); await alert('same name')
    await a.js('document.activeElement.select()')
    await a.type('Maya'); await a.key('Tab'); await a.key('Tab'); await a.type('5oo'); await a.key('Enter'); await alert('1234.50')
    await a.shot('accounts-add')
    await a.js('document.activeElement.select()'); await a.type('500'); await a.key('Enter')
    await said('Account added'); await total(a, '₱11,018.00')
    assert.equal(await a.js(`return document.activeElement.className`), 'quiet add', 'focus goes back')
    await a.key('z', 2); await total(a, '₱10,518.00'); await a.until(`!document.querySelector('.list').innerText.includes('Maya')`)
    await a.click('.add'); await opened(); await a.type('Maya'); await a.key('Tab'); await a.key('Tab'); await a.type('500'); await a.key('Enter'); await total(a, '₱11,018.00')
    // One with money in it cannot go.
    await a.click('.accounts .name', 'Maya'); await opened()
    await a.type('Maya Wallet'); await a.key('Enter'); await said('Name changed')
    await a.click('.accounts .name', 'Maya Wallet'); await opened()
    await a.click('.editor .quiet', 'Remove'); await alert('still money in it')
    await a.shot('accounts-remove')
    await a.key('Escape'); await a.until(`!document.querySelector('.accounts .editor')`)
    assert.match(await a.js('return document.activeElement.innerText'), /Maya Wallet/)
    await a.key('Escape'); await a.until(`!document.querySelector('.accounts')`)
    assert.equal(await a.js('return document.activeElement.innerText'), 'Accounts')
    const maya = await a.js(`return [...document.querySelectorAll('.w-acct option')].find(o=>o.innerText==='Maya Wallet').value`)
    await set(a, '.w-acct', maya)
    await a.js(`document.querySelector('.w-amount').focus()`); await a.type('500'); await a.key('Tab'); await a.type('Sapatos'); await a.key('Enter'); await total(a, '₱10,518.00')
    await a.click('.tools button', 'Accounts'); await a.until(`document.querySelector('.accounts')`)
    await a.click('.accounts .name', 'Maya Wallet'); await opened(); await a.click('.editor .quiet', 'Remove'); await said('Account removed')
    await a.key('Escape'); await a.until(`!document.querySelector('.accounts')`)
    // Its old entry still says where it was paid from, and a new amount brings it back.
    assert.match(await a.text('.past'), /Sapatos\s+Maya Wallet/)
    await openLine(a, 'Sapatos')
    assert.equal(await a.js(`return document.querySelector('.editor .f-acct select').selectedOptions[0].innerText`), 'Maya Wallet')
    await a.type('400'); await a.key('Enter'); await total(a, '₱10,618.00')
    await a.until(`document.querySelector('.message').innerText.includes('Maya Wallet is back')`)
    await a.shot('accounts-back')
    return [dir, a]
  },
  async 'change payday and language'() {
    const dir = folder('normal'), a = await open(dir)
    await a.click('.tools button', 'Accounts'); await a.until(`document.querySelector('.payday-change')`)
    await a.click('.payday-change'); await a.until(`document.activeElement.matches('.editor input')`)
    await a.click('.choices input[value=two_weeks]'); await a.until(`document.querySelector('.editor [role=alert]').innerText.includes('Choose a date')`)
    await a.click('.editor .main'); await sleep(150)
    assert.equal(await answer(a), '₱10,518.00', 'nothing saved without a date')
    await a.click('.choices input[value=monthly]'); await a.until(`document.querySelector('.more input[type=number]')`)
    await set(a, '.more input[type=number]', '5')
    await a.until(`document.querySelector('.next').innerText.includes('Tue, Jan 5')`)
    assert.equal(await a.js(`const b=document.querySelector('.editor .main').getBoundingClientRect();return b.bottom<=document.querySelector('footer').getBoundingClientRect().top`), true, 'the save button is in sight')
    await a.shot('accounts-payday')
    await a.click('.editor .main')
    // Only Meralco falls before Jan 5: 19317 - 750 - 1850, over 5 days.
    await total(a, '₱16,717.00'); assert.match(await a.text('.perday'), /₱3,343\.40 a day for 5 days/)
    assert.match(await a.text('.accounts'), /Once a month, on day 5/)
    await a.key('z', 2); await total(a, '₱10,518.00')
    assert.match(await a.text('.accounts'), /15th and last day/)
    await a.click('fieldset input[name=lang]:not(:checked)'); await a.until(`document.querySelector('footer').innerText.includes('Hanggang sweldo')`)
    await a.close()
    const b = await open(dir, { lang: 'fil' })
    assert.equal(await answer(b), '₱10,518.00')
    return [dir, b]
  },
  async 'a bill already caught by a balance check is not counted twice'() {
    const dir = folder('normal'), a = await open(dir)
    await a.click('.tools button'); await a.until(`document.querySelector('.real')`)
    await a.js(`document.querySelectorAll('.real')[2].focus()`); await a.type('13045'); await a.key('Enter')
    // 2,000 left BPI unlisted: 10,518 - 2,000.
    await total(a, '₱8,518.00')
    const pay = () => a.click('.coming .quiet[aria-label*=Meralco]')
    await pay()
    await a.until(`document.querySelector('.caught')?.contains(document.activeElement)`, 'asked about the unlisted 2,000')
    assert.match(await a.text('.caught'), /₱2,000\.00.*BPI.*Dec 31/s)
    await a.shot('caught')
    await a.key('Enter')
    // Meralco is no longer waiting, and its money was already gone: 8,518 + 1,850.
    await total(a, '₱10,368.00')
    assert.match(await a.text('.past'), /Unlisted spending\s+BPI\s+150\.00/)
    await a.key('z', 2); await total(a, '₱8,518.00')
    // Escape changes nothing; "No" pays it as usual.
    await pay(); await a.until(`document.querySelector('.caught')`); await a.key('Escape')
    await a.until(`!document.querySelector('.caught')`); assert.equal(await answer(a), '₱8,518.00')
    assert.match(await a.js(`return document.activeElement.getAttribute('aria-label')`), /Meralco/, 'focus goes back')
    await pay(); await a.until(`document.querySelector('.caught')`)
    await a.click('.caught .no'); await a.until(`document.activeElement.id==='pay-from'`)
    await a.key('Enter'); await a.until(`!document.querySelector('.ahead').innerText.includes('Meralco')`)
    assert.equal(await answer(a), '₱8,518.00')
    // Rent is more than the unlisted amount, so there is nothing to ask.
    await a.click('.coming .quiet[aria-label*=Rent]'); await a.until(`document.activeElement.id==='pay-from'`)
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
    for (const width of [340, 400, 760, 1040]) {
      await a.send('Emulation.setDeviceMetricsOverride', { width, height: 760, deviceScaleFactor: 1, mobile: false }); await sleep(80)
      assert.equal(await a.js(`return [...document.querySelectorAll('footer *')].filter(e=>e.getBoundingClientRect().right>innerWidth).length`), 0, `footer spills at ${width}`)
    }
    await a.send('Emulation.setDeviceMetricsOverride', { width: 400, height: 760, deviceScaleFactor: 1, mobile: false })
    const big = folder('normal'), b = await open(big, { zoom: 2 })
    assert.equal(await b.js(`return document.querySelector('.w-amount').getBoundingClientRect().bottom<=document.querySelector('footer').getBoundingClientRect().top`), true, 'amount box is whole at 200% text')
    await b.close(); await clean(big)
    const seen = new Set()
    for (let i = 0; i < 22; i++) { seen.add(await a.js(`const e=document.activeElement;return e.getAttribute('aria-label')||e.innerText`)); await a.key('Tab') }
    for (const want of ['Amount', 'What was it for?', 'Account', 'Add', 'Kind of entry', 'Mark paid: Rent', 'Change Rent', 'Check balances']) assert.ok(seen.has(want), `Tab never reached ${want}`)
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
