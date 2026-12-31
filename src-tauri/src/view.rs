//! Turns core results into exactly what the page shows. Amounts leave here as
//! finished text, so the interface never does arithmetic on money.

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
    ahead: Vec<AheadRow>,
    left: Amount,
    per_day: Amount,
    days: i64,
    payday: String,
    payday_overdue: bool,
    short: Option<Short>,
    /// The day the longest-unchecked spendable account was last known to be right.
    checked: Option<String>,
    /// The latest entry is after today, so the computer's date may be wrong.
    date_warning: bool,
    can_undo: bool,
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
    let added = |id| {
        past.iter().find(|r| r.kind == "opening" && (r.to == Some(id) || r.from == Some(id))).map(|r| r.day.clone())
    };
    let checked =
        left.spendable.iter().filter_map(|a| a.last_check.map(|d| d.to_string()).or_else(|| added(a.id))).min();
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
        accounts: store
            .accounts()?
            .into_iter()
            .filter(|a| a.spendable)
            .map(|a| AccountView { id: a.id, name: a.name, balance: a.balance.into() })
            .collect(),
        ahead,
        left: left.left.into(),
        per_day: left.per_day.into(),
        days: left.days,
        payday: left.payday.to_string(),
        payday_overdue: left.payday_overdue,
        short,
        checked,
        can_undo: can_undo(store)?,
    })))
}

/// Undo stops at the first setup; past that, the page would lose its footing.
pub fn can_undo(store: &Store) -> Result<bool> {
    let latest = store.history(500)?.into_iter().find(|a| !a.undone && a.kind != "undo");
    Ok(latest.is_some_and(|a| a.kind != "set_payday"))
}
