//! Turns core results into exactly what the page shows. Amounts leave here as
//! finished text, so the interface never does arithmetic on money.

use crate::commands::Payday;
use budgetto_core::*;
use serde::Serialize;

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Page {
    /// Nothing recorded yet.
    New,
    Ready(Box<Ready>),
}

#[derive(Serialize)]
pub struct Ready {
    past: Vec<PastRow>,
    /// Spendable money right now.
    now: Amount,
    accounts: Vec<AccountView>,
    /// Every account an entry may use, with those put away.
    names: Vec<(Id, String)>,
    schedule: Payday,
    ahead: Vec<AheadRow>,
    left: Amount,
    per_day: Amount,
    days: i64,
    payday: String,
    payday_overdue: bool,
    short: Option<Short>,
    /// The latest entry is after today, so the computer's date may be wrong.
    date_warning: bool,
    can_undo: bool,
    /// When a copy was last saved somewhere the person chose.
    last_copy: Option<String>,
}

#[derive(Serialize)]
pub struct Amount {
    /// Without the peso sign, for columns.
    text: String,
    negative: bool,
}

#[derive(Serialize)]
pub struct AccountView {
    id: Id,
    name: String,
    balance: Amount,
    /// The day it was last known to be right.
    checked: Option<String>,
}

#[derive(Serialize)]
pub struct PastRow {
    id: Id,
    kind: &'static str,
    day: String,
    note: String,
    from: Option<Id>,
    to: Option<Id>,
    out: Option<String>,
    r#in: Option<String>,
    balance: Amount,
}

#[derive(Serialize)]
pub struct AheadRow {
    id: Id,
    kind: &'static str,
    name: String,
    day: String,
    overdue: bool,
    out: String,
    balance: Amount,
    short: bool,
}

#[derive(Serialize)]
pub struct Short {
    day: String,
    /// What the money runs out at; none if it is already gone.
    name: Option<String>,
    by: String,
}

fn plain(c: Centavos) -> String {
    c.to_string().replace('₱', "")
}

impl From<Centavos> for Amount {
    fn from(c: Centavos) -> Amount {
        Amount { text: plain(c), negative: c < Centavos::ZERO }
    }
}

pub fn page(store: &Store, today: Date) -> Result<Page> {
    let left = match store.left(today) {
        Err(Error::NoSchedule) => return Ok(Page::New),
        other => other?,
    };
    let past: Vec<PastRow> = store
        .ledger(Scope::Spendable)?
        .into_iter()
        .map(|r| {
            // A move between spendable accounts shows on both sides and changes nothing.
            let moved = r.change == Centavos::ZERO;
            let amount = if moved { r.amount } else { r.change.abs() };
            PastRow {
                id: r.entry,
                kind: match r.kind {
                    RowKind::Opening => "opening",
                    RowKind::Expense if r.category.as_deref() == Some("fees") => "fee",
                    RowKind::Expense => "expense",
                    RowKind::Income => "income",
                    RowKind::Salary => "salary",
                    RowKind::Transfer => "transfer",
                    RowKind::Unlisted if r.change < Centavos::ZERO => "unlisted_out",
                    RowKind::Unlisted => "unlisted_in",
                },
                day: r.day.to_string(),
                note: r.note,
                from: r.from,
                to: r.to,
                out: (moved || r.change < Centavos::ZERO).then(|| plain(amount)),
                r#in: (moved || r.change > Centavos::ZERO).then(|| plain(amount)),
                balance: r.running.into(),
            }
        })
        .collect();

    let name_of = |kind: PageRowKind| match kind {
        PageRowKind::Bill(id) => left.bills.iter().find(|b| b.id == id).map(|b| b.name.clone()),
        PageRowKind::SetAside(id) => left.set_asides.iter().find(|s| s.id == id).map(|s| s.name.clone()),
        PageRowKind::Card(id) => left.cards.iter().find(|c| c.card == id).map(|c| c.name.clone()),
    };
    let ahead = left
        .page
        .iter()
        .map(|r| {
            let (kind, id) = match r.kind {
                PageRowKind::Bill(id) => ("bill", id),
                PageRowKind::SetAside(id) => ("set_aside", id),
                PageRowKind::Card(id) => ("card", id),
            };
            let due = left.bills.iter().find(|b| r.kind == PageRowKind::Bill(b.id)).map(|b| b.due);
            AheadRow {
                id,
                kind,
                name: name_of(r.kind).unwrap_or_default(),
                day: due.unwrap_or(r.day).to_string(),
                overdue: due.is_some_and(|d| d < today),
                out: plain(-r.change),
                balance: r.running.into(),
                short: r.running < Centavos::ZERO,
            }
        })
        .collect();

    let now: Centavos = left.spendable.iter().map(|a| a.balance).sum();
    // Until its first check, an account was last known right on the day it was added.
    let checked_on = |id, last: Option<Date>| {
        let added = || past.iter().find(|r| r.kind == "opening" && (r.to == Some(id) || r.from == Some(id)));
        last.map(|d| d.to_string()).or_else(|| added().map(|r| r.day.clone()))
    };
    let accounts: Vec<AccountView> = store
        .accounts()?
        .into_iter()
        .filter(|a| a.spendable)
        .map(|a| AccountView {
            checked: checked_on(a.id, a.last_check),
            id: a.id,
            name: a.name,
            balance: a.balance.into(),
        })
        .collect();
    let short = left.short.map(|s| Short {
        day: s.day.to_string(),
        name: s.cause.and_then(name_of),
        by: plain(left.left.abs()),
    });
    // Days are written year first, so text order is date order.
    let date_warning = past.iter().any(|r| r.day > today.to_string());

    Ok(Page::Ready(Box::new(Ready {
        date_warning,
        past,
        now: now.into(),
        accounts,
        names: store.account_names()?,
        schedule: Payday::of(&store.schedule()?),
        ahead,
        left: left.left.into(),
        per_day: left.per_day.into(),
        days: left.days,
        payday: left.payday.to_string(),
        payday_overdue: left.payday_overdue,
        short,
        can_undo: store.can_undo()?,
        last_copy: store.last_backup()?.map(|d| d.to_string()),
    })))
}

