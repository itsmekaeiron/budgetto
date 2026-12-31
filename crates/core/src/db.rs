use crate::{Error, Result};
use rusqlite::{Connection, OptionalExtension, Transaction};
use std::path::{Path, PathBuf};

/// Marks the file as ours, so a stray database is never opened or restored by mistake.
pub(crate) const APPLICATION_ID: i64 = 0x4247_5431;

/// Tables holding the person's records. Every change to them is kept in `change`.
pub(crate) const TRACKED: [&str; 8] =
    ["account", "entry", "line", "bill", "set_aside", "schedule", "holiday", "balance_check"];

pub(crate) type Step = fn(&Transaction) -> rusqlite::Result<()>;

/// Step N takes the file from version N to N + 1. Never edit a released step; add a new one.
pub(crate) const STEPS: &[Step] = &[v1];

fn v1(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        "
        CREATE TABLE account (
            id INTEGER PRIMARY KEY,
            name TEXT NOT NULL,
            kind TEXT NOT NULL CHECK (kind IN ('cash','ewallet','bank','card')),
            currency TEXT NOT NULL,
            spendable INTEGER NOT NULL CHECK (spendable IN (0,1)),
            archived INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0,1))
        ) STRICT;
        CREATE UNIQUE INDEX account_name ON account (name COLLATE NOCASE) WHERE archived = 0;

        CREATE TABLE category (key TEXT PRIMARY KEY) STRICT;
        INSERT INTO category VALUES
            ('food'),('groceries'),('transport'),('load'),('bills'),('home'),
            ('health'),('family'),('fun'),('fees'),('other');

        -- AUTOINCREMENT: ids are never reused, because balance checks use them
        -- to know which entries came first on the same day.
        CREATE TABLE entry (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            kind TEXT NOT NULL CHECK (kind IN ('opening','expense','income','salary','transfer','unlisted')),
            day TEXT NOT NULL,
            note TEXT NOT NULL,
            category TEXT REFERENCES category(key),
            before_check INTEGER NOT NULL DEFAULT 0 CHECK (before_check IN (0,1)),
            fee_of INTEGER REFERENCES entry(id) ON DELETE CASCADE,
            for_payday TEXT
        ) STRICT;
        CREATE INDEX entry_day ON entry (day, id);
        CREATE INDEX entry_fee ON entry (fee_of);

        CREATE TABLE line (
            id INTEGER PRIMARY KEY,
            entry_id INTEGER NOT NULL REFERENCES entry(id) ON DELETE CASCADE,
            account_id INTEGER NOT NULL REFERENCES account(id),
            centavos INTEGER NOT NULL,
            UNIQUE (entry_id, account_id)
        ) STRICT;
        CREATE INDEX line_account ON line (account_id);

        CREATE TABLE bill (
            id INTEGER PRIMARY KEY,
            name TEXT NOT NULL,
            centavos INTEGER NOT NULL CHECK (centavos > 0),
            currency TEXT NOT NULL,
            due TEXT NOT NULL,
            card_id INTEGER REFERENCES account(id),
            paid_entry_id INTEGER UNIQUE REFERENCES entry(id) ON DELETE SET NULL
        ) STRICT;

        CREATE TABLE set_aside (
            id INTEGER PRIMARY KEY,
            name TEXT NOT NULL,
            centavos INTEGER NOT NULL CHECK (centavos > 0),
            currency TEXT NOT NULL,
            bill_id INTEGER UNIQUE REFERENCES bill(id) ON DELETE SET NULL
        ) STRICT;

        CREATE TABLE schedule (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            rule TEXT NOT NULL CHECK (rule IN ('15_last','15_30','two_weeks','monthly')),
            two_weeks_from TEXT,
            monthly_day INTEGER,
            shift TEXT NOT NULL CHECK (shift IN ('none','earlier','later')),
            awaiting TEXT NOT NULL
        ) STRICT;

        CREATE TABLE holiday (id INTEGER PRIMARY KEY, day TEXT NOT NULL UNIQUE) STRICT;

        CREATE TABLE balance_check (
            id INTEGER PRIMARY KEY,
            account_id INTEGER NOT NULL REFERENCES account(id),
            day TEXT NOT NULL,
            actual INTEGER NOT NULL,
            after_entry_id INTEGER NOT NULL,
            entry_id INTEGER UNIQUE REFERENCES entry(id) ON DELETE SET NULL
        ) STRICT;

        CREATE TABLE action (
            id INTEGER PRIMARY KEY,
            kind TEXT NOT NULL,
            at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
            undoes INTEGER UNIQUE REFERENCES action(id)
        ) STRICT;
        CREATE TABLE change (
            id INTEGER PRIMARY KEY,
            action_id INTEGER NOT NULL REFERENCES action(id),
            tbl TEXT NOT NULL,
            row_id INTEGER NOT NULL,
            before TEXT,
            after TEXT
        ) STRICT;
        CREATE INDEX change_action ON change (action_id);
        CREATE INDEX change_row ON change (tbl, row_id);

        CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;
        ",
    )?;
    track_changes(tx)
}

