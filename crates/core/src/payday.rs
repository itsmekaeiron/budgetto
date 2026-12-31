use crate::{Date, Error, Result, Weekday};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    /// The 15th and the last day of the month.
    FifteenthAndLast,
    /// The 15th and the 30th; in February, the last day.
    FifteenthAndThirtieth,
    /// Every 14 days, counted from a known payday.
    EveryTwoWeeks { from: Date },
    /// Once a month; in shorter months, the last day.
    Monthly { day: u8 },
}

/// What happens when payday lands on a weekend or holiday.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shift {
    None,
    Earlier,
    Later,
}

/// Holidays are the person's own list. None are built in, because they are
/// proclaimed each year and a wrong list would quietly move payday.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Schedule {
    pub rule: Rule,
    pub shift: Shift,
    pub holidays: BTreeSet<Date>,
}

impl Schedule {
    pub fn new(rule: Rule, shift: Shift) -> Result<Schedule> {
        if let Rule::Monthly { day } = rule {
            if !(1..=31).contains(&day) {
                return Err(Error::BadSchedule);
            }
        }
        Ok(Schedule { rule, shift, holidays: BTreeSet::new() })
    }

    /// The day the money actually arrives for a scheduled payday.
    pub fn actual(&self, scheduled: Date) -> Date {
        let step = match self.shift {
            Shift::None => return scheduled,
            Shift::Earlier => -1,
            Shift::Later => 1,
        };
        let mut d = scheduled;
        while matches!(d.weekday(), Weekday::Sat | Weekday::Sun) || self.holidays.contains(&d) {
            d = d.plus_days(step);
        }
        d
    }

    /// The first scheduled payday after a scheduled payday (or any date).
    pub fn scheduled_after(&self, d: Date) -> Date {
        let pair = |second: u8| {
            let (y, m) = (d.year(), d.month());
            let (ny, nm) = Date::next_month(y, m);
            [Date::clamped(y, m, 15), Date::clamped(y, m, second), Date::clamped(ny, nm, 15)]
                .into_iter()
                .find(|c| *c > d)
                .expect("the 15th of next month is always later")
        };
        match self.rule {
            Rule::FifteenthAndLast => pair(31),
            Rule::FifteenthAndThirtieth => pair(30),
            Rule::EveryTwoWeeks { from } => {
                let passed = from.days_until(d).div_euclid(14);
                from.plus_days((passed + 1) * 14)
            }
            Rule::Monthly { day } => {
                let this = Date::clamped(d.year(), d.month(), day);
                if this > d {
                    this
                } else {
                    let (y, m) = Date::next_month(d.year(), d.month());
                    Date::clamped(y, m, day)
                }
            }
        }
    }

    /// The first scheduled payday whose actual day is after `d`.
    pub fn first_arriving_after(&self, d: Date) -> Date {
        // A "later" shift can carry an older payday past `d`, so start well before it.
        let mut s = self.scheduled_after(d.plus_days(-45));
        while self.actual(s) <= d {
            s = self.scheduled_after(s);
        }
        s
    }
}
