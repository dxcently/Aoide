//! Aoide's channels: members, append-only messages, read cursors, pins and
//! wait, stored in one SQLite file. The store is a library; nothing here opens
//! a socket or parses a command line.

use std::path::Path;
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::Serialize;

pub mod commands;

pub type Result<T> = std::result::Result<T, Error>;

const MAX_TEXT_BYTES: usize = 16384;
const MAX_REFERENCE_BYTES: usize = 1024;
const MAX_TOPIC_BYTES: usize = 1024;
const MAX_READ: usize = 200;
const SEARCH_PAGE: usize = 50;
/// Longest a `wait` sleeps before it re-reads the file. A post from another
/// process never signals this handle's condvar, so the poll is what sees it.
const POLL: Duration = Duration::from_millis(250);
/// How long a statement waits for another process's write lock, and how long
/// `Store::open` keeps retrying the WAL switch while the file is busy.
const BUSY: Duration = Duration::from_secs(30);
const BUSY_RETRY: Duration = Duration::from_millis(50);

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS channels (
    id INTEGER PRIMARY KEY,
    name TEXT UNIQUE,
    topic TEXT NOT NULL,
    dm INTEGER NOT NULL,
    creator TEXT NOT NULL,
    last INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS members (
    channel INTEGER NOT NULL,
    id TEXT NOT NULL,
    person TEXT NOT NULL,
    kind TEXT NOT NULL,
    read INTEGER NOT NULL,
    post INTEGER NOT NULL,
    cursor INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (channel, id)
);
CREATE TABLE IF NOT EXISTS messages (
    channel INTEGER NOT NULL,
    number INTEGER NOT NULL,
    author TEXT NOT NULL,
    person TEXT NOT NULL,
    text TEXT NOT NULL,
    reply_to INTEGER,
    reference TEXT,
    at_ms INTEGER NOT NULL,
    removed INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (channel, number)
);
CREATE TABLE IF NOT EXISTS mentions (
    channel INTEGER NOT NULL,
    number INTEGER NOT NULL,
    member TEXT NOT NULL,
    PRIMARY KEY (channel, number, member)
);
CREATE TABLE IF NOT EXISTS pins (
    channel INTEGER NOT NULL,
    reference TEXT NOT NULL,
    PRIMARY KEY (channel, reference)
);
";

pub struct Store {
    conn: Mutex<Connection>,
    wake: Condvar,
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        let conn = Connection::open(path).map_err(db)?;
        conn.busy_timeout(BUSY).map_err(db)?;
        wal_when_free(&conn)?;
        Store::init(conn)
    }

    pub fn open_in_memory() -> Result<Store> {
        Store::init(Connection::open_in_memory().map_err(db)?)
    }

    fn init(conn: Connection) -> Result<Store> {
        conn.execute_batch(SCHEMA).map_err(db)?;
        Ok(Store { conn: Mutex::new(conn), wake: Condvar::new() })
    }

    fn lock(&self) -> Result<MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| Error::Db("the store lock was poisoned".into()))
    }

    pub fn create_channel(&self, by: &Who, name: &str, topic: &str) -> Result<i64> {
        if name.contains(':') {
            return Err(Error::BadName);
        }
        if topic.len() > MAX_TOPIC_BYTES {
            return Err(Error::TooLong { what: "topic", max: MAX_TOPIC_BYTES });
        }
        let mut conn = self.lock()?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(db)?;
        tx.execute(
            "INSERT INTO channels (name, topic, dm, creator) VALUES (?1, ?2, 0, ?3)",
            params![name, topic, by.id],
        )
        .map_err(|e| match e {
            rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation => {
                Error::NameTaken
            }
            other => db(other),
        })?;
        let id = tx.last_insert_rowid();
        join(&tx, id, by, true, true)?;
        tx.commit().map_err(db)?;
        Ok(id)
    }

    pub fn channel_id(&self, name: &str) -> Result<i64> {
        let conn = self.lock()?;
        conn.query_row("SELECT id FROM channels WHERE name = ?1", params![name], |r| r.get(0))
            .optional()
            .map_err(db)?
            .ok_or(Error::NoChannel)
    }

    /// `id` when `member` is a member of that channel, DM or named.
    pub fn member_channel(&self, id: i64, member: &str) -> Result<i64> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT 1 FROM members WHERE channel = ?1 AND id = ?2",
            params![id, member],
            |_| Ok(()),
        )
        .optional()
        .map_err(db)?
        .map(|()| id)
        .ok_or(Error::NoChannel)
    }

    pub fn cursor(&self, channel: i64, member: &str) -> Result<i64> {
        let conn = self.lock()?;
        readable(&conn, channel, member)?;
        conn.query_row(
            "SELECT cursor FROM members WHERE channel = ?1 AND id = ?2",
            params![channel, member],
            |r| r.get(0),
        )
        .map_err(db)
    }

    /// Opens the direct channel of `a` and `b`, or returns the one that exists.
    /// It checks only that the two differ. The caller decides who may open one:
    /// `peer` does that, and `commands::dm` calls it first.
    pub fn dm(&self, a: &Who, b: &Who) -> Result<i64> {
        if a.id == b.id {
            return Err(Error::NotAllowed);
        }
        let mut conn = self.lock()?;
        // Immediate: the write lock is taken before the look-up, so the second of
        // two callers waits and then finds the first one's channel (a deferred
        // transaction that read first fails with a database error instead).
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(db)?;
        let existing: Option<i64> = tx
            .query_row(
                "SELECT c.id FROM channels c
                 JOIN members x ON x.channel = c.id AND x.id = ?1
                 JOIN members y ON y.channel = c.id AND y.id = ?2
                 WHERE c.dm = 1 ORDER BY c.id LIMIT 1",
                params![a.id, b.id],
                |r| r.get(0),
            )
            .optional()
            .map_err(db)?;
        if let Some(id) = existing {
            return Ok(id);
        }
        tx.execute(
            "INSERT INTO channels (name, topic, dm, creator) VALUES (NULL, '', 1, ?1)",
            params![a.id],
        )
        .map_err(db)?;
        let id = tx.last_insert_rowid();
        join(&tx, id, a, true, true)?;
        join(&tx, id, b, true, true)?;
        tx.commit().map_err(db)?;
        Ok(id)
    }

    pub fn add_member(&self, channel: i64, actor: &str, who: &Who, read: bool, post: bool) -> Result<()> {
        let mut conn = self.lock()?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(db)?;
        let meta = require_channel(&tx, channel)?;
        if meta.dm || meta.creator != actor {
            return Err(Error::NotAllowed);
        }
        join(&tx, channel, who, read, post)?;
        tx.commit().map_err(db)
    }

    pub fn remove_member(&self, channel: i64, actor: &str, member: &str) -> Result<()> {
        let mut conn = self.lock()?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(db)?;
        let meta = require_channel(&tx, channel)?;
        if meta.dm || meta.creator != actor {
            return Err(Error::NotAllowed);
        }
        tx.execute(
            "DELETE FROM members WHERE channel = ?1 AND id = ?2",
            params![channel, member],
        )
        .map_err(db)?;
        tx.commit().map_err(db)
    }

    pub fn channels(&self, member: &str) -> Result<Vec<ChannelInfo>> {
        let conn = self.lock()?;
        let rows: Vec<(i64, String, String, bool, i64)> = {
            let mut st = conn
                .prepare(
                    "SELECT c.id, c.name, c.topic, c.dm, m.cursor
                     FROM members m JOIN channels c ON c.id = m.channel
                     WHERE m.id = ?1 AND m.read = 1 ORDER BY c.id",
                )
                .map_err(db)?;
            let found: Vec<(i64, String, String, bool, i64)> = st
                .query_map([member], |r| {
                    Ok((
                        r.get(0)?,
                        r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                        r.get(2)?,
                        r.get::<_, i64>(3)? != 0,
                        r.get(4)?,
                    ))
                })
                .map_err(db)?
                .collect::<rusqlite::Result<_>>()
                .map_err(db)?;
            found
        };
        rows.into_iter()
            .map(|(id, name, topic, dm, cursor)| {
                let name = if dm {
                    conn.query_row(
                        "SELECT id FROM members WHERE channel = ?1 AND id <> ?2",
                        params![id, member],
                        |r| r.get(0),
                    )
                    .map_err(db)?
                } else {
                    name
                };
                let (unread, mentions) = tally(&conn, id, member, cursor, dm)?;
                Ok(ChannelInfo { id, name, topic, dm, unread, mentions })
            })
            .collect()
    }

    pub fn post(
        &self,
        channel: i64,
        author: &str,
        text: &str,
        reply_to: Option<i64>,
        reference: Option<&str>,
    ) -> Result<Message> {
        let mut conn = self.lock()?;
        // Immediate: the write lock is taken before the number is read, so two
        // processes posting at once cannot both read the same `last`.
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(db)?;
        require_channel(&tx, channel)?;
        let me = membership(&tx, channel, author)?.ok_or(Error::NotMember)?;
        if !me.post {
            return Err(Error::CannotPost);
        }
        if text.trim().is_empty() {
            return Err(Error::Empty);
        }
        if text.len() > MAX_TEXT_BYTES {
            return Err(Error::TooLong { what: "message", max: MAX_TEXT_BYTES });
        }
        if reference.is_some_and(|r| r.len() > MAX_REFERENCE_BYTES) {
            return Err(Error::TooLong { what: "reference", max: MAX_REFERENCE_BYTES });
        }
        let root = match reply_to {
            None => None,
            Some(n) => {
                let parent: Option<Option<i64>> = tx
                    .query_row(
                        "SELECT reply_to FROM messages WHERE channel = ?1 AND number = ?2",
                        params![channel, n],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(db)?;
                match parent {
                    None => return Err(Error::NoMessage),
                    Some(up) => Some(up.unwrap_or(n)),
                }
            }
        };
        let number: i64 = tx
            .query_row(
                "UPDATE channels SET last = last + 1 WHERE id = ?1 RETURNING last",
                params![channel],
                |r| r.get(0),
            )
            .map_err(db)?;
        tx.execute(
            "INSERT INTO messages (channel, number, author, person, text, reply_to, reference, at_ms, removed)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0)",
            params![channel, number, author, me.person, text, root, reference, now_ms()?],
        )
        .map_err(db)?;
        for id in mention_candidates(text) {
            if membership(&tx, channel, &id)?.is_some() {
                tx.execute(
                    "INSERT INTO mentions (channel, number, member) VALUES (?1, ?2, ?3)",
                    params![channel, number, id],
                )
                .map_err(db)?;
            }
        }
        let msg = message_at(&tx, channel, number)?;
        tx.commit().map_err(db)?;
        self.wake.notify_all();
        Ok(msg)
    }

    pub fn read(&self, channel: i64, member: &str, after: i64, limit: usize) -> Result<Vec<Message>> {
        let conn = self.lock()?;
        readable(&conn, channel, member)?;
        let limit = limit.min(MAX_READ) as i64;
        let numbers: Vec<i64> = {
            let mut st = conn
                .prepare(
                    "SELECT number FROM messages WHERE channel = ?1 AND number > ?2
                     ORDER BY number LIMIT ?3",
                )
                .map_err(db)?;
            let found: Vec<i64> = st
                .query_map(params![channel, after, limit], |r| r.get(0))
                .map_err(db)?
                .collect::<rusqlite::Result<_>>()
                .map_err(db)?;
            found
        };
        numbers.into_iter().map(|n| message_at(&conn, channel, n)).collect()
    }

    pub fn seen(&self, channel: i64, member: &str, upto: i64) -> Result<()> {
        let conn = self.lock()?;
        readable(&conn, channel, member)?;
        conn.execute(
            "UPDATE members SET cursor = MAX(cursor, MIN(?3, (SELECT last FROM channels WHERE id = ?1)))
             WHERE channel = ?1 AND id = ?2",
            params![channel, member, upto],
        )
        .map_err(db)?;
        Ok(())
    }

    pub fn unread(&self, member: &str) -> Result<Vec<Message>> {
        let conn = self.lock()?;
        let keys = message_keys(
            &conn,
            "SELECT m.channel, m.number FROM messages m
             JOIN members mb ON mb.channel = m.channel AND mb.id = ?1 AND mb.read = 1
             WHERE m.number > mb.cursor AND m.author <> ?1
             ORDER BY m.at_ms, m.channel, m.number LIMIT 200",
            member,
        )?;
        keys.into_iter().map(|(c, n)| message_at(&conn, c, n)).collect()
    }

    /// Messages holding `query` as a plain substring in every channel `member`
    /// may read, newest first. `before` is a position (`messages.rowid`). The
    /// second value is the position to pass back for the next page, if any.
    pub fn search(&self, member: &str, query: &str, before: Option<i64>) -> Result<(Vec<Message>, Option<i64>)> {
        let conn = self.lock()?;
        let escaped = query.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
        let pattern = format!("%{escaped}%");
        let mut st = conn
            .prepare(
                r"SELECT m.channel, m.number, m.rowid FROM messages m
                  WHERE m.removed = 0 AND m.text LIKE ?2 ESCAPE '\'
                    AND (?3 IS NULL OR m.rowid < ?3)
                    AND EXISTS (SELECT 1 FROM members mb
                                WHERE mb.channel = m.channel AND mb.id = ?1 AND mb.read = 1)
                  ORDER BY m.rowid DESC LIMIT 51",
            )
            .map_err(db)?;
        let rows: Vec<(i64, i64, i64)> = st
            .query_map(params![member, pattern, before], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map_err(db)?
            .collect::<rusqlite::Result<_>>()
            .map_err(db)?;
        let next = (rows.len() > SEARCH_PAGE).then(|| rows[SEARCH_PAGE - 1].2);
        let msgs: Vec<Message> = rows
            .iter()
            .take(SEARCH_PAGE)
            .map(|&(c, n, _)| message_at(&conn, c, n))
            .collect::<Result<_>>()?;
        Ok((msgs, next))
    }

    /// The highest position in the store; 0 when it holds no message.
    pub fn top(&self) -> Result<i64> {
        let conn = self.lock()?;
        top_of(&conn)
    }

    /// Every message after position `after` in the channels `member` may read,
    /// oldest first, at most 200. The second value is the position to pass as
    /// the next `after`: the last message's position, or the floor the pass
    /// reached when nothing came back.
    pub fn follow(&self, member: &str, after: i64, timeout: Duration) -> Result<(Vec<Message>, i64)> {
        let deadline = Instant::now() + timeout;
        let mut conn = self.lock()?;
        let mut floor = after.max(0);
        loop {
            let top = top_of(&conn)?;
            if top > floor {
                let rows: Vec<(i64, i64, i64)> = {
                    let mut st = conn
                        .prepare(
                            "SELECT m.channel, m.number, m.rowid FROM messages m
                             WHERE m.rowid > ?2 AND m.rowid <= ?3
                               AND EXISTS (SELECT 1 FROM members mb
                                           WHERE mb.channel = m.channel AND mb.id = ?1 AND mb.read = 1)
                             ORDER BY m.rowid LIMIT 200",
                        )
                        .map_err(db)?;
                    let found: Vec<(i64, i64, i64)> = st
                        .query_map(params![member, floor, top], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                        .map_err(db)?
                        .collect::<rusqlite::Result<_>>()
                        .map_err(db)?;
                    found
                };
                if let Some(&(_, _, last)) = rows.last() {
                    let msgs: Vec<Message> =
                        rows.iter().map(|&(c, n, _)| message_at(&conn, c, n)).collect::<Result<_>>()?;
                    return Ok((msgs, last));
                }
                floor = top;
            }
            let now = Instant::now();
            if now >= deadline {
                return Ok((Vec::new(), floor));
            }
            conn = self
                .wake
                .wait_timeout(conn, (deadline - now).min(POLL))
                .map_err(|_| Error::Db("the store lock was poisoned".into()))?
                .0;
        }
    }

    pub fn wait(&self, member: &str, timeout: Duration) -> Result<Vec<Message>> {
        let deadline = Instant::now() + timeout;
        let mut conn = self.lock()?;
        loop {
            let keys = message_keys(
                &conn,
                "SELECT m.channel, m.number FROM messages m
                 JOIN members mb ON mb.channel = m.channel AND mb.id = ?1 AND mb.read = 1
                 JOIN channels c ON c.id = m.channel
                 WHERE m.number > mb.cursor AND m.author <> ?1 AND m.removed = 0
                   AND (c.dm = 1 OR EXISTS (SELECT 1 FROM mentions x
                        WHERE x.channel = m.channel AND x.number = m.number AND x.member = ?1))
                 ORDER BY m.at_ms, m.channel, m.number LIMIT 200",
                member,
            )?;
            if !keys.is_empty() {
                return keys.into_iter().map(|(c, n)| message_at(&conn, c, n)).collect();
            }
            let now = Instant::now();
            if now >= deadline {
                return Ok(Vec::new());
            }
            conn = self
                .wake
                .wait_timeout(conn, (deadline - now).min(POLL))
                .map_err(|_| Error::Db("the store lock was poisoned".into()))?
                .0;
        }
    }

    pub fn remove_message(&self, channel: i64, actor: &str, number: i64) -> Result<()> {
        let mut conn = self.lock()?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(db)?;
        let meta = require_channel(&tx, channel)?;
        let author: String = tx
            .query_row(
                "SELECT author FROM messages WHERE channel = ?1 AND number = ?2",
                params![channel, number],
                |r| r.get(0),
            )
            .optional()
            .map_err(db)?
            .ok_or(Error::NoMessage)?;
        if actor != author && actor != meta.creator {
            return Err(Error::NotAllowed);
        }
        tx.execute(
            "UPDATE messages SET text = '', removed = 1 WHERE channel = ?1 AND number = ?2",
            params![channel, number],
        )
        .map_err(db)?;
        tx.execute(
            "DELETE FROM mentions WHERE channel = ?1 AND number = ?2",
            params![channel, number],
        )
        .map_err(db)?;
        tx.commit().map_err(db)
    }

    pub fn pin(&self, channel: i64, actor: &str, reference: &str) -> Result<()> {
        if reference.len() > MAX_REFERENCE_BYTES {
            return Err(Error::TooLong { what: "reference", max: MAX_REFERENCE_BYTES });
        }
        let mut conn = self.lock()?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(db)?;
        may_pin(&tx, channel, actor)?;
        tx.execute(
            "INSERT OR IGNORE INTO pins (channel, reference) VALUES (?1, ?2)",
            params![channel, reference],
        )
        .map_err(db)?;
        tx.commit().map_err(db)
    }

    pub fn unpin(&self, channel: i64, actor: &str, reference: &str) -> Result<()> {
        let mut conn = self.lock()?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(db)?;
        may_pin(&tx, channel, actor)?;
        tx.execute(
            "DELETE FROM pins WHERE channel = ?1 AND reference = ?2",
            params![channel, reference],
        )
        .map_err(db)?;
        tx.commit().map_err(db)
    }

    pub fn pins(&self, channel: i64, member: &str) -> Result<Vec<String>> {
        let conn = self.lock()?;
        readable(&conn, channel, member)?;
        let mut st = conn
            .prepare("SELECT reference FROM pins WHERE channel = ?1 ORDER BY rowid")
            .map_err(db)?;
        let refs: Vec<String> = st
            .query_map(params![channel], |r| r.get(0))
            .map_err(db)?
            .collect::<rusqlite::Result<_>>()
            .map_err(db)?;
        Ok(refs)
    }

    pub fn members(&self, channel: i64, member: &str) -> Result<Vec<Member>> {
        let conn = self.lock()?;
        readable(&conn, channel, member)?;
        let mut st = conn
            .prepare("SELECT id, person, kind, post FROM members WHERE channel = ?1 ORDER BY id")
            .map_err(db)?;
        let found: Vec<Member> = st
            .query_map(params![channel], |r| {
                Ok(Member {
                    id: r.get(0)?,
                    person: r.get(1)?,
                    kind: r.get(2)?,
                    read_only: r.get::<_, i64>(3)? == 0,
                })
            })
            .map_err(db)?
            .collect::<rusqlite::Result<_>>()
            .map_err(db)?;
        Ok(found)
    }

    /// The member `other`, as a channel the caller can read and post in shows
    /// it: its person and kind are copied from that shared channel's row. An
    /// agent caller is refused when any row of `other`, in any channel, is an
    /// agent of another person. Only the exact kind `person` is a person.
    pub fn peer(&self, who: &Who, other: &str) -> Result<Who> {
        if other == who.id {
            return Err(Error::NotAllowed);
        }
        let conn = self.lock()?;
        let (person, kind): (String, String) = conn
            .query_row(
                "SELECT t.person, t.kind FROM members t
                 JOIN members me ON me.channel = t.channel AND me.id = ?1 AND me.read = 1 AND me.post = 1
                 WHERE t.id = ?2
                 ORDER BY (t.kind <> 'person') DESC, t.channel LIMIT 1",
                params![who.id, other],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(db)?
            .ok_or(Error::NoMember)?;
        if who.kind == Kind::Agent {
            let foreign: bool = conn
                .query_row(
                    "SELECT EXISTS (SELECT 1 FROM members WHERE id = ?1 AND kind <> 'person' AND person <> ?2)",
                    params![other, who.person],
                    |r| r.get(0),
                )
                .map_err(db)?;
            if foreign {
                return Err(Error::NotAllowed);
            }
        }
        let kind = if kind == kind_str(&Kind::Person) { Kind::Person } else { Kind::Agent };
        Ok(Who { id: other.to_string(), person, kind })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Member {
    pub id: String,
    pub person: String,
    pub kind: String,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Who {
    pub id: String,
    pub person: String,
    pub kind: Kind,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum Kind {
    Person,
    Agent,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChannelInfo {
    pub id: i64,
    pub name: String,
    pub topic: String,
    pub dm: bool,
    pub unread: i64,
    pub mentions: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Message {
    pub channel: i64,
    pub number: i64,
    pub author: String,
    pub person: String,
    pub text: String,
    pub mentions: Vec<String>,
    pub reply_to: Option<i64>,
    pub reference: Option<String>,
    pub at_ms: i64,
    pub removed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum Error {
    NoChannel,
    NotMember,
    CannotRead,
    CannotPost,
    NotAllowed,
    NoMember,
    NoMessage,
    Empty,
    TooLong { what: &'static str, max: usize },
    NameTaken,
    BadName,
    Db(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NoChannel => write!(f, "That channel does not exist."),
            Error::NotMember => write!(f, "You are not a member of that channel."),
            Error::CannotRead => write!(f, "You are not allowed to read that channel."),
            Error::CannotPost => write!(f, "You are not allowed to post in that channel."),
            Error::NotAllowed => write!(f, "You are not allowed to do that here."),
            Error::NoMember => write!(f, "That member is in no channel you can post in."),
            Error::NoMessage => write!(f, "That message does not exist in this channel."),
            Error::Empty => write!(f, "A message cannot be empty."),
            Error::TooLong { what, max } => write!(f, "A {what} cannot be longer than {max} bytes."),
            Error::NameTaken => write!(f, "A channel with that name already exists."),
            Error::BadName => write!(f, "A channel name cannot hold a colon."),
            Error::Db(detail) => write!(f, "The database refused the operation: {detail}."),
        }
    }
}

impl std::error::Error for Error {}

fn db(e: rusqlite::Error) -> Error {
    Error::Db(e.to_string())
}

/// The WAL switch takes the write lock, so it can come back busy while another
/// process holds the file. Retried until `BUSY` has passed; any other error is
/// returned at once.
fn wal_when_free(conn: &Connection) -> Result<()> {
    let started = Instant::now();
    loop {
        match conn.pragma_update(None, "journal_mode", "WAL") {
            Ok(()) => return Ok(()),
            Err(rusqlite::Error::SqliteFailure(f, _))
                if f.code == rusqlite::ErrorCode::DatabaseBusy && started.elapsed() < BUSY =>
            {
                std::thread::sleep(BUSY_RETRY);
            }
            Err(e) => return Err(db(e)),
        }
    }
}

fn top_of(conn: &Connection) -> Result<i64> {
    conn.query_row("SELECT COALESCE(MAX(rowid), 0) FROM messages", [], |r| r.get(0)).map_err(db)
}

fn now_ms() -> Result<i64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .map_err(|e| Error::Db(e.to_string()))
}

fn kind_str(kind: &Kind) -> &'static str {
    match kind {
        Kind::Person => "person",
        Kind::Agent => "agent",
    }
}

fn join(conn: &Connection, channel: i64, who: &Who, read: bool, post: bool) -> Result<()> {
    conn.execute(
        "INSERT INTO members (channel, id, person, kind, read, post, cursor)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0)
         ON CONFLICT (channel, id) DO UPDATE SET
             person = excluded.person, kind = excluded.kind,
             read = excluded.read, post = excluded.post",
        params![channel, who.id, who.person, kind_str(&who.kind), read as i64, post as i64],
    )
    .map_err(db)?;
    Ok(())
}

struct Chan {
    creator: String,
    dm: bool,
}

fn require_channel(conn: &Connection, channel: i64) -> Result<Chan> {
    conn.query_row(
        "SELECT creator, dm FROM channels WHERE id = ?1",
        params![channel],
        |r| Ok(Chan { creator: r.get(0)?, dm: r.get::<_, i64>(1)? != 0 }),
    )
    .optional()
    .map_err(db)?
    .ok_or(Error::NoChannel)
}

struct Membership {
    person: String,
    read: bool,
    post: bool,
}

fn membership(conn: &Connection, channel: i64, id: &str) -> Result<Option<Membership>> {
    conn.query_row(
        "SELECT person, read, post FROM members WHERE channel = ?1 AND id = ?2",
        params![channel, id],
        |r| {
            Ok(Membership {
                person: r.get(0)?,
                read: r.get::<_, i64>(1)? != 0,
                post: r.get::<_, i64>(2)? != 0,
            })
        },
    )
    .optional()
    .map_err(db)
}

fn readable(conn: &Connection, channel: i64, member: &str) -> Result<Membership> {
    require_channel(conn, channel)?;
    let me = membership(conn, channel, member)?.ok_or(Error::NotMember)?;
    if !me.read {
        return Err(Error::CannotRead);
    }
    Ok(me)
}

fn may_pin(conn: &Connection, channel: i64, actor: &str) -> Result<()> {
    let meta = require_channel(conn, channel)?;
    if actor == meta.creator {
        return Ok(());
    }
    match membership(conn, channel, actor)? {
        Some(me) if me.post => Ok(()),
        _ => Err(Error::NotAllowed),
    }
}

/// Every `@<id>` token in order of first appearance, unfiltered. The caller
/// keeps only the ids that are members of the channel.
fn mention_candidates(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find('@') {
        let tail = &rest[at + 1..];
        let id: String = tail
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        if !id.is_empty() && !out.contains(&id) {
            out.push(id.clone());
        }
        rest = &tail[id.len()..];
    }
    out
}

fn message_at(conn: &Connection, channel: i64, number: i64) -> Result<Message> {
    let mut msg = conn
        .query_row(
            "SELECT author, person, text, reply_to, reference, at_ms, removed
             FROM messages WHERE channel = ?1 AND number = ?2",
            params![channel, number],
            |r| {
                Ok(Message {
                    channel,
                    number,
                    author: r.get(0)?,
                    person: r.get(1)?,
                    text: r.get(2)?,
                    mentions: Vec::new(),
                    reply_to: r.get(3)?,
                    reference: r.get(4)?,
                    at_ms: r.get(5)?,
                    removed: r.get::<_, i64>(6)? != 0,
                })
            },
        )
        .map_err(db)?;
    msg.mentions = conn
        .prepare("SELECT member FROM mentions WHERE channel = ?1 AND number = ?2 ORDER BY rowid")
        .map_err(db)?
        .query_map(params![channel, number], |r| r.get::<_, String>(0))
        .map_err(db)?
        .collect::<rusqlite::Result<_>>()
        .map_err(db)?;
    Ok(msg)
}

fn message_keys(conn: &Connection, sql: &str, member: &str) -> Result<Vec<(i64, i64)>> {
    let mut st = conn.prepare(sql).map_err(db)?;
    let keys: Vec<(i64, i64)> = st
        .query_map(params![member], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(db)?
        .collect::<rusqlite::Result<_>>()
        .map_err(db)?;
    Ok(keys)
}

/// (unread, mentions) for one channel: messages after the cursor that the
/// member did not write; mentions are those naming the member, and in a DM
/// every live message from the other member.
fn tally(conn: &Connection, channel: i64, member: &str, cursor: i64, dm: bool) -> Result<(i64, i64)> {
    let unread = conn
        .query_row(
            "SELECT COUNT(*) FROM messages WHERE channel = ?1 AND number > ?2 AND author <> ?3",
            params![channel, cursor, member],
            |r| r.get(0),
        )
        .map_err(db)?;
    let mentions = conn
        .query_row(
            "SELECT COUNT(*) FROM messages m
             WHERE m.channel = ?1 AND m.number > ?2 AND m.author <> ?3
               AND (EXISTS (SELECT 1 FROM mentions x
                            WHERE x.channel = m.channel AND x.number = m.number AND x.member = ?3)
                    OR (?4 = 1 AND m.removed = 0))",
            params![channel, cursor, member, dm as i64],
            |r| r.get(0),
        )
        .map_err(db)?;
    Ok((unread, mentions))
}
