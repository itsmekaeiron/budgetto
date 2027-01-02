use crate::{db, Centavos, Date, Error, Result, RowKind, Rule, Schedule, Shift, PHP};
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use std::path::{Path, PathBuf};

pub type Id = i64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountKind {
    Cash,
    EWallet,
    Bank,
    /// A credit card. Its balance is negative when money is owed.
    Card,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub id: Id,
    pub name: String,
    pub kind: AccountKind,
    pub currency: String,
    pub spendable: bool,
    pub balance: Centavos,
    /// When its real balance was last checked.
    pub last_check: Option<Date>,
}

/// What someone types for an ordinary entry. Amounts are always positive; the
/// variant says which way the money went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryInput {
    Expense(Simple),
    Income(Simple),
    Transfer(Transfer),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Simple {
    pub account: Id,
    pub amount: Centavos,
    pub day: Date,
    pub note: String,
    pub category: Option<String>,
    /// True for something remembered after a balance check on the same day: the
    /// checked balance already includes it.
    pub before_check: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transfer {
    pub from: Id,
    pub to: Id,
    pub amount: Centavos,
    /// Zero for none. Saved as its own expense on the account the money left.
    pub fee: Centavos,
    pub day: Date,
    pub note: String,
    pub before_check: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bill {
    pub id: Id,
    pub name: String,
    pub amount: Centavos,
    pub due: Date,
    /// Set when this is a payment to a credit card.
    pub card: Option<Id>,
    pub paid_by: Option<Id>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetAside {
    pub id: Id,
    pub name: String,
    pub amount: Centavos,
    pub bill: Option<Id>,
}

/// One entry with everything needed to change it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: Id,
    pub kind: RowKind,
    pub day: Date,
    pub note: String,
    pub category: Option<String>,
    pub before_check: bool,
    pub from: Option<Id>,
    pub to: Option<Id>,
    /// Always positive.
    pub amount: Centavos,
    pub fee: Centavos,
}

/// The difference between what the app expected and what the person has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gap {
    pub expected: Centavos,
    pub actual: Centavos,
    /// Negative: money went out unlisted. Positive: money came in unlisted.
    pub difference: Centavos,
    /// Questions worth asking, most likely first. Never applied on their own.
    pub maybe: Vec<Maybe>,
}

/// An unlisted amount found by a balance check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caught {
    pub unlisted: Id,
    pub account: Id,
    pub day: Date,
    pub amount: Centavos,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Maybe {
    PaidBill {
        bill: Id,
        exact: bool,
    },
    SalaryArrived,
    /// The other account has exactly the opposite unlisted amount.
    TransferWith {
        account: Id,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub id: Id,
    pub kind: String,
    /// UTC time.
    pub at: String,
    pub undone: bool,
}

/// One recorded change to an entry: the row before and after, as JSON.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub action: String,
    pub at: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

pub struct Store {
    pub(crate) conn: Connection,
    pub(crate) path: PathBuf,
}

fn name_of(name: &str) -> Result<&str> {
    let n = name.trim();
    if n.is_empty() {
        Err(Error::EmptyName)
    } else {
        Ok(n)
    }
}

pub(crate) fn kind_from(s: &str) -> AccountKind {
    match s {
        "ewallet" => AccountKind::EWallet,
        "bank" => AccountKind::Bank,
        "card" => AccountKind::Card,
        _ => AccountKind::Cash,
    }
}

fn kind_text(k: AccountKind) -> &'static str {
    match k {
        AccountKind::Cash => "cash",
        AccountKind::EWallet => "ewallet",
        AccountKind::Bank => "bank",
        AccountKind::Card => "card",
    }
}

/// Kind of an account that is still in use.
pub(crate) fn active_kind(tx: &Connection, id: Id) -> Result<AccountKind> {
    let k: String = tx.query_row("SELECT kind FROM account WHERE id = ? AND archived = 0", [id], |r| r.get(0))?;
    Ok(kind_from(&k))
}

pub(crate) fn balance(c: &Connection, account: Id) -> Result<Centavos> {
    Ok(c.query_row("SELECT coalesce(sum(centavos), 0) FROM line WHERE account_id = ?", [account], |r| r.get(0))?)
}

fn changed_one(n: usize) -> Result<()> {
    if n == 1 {
        Ok(())
    } else {
        Err(Error::NotFound)
    }
}

fn add_entry(
    tx: &Transaction,
    kind: &str,
    day: Date,
    note: &str,
    category: Option<&str>,
    before_check: bool,
) -> Result<Id> {
    if let Some(key) = category {
        if !tx.prepare("SELECT 1 FROM category WHERE key = ?")?.exists([key])? {
            return Err(Error::NotFound);
        }
    }
    tx.execute(
        "INSERT INTO entry (kind, day, note, category, before_check) VALUES (?,?,?,?,?)",
        params![kind, day, note.trim(), category, before_check],
    )?;
    Ok(tx.last_insert_rowid())
}

fn add_line(tx: &Transaction, entry: Id, account: Id, amount: Centavos) -> Result<()> {
    tx.execute("INSERT INTO line (entry_id, account_id, centavos) VALUES (?,?,?)", params![entry, account, amount])?;
    Ok(())
}

/// Checks the input and writes its lines (and fee) for an entry that already exists.
/// `was` lists accounts the entry already used, which may since have been put away.
fn write_lines(tx: &Transaction, id: Id, input: &EntryInput, was: &[Id]) -> Result<()> {
    let usable = |account| if was.contains(&account) { Ok(()) } else { active_kind(tx, account).map(drop) };
    match input {
        EntryInput::Expense(s) | EntryInput::Income(s) => {
            usable(s.account)?;
            let amount = s.amount.positive()?;
            let out = matches!(input, EntryInput::Expense(_));
            add_line(tx, id, s.account, if out { -amount } else { amount })
        }
        EntryInput::Transfer(t) => {
            if t.from == t.to {
                return Err(Error::SameAccount);
            }
            usable(t.from)?;
            usable(t.to)?;
            let amount = t.amount.positive()?;
            add_line(tx, id, t.from, -amount)?;
            add_line(tx, id, t.to, amount)?;
            if t.fee != Centavos::ZERO {
                let fee = add_entry(tx, "expense", t.day, &t.note, Some("fees"), t.before_check)?;
                tx.execute("UPDATE entry SET fee_of = ? WHERE id = ?", [id, fee])?;
                add_line(tx, fee, t.from, -t.fee.positive()?)?;
            }
            Ok(())
        }
    }
}

pub(crate) fn insert_input(tx: &Transaction, input: &EntryInput) -> Result<Id> {
    insert_input_in(tx, input, &[])
}

fn insert_input_in(tx: &Transaction, input: &EntryInput, was: &[Id]) -> Result<Id> {
    let id = match input {
        EntryInput::Expense(s) => add_entry(tx, "expense", s.day, &s.note, s.category.as_deref(), s.before_check)?,
        EntryInput::Income(s) => add_entry(tx, "income", s.day, &s.note, s.category.as_deref(), s.before_check)?,
        EntryInput::Transfer(t) => add_entry(tx, "transfer", t.day, &t.note, None, t.before_check)?,
    };
    write_lines(tx, id, input, was)?;
    Ok(id)
}

/// Money must never sit in an account nobody can see, so a removed account comes
/// back when a change to its old entries leaves something in it.
fn reopen_accounts(tx: &Transaction) -> Result<()> {
    let hidden: Vec<(Id, String)> = tx
        .prepare_cached(
            "SELECT id, name FROM account a WHERE archived = 1
             AND (SELECT coalesce(sum(centavos), 0) FROM line WHERE account_id = a.id) <> 0",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, name) in hidden {
        free_account_name(tx, &name, id).map_err(|_| Error::RemovedAccount)?;
        tx.execute("UPDATE account SET archived = 0 WHERE id = ?", [id])?;
    }
    Ok(())
}

/// Makes every balance check hold: the balance at that moment is what the person
/// typed, and "unlisted" is only the part no entry explains. So when a forgotten
/// entry is added later, unlisted shrinks instead of the money being counted twice.
fn settle_checks(tx: &Transaction) -> Result<()> {
    struct Check {
        id: Id,
        day: Date,
        actual: i64,
        after: Id,
        entry: Option<Id>,
    }
    struct Item {
        id: Id,
        day: Date,
        opening: bool,
        before: bool,
        amount: i64,
    }
    let accounts: Vec<Id> = tx
        .prepare_cached("SELECT DISTINCT account_id FROM balance_check")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;

    for account in accounts {
        let checks: Vec<Check> = tx
            .prepare_cached(
                "SELECT id, day, actual, after_entry_id, entry_id FROM balance_check
                 WHERE account_id = ? ORDER BY day, id",
            )?
            .query_map([account], |r| {
                Ok(Check { id: r.get(0)?, day: r.get(1)?, actual: r.get(2)?, after: r.get(3)?, entry: r.get(4)? })
            })?
            .collect::<rusqlite::Result<_>>()?;
        let items: Vec<Item> = tx
            .prepare_cached(
                "SELECT e.id, e.day, e.kind = 'opening', e.before_check, l.centavos
                 FROM line l JOIN entry e ON e.id = l.entry_id
                 WHERE l.account_id = ? AND e.kind <> 'unlisted'",
            )?
            .query_map([account], |r| {
                Ok(Item { id: r.get(0)?, day: r.get(1)?, opening: r.get(2)?, before: r.get(3)?, amount: r.get(4)? })
            })?
            .collect::<rusqlite::Result<_>>()?;

        let mut unlisted_so_far = 0i64;
        for k in &checks {
            let listed: i64 = items
                .iter()
                .filter(|i| i.opening || i.day < k.day || (i.day == k.day && (i.before || i.id <= k.after)))
                .map(|i| i.amount)
                .sum();
            let gap = k.actual - listed - unlisted_so_far;
            unlisted_so_far += gap;
            match (k.entry, gap) {
                (None, 0) => {}
                (Some(e), 0) => {
                    tx.execute("DELETE FROM entry WHERE id = ?", [e])?;
                }
                (Some(e), _) => {
                    // Leave rows alone when nothing changed, to keep the history quiet.
                    tx.execute(
                        "UPDATE line SET centavos = ?1 WHERE entry_id = ?2 AND centavos <> ?1",
                        params![gap, e],
                    )?;
                }
                (None, _) => {
                    let e = add_entry(tx, "unlisted", k.day, "", None, false)?;
                    add_line(tx, e, account, Centavos(gap))?;
                    tx.execute("UPDATE balance_check SET entry_id = ? WHERE id = ?", [e, k.id])?;
                }
            }
        }
    }
    Ok(())
}

pub(crate) fn read_schedule(c: &Connection) -> Result<(Schedule, Date)> {
    let row = c
        .query_row("SELECT rule, two_weeks_from, monthly_day, shift, awaiting FROM schedule", [], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<Date>>(1)?,
                r.get::<_, Option<u8>>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Date>(4)?,
            ))
        })
        .optional()?
        .ok_or(Error::NoSchedule)?;
    let rule = match (row.0.as_str(), row.1, row.2) {
        ("15_last", ..) => Rule::FifteenthAndLast,
        ("15_30", ..) => Rule::FifteenthAndThirtieth,
        ("two_weeks", Some(from), _) => Rule::EveryTwoWeeks { from },
        ("monthly", _, Some(day)) => Rule::Monthly { day },
        _ => return Err(Error::BadSchedule),
    };
    let shift = match row.3.as_str() {
        "earlier" => Shift::Earlier,
        "later" => Shift::Later,
        _ => Shift::None,
    };
    let mut s = Schedule::new(rule, shift)?;
    s.holidays =
        c.prepare_cached("SELECT day FROM holiday")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok((s, row.4))
}

