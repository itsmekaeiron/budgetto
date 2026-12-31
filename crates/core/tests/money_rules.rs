mod common;
use budgetto_core::*;
use common::*;

const TODAY: &str = "2026-12-31";
fn left(s: &Store) -> Centavos {
    s.left(d(TODAY)).unwrap().left
}

#[test]
fn the_worked_example_from_the_proposal() {
    let t = Temp::new("example");
    let mut s = t.store();
    let gcash = s.add_account("GCash", AccountKind::EWallet, true, p("9324"), d("2026-12-29")).unwrap();
    s.set_schedule(&Schedule::new(Rule::FifteenthAndLast, Shift::None).unwrap(), d(TODAY), true).unwrap();
    s.add(&spend(gcash, "640", "2026-12-30")).unwrap();
    s.add(&spend(gcash, "75", TODAY)).unwrap();
    s.set_aside("Gifts", p("750"), None).unwrap();
    s.add_bill("Internet", p("1699"), d("2027-01-10"), None).unwrap();
    s.add_bill("Meralco", p("1850"), d("2027-01-05"), None).unwrap();
    s.add_bill("Rent", p("6000"), d("2027-01-16"), None).unwrap(); // after payday: not counted

    let l = s.left(d(TODAY)).unwrap();
    assert_eq!((l.left, l.per_day, l.days, l.payday), (p("4310"), p("287.33"), 15, d("2027-01-15")));
    let running: Vec<_> = l.page.iter().map(|r| r.running).collect();
    assert_eq!(running, [p("7859"), p("6009"), p("4310")]);
    assert_eq!(l.short, None);
}

#[test]
fn savings_and_expected_salary_are_never_counted() {
    let t = Temp::new("salary");
    let mut x = setup(&t);
    assert_eq!(left(&x.s), p("10000"));
    assert_eq!(x.s.next_payday().unwrap(), d("2027-01-15"));

    // Payday arrives but the salary does not: nothing is added and we keep waiting.
    let l = x.s.left(d("2027-01-18")).unwrap();
    assert_eq!((l.left, l.payday, l.payday_overdue, l.days), (p("10000"), d("2027-01-15"), true, 1));

    let mut pay = simple(x.bank, "15000", "2027-01-18", "Sweldo");
    x.s.receive_salary(&pay).unwrap();
    let l = x.s.left(d("2027-01-18")).unwrap();
    assert_eq!((l.left, l.payday, l.payday_overdue), (p("25000"), d("2027-01-31"), false));

    // Paid two days early, then back after more than a month away.
    pay.day = d("2027-01-29");
    x.s.receive_salary(&pay).unwrap();
    assert_eq!(x.s.next_payday().unwrap(), d("2027-02-15"));
    pay.day = d("2027-03-20");
    let late = x.s.receive_salary(&pay).unwrap();
    assert_eq!(x.s.next_payday().unwrap(), d("2027-03-31"));
    x.s.delete(late).unwrap();
    assert_eq!(x.s.next_payday().unwrap(), d("2027-02-15"));

    pay.account = x.card;
    assert!(matches!(x.s.receive_salary(&pay), Err(Error::WrongAccountKind)));
}

#[test]
fn setting_up_on_payday() {
    let t = Temp::new("payday");
    let mut s = t.store();
    assert!(matches!(s.left(d(TODAY)), Err(Error::NoSchedule)));
    let sched = Schedule::new(Rule::FifteenthAndLast, Shift::None).unwrap();
    s.set_schedule(&sched, d(TODAY), false).unwrap();
    assert_eq!(s.next_payday().unwrap(), d(TODAY));
    s.set_schedule(&sched, d(TODAY), true).unwrap();
    assert_eq!(s.next_payday().unwrap(), d("2027-01-15"));
}

#[test]
fn transfers_are_not_spending_and_fees_are() {
    let t = Temp::new("transfer");
    let mut x = setup(&t);
    let id = x.s.add(&moved(x.bank, x.gcash, "2000", "15", TODAY)).unwrap();
    assert_eq!((balance(&x.s, x.bank), balance(&x.s, x.gcash)), (p("2985"), p("6000")));
    assert_eq!(left(&x.s), p("9985"));
    let rows = x.s.ledger(Scope::Spendable).unwrap();
    let transfer = rows.iter().find(|r| r.entry == id).unwrap();
    assert_eq!((transfer.kind, transfer.change, transfer.amount), (RowKind::Transfer, p("0"), p("2000")));
    assert_eq!(rows.iter().filter(|r| r.kind == RowKind::Expense).map(|r| r.change).sum::<Centavos>(), p("-15"));

    x.s.edit(id, &moved(x.bank, x.cash, "1000", "0", TODAY)).unwrap();
    assert_eq!(
        (balance(&x.s, x.bank), balance(&x.s, x.gcash), balance(&x.s, x.cash)),
        (p("4000"), p("4000"), p("2000"))
    );
    x.s.edit(id, &moved(x.bank, x.cash, "1000", "25", TODAY)).unwrap();
    x.s.delete(id).unwrap(); // takes its fee with it
    assert_eq!(left(&x.s), p("10000"));

    // Into savings is not spending, but it is no longer there to spend.
    x.s.add(&moved(x.bank, x.savings, "3000", "0", TODAY)).unwrap();
    assert_eq!(left(&x.s), p("7000"));
    assert!(matches!(x.s.add(&moved(x.bank, x.bank, "1", "0", TODAY)), Err(Error::SameAccount)));
}

