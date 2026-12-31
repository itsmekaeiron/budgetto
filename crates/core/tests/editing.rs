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
