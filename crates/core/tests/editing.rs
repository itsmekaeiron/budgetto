mod common;
use budgetto_core::*;
use common::*;

fn unlisted(s: &Store) -> Vec<(Id, Centavos)> {
    s.ledger(Scope::Spendable)
        .unwrap()
        .iter()
        .filter(|r| r.kind == RowKind::Unlisted)
        .map(|r| (r.entry, r.change))
        .collect()
}

#[test]
fn an_entry_can_be_read_back_with_its_fee() {
    let t = Temp::new("read");
    let mut x = setup(&t);
    let id = x.s.add(&moved(x.bank, x.gcash, "1000", "15", "2027-01-02")).unwrap();
    let e = x.s.entry(id).unwrap();
    assert_eq!((e.from, e.to, e.amount, e.fee), (Some(x.bank), Some(x.gcash), p("1000"), p("15")));
    // The fee's own row leads back to the transfer.
    let fee = x.s.ledger(Scope::Spendable).unwrap().into_iter().find(|r| r.amount == p("15")).unwrap();
    assert_eq!(x.s.entry(fee.entry).unwrap(), e);
    assert!(matches!(x.s.entry(999), Err(Error::NotFound)));
}

#[test]
fn explaining_unlisted_money_never_counts_it_twice() {
    let t = Temp::new("explain");
    let mut x = setup(&t);
    let (day, later) = (d("2027-01-06"), d("2027-01-09"));
    let bill = x.s.add_bill("Meralco", p("1850"), d("2027-01-08"), None).unwrap();
    // 10,000 less the bill held back.
    assert_eq!(x.s.left(day).unwrap().left, p("8150"));
    x.s.check_balance(x.gcash, p("1950"), day).unwrap(); // 2,050 gone: Meralco and 200 of other things
    x.s.add(&spend(x.gcash, "100", "2027-01-07")).unwrap();

    let (gap, amount) = unlisted(&x.s)[0];
    assert_eq!(amount, p("-2050"));
    x.s.explain(gap, p("0"), "", Some(bill)).unwrap();
    assert_eq!(unlisted(&x.s), [(gap, p("-200"))]);
    assert_eq!(balance(&x.s, x.gcash), p("1850"));
    assert_eq!(x.s.left(later).unwrap().left, p("7850")); // 8,150 - 200 - 100
    x.s.explain(gap, p("200"), "Gamot", None).unwrap();
    assert!(unlisted(&x.s).is_empty());
    assert_eq!(x.s.left(later).unwrap().left, p("7850"));

    x.s.undo().unwrap();
    x.s.undo().unwrap();
    assert_eq!(unlisted(&x.s)[0].1, p("-2050"));
    assert!(x.s.bills().unwrap()[0].paid_by.is_none());
    // Only unlisted amounts can be explained, and only money that left can be a bill.
    let spent = x.s.ledger(Scope::Spendable).unwrap().last().unwrap().entry;
    assert!(matches!(x.s.explain(spent, p("5"), "", None), Err(Error::NotEditable)));
    x.s.check_balance(x.cash, p("1300"), day).unwrap();
    let extra = unlisted(&x.s).into_iter().find(|u| u.1 == p("300")).unwrap().0;
    assert!(x.s.explain(extra, p("300"), "", Some(bill)).is_err());
    x.s.explain(extra, p("300"), "Utang ni Ben", None).unwrap();
    assert_eq!(balance(&x.s, x.cash), p("1300"));
}

#[test]
fn checking_again_the_same_day_corrects_the_first_check() {
    let t = Temp::new("again");
    let mut x = setup(&t);
    let day = d("2027-01-06");
    x.s.check_balance(x.cash, p("100"), day).unwrap(); // meant 900
    x.s.check_balance(x.cash, p("900"), day).unwrap();
    assert_eq!(unlisted(&x.s).iter().map(|u| u.1).collect::<Vec<_>>(), [p("-100")]);
    x.s.undo().unwrap();
    assert_eq!(balance(&x.s, x.cash), p("100"));
    // With new spending in between, both checks stand.
    x.s.add(&spend(x.cash, "30", "2027-01-06")).unwrap();
    x.s.check_balance(x.cash, p("60"), day).unwrap();
    assert_eq!(unlisted(&x.s).iter().map(|u| u.1).collect::<Vec<_>>(), [p("-900"), p("-10")]);
}

#[test]
fn a_bill_a_check_already_caught_is_found() {
    let t = Temp::new("caught");
    let mut x = setup(&t);
    let day = d("2027-01-06");
    let bill = x.s.add_bill("Meralco", p("1850"), d("2027-01-08"), None).unwrap();
    let far = x.s.add_bill("Tuition", p("1000"), d("2027-02-20"), None).unwrap();
    assert!(x.s.caught_by_check(bill, day).unwrap().is_empty());
    x.s.check_balance(x.gcash, p("1950"), day).unwrap(); // 2,050 gone
    x.s.check_balance(x.bank, p("3150"), day).unwrap(); // exactly 1,850 gone
    x.s.check_balance(x.cash, p("100"), day).unwrap(); // 900: too small to be it
    x.s.check_balance(x.card, p("-20000"), day).unwrap(); // a card is not where it was paid from

    let found = x.s.caught_by_check(bill, day).unwrap();
    let brief: Vec<_> = found.iter().map(|c| (c.account, c.amount, c.day)).collect();
    assert_eq!(brief, [(x.bank, p("1850"), day), (x.gcash, p("2050"), day)], "the exact amount first");
    assert!(x.s.caught_by_check(far, day).unwrap().is_empty(), "not paid six weeks early");
    assert!(x.s.caught_by_check(bill, d("2027-02-07")).unwrap().is_empty(), "too long ago");

    // Paying on top would take 1,850 twice; saying which one it was does not.
    let before = x.s.left(day).unwrap().left;
    x.s.explain(found[0].unlisted, p("0"), "", Some(bill)).unwrap();
    assert_eq!(x.s.left(day).unwrap().left, before + p("1850"), "no longer held back, and already gone");
    assert_eq!(balance(&x.s, x.bank), p("3150"));
    assert!(x.s.caught_by_check(far, d("2027-02-10")).unwrap().is_empty());
}
