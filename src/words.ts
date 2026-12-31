import { computed, ref } from 'vue'

export type Lang = 'en' | 'fil'
const saved = localStorage.getItem('lang')
export const lang = ref<Lang>(saved === 'fil' || (!saved && /^(fil|tl)/.test(navigator.language)) ? 'fil' : 'en')
export function setLang(l: Lang) {
  lang.value = l
  localStorage.setItem('lang', l)
  document.documentElement.lang = l
}
document.documentElement.lang = lang.value

const en = {
  date: 'Date', entry: 'Entry', account: 'Account', out: 'Out', in: 'In', balance: 'Balance',
  left: 'Left until payday', shortBy: 'Short before payday',
  aDay: (n: number) => (n === 1 ? 'for today' : `a day for ${n} days`),
  payday: (d: string) => `Payday ${d}`,
  paydayLate: (d: string) => `Payday was ${d}. Has your salary arrived? Record it when it does.`,
  paydayToday: 'Payday is today. Record your salary when it arrives.',
  runsOut: (d: string, n: string) => `Runs out around ${d}, at ${n}. Estimate from listed bills.`,
  alreadyOut: 'Your accounts add up to less than zero. Check their balances.',
  today: 'Today', now: 'You have now', add: 'Add',
  spent: 'Spent', moneyIn: 'Money in', moved: 'Moved', bill: 'Bill', salary: 'Salary',
  amount: 'Amount', note: { spent: 'What was it for?', moneyIn: 'Where from?', moved: '', bill: 'Which bill?', salary: 'Note' }, kind: 'Kind of entry', due: 'Due', spentFrom: 'Account',
  noBills: 'No bills before payday yet. Choose “Bill” above to add one.',
  paid: 'Mark paid', paidFrom: 'Paid from', cancel: 'Cancel', overdue: 'Overdue', shortHere: 'Short',
  staleSome: (who: string, n: number) => `${who} not checked for ${n} days, so this may be off.`,
  stale: (n: number) => `Balances not checked for ${n} days, so this may be off.`,
  from: (n: string) => `From ${n}`, to: (n: string) => `To ${n}`, fromLabel: 'From', toLabel: 'To', fee: 'Fee',
  edit: {
    open: (n: string) => `Change ${n}`, save: 'Save change', remove: 'Delete', changed: 'Changed.', removed: 'Deleted.', listed: 'Listed.',
    held: 'Saved. Your balance check still holds, so “unlisted” took up the difference.',
    opening: 'This is what you started with. If it was wrong, check your balances and the page corrects itself.',
    unlisted: (a: string) => `A balance check found ₱${a} that isn’t listed. What was it?`, other: 'Something else', name: 'List it',
  },
  check: {
    open: 'Check balances', title: 'What do you really have?',
    hint: 'Open each app and count your cash. Skip any you can’t check now.',
    last: 'Last checked', listed: 'On this page', real: 'Really have', gap: 'Difference', matches: 'Matches',
    asks: {
      bill: (n: string, a: string) => `I paid ${n}, ₱${a}, from here`, salary: (_: string, a: string) => `My salary of ₱${a} arrived here`,
      to: (n: string, a: string) => `I moved ₱${a} from here to ${n}`, from: (n: string, a: string) => `I moved ₱${a} here from ${n}`,
    },
    out: (a: string) => `₱${a} will be listed as unlisted spending`, in: (a: string) => `₱${a} will be listed as unlisted money in`,
    save: 'Save check', needOne: 'Type at least one real balance', saved: 'Balances corrected.',
  },
  opening: 'Starting balance', expense: 'Spent', income: 'Money in', transfer: 'Moved', unlisted_out: 'Unlisted spending', unlisted_in: 'Unlisted money in',
  setAside: 'Set aside', card: 'Card purchases to pay',
  forward: 'Carried forward', undo: 'Undo', undone: 'Undone.',
  saved: { spent: 'Saved.', moneyIn: 'Saved.', moved: 'Move saved.', bill: 'Bill added.', salary: 'Salary recorded.', paid: 'Marked as paid.' },
  dateWarning: 'Some entries are dated after today. Check this computer’s date.',
  errors: {
    bad_amount: 'Type an amount like 1234.50', not_positive: 'Type an amount above zero', too_large: 'That amount is too large',
    bad_date: 'Choose a date', day_outside: 'Choose a date from your first day here up to today', empty_name: 'Give the bill a name', already_paid: 'That bill is already paid', nothing_to_undo: 'Nothing to undo',
    same_account: 'Choose two different accounts', name_taken: 'Two accounts have the same name', newer_version: 'These records were saved by a newer version of the app. Update the app to open them.',
    damaged: 'The records file is damaged or in use. It has not been changed.',
    storage: 'Could not save to this computer. Check that the disk is not full, then try again.', other: 'That did not work. Nothing was changed.',
  } as Record<string, string>,
  cannotOpen: 'Your records did not open', retry: 'Try again',
  startTitle: 'What do you have right now?', startHint: 'Count only money you would spend. Leave out savings. Blank rows are skipped.',
  cash: 'Cash', bank: 'Bank', accountName: 'Account name', bankHint: 'Bank name',
  paydayQ: 'When is payday?',
  rules: { '15_last': '15th and last day', '15_30': '15th and 30th', two_weeks: 'Every two weeks', monthly: 'Once a month' },
  firstDay: 'A recent or coming payday', dayOfMonth: 'Day of the month',
  shiftQ: 'If it falls on a weekend', shifts: { earlier: 'Paid earlier', later: 'Paid later', none: 'Same day' },
  next: (d: string) => `Next payday: ${d}`, paidToday: 'Today’s salary is already in the amounts above',
  begin: 'Show what’s left', needOne: 'Fill in at least one amount',
}
const fil: typeof en = {
  date: 'Petsa', entry: 'Tala', account: 'Account', out: 'Labas', in: 'Pasok', balance: 'Balanse',
  left: 'Hanggang sweldo', shortBy: 'Kulang bago sweldo',
  aDay: (n) => (n === 1 ? 'para ngayong araw' : `kada araw, ${n} araw`),
  payday: (d) => `Sweldo sa ${d}`,
  paydayLate: (d) => `Sweldo dapat noong ${d}. Dumating na ba? Itala kapag nandiyan na.`,
  paydayToday: 'Sweldo ngayon. Itala kapag dumating na.',
  runsOut: (d, n) => `Mauubos sa bandang ${d}, sa ${n}. Tantiya mula sa mga nakalistang bayarin.`,
  alreadyOut: 'Mas mababa sa zero ang kabuuan ng mga account mo. Tingnan ang mga balanse.',
  today: 'Ngayon', now: 'Pera mo ngayon', add: 'Itala',
  spent: 'Gastos', moneyIn: 'Pasok', moved: 'Inilipat', bill: 'Bayarin', salary: 'Sweldo',
  amount: 'Halaga', note: { spent: 'Para saan?', moneyIn: 'Galing saan?', moved: '', bill: 'Anong bayarin?', salary: 'Paalala' }, kind: 'Uri ng tala', due: 'Takdang araw', spentFrom: 'Account',
  noBills: 'Wala pang bayarin bago sweldo. Piliin ang “Bayarin” sa itaas para magdagdag.',
  paid: 'Nabayaran na', paidFrom: 'Binayaran mula sa', cancel: 'Huwag muna', overdue: 'Lampas na', shortHere: 'Kulang',
  staleSome: (who, n) => `${n} araw nang hindi natitingnan ang ${who}, kaya maaaring hindi ito eksakto.`,
  stale: (n) => `${n} araw nang hindi natitingnan ang mga balanse, kaya maaaring hindi ito eksakto.`,
  from: (n) => `Mula ${n}`, to: (n) => `Papunta ${n}`, fromLabel: 'Mula sa', toLabel: 'Papunta sa', fee: 'Fee',
  edit: {
    open: (n) => `Baguhin ang ${n}`, save: 'I-save', remove: 'Burahin', changed: 'Nabago.', removed: 'Nabura.', listed: 'Nailista.',
    held: 'Naitala. Tama pa rin ang tiningnan mong balanse, kaya sa “di nailista” napunta ang diperensiya.',
    opening: 'Ito ang panimula mo. Kung mali, itugma ang mga balanse at itatama ito ng pahina.',
    unlisted: (a) => `May ₱${a} na wala sa listahan nang tingnan mo ang balanse. Ano iyon?`, other: 'Iba pa', name: 'Ilista',
  },
  check: {
    open: 'Itugma ang balanse', title: 'Magkano talaga ang pera mo?',
    hint: 'Buksan ang bawat app at bilangin ang cash. Laktawan ang hindi mo matingnan ngayon.',
    last: 'Huling tingin', listed: 'Nasa pahinang ito', real: 'Totoong laman', gap: 'Diperensiya', matches: 'Tugma',
    asks: {
      bill: (n, a) => `Binayaran ko ang ${n}, ₱${a}, mula rito`, salary: (_, a) => `Dumating dito ang sweldo kong ₱${a}`,
      to: (n, a) => `Naglipat ako ng ₱${a} mula rito papunta sa ${n}`, from: (n, a) => `Naglipat ako ng ₱${a} dito mula sa ${n}`,
    },
    out: (a) => `₱${a} ang itatala bilang gastos na di nailista`, in: (a) => `₱${a} ang itatala bilang pasok na di nailista`,
    save: 'I-save', needOne: 'Maglagay ng kahit isang totoong balanse', saved: 'Naitama ang mga balanse.',
  },
  opening: 'Panimulang balanse', expense: 'Gastos', income: 'Pumasok na pera', transfer: 'Inilipat', unlisted_out: 'Gastos na di nailista', unlisted_in: 'Pasok na di nailista',
  setAside: 'Nakatabi', card: 'Babayaran sa card',
  forward: 'Dala mula sa nakaraan', undo: 'Ibalik', undone: 'Naibalik.',
  saved: { spent: 'Naitala.', moneyIn: 'Naitala.', moved: 'Naitala ang paglipat.', bill: 'Naidagdag ang bayarin.', salary: 'Naitala ang sweldo.', paid: 'Minarkahang bayad na.' },
  dateWarning: 'May mga talang lampas sa petsa ngayon. Tingnan ang petsa ng computer.',
  errors: {
    bad_amount: 'Mag-type ng halaga, gaya ng 1234.50', not_positive: 'Dapat higit sa zero ang halaga', too_large: 'Masyadong malaki ang halaga',
    bad_date: 'Pumili ng petsa', day_outside: 'Pumili ng petsa mula sa unang araw mo rito hanggang ngayon', empty_name: 'Lagyan ng pangalan ang bayarin', already_paid: 'Bayad na ang bayaring iyan', nothing_to_undo: 'Walang maibabalik',
    same_account: 'Pumili ng dalawang magkaibang account', name_taken: 'May dalawang account na magkapareho ang pangalan', newer_version: 'Mas bagong bersyon ng app ang nag-save nito. I-update ang app para mabuksan.',
    damaged: 'Sira o ginagamit pa ang file ng mga tala. Walang binago rito.',
    storage: 'Hindi ma-save sa computer. Tingnan kung puno ang disk, saka subukan ulit.', other: 'Hindi nagawa. Walang nabago.',
  },
  cannotOpen: 'Hindi nabuksan ang mga tala mo', retry: 'Subukan ulit',
  startTitle: 'Magkano ang pera mo ngayon?', startHint: 'Bilangin lang ang perang panggastos. Huwag isama ang ipon. Lalaktawan ang mga blangko.',
  cash: 'Cash', bank: 'Bangko', accountName: 'Pangalan ng account', bankHint: 'Pangalan ng bangko',
  paydayQ: 'Kailan ang sweldo?',
  rules: { '15_last': 'Ika-15 at katapusan', '15_30': 'Ika-15 at ika-30', two_weeks: 'Tuwing dalawang linggo', monthly: 'Minsan sa isang buwan' },
  firstDay: 'Isang nakaraan o darating na sweldo', dayOfMonth: 'Araw ng buwan',
  shiftQ: 'Kapag tumapat sa Sabado o Linggo', shifts: { earlier: 'Mas maaga', later: 'Mas huli', none: 'Parehong araw' },
  next: (d) => `Susunod na sweldo: ${d}`, paidToday: 'Kasama na sa itaas ang sweldo ngayong araw',
  begin: 'Ipakita ang natitira', needOne: 'Maglagay ng kahit isang halaga',
}
export const t = computed(() => (lang.value === 'fil' ? fil : en))