#[derive(Serialize)]
pub struct Finding {
    account: Id,
    difference: Amount,
    asks: Vec<AskView>,
    /// None when everything is explained.
    unlisted: Option<Amount>,
}

#[derive(Serialize)]
pub struct AskView {
    kind: &'static str,
    /// The bill, or the other account.
    id: Id,
    name: String,
    amount: String,
    yes: bool,
}

pub fn findings(store: &Store, found: Vec<budgetto_core::Finding>) -> Result<Vec<Finding>> {
    let (accounts, bills) = (store.accounts()?, store.bills()?);
    let account = |id| accounts.iter().find(|a| a.id == id).map(|a| a.name.clone()).unwrap_or_default();
    let bill = |id| bills.iter().find(|b| b.id == id).map(|b| b.name.clone()).unwrap_or_default();
    Ok(found
        .into_iter()
        .map(|f| Finding {
            account: f.account,
            difference: f.difference.into(),
            unlisted: (f.unlisted != Centavos::ZERO).then(|| f.unlisted.into()),
            asks: f
                .asks
                .into_iter()
                .map(|a| {
                    let (kind, id, name) = match a.what {
                        Maybe::PaidBill { bill: id, .. } => ("bill", id, bill(id)),
                        Maybe::SalaryArrived => ("salary", 0, String::new()),
                        Maybe::TransferWith { account: id } if f.difference < Centavos::ZERO => ("to", id, account(id)),
                        Maybe::TransferWith { account: id } => ("from", id, account(id)),
                    };
                    AskView { kind, id, name, amount: plain(a.amount), yes: a.yes }
                })
                .collect(),
        })
        .collect())
}

/// One entry, opened to be changed.
#[derive(Serialize)]
pub struct Entry {
    id: Id,
    kind: &'static str,
    day: String,
    note: String,
    from: Option<Id>,
    to: Option<Id>,
    amount: String,
    fee: String,
    /// Accounts it uses that the page does not list, such as savings or one put away.
    others: Vec<(Id, String)>,
    /// For unlisted spending: unpaid bills it could have been.
    bills: Vec<(Id, String, String)>,
}

pub fn entry(store: &Store, id: Id, today: Date) -> Result<Entry> {
    let e = store.entry(id)?;
    let unlisted = e.kind == RowKind::Unlisted;
    let bills = if unlisted && e.from.is_some() { store.bills()? } else { Vec::new() };
    let listed: Vec<Id> = store.accounts()?.into_iter().filter(|a| a.spendable).map(|a| a.id).collect();
    Ok(Entry {
        id: e.id,
        kind: match e.kind {
            RowKind::Opening => "opening",
            RowKind::Expense => "expense",
            RowKind::Income => "income",
            RowKind::Salary => "salary",
            RowKind::Transfer => "transfer",
            RowKind::Unlisted if e.from.is_some() => "unlisted_out",
            RowKind::Unlisted => "unlisted_in",
        },
        day: e.day.to_string(),
        note: e.note,
        others: store
            .account_names()?
            .into_iter()
            .filter(|(id, _)| !listed.contains(id) && (e.from == Some(*id) || e.to == Some(*id)))
            .collect(),
        from: e.from,
        to: e.to,
        amount: plain(e.amount),
        fee: if e.fee == Centavos::ZERO { String::new() } else { plain(e.fee) },
        bills: bills
            .into_iter()
            .filter(|b| b.paid_by.is_none() && b.amount <= e.amount && b.due <= today.plus_days(16))
            .map(|b| (b.id, b.name, plain(b.amount)))
            .collect(),
    })
}

#[derive(Serialize)]
pub struct Caught {
    unlisted: Id,
    account: String,
    day: String,
    amount: String,
}

pub fn caught(store: &Store, bill: Id, today: Date) -> Result<Vec<Caught>> {
    let names = store.account_names()?;
    let name = |id| names.iter().find(|n| n.0 == id).map(|n| n.1.clone()).unwrap_or_default();
    let found = store.caught_by_check(bill, today)?.into_iter();
    Ok(found
        .map(|c| Caught {
            unlisted: c.unlisted,
            account: name(c.account),
            day: c.day.to_string(),
            amount: plain(c.amount),
        })
        .collect())
}