#[test]
fn card_purchases_count_once() {
    let t = Temp::new("card");
    let mut x = setup(&t);
    // Old debt alone changes nothing until the person plans to pay some of it.
    assert_eq!(left(&x.s), p("10000"));
    x.s.add(&spend(x.card, "1200", TODAY)).unwrap();
    assert_eq!(left(&x.s), p("8800"));

    // Paying off the new purchase is a transfer: no second hit.
    let paid = x.s.add(&moved(x.bank, x.card, "1200", "0", TODAY)).unwrap();
    assert_eq!(left(&x.s), p("8800"));
    x.s.delete(paid).unwrap();

    // Planning ₱3,000 toward the old debt counts beside the purchase, and
    // actually paying it changes nothing.
    let bill = x.s.add_bill("Card", p("3000"), d("2027-01-10"), Some(x.card)).unwrap();
    assert_eq!(left(&x.s), p("5800"));
    x.s.pay_bill(bill, x.bank, p("3000"), d(TODAY), false).unwrap();
    assert_eq!(left(&x.s), p("5800"));
    assert_eq!(balance(&x.s, x.card), p("-6200"));
}

#[test]
fn a_full_statement_bill_does_not_double_the_purchases() {
    let t = Temp::new("statement");
    let mut x = setup(&t);
    x.s.add(&spend(x.card, "1200", TODAY)).unwrap();
    // The bill covers old debt and the new purchase together: ₱9,200 in all.
    let bill = x.s.add_bill("Card", p("9200"), d("2027-01-10"), Some(x.card)).unwrap();
    assert_eq!(left(&x.s), p("800"));
    x.s.pay_bill(bill, x.bank, p("9200"), d(TODAY), false).unwrap();
    assert_eq!(left(&x.s), p("800"));

    // A bill bigger than anything we know about is believed.
    x.s.add_bill("Card", p("500"), d("2027-01-12"), Some(x.card)).unwrap();
    assert_eq!(left(&x.s), p("300"));
}

#[test]
fn money_set_aside_for_a_bill_counts_once() {
    let t = Temp::new("aside");
    let mut x = setup(&t);
    let bill = x.s.add_bill("Meralco", p("1850"), d("2027-01-05"), None).unwrap();
    assert_eq!(left(&x.s), p("8150"));
    let aside = x.s.set_aside("For Meralco", p("1000"), Some(bill)).unwrap();
    assert_eq!(left(&x.s), p("8150"));
    x.s.edit_set_aside(aside, "For Meralco", p("2000")).unwrap();
    assert_eq!(left(&x.s), p("8000")); // the larger of the two
    assert!(x.s.set_aside("Again", p("5"), Some(bill)).is_err());
    x.s.pay_bill(bill, x.gcash, p("1900"), d(TODAY), false).unwrap();
    assert_eq!(left(&x.s), p("8100"));
    assert!(x.s.set_asides().unwrap().is_empty());
    assert!(matches!(x.s.pay_bill(bill, x.gcash, p("1"), d(TODAY), false), Err(Error::AlreadyPaid)));

    // For a bill after payday, the money is still held now.
    let later = x.s.add_bill("Tuition", p("9000"), d("2027-02-01"), None).unwrap();
    x.s.set_aside("Tuition", p("500"), Some(later)).unwrap();
    assert_eq!(left(&x.s), p("7600"));
}

#[test]
fn bills_on_payday_and_overdue_bills_count() {
    let t = Temp::new("due");
    let mut x = setup(&t);
    x.s.add_bill("On payday", p("100"), d("2027-01-15"), None).unwrap();
    x.s.add_bill("Overdue", p("10"), d("2026-12-01"), None).unwrap();
    x.s.add_bill("Next day", p("1"), d("2027-01-16"), None).unwrap();
    assert_eq!(left(&x.s), p("9890"));
    // If the salary is late, bills that come due meanwhile are not hidden.
    assert_eq!(x.s.left(d("2027-01-16")).unwrap().left, p("9889"));
}

