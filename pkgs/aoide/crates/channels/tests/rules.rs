use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use aoide_channels::{ChannelInfo, Error, Kind, Message, Store, Who};

fn store() -> Store {
    Store::open_in_memory().unwrap()
}

fn who(id: &str) -> Who {
    Who { id: id.into(), person: id.into(), kind: Kind::Person }
}

fn agent(id: &str, person: &str) -> Who {
    Who { id: id.into(), person: person.into(), kind: Kind::Agent }
}

fn info(s: &Store, member: &str, channel: i64) -> ChannelInfo {
    s.channels(member)
        .unwrap()
        .into_iter()
        .find(|c| c.id == channel)
        .expect("the channel is listed for this member")
}

/// Ana creates `general`; Bo joins with read and post.
fn with_bo(s: &Store) -> i64 {
    let c = s.create_channel(&who("ana"), "general", "").unwrap();
    s.add_member(c, "ana", &who("bo"), true, true).unwrap();
    c
}

fn numbers(msgs: &[Message]) -> Vec<i64> {
    msgs.iter().map(|m| m.number).collect()
}

// Rule 1: message numbers start at 1 per channel and rise by one; they never shift.

#[test]
fn r1_numbers_start_at_one_per_channel_and_rise_by_one() {
    let s = store();
    let c1 = s.create_channel(&who("ana"), "one", "").unwrap();
    let c2 = s.create_channel(&who("ana"), "two", "").unwrap();
    let got: Vec<i64> = (0..3)
        .map(|_| s.post(c1, "ana", "hi", None, None).unwrap().number)
        .collect();
    assert_eq!(got, vec![1, 2, 3]);
    assert_eq!(s.post(c2, "ana", "hi", None, None).unwrap().number, 1);
}

#[test]
fn r1_numbers_do_not_shift_after_a_removal() {
    let s = store();
    let c = s.create_channel(&who("ana"), "general", "").unwrap();
    for text in ["one", "two", "three"] {
        s.post(c, "ana", text, None, None).unwrap();
    }
    s.remove_message(c, "ana", 2).unwrap();
    assert_eq!(s.post(c, "ana", "four", None, None).unwrap().number, 4);
    let all = s.read(c, "ana", 0, 10).unwrap();
    assert_eq!(numbers(&all), vec![1, 2, 3, 4]);
    assert!(all[1].removed);
}

// Rule 2: post refusals, and the stored person comes from the members row.

#[test]
fn r2_post_refuses_empty_after_trim() {
    let s = store();
    let c = with_bo(&s);
    assert_eq!(s.post(c, "bo", " \n\t ", None, None), Err(Error::Empty));
}

#[test]
fn r2_post_refuses_over_16384_bytes() {
    let s = store();
    let c = with_bo(&s);
    assert!(s.post(c, "bo", &"x".repeat(16384), None, None).is_ok());
    assert_eq!(s.post(c, "bo", &"x".repeat(16385), None, None), Err(Error::TooLong { what: "message", max: 16384 }));
}

#[test]
fn r2_post_refuses_a_non_member() {
    let s = store();
    let c = with_bo(&s);
    assert_eq!(s.post(c, "cy", "hi", None, None), Err(Error::NotMember));
}

#[test]
fn r2_post_refuses_a_member_without_post() {
    let s = store();
    let c = s.create_channel(&who("ana"), "general", "").unwrap();
    s.add_member(c, "ana", &who("bo"), true, false).unwrap();
    assert_eq!(s.post(c, "bo", "hi", None, None), Err(Error::CannotPost));
}

#[test]
fn r2_stored_person_comes_from_the_members_row() {
    let s = store();
    let c = s.create_channel(&who("ana"), "general", "").unwrap();
    s.add_member(c, "ana", &agent("bo-agent", "bo"), true, true).unwrap();
    let m = s.post(c, "bo-agent", "hi", None, None).unwrap();
    assert_eq!(m.author, "bo-agent");
    assert_eq!(m.person, "bo");
}

// Rule 3: mentions are the member ids named by @<id>, each once, first-appearance order.

#[test]
fn r3_mentions_are_members_once_in_first_appearance_order() {
    let s = store();
    let c = with_bo(&s);
    let m = s
        .post(c, "ana", "@bo look, @ana see @ghost and @bo and @ana", None, None)
        .unwrap();
    assert_eq!(m.mentions, vec!["bo".to_string(), "ana".to_string()]);
}

// Rule 4: reply_to names a message in the same channel; a reply to a reply stores the root.

#[test]
fn r4_reply_to_must_name_a_message_in_the_same_channel() {
    let s = store();
    let c1 = with_bo(&s);
    let c2 = s.create_channel(&who("ana"), "other", "").unwrap();
    s.post(c1, "ana", "first", None, None).unwrap();
    assert_eq!(s.post(c2, "ana", "reply", Some(1), None), Err(Error::NoMessage));
    assert_eq!(s.post(c1, "ana", "reply", Some(9), None), Err(Error::NoMessage));
}

