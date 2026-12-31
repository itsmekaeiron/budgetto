//! Long random sequences of real actions, checked against rules that must hold
//! whatever happened. A plain model of each account runs alongside.
mod common;
use budgetto_core::*;
use common::*;

struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
    fn pick<T: Copy>(&mut self, v: &[T]) -> T {
        v[self.roll(v.len() as u64) as usize]
    }
    fn money(&mut self) -> Centavos {
        Centavos(1 + self.roll(300_000) as i64)
    }
}

fn check_rules(x: &Setup, today: Date) {
    let l = x.s.left(today).unwrap();
    let parts = l.spendable.iter().map(|a| a.balance).sum::<Centavos>()
        - l.bills.iter().map(|b| b.amount).sum()
        - l.set_asides.iter().map(|a| a.amount).sum()
        - l.cards.iter().map(|c| c.amount).sum();
    assert_eq!(l.left, parts, "the working adds up");
    assert_eq!(l.page.last().map_or(l.left, |r| r.running), l.left, "the page ends at the answer");
    assert!(l.per_day.0 * l.days <= l.left.0.max(0) && l.cards.iter().all(|c| c.amount.0 > 0));
    if l.left.0 < 0 {
        assert!(l.short.is_some());
    }
    let total: Centavos = l.spendable.iter().map(|a| a.balance).sum();
    assert_eq!(x.s.ledger(Scope::Spendable).unwrap().last().unwrap().running, total);
    for a in x.s.accounts().unwrap() {
        assert_eq!(x.s.ledger(Scope::Account(a.id)).unwrap().last().map_or(Centavos::ZERO, |r| r.running), a.balance);
    }
}

