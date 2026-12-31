mod common;
use budgetto_core::*;
use common::*;

fn real(account: Id, actual: &str) -> Real {
    Real { account, actual: p(actual), ..Real::default() }
}
fn left(s: &Store) -> Centavos {
    s.left(d("2027-01-07")).unwrap().left
}
fn unlisted(s: &Store) -> Vec<Centavos> {
    s.ledger(Scope::Spendable).unwrap().iter().filter(|r| r.kind == RowKind::Unlisted).map(|r| r.change).collect()
}

// Setup: cash 1,000, gcash 4,000, bank 5,000; next payday Jan 15.

#[test]
fn a_whole_check_is_one_step_to_undo() {
    let t = Temp::new("one-step");
    let mut x = setup(&t);
    let day = d("2027-01-07");
    let bill = x.s.add_bill("Meralco", p("1850"), d("2027-01-05"), None).unwrap();
    let before = (left(&x.s), x.s.ledger(Scope::Spendable).unwrap());

    // Paid Meralco from GCash, moved 1,000 from the bank to cash, lost track of 200.
    let mut reals = [real(x.cash, "2000"), real(x.gcash, "1950"), real(x.bank, "4000")];
    let f = x.s.look_into(&reals, day).unwrap();
    assert_eq!(f[1].asks, [Ask { what: Maybe::PaidBill { bill, exact: false }, amount: p("1850"), yes: false }]);
    assert_eq!(f[2].asks, [Ask { what: Maybe::TransferWith { account: x.cash }, amount: p("1000"), yes: false }]);
    assert_eq!(x.s.ledger(Scope::Spendable).unwrap(), before.1, "looking must not save");

    reals[1].paid = vec![bill];
    reals[2].moved = Some(x.cash);
    let f = x.s.look_into(&reals, day).unwrap();
    assert_eq!([f[0].unlisted, f[1].unlisted, f[2].unlisted], [p("0"), p("-200"), p("0")]);
    x.s.check_balances(&reals, day).unwrap();
    for r in &reals {
        assert_eq!(balance(&x.s, r.account), r.actual);
    }
    assert_eq!(unlisted(&x.s), [p("-200")]);
    assert_eq!(left(&x.s), before.0 - p("200")); // the bill was already held back

    x.s.undo().unwrap();
    assert_eq!((left(&x.s), x.s.ledger(Scope::Spendable).unwrap()), before);
    assert!(x.s.accounts().unwrap().iter().all(|a| a.last_check.is_none()));
    assert!(x.s.bills().unwrap()[0].paid_by.is_none());
}

#[test]
fn an_answer_that_no_longer_fits_is_dropped() {
    let t = Temp::new("drop");
    let mut x = setup(&t);
    let day = d("2027-01-07");
    let bill = x.s.add_bill("Rent", p("900"), d("2027-01-08"), None).unwrap();
    // One bill cannot be paid from two accounts, or out of a smaller gap.
    let both = [
        Real { paid: vec![bill], ..real(x.gcash, "3000") },
        Real { paid: vec![bill], moved: Some(x.gcash), salary: true, ..real(x.bank, "3900") },
    ];
    let f = x.s.look_into(&both, day).unwrap();
    assert_eq!((f[0].unlisted, f[1].unlisted), (p("-100"), p("-1100")));
    assert!(f[1].asks.is_empty());
    let small = [Real { paid: vec![bill], ..real(x.gcash, "3500") }];
    assert!(x.s.look_into(&small, day).unwrap()[0].asks.is_empty());
    x.s.check_balances(&small, day).unwrap();
    assert!(x.s.bills().unwrap()[0].paid_by.is_none());
    assert_eq!(balance(&x.s, x.gcash), p("3500"));
}

#[test]
fn salary_found_by_a_check_moves_payday_on() {
    let t = Temp::new("salary");
    let mut x = setup(&t);
    let day = d("2027-01-15");
    assert!(x.s.look_into(&[real(x.bank, "19000")], d("2027-01-08")).unwrap()[0].asks.is_empty());
    let found = [Real { salary: true, ..real(x.bank, "19000") }, Real { salary: true, ..real(x.gcash, "4100") }];
    let f = x.s.look_into(&found, day).unwrap();
    assert_eq!((f[0].unlisted, f[1].unlisted), (p("0"), p("100")), "salary arrives once");
    x.s.check_balances(&found, day).unwrap();
    assert!(x.s.next_payday().unwrap() > day);
    assert_eq!(unlisted(&x.s), [p("100")]);
}

#[test]
fn a_move_is_matched_to_an_earlier_check() {
    let t = Temp::new("earlier");
    let mut x = setup(&t);
    x.s.check_balances(&[real(x.bank, "4000")], d("2027-01-05")).unwrap();
    let cash = [Real { moved: Some(x.bank), ..real(x.cash, "2000") }];
    x.s.check_balances(&cash, d("2027-01-07")).unwrap();
    assert!(unlisted(&x.s).is_empty());
    assert_eq!((balance(&x.s, x.bank), balance(&x.s, x.cash)), (p("4000"), p("2000")));
    // GCash was already checked after that day, so an old gap elsewhere cannot explain a new one.
    x.s.check_balances(&[real(x.cash, "1500")], d("2027-01-08")).unwrap();
    x.s.check_balances(&[real(x.gcash, "4000")], d("2027-01-09")).unwrap();
    assert!(x.s.look_into(&[real(x.gcash, "4500")], d("2027-01-10")).unwrap()[0].asks.is_empty());
}