#[test]
fn r4_reply_to_a_reply_stores_the_root() {
    let s = store();
    let c = with_bo(&s);
    let m1 = s.post(c, "ana", "root", None, None).unwrap();
    let m2 = s.post(c, "bo", "reply", Some(m1.number), None).unwrap();
    let m3 = s.post(c, "ana", "reply to reply", Some(m2.number), None).unwrap();
    assert_eq!(m2.reply_to, Some(1));
    assert_eq!(m3.reply_to, Some(1));
}

// Rule 5: read and pins need read; `after` is exclusive; `limit` caps at 200.

#[test]
fn r5_read_and_pins_refuse_a_non_member_and_a_member_without_read() {
    let s = store();
    let c = s.create_channel(&who("ana"), "general", "").unwrap();
    s.add_member(c, "ana", &who("bo"), false, true).unwrap();
    assert_eq!(s.read(c, "cy", 0, 10), Err(Error::NotMember));
    assert_eq!(s.pins(c, "cy"), Err(Error::NotMember));
    assert_eq!(s.read(c, "bo", 0, 10), Err(Error::CannotRead));
    assert_eq!(s.pins(c, "bo"), Err(Error::CannotRead));
}

#[test]
fn r5_after_is_exclusive_and_limit_caps_at_200() {
    let s = store();
    let c = with_bo(&s);
    for i in 0..250 {
        s.post(c, "ana", &format!("m{i}"), None, None).unwrap();
    }
    assert_eq!(s.read(c, "bo", 0, 500).unwrap().len(), 200);
    assert_eq!(numbers(&s.read(c, "bo", 5, 2).unwrap()), vec![6, 7]);
}

// Rule 6: a cursor starts at 0 on join; seen moves it forward only, never past the last message.

#[test]
fn r6_cursor_starts_at_zero_and_seen_moves_forward_only() {
    let s = store();
    let c = s.create_channel(&who("ana"), "general", "").unwrap();
    for _ in 0..5 {
        s.post(c, "ana", "hi", None, None).unwrap();
    }
    s.add_member(c, "ana", &who("bo"), true, true).unwrap();
    assert_eq!(info(&s, "bo", c).unread, 5);
    s.seen(c, "bo", 3).unwrap();
    assert_eq!(info(&s, "bo", c).unread, 2);
    s.seen(c, "bo", 1).unwrap();
    assert_eq!(info(&s, "bo", c).unread, 2);
}

#[test]
fn r6_seen_never_passes_the_last_message() {
    let s = store();
    let c = with_bo(&s);
    for _ in 0..3 {
        s.post(c, "ana", "hi", None, None).unwrap();
    }
    s.seen(c, "bo", 99).unwrap();
    assert_eq!(info(&s, "bo", c).unread, 0);
    s.post(c, "ana", "one more", None, None).unwrap();
    assert_eq!(info(&s, "bo", c).unread, 1);
}

// Rule 7: ChannelInfo counts; in a DM every message from the other member is a mention.

#[test]
fn r7_channel_info_counts_unread_and_mentions() {
    let s = store();
    let c = with_bo(&s);
    s.post(c, "ana", "hi", None, None).unwrap();
    s.post(c, "ana", "@bo look", None, None).unwrap();
    s.post(c, "bo", "reply", None, None).unwrap();
    s.post(c, "ana", "@bo again", None, None).unwrap();
    let bo = info(&s, "bo", c);
    assert_eq!((bo.unread, bo.mentions), (3, 2));
    let ana = info(&s, "ana", c);
    assert_eq!((ana.unread, ana.mentions), (1, 0));
}

#[test]
fn r7_in_a_dm_every_message_from_the_other_member_is_a_mention() {
    let s = store();
    let d = s.dm(&who("ana"), &who("bo")).unwrap();
    s.post(d, "ana", "no at-sign", None, None).unwrap();
    s.post(d, "ana", "still none", None, None).unwrap();
    s.post(d, "bo", "mine", None, None).unwrap();
    let bo = info(&s, "bo", d);
    assert!(bo.dm);
    assert_eq!(bo.name, "ana", "a DM is named by the other member's id");
    assert_eq!((bo.unread, bo.mentions), (2, 2));
    let ana = info(&s, "ana", d);
    assert_eq!((ana.unread, ana.mentions), (1, 1));
}

// Rule 8: unread spans readable channels, oldest first, and moves no cursor.

