mod common;
use budgetto_core::*;
use common::*;

#[test]
fn reads_amounts_people_type() {
    for (text, centavos) in [
        ("1234.5", 123_450),
        ("1,234.50", 123_450),
        ("₱1,234.50", 123_450),
        (" ₱ 20 ", 2_000),
        ("0.05", 5),
        (".5", 50),
        ("7.", 700),
        ("0", 0),
        ("007", 700),
        ("-1,000", -100_000),
        ("-₱5.25", -525),
        ("999,999,999,999.99", 99_999_999_999_999),
    ] {
        assert_eq!(Centavos::parse(text).unwrap(), Centavos(centavos), "{text}");
    }
}

#[test]
fn refuses_doubtful_amounts() {
    for text in [
        "", " ", ".", "-", "₱", "1.234", "1,23", "1,2345", ",123", "1,,234", "1234,567", "12a", "1 234", "1.2.3",
        "--1", "1e5", "٣", "1.-5", "+5", "NaN",
    ] {
        assert!(matches!(Centavos::parse(text), Err(Error::BadAmount)), "{text:?}");
    }
    assert!(matches!(Centavos::parse("1000000000000"), Err(Error::TooLarge)));
    assert!(matches!(Centavos::parse(&"9".repeat(60)), Err(Error::TooLarge)));
}

#[test]
fn shows_amounts() {
    for (c, text) in [
        (0, "₱0.00"),
        (5, "₱0.05"),
        (123_450, "₱1,234.50"),
        (-123_450, "-₱1,234.50"),
        (100_000_000, "₱1,000,000.00"),
        (99_999, "₱999.99"),
    ] {
        assert_eq!(Centavos(c).to_string(), text);
    }
    for c in (-3_000_000..3_000_000).step_by(997) {
        assert_eq!(Centavos::parse(&Centavos(c).to_string()).unwrap(), Centavos(c));
    }
}

#[test]
fn calendar_is_right_every_day_for_200_years() {
    let mut day = d("1950-01-01");
    assert_eq!((day.number(), day.weekday()), (-7305, Weekday::Sun));
    let (mut y, mut m, mut dd) = (1950, 1u8, 1u8);
    for n in 0..73_000 {
        assert_eq!((day.year(), day.month(), day.day()), (y, m, dd));
        assert_eq!(d("1950-01-01").plus_days(n), day);
        // Step by hand: the next day either exists in this month or it doesn't.
        if Date::new(y, m, dd + 1).is_ok() {
            dd += 1
        } else if m < 12 {
            m += 1;
            dd = 1
        } else {
            y += 1;
            m = 1;
            dd = 1
        }
        day = day.plus_days(1);
    }
    assert!(Date::parse("2027-02-29").is_err() && Date::parse("2028-02-29").is_ok());
    assert!(Date::parse("2100-02-29").is_err() && Date::parse("2000-02-29").is_ok());
    for bad in ["2027-2-01", "2027/02/01", "", "2027-13-01", "2027-00-10", "2027-01-00", "٢٠٢٧-01-01"] {
        assert!(Date::parse(bad).is_err(), "{bad}");
    }
    assert_eq!(d("2026-12-31").weekday(), Weekday::Thu);
}

fn run(rule: Rule, shift: Shift, holidays: &[&str], from: &str, n: usize) -> Vec<String> {
    let mut s = Schedule::new(rule, shift).unwrap();
    s.holidays = holidays.iter().map(|h| d(h)).collect();
    let mut at = s.first_arriving_after(d(from));
    (0..n)
        .map(|_| {
            let a = s.actual(at).to_string();
            at = s.scheduled_after(at);
            a
        })
        .collect()
}

#[test]
fn paydays_in_february_and_leap_years() {
    use Rule::*;
    assert_eq!(
        run(FifteenthAndLast, Shift::None, &[], "2027-01-31", 4),
        ["2027-02-15", "2027-02-28", "2027-03-15", "2027-03-31"]
    );
    assert_eq!(run(FifteenthAndLast, Shift::None, &[], "2028-02-15", 2), ["2028-02-29", "2028-03-15"]);
    assert_eq!(
        run(FifteenthAndThirtieth, Shift::None, &[], "2027-01-15", 4),
        ["2027-01-30", "2027-02-15", "2027-02-28", "2027-03-15"]
    );
    assert_eq!(run(FifteenthAndThirtieth, Shift::None, &[], "2027-01-30", 1), ["2027-02-15"]);
    assert_eq!(run(Monthly { day: 31 }, Shift::None, &[], "2028-01-31", 3), ["2028-02-29", "2028-03-31", "2028-04-30"]);
    assert_eq!(
        run(EveryTwoWeeks { from: d("2027-01-08") }, Shift::None, &[], "2027-02-10", 3),
        ["2027-02-19", "2027-03-05", "2027-03-19"]
    );
    // A known payday in the future works backwards too.
    assert_eq!(run(EveryTwoWeeks { from: d("2027-06-04") }, Shift::None, &[], "2027-05-20", 1), ["2027-05-21"]);
    assert!(Schedule::new(Monthly { day: 0 }, Shift::None).is_err());
}

#[test]
fn paydays_on_weekends_and_holidays() {
    use Rule::*;
    // Jan 31 and Feb 28, 2027 are Sundays.
    assert_eq!(run(FifteenthAndLast, Shift::Earlier, &[], "2027-01-15", 3), ["2027-01-29", "2027-02-15", "2027-02-26"]);
    assert_eq!(run(FifteenthAndLast, Shift::Later, &[], "2027-01-15", 3), ["2027-02-01", "2027-02-15", "2027-03-01"]);
    // A payday moved into next month is still found.
    assert_eq!(run(FifteenthAndLast, Shift::Later, &[], "2027-01-31", 1), ["2027-02-01"]);
    // Friday holiday before a weekend payday goes back to Thursday.
    assert_eq!(run(FifteenthAndLast, Shift::Earlier, &["2027-01-29"], "2027-01-15", 1), ["2027-01-28"]);
    assert_eq!(run(FifteenthAndLast, Shift::None, &["2027-01-15"], "2027-01-01", 1), ["2027-01-15"]);
}

#[test]
fn paydays_never_repeat_or_skip() {
    for rule in [
        Rule::FifteenthAndLast,
        Rule::FifteenthAndThirtieth,
        Rule::EveryTwoWeeks { from: d("2026-01-02") },
        Rule::Monthly { day: 30 },
    ] {
        for shift in [Shift::None, Shift::Earlier, Shift::Later] {
            let days = run(rule, shift, &[], "2024-01-01", 200);
            let most = if matches!(rule, Rule::Monthly { .. }) { 35 } else { 19 };
            for w in days.windows(2) {
                let gap = d(&w[0]).days_until(d(&w[1]));
                assert!((9..=most).contains(&gap), "{rule:?} {shift:?} {w:?}");
            }
        }
    }
}
