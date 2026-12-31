//! Kills a separate process while it is saving. Whatever it had confirmed must
//! still be there, and nothing may be half saved.
mod common;
use budgetto_core::*;
use common::*;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

/// Not a test by itself: it is the process that gets killed.
#[test]
fn writer_process() {
    let Ok(path) = std::env::var("BUDGETTO_WRITER") else { return };
    let mut s = Store::open(path.as_ref()).unwrap();
    let ids: Vec<Id> = s.accounts().unwrap().iter().map(|a| a.id).collect();
    let mut out = std::io::stderr();
    loop {
        s.add(&moved(ids[0], ids[1], "10", "1", "2027-01-01")).unwrap();
        writeln!(out, "saved").unwrap();
    }
}

#[test]
fn force_closing_while_saving_loses_nothing_confirmed() {
    let t = Temp::new("force");
    let x = setup(&t);
    let (cash, gcash) = (x.cash, x.gcash);
    drop(x);
    let mut confirmed = 0;
    for round in 0..15u64 {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["writer_process", "--exact", "--nocapture"])
            .env("BUDGETTO_WRITER", t.file("data.db"))
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = BufReader::new(child.stderr.take().unwrap()).lines();
        let reader = std::thread::spawn(move || lines.map_while(|l| l.ok()).filter(|l| l == "saved").count() as i64);
        std::thread::sleep(std::time::Duration::from_millis(120 + round * 23));
        child.kill().unwrap();
        child.wait().unwrap();
        confirmed += reader.join().unwrap();

        let s = t.store();
        let sent = 100_000 - balance(&s, cash).0;
        let received = balance(&s, gcash).0 - 400_000;
        assert_eq!((sent % 1100, received % 1000), (0, 0));
        assert_eq!(sent / 1100, received / 1000, "a transfer and its fee are saved together");
        let saved = received / 1000;
        assert!(saved >= confirmed, "{saved} saved, {confirmed} confirmed");
        confirmed = saved;
    }
    assert!(confirmed > 50, "the writer really was writing: {confirmed}");
}