#[test]
fn r8_unread_spans_readable_channels_oldest_first_and_moves_nothing() {
    let s = store();
    let c1 = with_bo(&s);
    let c2 = s.create_channel(&who("ana"), "two", "").unwrap();
    s.add_member(c2, "ana", &who("bo"), true, true).unwrap();
    let hidden = s.create_channel(&who("ana"), "hidden", "").unwrap();
    s.add_member(hidden, "ana", &who("bo"), false, true).unwrap();
    s.post(c1, "ana", "a1", None, None).unwrap();
    thread::sleep(Duration::from_millis(2));
    s.post(c2, "ana", "b1", None, None).unwrap();
    thread::sleep(Duration::from_millis(2));
    s.post(c1, "ana", "a2", None, None).unwrap();
    thread::sleep(Duration::from_millis(2));
    s.post(c1, "bo", "own", None, None).unwrap();
    s.post(hidden, "ana", "secret", None, None).unwrap();
    let texts: Vec<String> = s.unread("bo").unwrap().into_iter().map(|m| m.text).collect();
    assert_eq!(texts, vec!["a1", "b1", "a2"]);
    let again: Vec<String> = s.unread("bo").unwrap().into_iter().map(|m| m.text).collect();
    assert_eq!(again, texts);
    assert_eq!(info(&s, "bo", c1).unread, 2);
}

// Rule 9: wait returns addressed messages at once, wakes on a post, or times out empty.

#[test]
fn r9_wait_returns_at_once_with_addressed_messages() {
    let s = store();
    let c = with_bo(&s);
    s.post(c, "ana", "@bo ping", None, None).unwrap();
    let start = Instant::now();
    let got = s.wait("bo", Duration::from_millis(400)).unwrap();
    assert!(start.elapsed() < Duration::from_millis(200));
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].text, "@bo ping");
    assert_eq!(s.wait("bo", Duration::from_millis(400)).unwrap().len(), 1, "wait moves no cursor");
}

#[test]
fn r9_wait_is_woken_by_a_post_from_another_thread_within_2s() {
    let s = Arc::new(store());
    let c = with_bo(&s);
    let poster = Arc::clone(&s);
    let t = thread::spawn(move || {
        thread::sleep(Duration::from_millis(100));
        poster.post(c, "ana", "@bo wake", None, None).unwrap();
    });
    let start = Instant::now();
    let got = s.wait("bo", Duration::from_millis(400)).unwrap();
    t.join().unwrap();
    assert!(start.elapsed() < Duration::from_secs(2));
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].text, "@bo wake");
}

#[test]
fn r9_wait_times_out_empty() {
    let s = store();
    with_bo(&s);
    let start = Instant::now();
    let got = s.wait("bo", Duration::from_millis(300)).unwrap();
    let took = start.elapsed();
    assert!(got.is_empty());
    assert!(took >= Duration::from_millis(250) && took < Duration::from_secs(1));
}

#[test]
fn r9_a_post_addressed_to_someone_else_does_not_end_the_wait() {
    let s = Arc::new(store());
    let c = with_bo(&s);
    let poster = Arc::clone(&s);
    let t = thread::spawn(move || {
        thread::sleep(Duration::from_millis(100));
        poster.post(c, "ana", "@ana not for bo", None, None).unwrap();
    });
    let start = Instant::now();
    let got = s.wait("bo", Duration::from_millis(400)).unwrap();
    t.join().unwrap();
    assert!(got.is_empty());
    assert!(start.elapsed() >= Duration::from_millis(350));
}

// Rule 10: removal by the author or the creator; the row stays.

#[test]
fn r10_remove_message_only_by_author_or_creator() {
    let s = store();
    let c = with_bo(&s);
    s.post(c, "bo", "mine", None, None).unwrap();
    assert_eq!(s.remove_message(c, "cy", 1), Err(Error::NotAllowed));
    s.remove_message(c, "bo", 1).unwrap();
    s.post(c, "bo", "again", None, None).unwrap();
    s.remove_message(c, "ana", 2).unwrap();
}

#[test]
fn r10_a_removed_row_keeps_its_number_and_loses_its_text_and_mentions() {
    let s = store();
    let c = with_bo(&s);
    s.post(c, "ana", "secret @bo", None, None).unwrap();
    s.post(c, "ana", "two", None, None).unwrap();
    assert_eq!(info(&s, "bo", c).mentions, 1);
    s.remove_message(c, "ana", 1).unwrap();
    let all = s.read(c, "bo", 0, 10).unwrap();
    assert_eq!(numbers(&all), vec![1, 2]);
    assert!(all[0].removed);
    assert_eq!(all[0].text, "");
    assert!(all[0].mentions.is_empty());
    assert!(!all[1].removed);
    assert_eq!(all[1].text, "two");
    assert_eq!(info(&s, "bo", c).mentions, 0);
    assert_eq!(s.remove_message(c, "ana", 9), Err(Error::NoMessage));
}

