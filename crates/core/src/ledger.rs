use crate::{Centavos, Date, Id, Result, Store};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// All spendable accounts together. Moving money between them changes nothing.
    Spendable,
    Account(Id),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    Opening,
    Expense,
    Income,
    Salary,
    Transfer,
    Unlisted,
}

impl RowKind {
    pub(crate) fn from_text(s: &str) -> RowKind {
        match s {
            "opening" => RowKind::Opening,
            "income" => RowKind::Income,
            "salary" => RowKind::Salary,
            "transfer" => RowKind::Transfer,
            "unlisted" => RowKind::Unlisted,
            _ => RowKind::Expense,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub entry: Id,
    pub kind: RowKind,
    pub day: Date,
    pub note: String,
    pub category: Option<String>,
    /// The account money left and the one it reached; one of them for most entries.
    pub from: Option<Id>,
    pub to: Option<Id>,
    /// The amount moved, always positive.
    pub amount: Centavos,
    /// What it did to the balance being shown.
    pub change: Centavos,
    pub running: Centavos,
}

impl Store {
    /// Every entry that touches the scope, oldest first, with a running balance
    /// that ends at the scope's current balance.
    pub fn ledger(&self, scope: Scope) -> Result<Vec<Row>> {
        let account = match scope {
            Scope::Spendable => None,
            Scope::Account(id) => Some(id),
        };
        let mut s = self.conn.prepare_cached(
            "SELECT e.id, e.kind, e.day, e.note, e.category,
                    max(CASE WHEN l.centavos < 0 THEN l.account_id END),
                    max(CASE WHEN l.centavos > 0 THEN l.account_id END),
                    max(abs(l.centavos)),
                    sum(CASE WHEN l.account_id = ?1 OR (?1 IS NULL AND a.spendable) THEN l.centavos ELSE 0 END),
                    max(l.account_id = ?1 OR (?1 IS NULL AND a.spendable))
             FROM entry e JOIN line l ON l.entry_id = e.id JOIN account a ON a.id = l.account_id
             GROUP BY e.id ORDER BY e.kind <> 'opening', e.day, e.id",
        )?;
        let mut running = Centavos::ZERO;
        let mut out = Vec::new();
        let mut rows = s.query([account])?;
        while let Some(r) = rows.next()? {
            if r.get::<_, Option<bool>>(9)? != Some(true) {
                continue;
            }
            let change: Centavos = r.get(8)?;
            running += change;
            out.push(Row {
                entry: r.get(0)?,
                kind: RowKind::from_text(&r.get::<_, String>(1)?),
                day: r.get(2)?,
                note: r.get(3)?,
                category: r.get(4)?,
                from: r.get(5)?,
                to: r.get(6)?,
                amount: r.get(7)?,
                change,
                running,
            });
        }
        Ok(out)
    }
}
