use crate::{db, Centavos, Date, Error, Result, Store};
use rusqlite::{backup::Backup, types::ValueRef, Connection, OpenFlags, OptionalExtension};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupInfo {
    pub entries: i64,
    pub last_entry: Option<Date>,
    /// All spendable money in it, to recognise it by.
    pub total: Centavos,
}

/// A copy the app keeps beside the records.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptCopy {
    pub file: PathBuf,
    /// Set for the automatic daily copies.
    pub day: Option<Date>,
    pub info: BackupInfo,
}

/// How many daily copies to keep.
const DAILY: usize = 7;

fn describe(c: &Connection) -> Result<BackupInfo> {
    let (entries, last_entry) =
        c.query_row("SELECT count(*), max(day) FROM entry", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let total = c.query_row(
        "SELECT coalesce(sum(l.centavos), 0) FROM line l JOIN account a ON a.id = l.account_id
         WHERE a.spendable AND a.archived = 0",
        [],
        |r| r.get(0),
    )?;
    Ok(BackupInfo { entries, last_entry, total })
}

fn day_of(file: &Path) -> Option<Date> {
    Date::parse(file.file_stem()?.to_str()?.strip_prefix("daily-")?).ok()
}

/// Writes a complete copy, checks it, and only then gives it its final name, so
/// a failed backup never replaces a good one.
pub(crate) fn write_copy(c: &Connection, to: &Path) -> Result<()> {
    write_stamped(c, to, None)
}

fn stamp(c: &Connection, day: Date) -> Result<()> {
    c.execute(
        "INSERT INTO meta VALUES ('last_backup', ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        [day],
    )?;
    Ok(())
}

fn last_backup(c: &Connection) -> Result<Option<Date>> {
    Ok(c.query_row("SELECT value FROM meta WHERE key = 'last_backup'", [], |r| r.get(0)).optional()?)
}

/// `saved` is noted inside the copy too, so a new computer knows this copy exists.
fn write_stamped(c: &Connection, to: &Path, saved: Option<Date>) -> Result<()> {
    let mut part = to.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    if part.exists() {
        std::fs::remove_file(&part)?;
    }
    c.execute("VACUUM INTO ?", [part.to_str().ok_or(Error::NotABackup)?])?;
    let checked = (|| {
        if let Some(day) = saved {
            stamp(&Connection::open(&part)?, day)?;
        }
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
        write_stamped(&self.conn, to, Some(today))?;
        stamp(&self.conn, today)
    }

    pub fn last_backup(&self) -> Result<Option<Date>> {
        last_backup(&self.conn)
    }

    /// Looks inside a backup without changing anything, for a preview.
    pub fn inspect_backup(file: &Path) -> Result<BackupInfo> {
        describe(&open_backup(file)?)
    }

    /// Replaces everything with the backup. What was here before is saved first,
    /// and the path to that copy is returned.
    pub fn restore(&mut self, from: &Path) -> Result<PathBuf> {
        // Copying the records onto themselves would only look like a restore.
        if from.canonicalize().ok() == self.path.canonicalize().ok() {
            return Err(Error::NotABackup);
        }
        let source = open_backup(from)?;
        let safety = db::free_name(&self.path, "before-restore")?;
        write_copy(&self.conn, &safety)?;
        let known = last_backup(&self.conn)?;
        Backup::new(&source, &mut self.conn)?.run_to_completion(1000, std::time::Duration::ZERO, None)?;
        db::configure(&self.conn)?;
        db::migrate(&mut self.conn, &self.path, db::STEPS)?;
        // An older copy does not know about copies saved since.
        if let Some(day) = known.max(last_backup(&self.conn)?) {
            stamp(&self.conn, day)?;
        }
        Ok(safety)
    }

    /// Brings a backup back when the records file is too damaged to open. The
    /// damaged file is moved aside, never deleted.
    pub fn replace_damaged(path: &Path, from: &Path) -> Result<Store> {
        let source = open_backup(from)?;
        // The new file is complete and checked before the old one is touched.
        let ready = path.with_extension("restored");
        write_copy(&source, &ready)?;
        drop(source);
        if path.exists() {
            let aside = db::free_name(path, "damaged")?;
            std::fs::rename(path, &aside)?;
            // Leftover changes belong to the damaged file and must not reach the new one.
            for end in ["-wal", "-shm"] {
                let beside = |p: &Path| PathBuf::from(format!("{}{end}", p.display()));
                if beside(path).exists() {
                    std::fs::rename(beside(path), beside(&aside))?;
                }
            }
        }
        std::fs::rename(&ready, path)?;
        Store::open(path)
    }

    /// Keeps a copy for each day the app is used, and drops the oldest. Older copies
    /// go only after the new one is written and checked.
    pub fn keep_daily_copy(&self, today: Date) -> Result<()> {
        let folder = self.path.with_file_name("backups");
        let file = folder.join(format!("daily-{today}.db"));
        let used = self.conn.prepare("SELECT 1 FROM entry")?.exists([])?;
        if file.exists() || !used {
            return Ok(());
        }
        std::fs::create_dir_all(&folder)?;
        write_copy(&self.conn, &file)?;
        let mut days: Vec<(Date, PathBuf)> = std::fs::read_dir(&folder)?
            .filter_map(|f| f.ok().map(|f| f.path()))
            .filter(|f| *f != file)
            .filter_map(|f| day_of(&f).map(|d| (d, f)))
            .collect();
        days.sort();
        let extra = (days.len() + 1).saturating_sub(DAILY);
        for (_, old) in &days[..extra] {
            std::fs::remove_file(old)?;
        }
        Ok(())
    }

    /// The copies kept beside the records, newest first. Files that cannot be read
    /// are left out. Works even when the records themselves will not open.
    pub fn kept_copies(path: &Path) -> Vec<KeptCopy> {
        let Ok(folder) = std::fs::read_dir(path.with_file_name("backups")) else { return Vec::new() };
        let mut found: Vec<(std::time::SystemTime, KeptCopy)> = folder
            .filter_map(|f| {
                let f = f.ok()?;
                let file = f.path();
                // Damaged files moved aside are kept for a specialist, not offered here.
                let name = file.file_name()?.to_str()?;
                if !name.ends_with(".db") || name.starts_with("damaged") {
                    return None;
                }
                let c = Connection::open_with_flags(&file, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
                db::identify(&c, db::STEPS.len()).ok()?;
                let info = describe(&c).ok().filter(|i| i.entries > 0)?;
                Some((f.metadata().ok()?.modified().ok()?, KeptCopy { day: day_of(&file), file, info }))
            })
            .collect();
        found.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.file.cmp(&a.1.file)));
        found.into_iter().map(|(_, c)| c).collect()
    }

    #[doc(hidden)]
    pub fn fingerprint(&self) -> Result<u64> {
        fingerprint(&self.conn)
    }
}