// Rule 11: membership, pins, DMs and names.

#[test]
fn r11_only_the_creator_adds_or_removes_members() {
    let s = store();
    let c = with_bo(&s);
    assert_eq!(s.add_member(c, "bo", &who("cy"), true, false), Err(Error::NotAllowed));
    s.add_member(c, "ana", &who("cy"), true, false).unwrap();
    assert_eq!(s.remove_member(c, "bo", "cy"), Err(Error::NotAllowed));
    s.remove_member(c, "ana", "cy").unwrap();
}

#[test]
fn r11_pin_and_unpin_need_post_or_the_creator() {
    let s = store();
    let c = s.create_channel(&who("ana"), "general", "").unwrap();
    s.add_member(c, "ana", &who("bo"), true, false).unwrap();
    assert_eq!(s.pin(c, "bo", "doc-1"), Err(Error::NotAllowed));
    s.pin(c, "ana", "doc-1").unwrap();
    assert_eq!(s.unpin(c, "bo", "doc-1"), Err(Error::NotAllowed));
    assert_eq!(s.pins(c, "bo").unwrap(), vec!["doc-1".to_string()]);
    s.unpin(c, "ana", "doc-1").unwrap();
    assert!(s.pins(c, "bo").unwrap().is_empty());
}

#[test]
fn r11_a_dm_takes_no_added_members() {
    let s = store();
    let d = s.dm(&who("ana"), &who("bo")).unwrap();
    assert_eq!(s.add_member(d, "ana", &who("cy"), true, true), Err(Error::NotAllowed));
}

#[test]
fn r11_dm_returns_the_existing_dm() {
    let s = store();
    let first = s.dm(&who("ana"), &who("bo")).unwrap();
    let again = s.dm(&who("bo"), &who("ana")).unwrap();
    assert_eq!(first, again);
    let listed = s.channels("ana").unwrap().into_iter().filter(|c| c.dm).count();
    assert_eq!(listed, 1);
}

#[test]
fn r11_channel_names_are_unique() {
    let s = store();
    s.create_channel(&who("ana"), "general", "").unwrap();
    assert_eq!(s.create_channel(&who("bo"), "general", ""), Err(Error::NameTaken));
}

// Rule 12: time is unix milliseconds from std.

#[test]
fn r12_at_ms_is_unix_milliseconds_from_system_time() {
    let s = store();
    let c = with_bo(&s);
    let before = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64;
    let m = s.post(c, "ana", "hi", None, None).unwrap();
    let after = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64;
    assert!(m.at_ms >= before && m.at_ms <= after);
}

// Errors read as one plain sentence each.

#[test]
fn every_error_displays_as_one_plain_sentence() {
    let all = [
        Error::NoChannel,
        Error::NotMember,
        Error::CannotRead,
        Error::CannotPost,
        Error::NotAllowed,
        Error::NoMember,
        Error::NoMessage,
        Error::Empty,
        Error::TooLong { what: "message", max: 16384 },
        Error::NameTaken,
        Error::BadName,
        Error::Db("disk full".into()),
    ];
    for e in all {
        let text = e.to_string();
        assert!(text.ends_with('.'), "{text}");
        assert!(!text.contains('\n'), "{text}");
        assert_eq!(text.matches('.').count(), 1, "{text}");
    }
}

// Persistence: a file store reopens with its channels and messages.

#[test]
fn a_file_store_reopens_with_its_messages() {
    let dir = std::env::temp_dir().join(format!("aoide-channels-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("channels.db");
    {
        let s = Store::open(&path).unwrap();
        let c = s.create_channel(&who("ana"), "general", "talk").unwrap();
        s.add_member(c, "ana", &who("bo"), true, true).unwrap();
        s.post(c, "ana", "kept @bo", None, None).unwrap();
    }
    let s = Store::open(&path).unwrap();
    let listed = s.channels("bo").unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name, "general");
    let msgs = s.read(listed[0].id, "bo", 0, 10).unwrap();
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].text, "kept @bo");
    assert_eq!(msgs[0].mentions, vec!["bo".to_string()]);
}

#[test]
fn channel_id_finds_a_channel_by_name_and_refuses_an_absent_one() {
    let s = store();
    let c = s.create_channel(&who("ana"), "general", "").unwrap();
    assert_eq!(s.channel_id("general").unwrap(), c);
    assert_eq!(s.channel_id("nowhere"), Err(Error::NoChannel));
}

// Rule 13: `id:<n>` addresses a channel for a member; a new name holds no colon.

#[test]
fn r13_member_channel_resolves_a_dm_and_a_named_channel_for_a_member() {
    let s = store();
    let named = with_bo(&s);
    let dm = s.dm(&who("ana"), &who("bo")).unwrap();
    assert_eq!(s.member_channel(named, "bo").unwrap(), named);
    assert_eq!(s.member_channel(dm, "ana").unwrap(), dm);
    assert_eq!(s.member_channel(dm, "bo").unwrap(), dm);
}

