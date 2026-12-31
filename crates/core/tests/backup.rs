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
