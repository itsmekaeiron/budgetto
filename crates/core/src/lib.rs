//! The money rules. Everything that adds, subtracts or stores an amount lives
//! here; the interface only sends input and shows results.
//!
//! The core never reads the clock: callers pass today's date in, so a wrong
//! device date can be tested and never hides inside a calculation.

mod backup;
mod check;
mod date;
mod db;
mod error;
mod ledger;
mod left;
mod money;
mod payday;
mod store;

pub use backup::{BackupInfo, KeptCopy};
pub use check::{Ask, Finding, Real};
pub use date::{Date, Weekday};
pub use error::{Error, Result};
pub use ledger::{Row, RowKind, Scope};
pub use left::{BillDue, CardHold, Left, PageRow, PageRowKind, SetAsideHold, Shortfall};
pub use money::{Centavos, PHP};
pub use payday::{Rule, Schedule, Shift};
pub use store::*;