#[test]
fn running_short_names_the_day_and_the_bill() {
    let t = Temp::new("short");
    let mut x = setup(&t);
    x.s.add_bill("Rent", p("7000"), d("2027-01-05"), None).unwrap();
    let cause = x.s.add_bill("Tuition", p("3000.01"), d("2027-01-08"), None).unwrap();
    x.s.add_bill("Net", p("500"), d("2027-01-09"), None).unwrap();
    let l = x.s.left(d(TODAY)).unwrap();
    assert_eq!((l.left, l.per_day), (p("-500.01"), p("0")));
    assert_eq!(l.short, Some(Shortfall { day: d("2027-01-08"), cause: Some(PageRowKind::Bill(cause)) }));
}

#[test]
fn a_forgotten_week_is_fixed_by_one_check_per_account() {
    let t = Temp::new("week");
    let mut x = setup(&t);
    let day = d("2027-01-07");
    for (id, real) in [(x.cash, "120.75"), (x.gcash, "3999.99"), (x.bank, "5250")] {
        x.s.check_balance(id, p(real), day).unwrap();
        assert_eq!(balance(&x.s, id), p(real));
    }
    assert_eq!(x.s.left(day).unwrap().left, p("9370.74"));
    let unlisted: Vec<_> =
        x.s.ledger(Scope::Spendable)
            .unwrap()
            .into_iter()
            .filter(|r| r.kind == RowKind::Unlisted)
            .map(|r| r.change)
            .collect();
    assert_eq!(unlisted, [p("-879.25"), p("-0.01"), p("250")]);
    // A matching check adds nothing but still counts as checked.
    x.s.check_balance(x.cash, p("120.75"), day.plus_days(1)).unwrap();
    assert_eq!(x.s.accounts().unwrap()[0].last_check, Some(day.plus_days(1)));
    assert_eq!(x.s.ledger(Scope::Account(x.cash)).unwrap().len(), 2);
}

#[test]
fn a_bill_found_after_the_check_is_not_counted_twice() {
    let t = Temp::new("found");
    let mut x = setup(&t);
    let bill = x.s.add_bill("Meralco", p("1850"), d("2027-01-05"), None).unwrap();
    let truth = left(&x.s) - p("200");

    // Paid Meralco and ₱200 of small things from GCash, and logged neither.
    let gap = x.s.compare(x.gcash, p("1950"), d("2027-01-06")).unwrap();
    assert_eq!(gap.difference, p("-2050"));
    assert_eq!(gap.maybe, [Maybe::PaidBill { bill, exact: false }]);
    x.s.check_balance(x.gcash, p("1950"), d("2027-01-06")).unwrap();
    assert_eq!(left(&x.s), truth - p("1850")); // counted twice until we ask

    x.s.pay_bill(bill, x.gcash, p("1850"), d("2027-01-06"), true).unwrap();
    assert_eq!(balance(&x.s, x.gcash), p("1950"));
    assert_eq!(left(&x.s), truth);
    let unlisted =
        x.s.ledger(Scope::Account(x.gcash)).unwrap().into_iter().find(|r| r.kind == RowKind::Unlisted).unwrap();
    assert_eq!(unlisted.change, p("-200"));

    // Remembering the rest removes "unlisted" altogether; new spending still counts.
    x.s.add(&spend(x.gcash, "200", "2027-01-03")).unwrap();
    assert!(x.s.ledger(Scope::Account(x.gcash)).unwrap().iter().all(|r| r.kind != RowKind::Unlisted));
    x.s.add(&spend(x.gcash, "50", "2027-01-06")).unwrap();
    assert_eq!(balance(&x.s, x.gcash), p("1900"));
}

#[test]
fn a_forgotten_transfer_is_recognised() {
    let t = Temp::new("forgot");
    let mut x = setup(&t);
    let day = d("2027-01-06");
    x.s.check_balance(x.bank, p("4000"), day).unwrap();
    let gap = x.s.compare(x.cash, p("2000"), day).unwrap();
    assert_eq!(gap.maybe, [Maybe::TransferWith { account: x.bank }]);
    x.s.check_balance(x.cash, p("2000"), day).unwrap();
    let mut fix = moved(x.bank, x.cash, "1000", "0", "2027-01-06");
    if let EntryInput::Transfer(t) = &mut fix {
        t.before_check = true
    }
    x.s.add(&fix).unwrap();
    assert!(x.s.ledger(Scope::Spendable).unwrap().iter().all(|r| r.kind != RowKind::Unlisted));
    assert_eq!((balance(&x.s, x.bank), balance(&x.s, x.cash)), (p("4000"), p("2000")));

    let gap = x.s.compare(x.bank, p("19000"), d("2027-01-13")).unwrap();
    assert_eq!(gap.maybe, [Maybe::SalaryArrived]);
}