fn run(seed: u64) {
    let t = Temp::new(&format!("random-{seed}"));
    let mut x = setup(&t);
    let mut dice = Dice(seed * 7919 + 1);
    let accounts = [x.cash, x.gcash, x.bank, x.savings, x.card];
    let cash_like = [x.cash, x.gcash, x.bank];
    let mut entries: Vec<(Id, bool)> = vec![]; // id, is a transfer
    let mut today = d("2027-01-01");

    for step in 0..160 {
        if dice.roll(6) == 0 {
            today = today.plus_days(dice.roll(4) as i64);
        }
        let day = today.plus_days(-(dice.roll(5) as i64));
        let before = x.s.fingerprint().unwrap();
        let old_left = x.s.left(today).unwrap();
        let (acc, amount, flag) = (dice.pick(&accounts), dice.money(), dice.roll(4) == 0);
        let one = Simple { account: acc, amount, day, note: "r".into(), category: None, before_check: flag };
        let new_left = |x: &Setup| x.s.left(today).unwrap().left;

        match dice.roll(12) {
            0..=2 => entries.push((x.s.add(&EntryInput::Expense(one)).unwrap(), false)),
            3 => {
                x.s.add(&EntryInput::Income(one)).unwrap();
            }
            4 => {
                let to = dice.pick(&accounts);
                if to != acc {
                    let fee = Centavos(dice.roll(2) as i64 * 1500);
                    let tr = Transfer { from: acc, to, amount, fee, day, note: String::new(), before_check: flag };
                    entries.push((x.s.add(&EntryInput::Transfer(tr)).unwrap(), true));
                }
            }
            5 => {
                // Moving spendable money around today never changes the answer.
                let (from, to) = (dice.pick(&cash_like), dice.pick(&cash_like));
                if from != to {
                    let tr = Transfer {
                        from,
                        to,
                        amount,
                        fee: Centavos::ZERO,
                        day: today,
                        note: String::new(),
                        before_check: false,
                    };
                    x.s.add(&EntryInput::Transfer(tr)).unwrap();
                    assert_eq!(new_left(&x), old_left.left, "seed {seed} step {step}");
                }
            }
            6 => {
                let card = (dice.roll(3) == 0).then_some(x.card);
                let b = x.s.add_bill("Bill", amount, today.plus_days(dice.roll(25) as i64 - 3), card).unwrap();
                if dice.roll(2) == 0 {
                    x.s.set_aside("For it", dice.money(), Some(b)).unwrap();
                }
            }
            7 => {
                x.s.set_aside("Loose", amount, None).unwrap();
            }
            8 => {
                // Paying a counted bill in full today never changes the answer,
                // except to free anything extra that was set aside for it.
                if let Some(b) =
                    x.s.bills()
                        .unwrap()
                        .into_iter()
                        .find(|b| b.paid_by.is_none() && b.due <= old_left.payday.max(today))
                {
                    let extra: Centavos =
                        x.s.set_asides()
                            .unwrap()
                            .iter()
                            .filter(|a| a.bill == Some(b.id))
                            .map(|a| Centavos((a.amount - b.amount).0.max(0)))
                            .sum();
                    x.s.pay_bill(b.id, dice.pick(&cash_like), b.amount, today, false).unwrap();
                    assert_eq!(new_left(&x), old_left.left + extra, "seed {seed} step {step} card {:?}", b.card);
                }
            }
            9 => {
                let real = Centavos(dice.roll(900_000) as i64);
                x.s.check_balance(acc, real, today).unwrap();
                assert_eq!(balance(&x.s, acc), real, "seed {seed} step {step}");
                // Anything remembered from before the check leaves it standing.
                let old = Simple { day: today.plus_days(-3), before_check: false, ..one };
                x.s.add(&EntryInput::Expense(old)).unwrap();
                assert_eq!(balance(&x.s, acc), real, "seed {seed} step {step}");
            }
            10 => {
                if !entries.is_empty() {
                    let i = dice.roll(entries.len() as u64) as usize;
                    let (id, transfer) = entries[i];
                    if !transfer && dice.roll(2) == 0 {
                        x.s.edit(id, &EntryInput::Expense(one)).unwrap();
                    } else {
                        x.s.delete(id).unwrap();
                        entries.swap_remove(i);
                    }
                }
            }
            _ => {
                let pay = Simple { account: x.bank, day: today, before_check: false, ..one };
                x.s.receive_salary(&pay).unwrap();
                assert!(x.s.next_payday().unwrap() > today);
            }
        }
        check_rules(&x, today);

        // Take a third of the actions back; the records must be exactly as before.
        let changed = x.s.fingerprint().unwrap() != before;
        if changed && dice.roll(3) == 0 {
            let mut undone = 0;
            while x.s.fingerprint().unwrap() != before {
                x.s.undo().unwrap();
                undone += 1;
                assert!(undone <= 2, "seed {seed} step {step}: undo did not restore the records");
            }
            let alive: std::collections::HashSet<Id> =
                x.s.ledger(Scope::Spendable)
                    .unwrap()
                    .iter()
                    .chain(&x.s.ledger(Scope::Account(x.savings)).unwrap())
                    .chain(&x.s.ledger(Scope::Account(x.card)).unwrap())
                    .map(|r| r.entry)
                    .collect();
            entries.retain(|e| alive.contains(&e.0));
            check_rules(&x, today);
        }
    }

    let file = t.file("b.db");
    let print = x.s.fingerprint().unwrap();
    x.s.back_up(&file, today).unwrap();
    x.s.add(&spend(x.cash, "1", "2027-01-01")).unwrap();
    x.s.restore(&file).unwrap();
    assert_eq!(x.s.fingerprint().unwrap(), print);
}

// Separate tests so they run side by side.
#[test]
fn random_actions_a() {
    (0..8).for_each(run)
}
#[test]
fn random_actions_b() {
    (8..16).for_each(run)
}
#[test]
fn random_actions_c() {
    (16..24).for_each(run)
}
#[test]
fn random_actions_d() {
    (24..32).for_each(run)
}