const MONTHS = {
  en: ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'],
  fil: ['Ene', 'Peb', 'Mar', 'Abr', 'May', 'Hun', 'Hul', 'Ago', 'Set', 'Okt', 'Nob', 'Dis'],
}
const DAYS = {
  en: ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'],
  fil: ['Lin', 'Lun', 'Mar', 'Miy', 'Huw', 'Biy', 'Sab'],
}
/** "2027-01-15" as "Jan 15", with the weekday or year when asked. */
export function day(iso: string, show: { week?: boolean; year?: boolean } = {}): string {
  const [y, m, d] = iso.split('-').map(Number)
  const text = `${MONTHS[lang.value][m - 1]} ${d}`
  const week = show.week ? `${DAYS[lang.value][new Date(y, m - 1, d).getDay()]}, ` : ''
  return week + text + (show.year ? `, ${y}` : '')
}
/** Whole days from one date to another. */
export function daysBetween(a: string, b: string): number {
  const n = (s: string) => { const [y, m, d] = s.split('-').map(Number); return Date.UTC(y, m - 1, d) }
  return Math.round((n(b) - n(a)) / 86_400_000)
}
/** Today on this computer's own calendar, not in UTC. */
export function today(): string {
  const n = new Date()
  return `${n.getFullYear()}-${String(n.getMonth() + 1).padStart(2, '0')}-${String(n.getDate()).padStart(2, '0')}`
}
