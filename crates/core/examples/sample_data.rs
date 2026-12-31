//! Writes made-up records for trying out the page. Usage: sample_data KIND FOLDER
//! Kinds: normal, short, full, long, huge, late. Today is taken as 2026-12-31.
use budgetto_core::*;

fn d(s: &str) -> Date {
    Date::parse(s).unwrap()
}
fn c(pesos: &str) -> Centavos {
    Centavos::parse(pesos).unwrap()
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let (kind, dir) = (args[1].as_str(), std::path::Path::new(&args[2]));
    std::fs::create_dir_all(dir)?;
    let mut s = Store::open(&dir.join("data.db"))?;
    let start = d(if kind == "full" { "2025-01-15" } else { "2026-12-15" });
    let huge = kind == "huge";
    let names = if kind == "long" {
        [
            "Cash in the blue envelope at home",
            "GCash na pang-araw-araw na gastusin",
            "Bank of the Philippine Islands payroll",
        ]
    } else {
        ["Cash", "GCash", "BPI"]
    };
    let cash = s.add_account(names[0], AccountKind::Cash, true, c("650"), start)?;
    let gcash = s.add_account(names[1], AccountKind::EWallet, true, c("1284.50"), start)?;
    let bank =
        s.add_account(names[2], AccountKind::Bank, true, c(if huge { "98765432109.87" } else { "2310" }), start)?;
    s.set_schedule(&Schedule::new(Rule::FifteenthAndLast, Shift::Earlier)?, start, false)?;

    let entry = |account, amount: &str, day: Date, note: &str| Simple {
        account,
        amount: c(amount),
        day,
        note: note.into(),
        category: None,
        before_check: false,
    };
    let things = [
        ("Jeep", "26", cash),
        ("Palengke", "640", cash),
        ("Load", "99", gcash),
        ("Lunch", "145", gcash),
        ("Kape", "85.50", gcash),
        ("Tricycle", "40", cash),
        ("Gamot ni Nanay", "312.75", gcash),
    ];
    if kind == "full" {
        let mut day = start;
        for i in 0..10_000usize {
            if i % 14 == 13 {
                day = day.plus_days(1);
            }
            let (note, amount, account) = things[i % 7];
            s.add(&EntryInput::Expense(entry(account, amount, day, note)))?;
            if s.next_payday()? <= day {
                s.receive_salary(&entry(bank, "41500", day, "Sweldo"))?;
                for (to, amount) in [(cash, "21100"), (gcash, "19200")] {
                    s.add(&EntryInput::Transfer(Transfer {
                        from: bank,
                        to,
                        amount: c(amount),
                        fee: c("0"),
                        day,
                        note: String::new(),
                        before_check: false,
                    }))?;
                }
            }
        }
    } else {
        s.receive_salary(&entry(bank, if kind == "short" { "5500" } else { "14250" }, start, "Sweldo"))?;
        s.add(&EntryInput::Transfer(Transfer {
            from: bank,
            to: gcash,
            amount: c(if kind == "short" { "2500" } else { "4000" }),
            fee: c("15"),
            day: start,
            note: String::new(),
            before_check: false,
        }))?;
        s.add(&EntryInput::Transfer(Transfer {
            from: bank,
            to: cash,
            amount: c("2500"),
            fee: c("0"),
            day: d("2026-12-16"),
            note: "ATM".into(),
            before_check: false,
        }))?;
        for (i, (note, amount, account)) in things.iter().cycle().take(17).enumerate() {
            let day = d("2026-12-16").plus_days(i as i64 * 6 / 7);
            let note = if kind == "long" && i > 11 {
                "Groceries for the whole family reunion including pancit, lumpia and the cake"
            } else {
                note
            };
            s.add(&EntryInput::Expense(entry(*account, amount, day, note)))?;
        }
        s.check_balance(gcash, c("3200"), d("2026-12-29"))?;
        if kind != "late" {
            s.receive_salary(&entry(bank, if kind == "short" { "2500" } else { "5000" }, d("2026-12-31"), "Sweldo"))?;
        }
    }
    let bills = [
        ("Meralco", "1850", "2027-01-05"),
        ("Rent", if kind == "short" { "6100" } else { "4500" }, "2027-01-08"),
        ("Internet", "1699", "2027-01-10"),
    ];
    for (name, amount, due) in bills {
        let name =
            if kind == "long" { "Association dues and parking for the second unit near the main gate" } else { name };
        s.add_bill(name, c(amount), d(due), None)?;
    }
    if huge {
        s.add_bill("House", c("87654321098.76"), d("2027-01-12"), None)?;
    }
    if kind == "full" {
        s.add_bill("Water", c("412.30"), d("2026-12-28"), None)?;
        for i in 0..14 {
            s.add_bill(&format!("Installment {}", i + 1), c("350"), d("2027-01-02").plus_days(i % 12), None)?;
        }
    }
    s.set_aside("Pamasko", c("750"), None)?;
    Ok(())
}
