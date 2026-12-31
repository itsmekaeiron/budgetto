mod common;
use budgetto_core::*;
use common::*;

#[test]
fn restore_on_another_computer_matches_exactly() {
    let (a, b) = (Temp::new("pc-a"), Temp::new("pc-b"));
    let mut x = setup(&a);
    x.s.add(&spend(x.gcash, "123.45", "2026-12-31")).unwrap();
    x.s.add_bill("Piñata ₱", p("99.99"), d("2027-01-02"), None).unwrap();
    x.s.check_balance(x.cash, p("950.05"), d("2027-01-01")).unwrap();
    let file = a.file("my backup ñ.db");
    assert_eq!(x.s.last_backup().unwrap(), None);
    x.s.back_up(&file, d("2027-01-01")).unwrap();
    assert_eq!(x.s.last_backup().unwrap(), Some(d("2027-01-01")));
    let (print, left) = (x.s.fingerprint().unwrap(), x.s.left(d("2027-01-01")).unwrap());

    let mut other = b.store();
    other.add_account("Old", AccountKind::Cash, true, p("5"), d("2026-01-01")).unwrap();
    let was = other.fingerprint().unwrap();
    assert_eq!(Store::inspect_backup(&file).unwrap().last_entry, Some(d("2027-01-01")));
    let safety = other.restore(&file).unwrap();
    assert_eq!(other.last_backup().unwrap(), Some(d("2027-01-01")), "the copy knows it was saved");
    assert_eq!(other.fingerprint().unwrap(), print);
    assert_eq!(other.left(d("2027-01-01")).unwrap(), left);

    // Still right after closing, still usable, undo history came along...
    drop(other);
    let mut other = b.store();
    assert_eq!(other.fingerprint().unwrap(), print);
    assert_eq!(other.undo().unwrap(), "check_balance");
    // ...and the data that was replaced can be brought back.
    other.restore(&safety).unwrap();
    assert_eq!(other.fingerprint().unwrap(), was);
    assert_eq!(other.last_backup().unwrap(), Some(d("2027-01-01")), "older data does not forget it");
}

#[test]
fn bad_backup_files_change_nothing() {
    let t = Temp::new("badfile");
    let mut x = setup(&t);
    for i in 0..400 {
        x.s.add(&spend(x.cash, "1", "2026-12-31")).unwrap_or_else(|e| panic!("{i} {e}"));
    }
    let good = t.file("good.db");
    x.s.back_up(&good, d("2027-01-01")).unwrap();
    let print = x.s.fingerprint().unwrap();
    let bytes = std::fs::read(&good).unwrap();

    let try_file = |s: &mut Store, name: &str, content: &[u8]| {
        std::fs::write(t.file(name), content).unwrap();
        s.restore(&t.file(name)).unwrap_err()
    };
    assert!(matches!(
        try_file(&mut x.s, "text.db", b"not a database at all, only words. ".repeat(40).as_slice()),
        Error::NotABackup
    ));
    assert!(matches!(try_file(&mut x.s, "empty.db", b""), Error::NotABackup));
    try_file(&mut x.s, "cut.db", &bytes[..bytes.len() / 2]);
    let mut scrambled = bytes.clone();
    for page in scrambled.chunks_mut(4096).skip(4) {
        page[..200].fill(0x5a);
    }
    try_file(&mut x.s, "scrambled.db", &scrambled);
    assert!(matches!(x.s.restore(&t.file("missing.db")), Err(Error::NotFound)));
    assert_eq!(x.s.fingerprint().unwrap(), print);

    // A failed backup leaves the last good one alone.
    assert!(x.s.back_up(&t.file("no/such/folder/b.db"), d("2027-01-01")).is_err());
    x.s.back_up(&good, d("2027-01-02")).unwrap();
    assert!(Store::inspect_backup(&good).is_ok());
}

