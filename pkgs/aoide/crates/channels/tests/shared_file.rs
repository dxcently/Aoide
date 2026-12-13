//! Two `Store` handles on one file, as two processes hold it: a post made on
//! one handle must reach a `wait` on the other, and concurrent posts must
//! number without a gap or a duplicate.

use std::path::PathBuf;
use std::sync::Arc;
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
fn eight_concurrent_dm_calls_on_two_handles_all_return_the_one_channel() {
    let path = temp_db("dm");
    let first = Store::open(&path).unwrap();
    let second = Store::open(&path).unwrap();
    let c = first.create_channel(&who("ana"), "general", "").unwrap();
    first.add_member(c, "ana", &who("bo"), true, true).unwrap();

    let handles = [Arc::new(first), Arc::new(second)];
    let workers: Vec<_> = (0..8)
        .map(|i| {
            let h = Arc::clone(&handles[i % 2]);
            thread::spawn(move || {
                let (a, b) = if (i / 2) % 2 == 0 { (who("ana"), who("bo")) } else { (who("bo"), who("ana")) };
                h.dm(&a, &b)
            })
        })
        .collect();
    let ids: Vec<i64> = workers
        .into_iter()
        .map(|w| *w.join().unwrap().as_ref().expect("every dm call returns Ok"))
        .collect();

    assert!(ids.iter().all(|&id| id == ids[0]), "{ids:?}");
    let dms = handles[0].channels("ana").unwrap().into_iter().filter(|c| c.dm).count();
    assert_eq!(dms, 1);
}

#[test]
fn posts_and_pins_on_two_handles_never_return_a_lock_error() {
    let path = temp_db("pin");
    let first = Store::open(&path).unwrap();
    let c = first.create_channel(&who("ana"), "general", "").unwrap();
    let second = Store::open(&path).unwrap();

    let poster = thread::spawn(move || {
        for i in 0..50 {
            first.post(c, "ana", &format!("p{i}"), None, None).expect("every post returns Ok");
        }
    });
    let pinner = thread::spawn(move || {
        for i in 0..50 {
            let reference = format!("ref{i}");
            second.pin(c, "ana", &reference).expect("every pin returns Ok");
            second.unpin(c, "ana", &reference).expect("every unpin returns Ok");
        }
    });
    poster.join().unwrap();
    pinner.join().unwrap();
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

#[test]
fn a_follow_on_one_handle_sees_a_post_made_on_another_within_a_second() {
    let path = temp_db("follow");
    let a = Store::open(&path).unwrap();
    let b = Store::open(&path).unwrap();
    let c = a.create_channel(&who("ana"), "general", "").unwrap();
    a.add_member(c, "ana", &who("bo"), true, true).unwrap();
    let before = a.top().unwrap();

    let poster = thread::spawn(move || {
        thread::sleep(Duration::from_millis(100));
        b.post(c, "ana", "hello from the other handle", None, None).unwrap();
    });
    let start = Instant::now();
    let (got, next) = a.follow("bo", before, Duration::from_secs(5)).unwrap();
    let took = start.elapsed();
    poster.join().unwrap();

    assert_eq!(got.len(), 1, "the other handle's post is readable by bo");
    assert_eq!(next, 1);
    assert!(took < Duration::from_secs(1), "seen within a second, took {took:?}");
}

#[test]
fn eight_opens_of_one_fresh_file_at_once_all_return_ok() {
    let path = temp_db("open");
    let workers: Vec<_> = (0..8)
        .map(|_| {
            let path = path.clone();
            thread::spawn(move || Store::open(&path).map(|_| ()).map_err(|e| e.to_string()))
        })
        .collect();
    for w in workers {
        w.join().unwrap().expect("every open returns Ok");
    }
}
