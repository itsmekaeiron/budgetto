use crate::store::{read_accounts, read_bills, read_schedule, read_set_asides};
use crate::{Account, AccountKind, Centavos, Date, Id, Result, Store};
use rusqlite::Connection;

/// "Left until payday" with its full working. The parts always add up to `left`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Left {
    pub left: Centavos,
    /// `left` spread over the days before payday, rounded down. Zero when short.
    pub per_day: Centavos,
    /// Days to cover, counting today and not payday. At least 1.
    pub days: i64,
    pub payday: Date,
    /// Payday has come but no salary is recorded yet.
    pub payday_overdue: bool,

    pub spendable: Vec<Account>,
    pub cards: Vec<CardHold>,
    pub set_asides: Vec<SetAsideHold>,
    /// Unpaid bills due up to and including payday, plus any overdue.
    pub bills: Vec<BillDue>,

    /// The same sum as a page that runs from today to payday.
    pub page: Vec<PageRow>,
    /// The first point where the money falls short, if it does. An estimate: it
    /// covers known bills only, not everyday spending.
    pub short: Option<Shortfall>,
}

/// Card purchases not yet paid for. Older debt is left out, because it is
/// planned as a bill for the amount the person means to pay.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardHold {
    pub card: Id,
    pub name: String,
    pub amount: Centavos,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetAsideHold {
    pub id: Id,
    pub name: String,
    /// The part not already counted by the bill it is for.
    pub amount: Centavos,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BillDue {
    pub id: Id,
    pub name: String,
    pub amount: Centavos,
    pub due: Date,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageRow {
    pub kind: PageRowKind,
    /// Never earlier than today; overdue bills are shown as due now.
    pub day: Date,
    pub change: Centavos,
    pub running: Centavos,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageRowKind {
    Card(Id),
    SetAside(Id),
    Bill(Id),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortfall {
    pub day: Date,
    pub cause: Option<PageRowKind>,
}

/// What is owed on a card, split into debt from before and purchases since.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Debt {
    old: i64,
    new: i64,
    credit: i64,
}

impl Debt {
    fn spend(&mut self, amount: i64) {
        let from_credit = amount.min(self.credit);
        self.credit -= from_credit;
        self.new += amount - from_credit;
    }

    /// A planned payment goes to old debt first, since that is what the bill was
    /// for. Any other payment goes to new purchases first.
    fn pay(&mut self, amount: i64, planned: bool) {
        let mut rest = amount;
        let mut take = |part: &mut i64| {
            let n = rest.min(*part);
            *part -= n;
            rest -= n;
        };
        if planned {
            take(&mut self.old);
            take(&mut self.new);
        } else {
            take(&mut self.new);
            take(&mut self.old);
        }
        self.credit += rest;
    }

    /// Held back beyond the `planned` card bills already counted. Together they
    /// cover all new purchases and as much old debt as is planned, once each.
    fn hold(&self, planned: i64) -> i64 {
        (self.new + planned.min(self.old)).max(planned) - planned
    }
}

fn card_debt(c: &Connection, card: Id) -> Result<Debt> {
    let mut debt = Debt::default();
    let mut s = c.prepare_cached(
        "SELECT l.centavos, e.kind = 'opening',
                EXISTS (SELECT 1 FROM bill b WHERE b.paid_entry_id = e.id AND b.card_id = l.account_id)
         FROM line l JOIN entry e ON e.id = l.entry_id
         WHERE l.account_id = ? ORDER BY e.kind <> 'opening', e.day, e.id",
    )?;
    let mut rows = s.query([card])?;
    while let Some(r) = rows.next()? {
        let (amount, opening, planned): (i64, bool, bool) = (r.get(0)?, r.get(1)?, r.get(2)?);
        match (amount < 0, opening) {
            (true, true) => debt.old += -amount,
            (true, false) => debt.spend(-amount),
            (false, _) => debt.pay(amount, planned),
        }
    }
    Ok(debt)
}

impl Store {
    pub fn left(&self, today: Date) -> Result<Left> {
        // One read transaction, so every part comes from the same moment.
        let tx = self.conn.unchecked_transaction()?;
        let c: &Connection = &tx;
        let (schedule, awaiting) = read_schedule(c)?;
        let payday = schedule.actual(awaiting);
        let accounts = read_accounts(c)?;
        // A late salary must not hide a bill that has come due since.
        let until = payday.max(today);

        let due: Vec<_> = read_bills(c)?.into_iter().filter(|b| b.paid_by.is_none() && b.due <= until).collect();

        let mut cards = Vec::new();
        for a in accounts.iter().filter(|a| a.kind == AccountKind::Card) {
            let planned: Centavos = due.iter().filter(|b| b.card == Some(a.id)).map(|b| b.amount).sum();
            let amount = Centavos(card_debt(c, a.id)?.hold(planned.0));
            if amount != Centavos::ZERO {
                cards.push(CardHold { card: a.id, name: a.name.clone(), amount });
            }
        }

        let mut set_asides = Vec::new();
        for s in read_set_asides(c)? {
            let covered = due.iter().find(|b| Some(b.id) == s.bill).map_or(0, |b| b.amount.0);
            let amount = Centavos((s.amount.0 - covered).max(0));
            if amount != Centavos::ZERO {
                set_asides.push(SetAsideHold { id: s.id, name: s.name, amount });
            }
        }

        let bills: Vec<BillDue> =
            due.into_iter().map(|b| BillDue { id: b.id, name: b.name, amount: b.amount, due: b.due }).collect();
        let spendable: Vec<Account> = accounts.into_iter().filter(|a| a.spendable).collect();

        let mut running: Centavos = spendable.iter().map(|a| a.balance).sum();
        let mut short = (running.0 < 0).then_some(Shortfall { day: today, cause: None });
        let mut page = Vec::new();
        let held = cards.iter().map(|h| (PageRowKind::Card(h.card), today, h.amount));
        let aside = set_asides.iter().map(|h| (PageRowKind::SetAside(h.id), today, h.amount));
        let ahead = bills.iter().map(|b| (PageRowKind::Bill(b.id), b.due.max(today), b.amount));
        for (kind, day, amount) in held.chain(aside).chain(ahead) {
            running -= amount;
            if running.0 < 0 && short.is_none() {
                short = Some(Shortfall { day, cause: Some(kind) });
            }
            page.push(PageRow { kind, day, change: -amount, running });
        }

        let days = today.days_until(payday).max(1);
        Ok(Left {
            left: running,
            per_day: Centavos(running.0.max(0) / days),
            days,
            payday,
            payday_overdue: payday <= today,
            spendable,
            cards,
            set_asides,
            bills,
            page,
            short,
        })
    }
}