#[test]
fn a_damaged_file_can_be_replaced_and_is_kept_aside() {
    let t = Temp::new("replace");
    let mut x = setup(&t);
    x.s.keep_daily_copy(d("2027-01-01")).unwrap();
    let print = x.s.fingerprint().unwrap();
    x.s.add(&spend(x.cash, "5", "2027-01-01")).unwrap();
    drop(x);
    let live = t.file("data.db");
    std::fs::write(&live, b"scrambled ".repeat(900)).unwrap();
    // A leftover log from the damaged file must not leak into the restored one.
    std::fs::write(t.file("data.db-wal"), b"junk".repeat(2000)).unwrap();
    assert!(Store::open(&live).err().unwrap().is_damage());

    let copies = Store::kept_copies(&live);
    assert_eq!((copies.len(), copies[0].day, copies[0].info.total), (1, Some(d("2027-01-01")), p("10000")));
    // A bad copy leaves even the damaged file where it was.
    std::fs::write(t.file("bad.db"), b"no").unwrap();
    assert!(Store::replace_damaged(&live, &t.file("bad.db")).is_err());
    assert!(std::fs::read(&live).unwrap().starts_with(b"scrambled"));

    let mut s = Store::replace_damaged(&live, &copies[0].file).unwrap();
    assert_eq!(s.fingerprint().unwrap(), print);
    let cash = s.accounts().unwrap()[0].id;
    s.add(&spend(cash, "7", "2027-01-02")).unwrap();
    drop(s);
    assert_eq!(balance(&t.store(), cash), p("993"));
    let aside = std::fs::read_dir(t.file("backups"))
        .unwrap()
        .map(|f| f.unwrap().path())
        .find(|f| f.file_name().unwrap().to_str().unwrap().starts_with("damaged") && f.extension().unwrap() == "db")
        .unwrap();
    assert!(std::fs::read(aside).unwrap().starts_with(b"scrambled"));
    assert_eq!(Store::kept_copies(&live).len(), 1, "damaged files are not offered");
}

#[test]
fn seven_daily_copies_are_kept_and_nothing_else_is_removed() {
    let t = Temp::new("daily");
    let empty = t.store();
    empty.keep_daily_copy(d("2026-12-31")).unwrap();
    assert!(Store::kept_copies(&t.file("data.db")).is_empty(), "nothing to keep yet");
    drop(empty);
    let mut x = setup(&t);
    let own = t.file("own.db");
    x.s.back_up(&own, d("2027-01-01")).unwrap();
    x.s.restore(&own).unwrap(); // leaves a before-restore copy
    std::fs::write(t.file("backups").join("daily-notes.txt"), "mine").unwrap();
    for i in 0..10 {
        x.s.keep_daily_copy(d("2027-01-01").plus_days(i)).unwrap();
    }
    let days = |t: &Temp| -> Vec<Date> {
        let mut v: Vec<Date> = Store::kept_copies(&t.file("data.db")).iter().filter_map(|c| c.day).collect();
        v.sort();
        v
    };
    assert_eq!((days(&t).len(), days(&t)[0]), (7, d("2027-01-04")));
    assert_eq!(Store::kept_copies(&t.file("data.db")).len(), 8);
    assert!(t.file("backups").join("daily-notes.txt").exists());
    // A clock set back must not throw away the copy just made.
    x.s.keep_daily_copy(d("2026-06-01")).unwrap();
    assert!(days(&t).contains(&d("2026-06-01")));
    // The first copy of a day stands; a second look changes nothing.
    x.s.add(&spend(x.cash, "5", "2027-01-10")).unwrap();
    x.s.keep_daily_copy(d("2027-01-10")).unwrap();
    let kept = Store::kept_copies(&t.file("data.db")).into_iter().find(|c| c.day == Some(d("2027-01-10"))).unwrap();
    assert_eq!(kept.info.total, p("10000"));
    // Restoring the live file onto itself is refused.
    assert!(x.s.restore(&t.file("data.db")).is_err());
}