#[test]
fn r13_member_channel_is_no_channel_for_a_non_member_and_for_an_absent_id() {
    let s = store();
    let c = with_bo(&s);
    assert_eq!(s.member_channel(c, "cy"), Err(Error::NoChannel));
    assert_eq!(s.member_channel(999, "ana"), Err(Error::NoChannel));
}

#[test]
fn r13_a_new_name_with_a_colon_is_a_bad_name() {
    let s = store();
    assert_eq!(s.create_channel(&who("ana"), "ops:team", ""), Err(Error::BadName));
    assert_eq!(s.channel_id("ops:team"), Err(Error::NoChannel), "nothing was created");
}

// Rule 14: members lists every member, by id, to a member who can read; a non-member or a
// member without read is refused.

#[test]
fn r14_members_lists_each_member_with_person_kind_and_read_only() {
    let s = store();
    let c = with_bo(&s);
    s.add_member(c, "ana", &agent("bo-agent", "bo"), true, true).unwrap();
    s.add_member(c, "ana", &who("cy"), true, false).unwrap();
    let rows: Vec<(String, String, String, bool)> = s
        .members(c, "bo")
        .unwrap()
        .into_iter()
        .map(|m| (m.id, m.person, m.kind, m.read_only))
        .collect();
    let row = |id: &str, person: &str, kind: &str, ro: bool| (id.to_string(), person.to_string(), kind.to_string(), ro);
    assert_eq!(
        rows,
        vec![
            row("ana", "ana", "person", false),
            row("bo", "bo", "person", false),
            row("bo-agent", "bo", "agent", false),
            row("cy", "cy", "person", true),
        ]
    );
}

#[test]
fn r14_members_refuses_a_non_member_and_a_member_without_read() {
    let s = store();
    let c = s.create_channel(&who("ana"), "general", "").unwrap();
    s.add_member(c, "ana", &who("bo"), false, true).unwrap();
    assert_eq!(s.members(c, "cy"), Err(Error::NotMember));
    assert_eq!(s.members(c, "bo"), Err(Error::CannotRead));
}

// Rule 15: dm takes its peer's person and kind from a channel both share, where the caller can
// read and post; an agent reaches only a person or an agent of its own person; no DM with self.

#[test]
fn r15_peer_copies_person_and_kind_from_a_shared_channel() {
    let s = store();
    let c = s.create_channel(&who("ana"), "general", "").unwrap();
    s.add_member(c, "ana", &agent("bo-agent", "bo"), true, true).unwrap();
    assert_eq!(s.peer(&who("ana"), "bo-agent").unwrap(), agent("bo-agent", "bo"));
}

#[test]
fn r15_peer_refuses_a_stranger() {
    let s = store();
    with_bo(&s);
    let other = s.create_channel(&who("ana"), "other", "").unwrap();
    s.add_member(other, "ana", &who("cy"), true, true).unwrap();
    assert_eq!(s.peer(&who("cy"), "bo"), Err(Error::NoMember));
}

#[test]
fn r15_peer_refuses_a_caller_who_is_read_only_everywhere() {
    let s = store();
    let c = s.create_channel(&who("ana"), "general", "").unwrap();
    s.add_member(c, "ana", &who("bo"), true, true).unwrap();
    s.add_member(c, "ana", &who("cy"), true, false).unwrap();
    assert_eq!(s.peer(&who("cy"), "bo"), Err(Error::NoMember));
}

#[test]
fn r15_an_agent_reaches_a_person_and_its_own_persons_agent_but_not_another_persons_agent() {
    let s = store();
    let c = s.create_channel(&who("ana"), "general", "").unwrap();
    s.add_member(c, "ana", &agent("ana-bot", "ana"), true, true).unwrap();
    s.add_member(c, "ana", &agent("ana-other", "ana"), true, true).unwrap();
    s.add_member(c, "ana", &agent("bo-bot", "bo"), true, true).unwrap();
    s.add_member(c, "ana", &who("bo"), true, true).unwrap();
    let mine = agent("ana-bot", "ana");
    assert_eq!(s.peer(&mine, "bo").unwrap().kind, Kind::Person);
    assert_eq!(s.peer(&mine, "ana-other").unwrap(), agent("ana-other", "ana"));
    assert_eq!(s.peer(&mine, "bo-bot"), Err(Error::NotAllowed));
}

#[test]
fn r15_peer_refuses_yourself() {
    let s = store();
    with_bo(&s);
    assert_eq!(s.peer(&who("bo"), "bo"), Err(Error::NotAllowed));
}

