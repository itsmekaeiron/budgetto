#![allow(dead_code)]
use budgetto_core::*;
use std::path::PathBuf;

/// A folder of its own for each test, removed afterwards.
pub struct Temp(pub PathBuf);
impl Temp {
    pub fn new(name: &str) -> Temp {
        let dir = std::env::temp_dir().join(format!("budgetto-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Temp(dir)
    }
    pub fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
    pub fn store(&self) -> Store {
        Store::open(&self.file("data.db")).unwrap()
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn d(s: &str) -> Date {
    Date::parse(s).unwrap()
}
pub fn p(s: &str) -> Centavos {
    Centavos::parse(s).unwrap()
}
pub fn simple(account: Id, amount: &str, day: &str, note: &str) -> Simple {
    Simple { account, amount: p(amount), day: d(day), note: note.into(), category: None, before_check: false }
}
pub fn spend(account: Id, amount: &str, day: &str) -> EntryInput {
    EntryInput::Expense(simple(account, amount, day, "test"))
}
pub fn earn(account: Id, amount: &str, day: &str) -> EntryInput {
    EntryInput::Income(simple(account, amount, day, "test"))
}
pub fn moved(from: Id, to: Id, amount: &str, fee: &str, day: &str) -> EntryInput {
    EntryInput::Transfer(Transfer {
        from,
        to,
        amount: p(amount),
        fee: p(fee),
        day: d(day),
        note: String::new(),
        before_check: false,
    })
}
pub fn balance(s: &Store, id: Id) -> Centavos {
    s.accounts().unwrap().into_iter().find(|a| a.id == id).unwrap().balance
}

pub struct Setup {
    pub s: Store,
    pub cash: Id,
    pub gcash: Id,
    pub bank: Id,
    pub savings: Id,
    pub card: Id,
}
/// Dec 31, 2026, payday Jan 15. ₱10,000 spendable, ₱50,000 savings, ₱8,000 old card debt.
pub fn setup(t: &Temp) -> Setup {
    let mut s = t.store();
    let day = d("2026-12-31");
    let cash = s.add_account("Cash", AccountKind::Cash, true, p("1000"), day).unwrap();
    let gcash = s.add_account("GCash", AccountKind::EWallet, true, p("4000"), day).unwrap();
    let bank = s.add_account("BPI", AccountKind::Bank, true, p("5000"), day).unwrap();
    let savings = s.add_account("Ipon", AccountKind::Bank, false, p("50000"), day).unwrap();
    let card = s.add_account("Card", AccountKind::Card, false, p("-8000"), day).unwrap();
    s.set_schedule(&Schedule::new(Rule::FifteenthAndLast, Shift::None).unwrap(), day, true).unwrap();
    Setup { s, cash, gcash, bank, savings, card }
}
