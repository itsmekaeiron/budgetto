use crate::{db, Date, Error, Result, Store};
use rusqlite::{backup::Backup, types::ValueRef, Connection, OpenFlags, OptionalExtension};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupInfo {
    pub entries: i64,
    pub last_entry: Option<Date>,
}

/// Writes a complete copy, checks it, and only then gives it its final name, so
/// a failed backup never replaces a good one.
pub(crate) fn write_copy(c: &Connection, to: &Path) -> Result<()> {
    let mut part = to.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    if part.exists() {
        std::fs::remove_file(&part)?;
    }
    c.execute("VACUUM INTO ?", [part.to_str().ok_or(Error::NotABackup)?])?;
    let checked = (|| {
        let copy = Connection::open_with_flags(&part, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        sound(&copy)?;
        if fingerprint(&copy)? != fingerprint(c)? {
            return Err(Error::DamagedBackup);
        }
        Ok(())
    })();
    if let Err(e) = checked {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    std::fs::OpenOptions::new().write(true).open(&part)?.sync_all()?;
    std::fs::rename(&part, to)?;
    Ok(())
}

fn sound(c: &Connection) -> Result<()> {
    let ok: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0)).map_err(|_| Error::DamagedBackup)?;
    let broken_link = c.prepare("PRAGMA foreign_key_check")?.exists([])?;
    if ok != "ok" || broken_link {
        return Err(Error::DamagedBackup);
    }
    Ok(())
}

/// A number that changes if any stored record changes in any way.
pub(crate) fn fingerprint(c: &Connection) -> Result<u64> {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |bytes: &[u8]| {
        for b in bytes.iter().chain(&[0xff]) {
            hash = (hash ^ *b as u64).wrapping_mul(0x0100_0000_01b3);
        }
    };
    for table in db::TRACKED {
        eat(table.as_bytes());
        let mut s = c.prepare(&format!("SELECT * FROM {table} ORDER BY id"))?;
        let width = s.column_count();
        let mut rows = s.query([])?;
        while let Some(r) = rows.next()? {
            for i in 0..width {
                match r.get_ref(i)? {
                    ValueRef::Null => eat(b"\0"),
                    ValueRef::Integer(n) => eat(&n.to_le_bytes()),
                    ValueRef::Text(t) => eat(t),
                    ValueRef::Real(f) => eat(&f.to_le_bytes()),
                    ValueRef::Blob(b) => eat(b),
                }
            }
        }
    }
    Ok(hash)
}

fn open_backup(file: &Path) -> Result<Connection> {
    if !file.is_file() {
        return Err(Error::NotFound);
    }
    let c = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db::identify(&c, db::STEPS.len())?;
    sound(&c)?;
    Ok(c)
}

impl Store {
    /// Saves everything to a file the person chose.
    pub fn back_up(&mut self, to: &Path, today: Date) -> Result<()> {
        write_copy(&self.conn, to)?;
        self.conn.execute(
            "INSERT INTO meta VALUES ('last_backup', ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            [today],
        )?;
        Ok(())
    }

    pub fn last_backup(&self) -> Result<Option<Date>> {
        Ok(self.conn.query_row("SELECT value FROM meta WHERE key = 'last_backup'", [], |r| r.get(0)).optional()?)
    }

    /// Looks inside a backup without changing anything, for a preview.
    pub fn inspect_backup(file: &Path) -> Result<BackupInfo> {
        let c = open_backup(file)?;
        Ok(c.query_row("SELECT count(*), max(day) FROM entry", [], |r| {
            Ok(BackupInfo { entries: r.get(0)?, last_entry: r.get(1)? })
        })?)
    }

    /// Replaces everything with the backup. What was here before is saved first,
    /// and the path to that copy is returned.
    pub fn restore(&mut self, from: &Path) -> Result<PathBuf> {
        let source = open_backup(from)?;
        let safety = db::free_name(&self.path, "before-restore")?;
        write_copy(&self.conn, &safety)?;
        Backup::new(&source, &mut self.conn)?.run_to_completion(1000, std::time::Duration::ZERO, None)?;
        db::configure(&self.conn)?;
        db::migrate(&mut self.conn, &self.path, db::STEPS)?;
        Ok(safety)
    }

    #[doc(hidden)]
    pub fn fingerprint(&self) -> Result<u64> {
        fingerprint(&self.conn)
    }
}
