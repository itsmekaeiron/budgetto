use crate::{view, view::Page, Data};
use budgetto_core::*;
use serde::Deserialize;
use tauri::State;

/// Errors reach the page as short codes, which it turns into plain words. They
/// never carry amounts or notes.
fn code(e: Error) -> &'static str {
    match e {
        Error::BadAmount => "bad_amount",
        Error::NotPositive => "not_positive",
        Error::TooLarge => "too_large",
        Error::BadDate => "bad_date",
        Error::EmptyName => "empty_name",
        Error::NameTaken => "name_taken",
        Error::AlreadyPaid => "already_paid",
        Error::NothingToUndo => "nothing_to_undo",
        Error::NewerVersion => "newer_version",
        Error::NotABackup | Error::DamagedBackup => "damaged",
        Error::Io(_) | Error::Db(_) => "storage",
        _ => "other",
    }
}

type Answer<T> = std::result::Result<T, &'static str>;

/// Does the work and returns the fresh page.
fn with(data: &State<Data>, today: &str, work: impl FnOnce(&mut Store, Date) -> Result<()>) -> Answer<Page> {
    using(data, today, |store, today| {
        work(store, today)?;
        view::page(store, today)
    })
}

/// Opens the data file on first use.
fn using<T>(data: &State<Data>, today: &str, work: impl FnOnce(&mut Store, Date) -> Result<T>) -> Answer<T> {
    let run = || {
        let today = Date::parse(today)?;
        let mut slot = data.store.lock().unwrap_or_else(|p| p.into_inner());
        if slot.is_none() {
            if let Some(dir) = data.path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            *slot = Some(Store::open(&data.path)?);
        }
        work(slot.as_mut().expect("opened above"), today)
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

#[derive(Deserialize)]
pub struct Payday {
    rule: String,
    /// A known payday, for "every two weeks".
    from: Option<String>,
    day: Option<u8>,
    shift: String,
}

impl Payday {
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

#[tauri::command]
pub fn set_up(data: State<Data>, today: &str, accounts: Vec<Start>, payday: Payday, paid_today: bool) -> Answer<Page> {
    with(&data, today, |store, today| {
        // Read everything before saving anything, so a typo cannot leave half a setup.
        let schedule = payday.schedule()?;
        let read = accounts
            .iter()
            .map(|a| {
                let kind = match a.kind.as_str() {
                    "ewallet" => AccountKind::EWallet,
                    "bank" => AccountKind::Bank,
                    _ => AccountKind::Cash,
                };
                Ok((a.name.as_str(), kind, Centavos::parse(&a.amount)?))
            })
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

#[tauri::command]
pub fn salary(data: State<Data>, today: &str, amount: &str, note: &str, account: Id) -> Answer<Page> {
    with(&data, today, |s, day| s.receive_salary(&simple(account, amount, note, day)?).map(drop))
}

#[tauri::command]
pub fn add_bill(data: State<Data>, today: &str, amount: &str, note: &str, due: &str) -> Answer<Page> {
    with(&data, today, |s, _| s.add_bill(note, Centavos::parse(amount)?, Date::parse(due)?, None).map(drop))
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
    with(&data, today, |s, _| if view::can_undo(s)? { s.undo().map(drop) } else { Err(Error::NothingToUndo) })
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