fn bill_from(r: &Row) -> rusqlite::Result<Bill> {
    Ok(Bill { id: r.get(0)?, name: r.get(1)?, amount: r.get(2)?, due: r.get(3)?, card: r.get(4)?, paid_by: r.get(5)? })
}
const BILL: &str = "SELECT id, name, centavos, due, card_id, paid_entry_id FROM bill";

pub(crate) fn check_in(tx: &Transaction, account: Id, actual: Centavos, day: Date) -> Result<Id> {
    active_kind(tx, account)?;
    // Checking again the same day, with nothing new in between, corrects the first
    // check instead of stacking a second gap on top of it.
    let earlier: Option<(Id, Option<Id>)> = tx
        .query_row(
            "SELECT k.id, k.entry_id FROM balance_check k WHERE k.account_id = ?1 AND k.day = ?2
             AND NOT EXISTS (SELECT 1 FROM entry e JOIN line l ON l.entry_id = e.id
                             WHERE l.account_id = ?1 AND e.day = ?2 AND e.kind <> 'unlisted'
                             AND e.before_check = 0 AND e.id > k.after_entry_id)
             ORDER BY k.id DESC LIMIT 1",
            params![account, day],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some((check, unlisted)) = earlier {
        tx.execute("DELETE FROM balance_check WHERE id = ?", [check])?;
        tx.execute("DELETE FROM entry WHERE id = ?", [unlisted])?;
    }
    tx.execute(
        "INSERT INTO balance_check (account_id, day, actual, after_entry_id)
         VALUES (?,?,?, coalesce((SELECT seq FROM sqlite_sequence WHERE name = 'entry'), 0))",
        params![account, day, actual],
    )?;
    Ok(tx.last_insert_rowid())
}

pub(crate) fn salary_in(tx: &Transaction, s: &Simple) -> Result<Id> {
    if active_kind(tx, s.account)? == AccountKind::Card {
        return Err(Error::WrongAccountKind);
    }
    let (schedule, awaiting) = read_schedule(tx)?;
    let id = add_entry(tx, "salary", s.day, &s.note, None, s.before_check)?;
    add_line(tx, id, s.account, s.amount.positive()?)?;
    tx.execute("UPDATE entry SET for_payday = ? WHERE id = ?", params![awaiting, id])?;
    let mut next = schedule.scheduled_after(awaiting);
    while schedule.actual(next) <= s.day {
        next = schedule.scheduled_after(next);
    }
    tx.execute("UPDATE schedule SET awaiting = ?", [next])?;
    Ok(id)
}

pub(crate) fn pay_bill_in(
    tx: &Transaction,
    bill: Id,
    account: Id,
    amount: Centavos,
    day: Date,
    before_check: bool,
) -> Result<Id> {
    let b = tx.query_row(&format!("{BILL} WHERE id = ?"), [bill], bill_from)?;
    if b.paid_by.is_some() {
        return Err(Error::AlreadyPaid);
    }
    let input = match b.card {
        Some(card) => {
            if active_kind(tx, account)? == AccountKind::Card {
                return Err(Error::WrongAccountKind);
            }
            EntryInput::Transfer(Transfer {
                from: account,
                to: card,
                amount,
                fee: Centavos::ZERO,
                day,
                note: b.name,
                before_check,
            })
        }
        None => EntryInput::Expense(Simple {
            account,
            amount,
            day,
            note: b.name,
            category: Some("bills".into()),
            before_check,
        }),
    };
    let entry = insert_input(tx, &input)?;
    tx.execute("UPDATE bill SET paid_entry_id = ? WHERE id = ?", [entry, bill])?;
    tx.execute("DELETE FROM set_aside WHERE bill_id = ?", [bill])?;
    Ok(entry)
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        Ok(Store { conn: db::open(path, db::STEPS)?, path: path.to_path_buf() })
    }

    /// Runs one thing the person did: all of it is saved, or none of it, and it
    /// is one step to undo.
    pub(crate) fn act<T>(&mut self, kind: &str, work: impl FnOnce(&Transaction) -> Result<T>) -> Result<T> {
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute("INSERT INTO action (kind) VALUES (?)", [kind])?;
        let out = work(&tx)?;
        settle_checks(&tx)?;
        reopen_accounts(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    // ---- Accounts

    /// `balance` is what is in it now; for a card, negative for what is owed.
    pub fn add_account(
        &mut self,
        name: &str,
        kind: AccountKind,
        spendable: bool,
        balance: Centavos,
        day: Date,
    ) -> Result<Id> {
        let name = name_of(name)?;
        let balance = balance.in_range()?;
        self.act("add_account", |tx| {
            free_account_name(tx, name, 0)?;
            tx.execute(
                "INSERT INTO account (name, kind, currency, spendable) VALUES (?,?,?,?)",
                params![name, kind_text(kind), PHP, spendable && kind != AccountKind::Card],
            )?;
            let id = tx.last_insert_rowid();
            if balance != Centavos::ZERO {
                let e = add_entry(tx, "opening", day, "", None, false)?;
                add_line(tx, e, id, balance)?;
            }
            Ok(id)
        })
    }

    pub fn edit_account(&mut self, id: Id, name: &str, spendable: bool) -> Result<()> {
        let name = name_of(name)?;
        self.act("edit_account", |tx| {
            free_account_name(tx, name, id)?;
            let card = active_kind(tx, id)? == AccountKind::Card;
            changed_one(tx.execute(
                "UPDATE account SET name = ?, spendable = ? WHERE id = ?",
                params![name, spendable && !card, id],
            )?)
        })
    }

    /// Hides an empty account. Its past entries stay in the ledger.
    pub fn archive_account(&mut self, id: Id) -> Result<()> {
        self.act("archive_account", |tx| {
            active_kind(tx, id)?;
            let others = "SELECT 1 FROM account WHERE spendable AND archived = 0 AND id <> ?";
            if !tx.prepare(others)?.exists([id])? {
                return Err(Error::LastAccount);
            }
            if balance(tx, id)? != Centavos::ZERO {
                return Err(Error::AccountNotEmpty);
            }
            changed_one(tx.execute("UPDATE account SET archived = 1 WHERE id = ?", [id])?)
        })
    }

    pub fn accounts(&self) -> Result<Vec<Account>> {
        read_accounts(&self.conn)
    }

    /// Names of all accounts, with those put away, because old entries still use them.
    pub fn account_names(&self) -> Result<Vec<(Id, String)>> {
        Ok(self
            .conn
            .prepare_cached("SELECT id, name FROM account ORDER BY id")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }

    // ---- Entries

    pub fn categories(&self) -> Result<Vec<String>> {
        Ok(self
            .conn
            .prepare("SELECT key FROM category ORDER BY rowid")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn add(&mut self, input: &EntryInput) -> Result<Id> {
        self.act("add_entry", |tx| insert_input(tx, input))
    }

    /// The day the ledger starts. Anything earlier is already in the starting balances.
    pub fn first_day(&self) -> Result<Option<Date>> {
        Ok(self.conn.query_row("SELECT min(day) FROM entry WHERE kind = 'opening'", [], |r| r.get(0))?)
    }

    /// An entry as it stands. A transfer's fee answers with the transfer itself.
    pub fn entry(&self, id: Id) -> Result<Entry> {
        let id: Id = self.conn.query_row("SELECT coalesce(fee_of, id) FROM entry WHERE id = ?", [id], |r| r.get(0))?;
        Ok(self.conn.query_row(
            "SELECT e.id, e.kind, e.day, e.note, e.category, e.before_check,
                    max(CASE WHEN l.centavos < 0 THEN l.account_id END),
                    max(CASE WHEN l.centavos > 0 THEN l.account_id END),
                    max(abs(l.centavos)),
                    coalesce((SELECT -sum(fl.centavos) FROM entry f JOIN line fl ON fl.entry_id = f.id
                              WHERE f.fee_of = e.id), 0)
             FROM entry e JOIN line l ON l.entry_id = e.id WHERE e.id = ? GROUP BY e.id",
            [id],
            |r| {
                Ok(Entry {
                    id: r.get(0)?,
                    kind: RowKind::from_text(&r.get::<_, String>(1)?),
                    day: r.get(2)?,
                    note: r.get(3)?,
                    category: r.get(4)?,
                    before_check: r.get(5)?,
                    from: r.get(6)?,
                    to: r.get(7)?,
                    amount: r.get(8)?,
                    fee: r.get(9)?,
                })
            },
        )?)
    }

    /// Says what (part of) an unlisted amount was. It goes before the balance check
    /// that found it, so unlisted shrinks and the balance stays as checked. A bill
    /// is marked paid for its own amount.
    pub fn explain(&mut self, unlisted: Id, amount: Centavos, note: &str, bill: Option<Id>) -> Result<Id> {
        let e = self.entry(unlisted)?;
        if e.kind != RowKind::Unlisted {
            return Err(Error::NotEditable);
        }
        self.act("explain", |tx| {
            let simple =
                |account| Simple { account, amount, day: e.day, note: note.into(), category: None, before_check: true };
            match (e.from, e.to, bill) {
                (Some(from), _, Some(b)) => {
                    let amount = tx.query_row("SELECT centavos FROM bill WHERE id = ?", [b], |r| r.get(0))?;
                    pay_bill_in(tx, b, from, amount, e.day, true)
                }
                (Some(from), _, None) => insert_input_in(tx, &EntryInput::Expense(simple(from)), &[from]),
                (None, Some(to), None) => insert_input_in(tx, &EntryInput::Income(simple(to)), &[to]),
                _ => Err(Error::NotFound),
            }
        })
    }

    /// Changes an entry in place. It stays the same kind of entry; salary is
    /// edited as income.
    pub fn edit(&mut self, id: Id, input: &EntryInput) -> Result<()> {
        self.act("edit_entry", |tx| {
            let (kind, fee_of): (String, Option<Id>) =
                tx.query_row("SELECT kind, fee_of FROM entry WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            let fits = matches!(
                (kind.as_str(), input),
                ("expense", EntryInput::Expense(_))
                    | ("income" | "salary", EntryInput::Income(_))
                    | ("transfer", EntryInput::Transfer(_))
            );
            if !fits || fee_of.is_some() {
                return Err(Error::NotEditable);
            }
            let (day, note, category, before) = match input {
                EntryInput::Expense(s) | EntryInput::Income(s) => {
                    (s.day, &s.note, s.category.as_deref(), s.before_check)
                }
                EntryInput::Transfer(t) => (t.day, &t.note, None, t.before_check),
            };
            let was: Vec<Id> = tx
                .prepare("SELECT account_id FROM line WHERE entry_id = ?")?
                .query_map([id], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            tx.execute("DELETE FROM entry WHERE fee_of = ?", [id])?;
            tx.execute("DELETE FROM line WHERE entry_id = ?", [id])?;
            tx.execute(
                "UPDATE entry SET day = ?, note = ?, category = ?, before_check = ? WHERE id = ?",
                params![day, note.trim(), category, before, id],
            )?;
            write_lines(tx, id, input, &was)
        })
    }

    /// Deletes an entry with its fee. A bill it paid becomes unpaid again, and
    /// deleting the latest salary goes back to waiting for that payday.
    pub fn delete(&mut self, id: Id) -> Result<()> {
        self.act("delete_entry", |tx| {
            let (kind, payday): (String, Option<Date>) =
                tx.query_row("SELECT kind, for_payday FROM entry WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            if kind == "unlisted" || kind == "opening" {
                return Err(Error::NotEditable);
            }
            tx.execute("DELETE FROM entry WHERE id = ?", [id])?;
            if let Some(p) = payday {
                tx.execute(
                    "UPDATE schedule SET awaiting = ?1 WHERE awaiting > ?1
                     AND NOT EXISTS (SELECT 1 FROM entry WHERE for_payday >= ?1)",
                    [p],
                )?;
            }
            Ok(())
        })
    }

    // ---- Payday

    /// `paid_today` matters only when today is a payday: whether that salary is
    /// already in the balances the person typed.
    pub fn set_schedule(&mut self, schedule: &Schedule, today: Date, paid_today: bool) -> Result<()> {
        let s = schedule.clone();
        let from = if paid_today { today } else { today.plus_days(-1) };
        self.act("set_payday", |tx| {
            Schedule::new(s.rule, s.shift)?;
            let (rule, two, monthly) = match s.rule {
                Rule::FifteenthAndLast => ("15_last", None, None),
                Rule::FifteenthAndThirtieth => ("15_30", None, None),
                Rule::EveryTwoWeeks { from } => ("two_weeks", Some(from), None),
                Rule::Monthly { day } => ("monthly", None, Some(day)),
            };
            let shift = match s.shift {
                Shift::None => "none",
                Shift::Earlier => "earlier",
                Shift::Later => "later",
            };
            tx.execute("DELETE FROM schedule", [])?;
            tx.execute(
                "INSERT INTO schedule VALUES (1,?,?,?,?,?)",
                params![rule, two, monthly, shift, s.first_arriving_after(from)],
            )?;
            tx.execute("DELETE FROM holiday", [])?;
            for h in &s.holidays {
                tx.execute("INSERT INTO holiday (day) VALUES (?)", [h])?;
            }
            Ok(())
        })
    }

    pub fn schedule(&self) -> Result<Schedule> {
        Ok(read_schedule(&self.conn)?.0)
    }

    /// The payday we are waiting for. It stays put, even in the past, until the
    /// salary is recorded.
    pub fn next_payday(&self) -> Result<Date> {
        let (s, awaiting) = read_schedule(&self.conn)?;
        Ok(s.actual(awaiting))
    }

    /// Records salary that has arrived and moves on to the next payday.
    pub fn receive_salary(&mut self, s: &Simple) -> Result<Id> {
        self.act("salary", |tx| salary_in(tx, s))
    }

    // ---- Bills and money set aside

    pub fn add_bill(&mut self, name: &str, amount: Centavos, due: Date, card: Option<Id>) -> Result<Id> {
        let (name, amount) = (name_of(name)?, amount.positive()?);
        self.act("add_bill", |tx| {
            must_be_card(tx, card)?;
            tx.execute(
                "INSERT INTO bill (name, centavos, currency, due, card_id) VALUES (?,?,?,?,?)",
                params![name, amount, PHP, due, card],
            )?;
            Ok(tx.last_insert_rowid())
        })
    }

    pub fn edit_bill(&mut self, id: Id, name: &str, amount: Centavos, due: Date) -> Result<()> {
        let (name, amount) = (name_of(name)?, amount.positive()?);
        self.act("edit_bill", |tx| {
            changed_one(tx.execute(
                "UPDATE bill SET name = ?, centavos = ?, due = ? WHERE id = ?",
                params![name, amount, due, id],
            )?)
        })
    }

    /// Money set aside for the bill stays set aside, no longer tied to it.
    pub fn delete_bill(&mut self, id: Id) -> Result<()> {
        self.act("delete_bill", |tx| changed_one(tx.execute("DELETE FROM bill WHERE id = ?", [id])?))
    }

    pub fn bills(&self) -> Result<Vec<Bill>> {
        read_bills(&self.conn)
    }

    /// Pays a bill. A card bill becomes a transfer to the card; anything else is
    /// an expense. Money set aside for the bill is released with it.
    pub fn pay_bill(&mut self, bill: Id, account: Id, amount: Centavos, day: Date, before_check: bool) -> Result<Id> {
        self.act("pay_bill", |tx| pay_bill_in(tx, bill, account, amount, day, before_check))
    }

    /// Unlisted spending that may already be this bill, likeliest first. Paying the
    /// bill on top of it would count the money twice; use `explain` instead.
    pub fn caught_by_check(&self, bill: Id, today: Date) -> Result<Vec<Caught>> {
        let b = self.conn.query_row(&format!("{BILL} WHERE id = ?"), [bill], bill_from)?;
        Ok(self
            .conn
            .prepare(
                "SELECT e.id, l.account_id, e.day, -l.centavos FROM entry e JOIN line l ON l.entry_id = e.id
                 JOIN account a ON a.id = l.account_id
                 WHERE e.kind = 'unlisted' AND -l.centavos >= ?1 AND a.archived = 0 AND a.kind <> 'card'
                 AND e.day BETWEEN ?2 AND ?3
                 ORDER BY -l.centavos <> ?1, e.day DESC, e.id DESC LIMIT 3",
            )?
            // As in a balance check: a bill is not paid much more than two weeks early.
            .query_map(params![b.amount, today.plus_days(-31).max(b.due.plus_days(-16)), today], |r| {
                Ok(Caught { unlisted: r.get(0)?, account: r.get(1)?, day: r.get(2)?, amount: r.get(3)? })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_aside(&mut self, name: &str, amount: Centavos, bill: Option<Id>) -> Result<Id> {
        let (name, amount) = (name_of(name)?, amount.positive()?);
        self.act("set_aside", |tx| {
            if let Some(b) = bill {
                let paid: bool =
                    tx.query_row("SELECT paid_entry_id IS NOT NULL FROM bill WHERE id = ?", [b], |r| r.get(0))?;
                if paid {
                    return Err(Error::AlreadyPaid);
                }
                if tx.prepare("SELECT 1 FROM set_aside WHERE bill_id = ?")?.exists([b])? {
                    return Err(Error::NameTaken);
                }
            }
            tx.execute(
                "INSERT INTO set_aside (name, centavos, currency, bill_id) VALUES (?,?,?,?)",
                params![name, amount, PHP, bill],
            )?;
            Ok(tx.last_insert_rowid())
        })
    }

    pub fn edit_set_aside(&mut self, id: Id, name: &str, amount: Centavos) -> Result<()> {
        let (name, amount) = (name_of(name)?, amount.positive()?);
        self.act("edit_set_aside", |tx| {
            changed_one(
                tx.execute("UPDATE set_aside SET name = ?, centavos = ? WHERE id = ?", params![name, amount, id])?,
            )
        })
    }

    pub fn release_set_aside(&mut self, id: Id) -> Result<()> {
        self.act("release_set_aside", |tx| changed_one(tx.execute("DELETE FROM set_aside WHERE id = ?", [id])?))
    }

    pub fn set_asides(&self) -> Result<Vec<SetAside>> {
        read_set_asides(&self.conn)
    }

    // ---- Balance checks

    /// Compares a real balance with ours without saving anything, and lists what
    /// might explain a gap so it can be asked about.
    pub fn compare(&self, account: Id, actual: Centavos, day: Date) -> Result<Gap> {
        let kind = active_kind(&self.conn, account)?;
        let expected = balance(&self.conn, account)?;
        let difference = actual.in_range()? - expected;
        let mut maybe = Vec::new();

        if difference.0 < 0 && kind != AccountKind::Card {
            let gone = difference.abs();
            let mut bills: Vec<Bill> = self
                .bills()?
                .into_iter()
                .filter(|b| b.paid_by.is_none() && b.amount <= gone && b.due <= day.plus_days(16))
                .collect();
            bills.sort_by_key(|b| (b.amount != gone, b.due));
            maybe.extend(bills.iter().map(|b| Maybe::PaidBill { bill: b.id, exact: b.amount == gone }));
        }
        if difference.0 > 0 && kind == AccountKind::Card {
            maybe.extend(
                self.bills()?
                    .iter()
                    .filter(|b| b.paid_by.is_none() && b.card == Some(account) && b.amount <= difference)
                    .map(|b| Maybe::PaidBill { bill: b.id, exact: b.amount == difference }),
            );
        }
        if difference != Centavos::ZERO {
            let others = self.opposite_unlisted(account, difference, day)?;
            maybe.extend(others.into_iter().map(|(account, _)| Maybe::TransferWith { account }));
        }
        if difference.0 > 0 && kind != AccountKind::Card {
            // Employers sometimes pay a few days early.
            if self.next_payday().is_ok_and(|p| p <= day.plus_days(3)) {
                maybe.push(Maybe::SalaryArrived);
            }
        }
        Ok(Gap { expected, actual, difference, maybe })
    }

    /// Other accounts with exactly the opposite unlisted amount in the past month,
    /// and its day. Skips days this account was already checked on or after, since
    /// that check would have seen the money move.
    pub(crate) fn opposite_unlisted(&self, account: Id, difference: Centavos, day: Date) -> Result<Vec<(Id, Date)>> {
        Ok(self
            .conn
            .prepare(
                "SELECT l.account_id, max(e.day) FROM entry e JOIN line l ON l.entry_id = e.id
                 JOIN account a ON a.id = l.account_id
                 WHERE e.kind = 'unlisted' AND l.centavos = ?1 AND l.account_id <> ?2 AND a.archived = 0
                 AND e.day BETWEEN ?3 AND ?4
                 AND e.day > coalesce((SELECT max(day) FROM balance_check WHERE account_id = ?2), '')
                 GROUP BY l.account_id",
            )?
            .query_map(params![-difference, account, day.plus_days(-31), day], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Saves a balance check. Any gap becomes one "unlisted" entry, which shrinks
    /// by itself if the missing entries are added later.
    pub fn check_balance(&mut self, account: Id, actual: Centavos, day: Date) -> Result<Id> {
        let actual = actual.in_range()?;
        self.act("check_balance", |tx| check_in(tx, account, actual, day))
    }

    // ---- Undo and history

    /// Takes back the latest action that has not been taken back yet, and returns
    /// its kind. The undo is itself kept in the history.
    pub fn undo(&mut self) -> Result<String> {
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (id, kind): (Id, String) = tx
            .query_row(
                "SELECT id, kind FROM action a WHERE undoes IS NULL
                 AND NOT EXISTS (SELECT 1 FROM action u WHERE u.undoes = a.id)
                 ORDER BY id DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or(Error::NothingToUndo)?;
        tx.execute_batch("PRAGMA defer_foreign_keys = ON")?;
        tx.execute("INSERT INTO action (kind, undoes) VALUES ('undo', ?)", [id])?;

        type Raw = (String, Id, Option<String>, Option<String>);
        let changes: Vec<Raw> = tx
            .prepare("SELECT tbl, row_id, before, after FROM change WHERE action_id = ? ORDER BY id DESC")?
            .query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (table, row, before, after) in changes {
            // The table name goes into SQL text, so accept only our own.
            let table = db::TRACKED.into_iter().find(|t| *t == table).ok_or(Error::DamagedBackup)?;
            let Some(before) = before else {
                tx.execute(&format!("DELETE FROM {table} WHERE id = ?"), [row])?;
                continue;
            };
            let columns: Vec<String> = tx
                .prepare("SELECT j.key FROM json_each(?) j JOIN pragma_table_info(?) c ON c.name = j.key")?
                .query_map([before.as_str(), table], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let values: Vec<String> = columns.iter().map(|c| format!("json_extract(?1, '$.{c}')")).collect();
            let sql = if after.is_none() {
                format!("INSERT INTO {table} ({}) SELECT {}", columns.join(","), values.join(","))
            } else {
                let sets: Vec<String> = columns.iter().zip(&values).map(|(c, v)| format!("{c} = {v}")).collect();
                format!("UPDATE {table} SET {} WHERE id = json_extract(?1, '$.id')", sets.join(","))
            };
            tx.execute(&sql, [before])?;
        }
        tx.commit()?;
        Ok(kind)
    }

    /// Whether there is something to take back. The first setup stays: without a
    /// payday there is no page to go back to.
    pub fn can_undo(&self) -> Result<bool> {
        let open = "undoes IS NULL AND NOT EXISTS (SELECT 1 FROM action u WHERE u.undoes = a.id)";
        let latest: Option<(Id, String)> = self
            .conn
            .prepare_cached(&format!("SELECT id, kind FROM action a WHERE {open} ORDER BY id DESC LIMIT 1"))?
            .query_row([], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let Some((id, kind)) = latest else { return Ok(false) };
        let earlier = format!("SELECT 1 FROM action a WHERE {open} AND kind = 'set_payday' AND id < ?");
        Ok(kind != "set_payday" || self.conn.prepare_cached(&earlier)?.exists([id])?)
    }

    pub fn history(&self, limit: u32) -> Result<Vec<Action>> {
        Ok(self
            .conn
            .prepare(
                "SELECT id, kind, at, EXISTS (SELECT 1 FROM action u WHERE u.undoes = a.id)
                 FROM action a ORDER BY id DESC LIMIT ?",
            )?
            .query_map([limit], |r| Ok(Action { id: r.get(0)?, kind: r.get(1)?, at: r.get(2)?, undone: r.get(3)? }))?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Everything that ever happened to an entry and its amounts, even if it was deleted.
    pub fn trace(&self, entry: Id) -> Result<Vec<Change>> {
        Ok(self
            .conn
            .prepare(
                "SELECT a.kind, a.at, c.before, c.after FROM change c JOIN action a ON a.id = c.action_id
                 WHERE (c.tbl = 'entry' AND c.row_id = ?1)
                    OR (c.tbl = 'line' AND json_extract(coalesce(c.after, c.before), '$.entry_id') = ?1)
                 ORDER BY c.id",
            )?
            .query_map([entry], |r| {
                Ok(Change { action: r.get(0)?, at: r.get(1)?, before: r.get(2)?, after: r.get(3)? })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
}

fn free_account_name(tx: &Transaction, name: &str, except: Id) -> Result<()> {
    let taken = tx
        .prepare("SELECT 1 FROM account WHERE name = ? COLLATE NOCASE AND archived = 0 AND id <> ?")?
        .exists(params![name, except])?;
    if taken {
        Err(Error::NameTaken)
    } else {
        Ok(())
    }
}

fn must_be_card(tx: &Transaction, card: Option<Id>) -> Result<()> {
    match card {
        Some(c) if active_kind(tx, c)? != AccountKind::Card => Err(Error::WrongAccountKind),
        _ => Ok(()),
    }
}

pub(crate) fn read_accounts(c: &Connection) -> Result<Vec<Account>> {
    Ok(c.prepare_cached(
        "SELECT id, name, kind, currency, spendable,
                (SELECT coalesce(sum(centavos), 0) FROM line WHERE account_id = a.id),
                (SELECT max(day) FROM balance_check WHERE account_id = a.id)
         FROM account a WHERE archived = 0 ORDER BY id",
    )?
    .query_map([], |r| {
        Ok(Account {
            id: r.get(0)?,
            name: r.get(1)?,
            kind: kind_from(&r.get::<_, String>(2)?),
            currency: r.get(3)?,
            spendable: r.get(4)?,
            balance: r.get(5)?,
            last_check: r.get(6)?,
        })
    })?
    .collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn read_bills(c: &Connection) -> Result<Vec<Bill>> {
    Ok(c.prepare_cached(&format!("{BILL} ORDER BY due, id"))?
        .query_map([], bill_from)?
        .collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn read_set_asides(c: &Connection) -> Result<Vec<SetAside>> {
    Ok(c.prepare_cached("SELECT id, name, centavos, bill_id FROM set_aside ORDER BY id")?
        .query_map([], |r| Ok(SetAside { id: r.get(0)?, name: r.get(1)?, amount: r.get(2)?, bill: r.get(3)? }))?
        .collect::<rusqlite::Result<_>>()?)
}
