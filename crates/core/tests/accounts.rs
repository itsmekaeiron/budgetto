mod common;
use budgetto_core::*;
use common::*;

const TODAY: &str = "2026-12-31";

fn put_away(x: &mut Setup) -> Id {
    let e = x.s.add(&spend(x.gcash, "100", TODAY)).unwrap();
    x.s.add(&moved(x.gcash, x.bank, "3900", "0", TODAY)).unwrap();
    x.s.archive_account(x.gcash).unwrap();
    e
}
fn total(s: &Store) -> Centavos {
    let sum = s.accounts().unwrap().iter().filter(|a| a.spendable).map(|a| a.balance).sum();
    let page = s.ledger(Scope::Spendable).unwrap().last().unwrap().running;
    assert_eq!(sum, page, "accounts and the page must agree");
    sum
}

#[test]
fn a_removed_account_never_hides_money() {
    let t = Temp::new("removed");
    let mut x = setup(&t);
    let e = put_away(&mut x);
    assert_eq!(total(&x.s), p("9900"));
    assert!(x.s.accounts().unwrap().iter().all(|a| a.id != x.gcash));
    assert!(x.s.account_names().unwrap().contains(&(x.gcash, "GCash".into())), "old entries keep its name");
    assert!(matches!(x.s.add(&spend(x.gcash, "1", TODAY)), Err(Error::NotFound)), "not for new entries");

    // Only the words change: it stays put away.
    let words = |note: &str, amount: &str, id| EntryInput::Expense(simple(id, amount, TODAY, note));
    x.s.edit(e, &words("Load", "100", x.gcash)).unwrap();
    assert!(x.s.accounts().unwrap().iter().all(|a| a.id != x.gcash));

    // A new amount leaves money in it: it comes back, and undo puts it away again.
    let before = x.s.fingerprint().unwrap();
    x.s.edit(e, &words("Load", "60", x.gcash)).unwrap();
    assert_eq!((balance(&x.s, x.gcash), total(&x.s)), (p("40"), p("9940")));
    x.s.undo().unwrap();
    assert_eq!(x.s.fingerprint().unwrap(), before);
    x.s.delete(e).unwrap();
    assert_eq!(balance(&x.s, x.gcash), p("100"));
    x.s.undo().unwrap();

    // Its name was given to another account meanwhile: say so, change nothing.
    x.s.add_account("gcash", AccountKind::EWallet, true, p("0"), d(TODAY)).unwrap();
    let before = x.s.fingerprint().unwrap();
    assert!(matches!(x.s.delete(e), Err(Error::RemovedAccount)));
    assert_eq!(x.s.fingerprint().unwrap(), before);
}

#[test]
fn the_last_account_stays() {
    let t = Temp::new("last");
    let mut s = t.store();
    let a = s.add_account("Cash", AccountKind::Cash, true, p("0"), d(TODAY)).unwrap();
    s.add_account("Ipon", AccountKind::Bank, false, p("0"), d(TODAY)).unwrap();
    assert!(matches!(s.archive_account(a), Err(Error::LastAccount)));
    let b = s.add_account("Maya", AccountKind::EWallet, true, p("0"), d(TODAY)).unwrap();
    s.archive_account(a).unwrap();
    assert!(matches!(s.archive_account(b), Err(Error::LastAccount)));
}

#[test]
fn a_new_payday_can_be_undone_but_the_first_cannot() {
    let t = Temp::new("newpayday");
    let mut x = setup(&t);
    assert!(!x.s.can_undo().unwrap());
    assert_eq!(x.s.next_payday().unwrap(), d("2027-01-15"));
    let monthly = Schedule::new(Rule::Monthly { day: 5 }, Shift::None).unwrap();
    x.s.set_schedule(&monthly, d(TODAY), false).unwrap();
    assert_eq!(x.s.next_payday().unwrap(), d("2027-01-05"));
    assert_eq!(x.s.left(d(TODAY)).unwrap().days, 5);
    assert!(x.s.can_undo().unwrap());
    x.s.undo().unwrap();
    assert_eq!(x.s.next_payday().unwrap(), d("2027-01-15"));
    assert!(!x.s.can_undo().unwrap());
}