#[test]
fn later_checks_survive_changes_to_the_past() {
    let t = Temp::new("past");
    let mut x = setup(&t);
    let e = x.s.add(&spend(x.cash, "100", "2027-01-01")).unwrap();
    x.s.check_balance(x.cash, p("700"), d("2027-01-02")).unwrap();
    x.s.check_balance(x.cash, p("400"), d("2027-01-04")).unwrap();
    x.s.edit(e, &spend(x.cash, "350", "2027-01-03")).unwrap();
    assert_eq!(balance(&x.s, x.cash), p("400"));
    let changes: Vec<_> = x.s.ledger(Scope::Account(x.cash)).unwrap().iter().map(|r| r.change).collect();
    assert_eq!(changes, [p("1000"), p("-300"), p("-350"), p("50")]);
    x.s.delete(e).unwrap();
    assert_eq!(balance(&x.s, x.cash), p("400"));
}

#[test]
fn bad_input_changes_nothing() {
    let t = Temp::new("bad");
    let mut x = setup(&t);
    let before = x.s.fingerprint().unwrap();
    let mut odd = simple(x.cash, "5", TODAY, "x");
    odd.category = Some("nope".into());
    assert!(x.s.add(&EntryInput::Expense(odd)).is_err());
    assert!(matches!(x.s.add(&spend(x.cash, "0", TODAY)), Err(Error::NotPositive)));
    assert!(matches!(x.s.add(&spend(x.cash, "-5", TODAY)), Err(Error::NotPositive)));
    assert!(matches!(x.s.add(&spend(999, "5", TODAY)), Err(Error::NotFound)));
    assert!(x.s.add(&moved(x.cash, x.bank, "5", "-1", TODAY)).is_err());
    assert!(matches!(x.s.add_account("gcash", AccountKind::Cash, true, p("0"), d(TODAY)), Err(Error::NameTaken)));
    assert!(matches!(x.s.add_account("  ", AccountKind::Cash, true, p("0"), d(TODAY)), Err(Error::EmptyName)));
    assert!(matches!(x.s.archive_account(x.cash), Err(Error::AccountNotEmpty)));
    assert!(matches!(x.s.add_bill("B", p("1"), d(TODAY), Some(x.cash)), Err(Error::WrongAccountKind)));
    assert!(matches!(x.s.edit_bill(77, "B", p("1"), d(TODAY)), Err(Error::NotFound)));
    assert!(matches!(x.s.pay_bill(77, x.cash, p("1"), d(TODAY), false), Err(Error::NotFound)));
    let e = x.s.add(&spend(x.cash, "5", TODAY)).unwrap();
    assert!(matches!(x.s.edit(e, &earn(x.cash, "5", TODAY)), Err(Error::NotEditable)));
    x.s.undo().unwrap();
    assert_eq!(x.s.fingerprint().unwrap(), before);
    assert_eq!(x.s.history(50).unwrap().len(), 8); // failed attempts leave no trace
}

#[test]
fn undo_and_history() {
    let t = Temp::new("undo");
    let mut x = setup(&t);
    let start = x.s.fingerprint().unwrap();
    let e = x.s.add(&spend(x.cash, "100", TODAY)).unwrap();
    let added = x.s.fingerprint().unwrap();
    x.s.edit(e, &spend(x.gcash, "250", "2026-12-30")).unwrap();
    x.s.delete(e).unwrap();
    assert_eq!(x.s.undo().unwrap(), "delete_entry");
    assert_eq!(x.s.undo().unwrap(), "edit_entry");
    assert_eq!(x.s.fingerprint().unwrap(), added);
    assert_eq!(x.s.undo().unwrap(), "add_entry");
    assert_eq!(x.s.fingerprint().unwrap(), start);
    assert_eq!(left(&x.s), p("10000"));

    let actions: Vec<_> = x.s.trace(e).unwrap().into_iter().map(|c| c.action).collect();
    assert!(
        actions.contains(&"add_entry".into())
            && actions.contains(&"delete_entry".into())
            && actions.contains(&"undo".into())
    );

    while x.s.undo().is_ok() {}
    assert!(matches!(x.s.undo(), Err(Error::NothingToUndo)));
    assert!(x.s.accounts().unwrap().is_empty());
}