/// A store on a file, for the tests that write a member row by hand.
fn file_store(tag: &str) -> (Store, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("aoide-channels-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("channels.db");
    (Store::open(&path).unwrap(), path)
}

fn raw(path: &std::path::Path, sql: &str) {
    rusqlite::Connection::open(path).unwrap().execute(sql, []).unwrap();
}

#[test]
fn r15_peer_reads_every_row_of_the_other_member() {
    let (s, _) = file_store("r15-rows");
    let general = s.create_channel(&who("ana"), "general", "").unwrap();
    let other = s.create_channel(&who("ana"), "other", "").unwrap();
    let bot = agent("ana-bot", "ana");
    for c in [general, other] {
        s.add_member(c, "ana", &bot, true, true).unwrap();
    }
    s.add_member(general, "ana", &who("x"), true, true).unwrap();
    s.add_member(other, "ana", &agent("x", "bo"), true, true).unwrap();
    s.add_member(general, "ana", &who("y"), true, true).unwrap();
    s.add_member(other, "ana", &agent("y", "ana"), true, true).unwrap();

    assert_eq!(s.peer(&bot, "x"), Err(Error::NotAllowed), "x is another person's agent in another channel");
    assert_eq!(s.peer(&bot, "y").unwrap(), agent("y", "ana"), "the same person's agent is reached, and its row wins");
}

#[test]
fn r15_a_row_with_an_unknown_kind_counts_as_an_agent() {
    let (s, path) = file_store("r15-kind");
    let general = s.create_channel(&who("ana"), "general", "").unwrap();
    s.add_member(general, "ana", &agent("ana-bot", "ana"), true, true).unwrap();
    s.add_member(general, "ana", &who("z"), true, true).unwrap();
    raw(&path, "UPDATE members SET kind = 'robot', person = 'bo' WHERE id = 'z'");
    assert_eq!(s.peer(&agent("ana-bot", "ana"), "z"), Err(Error::NotAllowed));
    assert_eq!(s.peer(&who("ana"), "z").unwrap().kind, Kind::Agent, "a person reads the unknown kind as an agent");
}

#[test]
fn r13_a_stored_name_with_a_colon_still_resolves_by_name() {
    let dir = std::env::temp_dir().join(format!("aoide-channels-r13-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("channels.db");
    {
        let s = Store::open(&path).unwrap();
        s.create_channel(&who("ana"), "general", "").unwrap();
    }
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute("INSERT INTO channels (name, topic, dm, creator) VALUES ('ops:team', '', 0, 'ana')", [])
        .unwrap();
    let s = Store::open(&path).unwrap();
    assert!(s.channel_id("ops:team").is_ok());
}

// Rule 16: search finds messages holding a plain substring, in channels the caller may read, newest
// first, 50 a page. `next` is the position to pass back as `before`.

#[test]
fn r16_search_finds_across_readable_channels_newest_first() {
    let s = store();
    let general = with_bo(&s);
    let ops = s.create_channel(&who("ana"), "ops", "").unwrap();
    s.add_member(ops, "ana", &who("bo"), true, true).unwrap();
    s.post(general, "ana", "release notes draft", None, None).unwrap();
    s.post(ops, "ana", "no match here", None, None).unwrap();
    s.post(ops, "ana", "the release notes are out", None, None).unwrap();
    s.post(general, "ana", "later: release notes", None, None).unwrap();
    let (found, next) = s.search("bo", "release notes", None).unwrap();
    assert_eq!(next, None);
    let texts: Vec<&str> = found.iter().map(|m| m.text.as_str()).collect();
    assert_eq!(texts, vec!["later: release notes", "the release notes are out", "release notes draft"]);
}

#[test]
fn r16_search_never_returns_a_channel_the_caller_is_not_in_or_cannot_read() {
    let s = store();
    let general = with_bo(&s);
    let private = s.create_channel(&who("ana"), "private", "").unwrap();
    s.add_member(private, "ana", &who("cy"), false, true).unwrap();
    s.post(general, "ana", "secret plan", None, None).unwrap();
    s.post(private, "ana", "secret plan", None, None).unwrap();
    assert_eq!(s.search("bo", "secret", None).unwrap().0.len(), 1);
    assert!(s.search("cy", "secret", None).unwrap().0.is_empty(), "a member without read");
    assert!(s.search("dee", "secret", None).unwrap().0.is_empty(), "a stranger");
}

#[test]
fn r16_percent_underscore_and_backslash_match_themselves() {
    let s = store();
    let c = with_bo(&s);
    for text in ["100%", "1000", "a_b", "axb", r"a\b"] {
        s.post(c, "ana", text, None, None).unwrap();
    }
    let texts = |q: &str| -> Vec<String> {
        s.search("bo", q, None).unwrap().0.into_iter().map(|m| m.text).collect()
    };
    assert_eq!(texts("0%"), vec!["100%"]);
    assert_eq!(texts("%"), vec!["100%"]);
    assert!(texts("0%x").is_empty());
    assert_eq!(texts("a_b"), vec!["a_b"]);
    assert_eq!(texts(r"\"), vec![r"a\b"]);
}

#[test]
fn r16_a_removed_message_is_not_found() {
    let s = store();
    let c = with_bo(&s);
    s.post(c, "bo", "the gone line", None, None).unwrap();
    s.remove_message(c, "bo", 1).unwrap();
    assert!(s.search("bo", "gone", None).unwrap().0.is_empty());
}

#[test]
fn r16_search_ignores_ascii_case() {
    let s = store();
    let c = with_bo(&s);
    s.post(c, "ana", "Deploy Now", None, None).unwrap();
    assert_eq!(s.search("bo", "deploy NOW", None).unwrap().0.len(), 1);
}

#[test]
fn r16_paging_with_next_walks_every_hit_once() {
    let s = store();
    let c = with_bo(&s);
    for i in 0..120 {
        s.post(c, "ana", &format!("hit {i}"), None, None).unwrap();
    }
    let mut pages: Vec<(usize, Option<i64>)> = Vec::new();
    let mut seen: Vec<i64> = Vec::new();
    let mut before = None;
    for _ in 0..5 {
        let (page, next) = s.search("bo", "hit", before).unwrap();
        pages.push((page.len(), next));
        seen.extend(page.iter().map(|m| m.number));
        match next {
            Some(p) => before = Some(p),
            None => break,
        }
    }
    assert_eq!(pages.iter().map(|p| p.0).collect::<Vec<_>>(), vec![50, 50, 20]);
    assert_eq!(pages.last().map(|p| p.1), Some(None), "the last page has no next");
    assert_eq!(seen.first(), Some(&120), "newest first");
    let mut unique = seen.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), 120, "no number twice");
    assert_eq!(seen.len(), 120);
}

#[test]
fn r16_a_page_of_exactly_fifty_has_no_next() {
    let s = store();
    let c = with_bo(&s);
    for i in 0..50 {
        s.post(c, "ana", &format!("hit {i}"), None, None).unwrap();
    }
    let (page, next) = s.search("bo", "hit", None).unwrap();
    assert_eq!(page.len(), 50);
    assert_eq!(next, None);
}

// Rule 17: a position is a message's rowid. `follow` returns every readable message after a
// position, oldest first, at most 200, with the position to pass as the next `after`.

fn private(s: &Store) -> i64 {
    s.create_channel(&who("ana"), "private", "").unwrap()
}

fn texts(msgs: &[Message]) -> Vec<&str> {
    msgs.iter().map(|m| m.text.as_str()).collect()
}

#[test]
fn r17_follow_returns_at_once_what_is_after_the_position_oldest_first() {
    let s = store();
    let c = with_bo(&s);
    for text in ["one", "two", "three"] {
        s.post(c, "ana", text, None, None).unwrap();
    }
    let start = Instant::now();
    let (got, next) = s.follow("bo", 1, Duration::from_secs(1)).unwrap();
    assert!(start.elapsed() < Duration::from_millis(500), "{:?}", start.elapsed());
    assert_eq!(texts(&got), vec!["two", "three"]);
    assert_eq!(next, 3);
}

#[test]
fn r17_follow_includes_the_callers_own_post() {
    let s = store();
    let c = with_bo(&s);
    s.post(c, "bo", "mine", None, None).unwrap();
    let (got, next) = s.follow("bo", 0, Duration::ZERO).unwrap();
    assert_eq!(texts(&got), vec!["mine"]);
    assert_eq!(got[0].author, "bo");
    assert_eq!(next, 1);
}

#[test]
fn r17_follow_never_returns_an_unreadable_channels_post() {
    let s = store();
    let c = with_bo(&s);
    let p = private(&s);
    s.post(p, "ana", "secret one", None, None).unwrap();
    s.post(c, "ana", "visible", None, None).unwrap();
    s.post(p, "ana", "secret two", None, None).unwrap();
    let (got, next) = s.follow("bo", 0, Duration::ZERO).unwrap();
    assert_eq!(texts(&got), vec!["visible"]);
    assert_eq!(next, 2, "the last readable message, not the store's top");
}

#[test]
fn r17_follow_times_out_empty_with_next_at_the_top() {
    let s = store();
    with_bo(&s);
    let p = private(&s);
    s.post(p, "ana", "a", None, None).unwrap();
    s.post(p, "ana", "b", None, None).unwrap();
    let start = Instant::now();
    let (got, next) = s.follow("bo", 0, Duration::from_millis(300)).unwrap();
    let took = start.elapsed();
    assert!(got.is_empty());
    assert_eq!(next, 2);
    assert_eq!(next, s.top().unwrap());
    assert!(took >= Duration::from_millis(250) && took < Duration::from_secs(1), "{took:?}");
}

#[test]
fn r17_a_readable_post_after_an_unreadable_run_is_still_delivered() {
    let s = store();
    let c = with_bo(&s);
    let p = private(&s);
    s.post(p, "ana", "a", None, None).unwrap();
    s.post(p, "ana", "b", None, None).unwrap();
    let (got, next) = s.follow("bo", 0, Duration::ZERO).unwrap();
    assert!(got.is_empty());
    assert_eq!(next, 2);
    s.post(c, "ana", "later", None, None).unwrap();
    let (got, next) = s.follow("bo", next, Duration::ZERO).unwrap();
    assert_eq!(texts(&got), vec!["later"]);
    assert_eq!(next, 3);
    let (again, next) = s.follow("bo", next, Duration::ZERO).unwrap();
    assert!(again.is_empty());
    assert_eq!(next, 3, "delivered once");
}

#[test]
fn r17_follow_caps_at_200_and_the_next_call_continues_without_a_gap() {
    let s = store();
    let c = with_bo(&s);
    for i in 1..=250 {
        s.post(c, "ana", &format!("m{i}"), None, None).unwrap();
    }
    let (first, next) = s.follow("bo", 0, Duration::ZERO).unwrap();
    assert_eq!(first.len(), 200);
    assert_eq!(next, 200);
    let (second, next) = s.follow("bo", next, Duration::ZERO).unwrap();
    assert_eq!(numbers(&second), (201..=250).collect::<Vec<_>>());
    assert_eq!(next, 250);
    let all: Vec<i64> = numbers(&first).into_iter().chain(numbers(&second)).collect();
    assert_eq!(all, (1..=250).collect::<Vec<_>>());
}

#[test]
fn r17_next_never_goes_back_for_a_position_above_the_top() {
    let s = store();
    let c = with_bo(&s);
    s.post(c, "ana", "one", None, None).unwrap();
    s.post(c, "ana", "two", None, None).unwrap();
    let (got, next) = s.follow("bo", 10, Duration::ZERO).unwrap();
    assert!(got.is_empty());
    assert_eq!(next, 10);
}

#[test]
fn r17_a_negative_after_reads_as_zero() {
    let s = store();
    let c = with_bo(&s);
    s.post(c, "ana", "one", None, None).unwrap();
    s.post(c, "ana", "two", None, None).unwrap();
    let (got, next) = s.follow("bo", -5, Duration::ZERO).unwrap();
    assert_eq!(texts(&got), vec!["one", "two"]);
    assert_eq!(next, 2);
}

#[test]
fn r17_top_is_zero_for_an_empty_store_and_the_last_position_after_posts() {
    let s = store();
    let c = with_bo(&s);
    assert_eq!(s.top().unwrap(), 0);
    for text in ["a", "b", "c"] {
        s.post(c, "ana", text, None, None).unwrap();
    }
    assert_eq!(s.top().unwrap(), 3);
}

#[test]
fn r18_a_reference_and_a_topic_hold_at_most_1024_bytes() {
    let s = store();
    let c = with_bo(&s);
    let at = "r".repeat(1024);
    let over = "r".repeat(1025);
    let refused = Error::TooLong { what: "reference", max: 1024 };
    assert!(s.post(c, "bo", "hi", None, Some(at.as_str())).is_ok());
    assert_eq!(s.post(c, "bo", "hi", None, Some(over.as_str())), Err(refused.clone()));
    assert_eq!(s.read(c, "bo", 0, 10).unwrap().len(), 1, "a refused post stores nothing");
    assert!(s.pin(c, "bo", &at).is_ok());
    assert_eq!(s.pin(c, "bo", &over), Err(refused));
    assert_eq!(s.pins(c, "bo").unwrap(), vec![at]);
    let topic = "t".repeat(1024);
    assert!(s.create_channel(&who("ana"), "fits", &topic).is_ok());
    let long = "t".repeat(1025);
    assert_eq!(s.create_channel(&who("ana"), "long", &long), Err(Error::TooLong { what: "topic", max: 1024 }));
    assert_eq!(s.channel_id("long"), Err(Error::NoChannel), "a refused create stores nothing");
}

#[test]
fn r18_unread_and_wait_answer_at_most_200() {
    let s = store();
    let c = with_bo(&s);
    for i in 0..201 {
        s.post(c, "ana", &format!("@bo {i}"), None, None).unwrap();
    }
    assert_eq!(s.unread("bo").unwrap().len(), 200);
    let addressed = s.wait("bo", Duration::ZERO).unwrap();
    assert_eq!(addressed.len(), 200);
    assert_eq!(addressed[0].text, "@bo 0", "the oldest come first");
}
