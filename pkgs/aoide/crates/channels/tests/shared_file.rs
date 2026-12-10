//! Two `Store` handles on one file, as two processes hold it: a post made on
//! one handle must reach a `wait` on the other, and concurrent posts must
//! number without a gap or a duplicate.

use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use aoide_channels::{Kind, Store, Who};

fn who(id: &str) -> Who {
    Who { id: id.into(), person: id.into(), kind: Kind::Person }
}

fn temp_db(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("aoide-channels-shared-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("channels.db")
}

#[test]
fn a_wait_on_one_handle_sees_a_post_made_on_another_within_a_second() {
    let path = temp_db("wait");
    let a = Store::open(&path).unwrap();
    let b = Store::open(&path).unwrap();
    let c = a.create_channel(&who("ana"), "general", "").unwrap();
    a.add_member(c, "ana", &who("bo"), true, true).unwrap();

    let poster = thread::spawn(move || {
        thread::sleep(Duration::from_millis(100));
        b.post(c, "ana", "@bo ping", None, None).unwrap();
    });
    let start = Instant::now();
    let got = a.wait("bo", Duration::from_secs(5)).unwrap();
    let took = start.elapsed();
    poster.join().unwrap();

    assert_eq!(got.len(), 1, "the other handle's post is addressed to bo");
    assert!(took < Duration::from_secs(1), "woken within a second, took {took:?}");
}

#[test]
fn concurrent_posts_from_two_handles_number_without_a_gap_or_a_duplicate() {
    let path = temp_db("numbers");
    let first = Store::open(&path).unwrap();
    let c = first.create_channel(&who("ana"), "general", "").unwrap();
    let second = Store::open(&path).unwrap();

    let a = thread::spawn(move || {
        for i in 0..50 {
            first.post(c, "ana", &format!("a{i}"), None, None).unwrap();
        }
        first
    });
    let b = thread::spawn(move || {
        for i in 0..50 {
            second.post(c, "ana", &format!("b{i}"), None, None).unwrap();
        }
    });
    let first = a.join().unwrap();
    b.join().unwrap();

    let numbers: Vec<i64> = first.read(c, "ana", 0, 200).unwrap().iter().map(|m| m.number).collect();
    assert_eq!(numbers, (1..=100).collect::<Vec<i64>>());
}
