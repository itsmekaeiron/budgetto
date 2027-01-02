use crate::{view, view::Page, Data};
use budgetto_core::*;
use serde::{Deserialize, Serialize};
use tauri::State;

/// Errors reach the page as short codes, which it turns into plain words. They
/// never carry amounts or notes.
pub fn code(e: Error) -> &'static str {
    match e {
        _ if e.is_damage() => "damaged",
        Error::BadAmount => "bad_amount",
        Error::NotPositive => "not_positive",
        Error::TooLarge => "too_large",
        Error::BadDate => "bad_date",
        Error::DayOutsideLedger => "day_outside",
        Error::EmptyName => "empty_name",
        Error::NameTaken => "name_taken",
        Error::AlreadyPaid => "already_paid",
        Error::SameAccount => "same_account",
        Error::AccountNotEmpty => "account_not_empty",
        Error::LastAccount => "last_account",
        Error::RemovedAccount => "removed_account",
        Error::NothingToUndo => "nothing_to_undo",
        Error::NewerVersion => "newer_version",
        Error::Io(_) | Error::Db(_) => "storage",
        _ => "other",
    }
}

pub type Answer<T> = std::result::Result<T, &'static str>;

/// Does the work and returns the fresh page.
fn with(data: &State<Data>, today: &str, work: impl FnOnce(&mut Store, Date) -> Result<()>) -> Answer<Page> {
    using(data, today, |store, today| {
        work(store, today)?;
        view::page(store, today)
    })
}

/// Opens the data file on first use.
pub fn using<T>(data: &State<Data>, today: &str, work: impl FnOnce(&mut Store, Date) -> Result<T>) -> Answer<T> {
    let run = || {
        let today = Date::parse(today)?;
        let mut slot = data.store.lock().unwrap_or_else(|p| p.into_inner());
        if slot.is_none() {
            if let Some(dir) = data.path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            *slot = Some(Store::open(&data.path)?);
        }
        let done = work(slot.as_mut().expect("opened above"), today);
        if done.as_ref().is_err_and(Error::is_damage) {
            *slot = None; // let go of it, so it can be moved aside
        }
        done
    };
    run().map_err(code)
}

/// Shows the window once the first page is drawn, so it never flashes blank.
#[tauri::command]
pub fn ready(window: tauri::WebviewWindow) {
    let _ = window.show();
}

#[tauri::command]
pub fn page(data: State<Data>, today: &str) -> Answer<Page> {
    with(&data, today, |_, _| Ok(()))
}

#[derive(Serialize, Deserialize)]
pub struct Payday {
    rule: String,
    /// A known payday, for "every two weeks".
    from: Option<String>,
    day: Option<u8>,
    shift: String,
}

impl Payday {
    pub fn of(s: &Schedule) -> Payday {
        let (rule, from, day) = match s.rule {
            Rule::FifteenthAndLast => ("15_last", None, None),
            Rule::FifteenthAndThirtieth => ("15_30", None, None),
            Rule::EveryTwoWeeks { from } => ("two_weeks", Some(from.to_string()), None),
            Rule::Monthly { day } => ("monthly", None, Some(day)),
        };
        let shift = match s.shift {
            Shift::Earlier => "earlier",
            Shift::Later => "later",
            Shift::None => "none",
        };
        Payday { rule: rule.into(), from, day, shift: shift.into() }
    }

    fn schedule(&self) -> Result<Schedule> {
        let rule = match self.rule.as_str() {
            "15_last" => Rule::FifteenthAndLast,
            "15_30" => Rule::FifteenthAndThirtieth,
            "two_weeks" => Rule::EveryTwoWeeks { from: Date::parse(self.from.as_deref().unwrap_or(""))? },
            "monthly" => Rule::Monthly { day: self.day.ok_or(Error::BadSchedule)? },
            _ => return Err(Error::BadSchedule),
        };
        let shift = match self.shift.as_str() {
            "earlier" => Shift::Earlier,
            "later" => Shift::Later,
            _ => Shift::None,
        };
        Schedule::new(rule, shift)
    }
}

/// The next payday for a choice, before it is saved. Today counts, so the page
/// can ask whether today's salary has arrived.
#[tauri::command]
pub fn payday_preview(today: &str, payday: Payday) -> Answer<String> {
    let find = || {
        let s = payday.schedule()?;
        Ok(s.actual(s.first_arriving_after(Date::parse(today)?.plus_days(-1))).to_string())
    };
    find().map_err(code)
}

#[derive(Deserialize)]
pub struct Start {
    name: String,
    kind: String,
    amount: String,
}

fn account_kind(text: &str) -> AccountKind {
    match text {
        "ewallet" => AccountKind::EWallet,
        "bank" => AccountKind::Bank,
        _ => AccountKind::Cash,
    }
}

