use std::fmt;

pub type Result<T> = std::result::Result<T, Error>;

/// Messages never contain amounts, names or notes, so they are safe to log.
#[derive(Debug)]
pub enum Error {
    /// Typed text is not an amount we can read with certainty.
    BadAmount,
    /// The amount must be more than zero.
    NotPositive,
    TooLarge,
    BadDate,
    /// Before the ledger starts (already in the starting balances), or in the future.
    DayOutsideLedger,
    BadSchedule,
    EmptyName,
    NameTaken,
    NotFound,
    /// Transfers need two different accounts.
    SameAccount,
    /// This account type cannot be used for that.
    WrongAccountKind,
    /// That kind of entry is changed some other way (for example, by redoing the balance check).
    NotEditable,
    AlreadyPaid,
    NoSchedule,
    NothingToUndo,
    /// Only an account with nothing in it can be put away.
    AccountNotEmpty,
    /// There must always be one account to spend from.
    LastAccount,
    /// The change needs a removed account back, but another account has its name now.
    RemovedAccount,
    /// The file is not a backup made by this app.
    NotABackup,
    /// The file is a backup, but it is damaged.
    DamagedBackup,
    /// The data was written by a newer version of the app.
    NewerVersion,
    Io(std::io::Error),
    Db(rusqlite::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Error::BadAmount => "amount not understood",
            Error::NotPositive => "amount must be more than zero",
            Error::TooLarge => "amount is too large",
            Error::BadDate => "date not understood",
            Error::DayOutsideLedger => "date is outside the ledger",
            Error::BadSchedule => "payday schedule is not valid",
            Error::EmptyName => "name is empty",
            Error::NameTaken => "name is already used",
            Error::NotFound => "not found",
            Error::SameAccount => "choose two different accounts",
            Error::WrongAccountKind => "that account cannot be used here",
            Error::NotEditable => "that entry cannot be changed directly",
            Error::AlreadyPaid => "bill is already paid",
            Error::NoSchedule => "no payday schedule yet",
            Error::NothingToUndo => "nothing to undo",
            Error::AccountNotEmpty => "account still has a balance",
            Error::LastAccount => "the last account cannot be put away",
            Error::RemovedAccount => "a removed account's name is taken",
            Error::NotABackup => "not a backup file",
            Error::DamagedBackup => "backup file is damaged",
            Error::NewerVersion => "file was made by a newer version",
            Error::Io(e) => return write!(f, "file error: {}", e.kind()),
            Error::Db(e) => return write!(f, "database error: {:?}", e.sqlite_error_code()),
        };
        f.write_str(text)
    }
}

impl std::error::Error for Error {}

impl Error {
    /// The records file itself is broken, so trying again will not help.
    pub fn is_damage(&self) -> bool {
        use rusqlite::ErrorCode::{DatabaseCorrupt, NotADatabase};
        match self {
            Error::NotABackup | Error::DamagedBackup => true,
            Error::Db(e) => matches!(e.sqlite_error_code(), Some(DatabaseCorrupt | NotADatabase)),
            _ => false,
        }
    }
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        match e {
            rusqlite::Error::QueryReturnedNoRows => Error::NotFound,
            e => Error::Db(e),
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}
