//! Checking several real balances at once, and asking what explains each gap.

use crate::store::{active_kind, check_in, insert_input, pay_bill_in, salary_in};
use crate::{AccountKind, Centavos, Date, EntryInput, Id, Maybe, Result, Simple, Store, Transfer};

/// What the person really has in one account, and which questions they said yes to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Real {
    pub account: Id,
    pub actual: Centavos,
    pub paid: Vec<Id>,
    pub salary: bool,
    pub moved: Option<Id>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ask {
    pub what: Maybe,
    pub amount: Centavos,
    pub yes: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub account: Id,
    pub expected: Centavos,
    pub difference: Centavos,
    pub asks: Vec<Ask>,
    /// What no answer explains. Saved as one unlisted entry.
    pub unlisted: Centavos,
}

/// More questions than this is a quiz, not a help.
const MOST_ASKS: usize = 3;

impl Store {
    /// Works out what a check would save, without saving it. Answers that no longer
    /// fit the amounts are dropped, so changing a number can never leave a wrong yes.
    pub fn look_into(&self, reals: &[Real], day: Date) -> Result<Vec<Finding>> {
        let gaps = reals.iter().map(|r| self.compare(r.account, r.actual, day)).collect::<Result<Vec<_>>>()?;
        let bills = self.bills()?;
        let amount_of = |id: Id| bills.iter().find(|b| b.id == id).map_or(Centavos::ZERO, |b| b.amount);
        let mut unlisted: Vec<Centavos> = gaps.iter().map(|g| g.difference).collect();
        let mut asks: Vec<Vec<Ask>> = vec![Vec::new(); reals.len()];

        // Bills. Each can be paid from one account only.
        let mut taken: Vec<Id> = Vec::new();
        let card = |i: usize| Ok::<_, crate::Error>(active_kind(&self.conn, reals[i].account)? == AccountKind::Card);
        for (i, gap) in gaps.iter().enumerate() {
            for m in &gap.maybe {
                let Maybe::PaidBill { bill, .. } = *m else { continue };
                let amount = amount_of(bill);
                if !card(i)? && reals[i].paid.contains(&bill) && !taken.contains(&bill) && amount <= unlisted[i].abs() {
                    taken.push(bill);
                    unlisted[i] += amount;
                    asks[i].push(Ask { what: *m, amount, yes: true });
                }
            }
        }
        for (i, gap) in gaps.iter().enumerate() {
            for m in &gap.maybe {
                let Maybe::PaidBill { bill, .. } = *m else { continue };
                let amount = amount_of(bill);
                if !card(i)? && !taken.contains(&bill) && amount <= unlisted[i].abs() && asks[i].len() < MOST_ASKS {
                    asks[i].push(Ask { what: *m, amount, yes: false });
                }
            }
        }

        // Moves: with another account in this check, or with one checked earlier.
        for i in 0..reals.len() {
            let gap = gaps[i].difference;
            if gap == Centavos::ZERO || unlisted[i] != gap {
                continue;
            }
            let now = (0..i)
                .filter(|&j| unlisted[j] == -gap && gaps[j].difference == -gap)
                .map(|j| (reals[j].account, Some(j)));
            let before = gaps[i].maybe.iter().filter_map(|m| match m {
                Maybe::TransferWith { account } if reals.iter().all(|r| r.account != *account) => {
                    Some((*account, None))
                }
                _ => None,
            });
            for (other, j) in now.chain(before).collect::<Vec<_>>() {
                let yes = reals[i].moved == Some(other) && unlisted[i] == gap;
                if yes {
                    unlisted[i] = Centavos::ZERO;
                    if let Some(j) = j {
                        unlisted[j] = Centavos::ZERO;
                        asks[j].retain(|a| a.yes);
                    }
                    asks[i].clear();
                }
                if yes || unlisted[i] == gap {
                    asks[i].insert(0, Ask { what: Maybe::TransferWith { account: other }, amount: gap.abs(), yes });
                }
            }
        }

        // Salary: one arrival, in one account.
        let mut arrived = false;
        for i in 0..reals.len() {
            if gaps[i].maybe.contains(&Maybe::SalaryArrived)
                && unlisted[i] == gaps[i].difference
                && reals[i].salary
                && !arrived
            {
                arrived = true;
                asks[i] = vec![Ask { what: Maybe::SalaryArrived, amount: unlisted[i], yes: true }];
                unlisted[i] = Centavos::ZERO;
            }
        }
        for i in 0..reals.len() {
            if !arrived && gaps[i].maybe.contains(&Maybe::SalaryArrived) && unlisted[i] == gaps[i].difference {
                asks[i].push(Ask { what: Maybe::SalaryArrived, amount: unlisted[i], yes: false });
            }
        }

        Ok(reals
            .iter()
            .zip(gaps)
            .zip(asks.into_iter().zip(unlisted))
            .map(|((r, g), (asks, unlisted))| Finding {
                account: r.account,
                expected: g.expected,
                difference: g.difference,
                asks,
                unlisted,
            })
            .collect())
    }

    /// Saves the checks and everything answered yes, as one step to undo.
    pub fn check_balances(&mut self, reals: &[Real], day: Date) -> Result<()> {
        let findings = self.look_into(reals, day)?;
        let mut moves = Vec::new();
        for f in &findings {
            for a in f.asks.iter().filter(|a| a.yes) {
                if let Maybe::TransferWith { account: other } = a.what {
                    let (from, to) =
                        if f.difference < Centavos::ZERO { (f.account, other) } else { (other, f.account) };
                    // If the other account was checked earlier, the move belongs before that check.
                    let earlier = !reals.iter().any(|r| r.account == other);
                    let found = self.opposite_unlisted(f.account, f.difference, day)?;
                    let on = found.iter().find(|(id, _)| earlier && *id == other).map_or(day, |(_, d)| *d);
                    moves.push(Transfer {
                        from,
                        to,
                        amount: a.amount,
                        fee: Centavos::ZERO,
                        day: on,
                        note: String::new(),
                        before_check: earlier,
                    });
                }
            }
        }
        self.act("check_balance", |tx| {
            for f in &findings {
                for a in f.asks.iter().filter(|a| a.yes) {
                    match a.what {
                        Maybe::PaidBill { bill, .. } => drop(pay_bill_in(tx, bill, f.account, a.amount, day, false)?),
                        Maybe::SalaryArrived => {
                            let s = Simple {
                                account: f.account,
                                amount: a.amount,
                                day,
                                note: String::new(),
                                category: None,
                                before_check: false,
                            };
                            salary_in(tx, &s)?;
                        }
                        Maybe::TransferWith { .. } => {}
                    }
                }
            }
            for t in moves {
                insert_input(tx, &EntryInput::Transfer(t))?;
            }
            // Last, so every entry above counts as already in the real balance.
            for r in reals {
                check_in(tx, r.account, r.actual, day)?;
            }
            Ok(())
        })
    }
}