/// (Re)creates the triggers that copy every old and new row into `change`.
/// A step that alters a tracked table must call this again.
fn track_changes(tx: &Transaction) -> rusqlite::Result<()> {
    for table in TRACKED {
        let columns: Vec<String> = tx
            .prepare("SELECT name FROM pragma_table_info(?)")?
            .query_map([table], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let json = |side: &str| {
            let pairs: Vec<String> = columns.iter().map(|c| format!("'{c}', {side}.{c}")).collect();
            format!("json_object({})", pairs.join(", "))
        };
        for (event, row, before, after) in [
            ("INSERT", "NEW", "NULL".to_string(), json("NEW")),
            ("UPDATE", "NEW", json("OLD"), json("NEW")),
            ("DELETE", "OLD", json("OLD"), "NULL".to_string()),
        ] {
            tx.execute_batch(&format!(
                "DROP TRIGGER IF EXISTS {table}_{event};
                 CREATE TRIGGER {table}_{event} AFTER {event} ON {table} BEGIN
                   INSERT INTO change (action_id, tbl, row_id, before, after)
                   VALUES ((SELECT max(id) FROM action), '{table}', {row}.id, {before}, {after});
                 END;"
            ))?;
        }
    }
    Ok(())
}

pub(crate) fn configure(c: &Connection) -> rusqlite::Result<()> {
    c.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = FULL;
         PRAGMA foreign_keys = ON;
         PRAGMA trusted_schema = OFF;",
    )
}

pub(crate) fn version(c: &Connection) -> rusqlite::Result<usize> {
    c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).map(|v| v.max(0) as usize)
}

/// Is this a file made by this app that this version can read?
pub(crate) fn identify(c: &Connection, latest: usize) -> Result<()> {
    let id: i64 = match c.query_row("PRAGMA application_id", [], |r| r.get(0)) {
        Err(rusqlite::Error::SqliteFailure(e, _)) if e.code == rusqlite::ErrorCode::NotADatabase => {
            return Err(Error::NotABackup)
        }
        other => other?,
    };
    if id != APPLICATION_ID {
        return Err(Error::NotABackup);
    }
    if version(c)? > latest {
        return Err(Error::NewerVersion);
    }
    Ok(())
}

pub(crate) fn open(path: &Path, steps: &[Step]) -> Result<Connection> {
    let mut c = Connection::open(path)?;
    let empty: Option<i64> = match c.query_row("SELECT 1 FROM sqlite_schema LIMIT 1", [], |r| r.get(0)).optional() {
        Err(rusqlite::Error::SqliteFailure(e, _)) if e.code == rusqlite::ErrorCode::NotADatabase => {
            return Err(Error::NotABackup)
        }
        other => other?,
    };
    if empty.is_some() {
        identify(&c, steps.len())?;
    }
    configure(&c)?;
    migrate(&mut c, path, steps)?;
    Ok(c)
}

/// Runs the missing steps one at a time. Existing records are copied to a
/// separate file before each one, and a failed step changes nothing.
pub(crate) fn migrate(c: &mut Connection, path: &Path, steps: &[Step]) -> Result<()> {
    loop {
        let from = version(c)?;
        if from >= steps.len() {
            return Ok(());
        }
        if from > 0 {
            crate::backup::write_copy(c, &free_name(path, &format!("before-update-{}", from + 1))?)?;
        }
        let tx = c.transaction()?;
        steps[from](&tx)?;
        tx.pragma_update(None, "application_id", APPLICATION_ID)?;
        tx.pragma_update(None, "user_version", (from + 1) as i64)?;
        tx.commit()?;
    }
}

/// A path in the "backups" folder beside the data that does not overwrite anything.
pub(crate) fn free_name(path: &Path, label: &str) -> Result<PathBuf> {
    let dir = path.parent().unwrap_or(Path::new(".")).join("backups");
    std::fs::create_dir_all(&dir)?;
    let mut n = 1;
    loop {
        let candidate = dir.join(format!("{label}-{n}.db"));
        if !candidate.exists() {
            return Ok(candidate);
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("budgetto-db-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("data.db")
    }

    fn add_colour(tx: &Transaction) -> rusqlite::Result<()> {
        tx.execute_batch("ALTER TABLE account ADD COLUMN colour TEXT NOT NULL DEFAULT 'green'")?;
        track_changes(tx)
    }
    fn broken(tx: &Transaction) -> rusqlite::Result<()> {
        tx.execute_batch("DELETE FROM account; CREATE TABLE oops (")
    }
    fn with_account(path: &Path) {
        let c = open(path, STEPS).unwrap();
        c.execute_batch(
            "INSERT INTO action (kind) VALUES ('test');
             INSERT INTO account (name, kind, currency, spendable) VALUES ('Cash','cash','PHP',1);",
        )
        .unwrap();
    }
    fn names(c: &Connection) -> i64 {
        c.query_row("SELECT count(*) FROM account WHERE name = 'Cash'", [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn update_keeps_records_and_copies_them_first() {
        let path = temp("update");
        with_account(&path);
        let c = open(&path, &[v1, add_colour]).unwrap();
        assert_eq!((version(&c).unwrap(), names(&c)), (2, 1));
        let copy = Connection::open(path.parent().unwrap().join("backups/before-update-2-1.db")).unwrap();
        assert_eq!((version(&copy).unwrap(), names(&copy)), (1, 1));
    }

    #[test]
    fn failed_update_changes_nothing() {
        let path = temp("failed");
        with_account(&path);
        assert!(open(&path, &[v1, broken]).is_err());
        let c = open(&path, STEPS).unwrap();
        assert_eq!((version(&c).unwrap(), names(&c)), (1, 1));
    }

    #[test]
    fn newer_or_foreign_files_are_refused_untouched() {
        let path = temp("newer");
        with_account(&path);
        open(&path, &[v1, add_colour]).unwrap();
        assert!(matches!(open(&path, STEPS), Err(Error::NewerVersion)));

        let other = temp("foreign");
        Connection::open(&other).unwrap().execute_batch("CREATE TABLE theirs (x)").unwrap();
        assert!(matches!(open(&other, STEPS), Err(Error::NotABackup)));

        let text = temp("text");
        std::fs::write(&text, "just some notes, long enough to not be an empty database file at all").unwrap();
        assert!(matches!(open(&text, STEPS), Err(Error::NotABackup)));
    }
}