/// The shared words for an empty name talk about bills.
fn about_account(code: &'static str) -> &'static str {
    if code == "empty_name" {
        "account_name"
    } else {
        code
    }
}

#[tauri::command]
pub fn add_account(data: State<Data>, today: &str, account: Start) -> Answer<Page> {
    with(&data, today, |s, day| {
        // Nothing typed means nothing in it.
        let amount = if account.amount.trim().is_empty() { Centavos::ZERO } else { Centavos::parse(&account.amount)? };
        s.add_account(&account.name, account_kind(&account.kind), true, amount, day).map(drop)
    })
    .map_err(about_account)
}

#[tauri::command]
pub fn rename_account(data: State<Data>, today: &str, id: Id, name: &str) -> Answer<Page> {
    with(&data, today, |s, _| s.edit_account(id, name, true)).map_err(about_account)
}

#[tauri::command]
pub fn remove_account(data: State<Data>, today: &str, id: Id) -> Answer<Page> {
    with(&data, today, |s, _| s.archive_account(id))
}

#[tauri::command]
pub fn change_payday(data: State<Data>, today: &str, payday: Payday, paid_today: bool) -> Answer<Page> {
    with(&data, today, |s, day| {
        let mut schedule = payday.schedule()?;
        schedule.holidays = s.schedule()?.holidays;
        s.set_schedule(&schedule, day, paid_today)
    })
}

#[tauri::command]
pub fn set_up(data: State<Data>, today: &str, accounts: Vec<Start>, payday: Payday, paid_today: bool) -> Answer<Page> {
    with(&data, today, |store, today| {
        // Read everything before saving anything, so a typo cannot leave half a setup.
        let schedule = payday.schedule()?;
        let read = accounts
            .iter()
            .map(|a| Ok((a.name.as_str(), account_kind(&a.kind), Centavos::parse(&a.amount)?)))
            .collect::<Result<Vec<_>>>()?;
        let mut existing = store.accounts()?;
        for (name, kind, amount) in read {
            // A setup cut off by a crash carries on instead of failing on the names.
            if let Some(i) = existing.iter().position(|a| a.name.eq_ignore_ascii_case(name.trim())) {
                existing.remove(i);
                continue;
            }
            store.add_account(name, kind, true, amount, today)?;
        }
        store.set_schedule(&schedule, today, paid_today)
    })
}

fn simple(account: Id, amount: &str, note: &str, day: Date) -> Result<Simple> {
    Ok(Simple {
        account,
        amount: Centavos::parse(amount)?,
        day,
        note: note.into(),
        category: None,
        before_check: false,
    })
}

#[tauri::command]
pub fn spend(data: State<Data>, today: &str, amount: &str, note: &str, account: Id) -> Answer<Page> {
    with(&data, today, |s, day| s.add(&EntryInput::Expense(simple(account, amount, note, day)?)).map(drop))
}

/// Money in that is not salary, so payday stays where it is.
#[tauri::command]
pub fn receive(data: State<Data>, today: &str, amount: &str, note: &str, account: Id) -> Answer<Page> {
    with(&data, today, |s, day| s.add(&EntryInput::Income(simple(account, amount, note, day)?)).map(drop))
}

/// An empty fee is no fee.
fn fee(text: &str) -> Result<Centavos> {
    if text.trim().is_empty() {
        Ok(Centavos::ZERO)
    } else {
        Centavos::parse(text)
    }
}

#[tauri::command]
pub fn move_money(data: State<Data>, today: &str, amount: &str, fee: &str, from: Id, to: Id) -> Answer<Page> {
    with(&data, today, |s, day| {
        let (amount, fee) = (Centavos::parse(amount)?, self::fee(fee)?);
        let note = String::new();
        s.add(&EntryInput::Transfer(Transfer { from, to, amount, fee, day, note, before_check: false })).map(drop)
    })
}

#[tauri::command]
pub fn entry(data: State<Data>, today: &str, id: Id) -> Answer<view::Entry> {
    using(&data, today, |s, day| view::entry(s, id, day))
}

/// An entry as typed. For a transfer, `account` is where the money left.
#[derive(Deserialize)]
pub struct Changed {
    day: String,
    amount: String,
    note: String,
    account: Id,
    to: Option<Id>,
    fee: String,
}

#[tauri::command]
pub fn change_entry(data: State<Data>, today: &str, id: Id, changed: Changed) -> Answer<Page> {
    with(&data, today, |s, today| {
        let old = s.entry(id)?;
        let (day, amount) = (Date::parse(&changed.day)?, Centavos::parse(&changed.amount)?);
        // What has not happened yet is a bill, not an entry.
        let too_early = s.first_day()?.is_some_and(|first| day < first);
        if day != old.day && (day > today || too_early) {
            return Err(Error::DayOutsideLedger);
        }
        let simple = Simple {
            account: changed.account,
            amount,
            day,
            note: changed.note.clone(),
            category: old.category.clone(),
            before_check: old.before_check,
        };
        let input = match (old.kind, changed.to) {
            (RowKind::Transfer, Some(to)) => EntryInput::Transfer(Transfer {
                from: changed.account,
                to,
                amount,
                fee: fee(&changed.fee)?,
                day,
                note: changed.note,
                before_check: old.before_check,
            }),
            (RowKind::Expense, _) => EntryInput::Expense(simple),
            _ => EntryInput::Income(simple),
        };
        s.edit(id, &input)
    })
}

#[tauri::command]
pub fn delete_entry(data: State<Data>, today: &str, id: Id) -> Answer<Page> {
    with(&data, today, |s, _| s.delete(id))
}

#[tauri::command]
pub fn explain(data: State<Data>, today: &str, id: Id, amount: &str, note: &str, bill: Option<Id>) -> Answer<Page> {
    with(&data, today, |s, _| {
        let amount = if bill.is_some() { Centavos::ZERO } else { Centavos::parse(amount)? };
        s.explain(id, amount, note, bill).map(drop)
    })
}

#[tauri::command]
pub fn change_bill(data: State<Data>, today: &str, id: Id, amount: &str, note: &str, due: &str) -> Answer<Page> {
    with(&data, today, |s, _| s.edit_bill(id, note, Centavos::parse(amount)?, Date::parse(due)?))
}

#[tauri::command]
pub fn delete_bill(data: State<Data>, today: &str, id: Id) -> Answer<Page> {
    with(&data, today, |s, _| s.delete_bill(id))
}

#[tauri::command]
pub fn salary(data: State<Data>, today: &str, amount: &str, note: &str, account: Id) -> Answer<Page> {
    with(&data, today, |s, day| s.receive_salary(&simple(account, amount, note, day)?).map(drop))
}

#[tauri::command]
pub fn add_bill(data: State<Data>, today: &str, amount: &str, note: &str, due: &str) -> Answer<Page> {
    with(&data, today, |s, _| s.add_bill(note, Centavos::parse(amount)?, Date::parse(due)?, None).map(drop))
}

/// Unlisted spending that may already be this bill, to ask about before paying it.
#[tauri::command]
pub fn caught_by_check(data: State<Data>, today: &str, bill: Id) -> Answer<Vec<view::Caught>> {
    using(&data, today, |s, day| view::caught(s, bill, day))
}

/// Pays a bill for its listed amount.
#[tauri::command]
pub fn pay_bill(data: State<Data>, today: &str, bill: Id, account: Id) -> Answer<Page> {
    with(&data, today, |s, day| {
        let amount = s.bills()?.into_iter().find(|b| b.id == bill).ok_or(Error::NotFound)?.amount;
        s.pay_bill(bill, account, amount, day, false).map(drop)
    })
}

#[tauri::command]
pub fn undo(data: State<Data>, today: &str) -> Answer<Page> {
    with(&data, today, |s, _| if s.can_undo()? { s.undo().map(drop) } else { Err(Error::NothingToUndo) })
}

/// One account in a balance check, as typed.
#[derive(Deserialize)]
pub struct Typed {
    account: Id,
    actual: String,
    paid: Vec<Id>,
    salary: bool,
    moved: Option<Id>,
}

impl Typed {
    fn read(self) -> Result<Real> {
        let actual = Centavos::parse(&self.actual)?;
        Ok(Real { account: self.account, actual, paid: self.paid, salary: self.salary, moved: self.moved })
    }
}

/// What a balance check would save. Amounts that cannot be read yet are left out.
#[tauri::command]
pub fn look_into(data: State<Data>, today: &str, reals: Vec<Typed>) -> Answer<Vec<view::Finding>> {
    using(&data, today, |s, day| {
        let read: Vec<Real> = reals.into_iter().filter_map(|t| t.read().ok()).collect();
        view::findings(s, s.look_into(&read, day)?)
    })
}

#[tauri::command]
pub fn check_balances(data: State<Data>, today: &str, reals: Vec<Typed>) -> Answer<Page> {
    with(&data, today, |s, day| {
        let read = reals.into_iter().map(Typed::read).collect::<Result<Vec<_>>>()?;
        s.check_balances(&read, day)
    })
}

/// What was being typed when the app last closed. Kept in a small file beside the
/// records, because the window's own storage loses the last seconds in a crash.
#[tauri::command]
pub fn draft(data: State<Data>) -> String {
    std::fs::read_to_string(data.path.with_file_name("draft.json")).unwrap_or_default()
}

#[tauri::command]
pub fn keep_draft(data: State<Data>, text: &str) -> Answer<()> {
    let write = || {
        let file = data.path.with_file_name("draft.json");
        let new = file.with_extension("new");
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Written in full, then swapped in, so a crash leaves the old draft or the new one.
        std::fs::write(&new, text)?;
        std::fs::rename(&new, &file)
    };
    write().map_err(|_| "storage")
}
