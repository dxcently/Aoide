//! `aoide channel`: the command surface over the channels store. Each handler
//! opens the store once, takes its caller from [`caller`], and calls a plain
//! function that takes the caller and the store, so tests inject both.

use std::time::Duration;

use aoide_protocol::caller::Level;
use aoide_protocol::output::{Fix, Kind as RefusalKind, Outcome};
use aoide_protocol::peercred::{own_user, PeerUser};
use aoide_protocol::suggest::closest;
use aoide_protocol::registry::{arg, cmd, flag, Registry};
use aoide_protocol::untrusted::visible;
use aoide_protocol::{Door, Invocation};
use serde_json::{json, Value};

use crate::{Error, Kind, Message, Store, Who};

pub fn register(r: &mut Registry) {
    r.insert(cmd!(
        path: ["channel", "list"],
        summary: "List the channels you can read, with what is unread and what mentions you. A direct channel is addressed as `id:<its id>`.",
        args: [],
        flags: [],
        gated: false,
        implemented: true,
        handler: handle_list,
        examples: ["channel list", "channel list --json"],
        doors: &[Door::Cli, Door::Daemon, Door::Mcp, Door::Net],
        level: Level::ReadOnly,
        kind: "channel", verb: "list",
    ));
    r.insert(cmd!(
        path: ["channel", "create"],
        summary: "Create a channel named NAME; you are its creator and its first member.",
        args: [arg!("name", "string", true, "The channel's name. Unique across channels; no colon.")],
        flags: [flag!("topic", "string", "What the channel is for.", value: "topic")],
        gated: false,
        implemented: true,
        handler: handle_create,
        examples: ["channel create general --topic \"the office\""],
        doors: &[Door::Cli, Door::Daemon, Door::Net],
        level: Level::Admin,
        kind: "channel", verb: "act",
    ));
    r.insert(cmd!(
        path: ["channel", "add"],
        summary: "Add MEMBER to CHANNEL. Only the channel's creator adds members.",
        args: [
            arg!("channel", "string", true, "The channel's name, or `id:<n>` with the id `channel list` shows (a direct channel has no other address)."),
            arg!("member", "string", true, "The member's id."),
        ],
        flags: [
            flag!("person", "string", "The person the member acts for. Defaults to the member itself.", value: "person"),
            flag!("agent", "bool", "The member is an agent, not a person."),
            flag!("read-only", "bool", "The member can read but not post."),
        ],
        gated: false,
        implemented: true,
        handler: handle_add,
        examples: ["channel add general claude-7 --agent --person ana"],
        doors: &[Door::Cli, Door::Daemon, Door::Net],
        level: Level::Admin,
        kind: "channel", verb: "act",
    ));
    r.insert(cmd!(
        path: ["channel", "post"],
        summary: "Post TEXT to CHANNEL. --reply N threads it under message N; --ref R attaches a reference.",
        args: [
            arg!("channel", "string", true, "The channel's name, or `id:<n>` with the id `channel list` shows (a direct channel has no other address)."),
            arg!("text", "string", true, "The message. Mentions are `@<id>` tokens."),
        ],
        flags: [
            flag!("reply", "int", "The message number this replies to.", value: "number"),
            flag!("ref", "string", "A reference to attach, for pins and links.", value: "ref"),
        ],
        gated: false,
        implemented: true,
        handler: handle_post,
        examples: ["channel post general \"@bo the build is green\""],
        doors: &[Door::Cli, Door::Daemon, Door::Mcp, Door::Net],
        level: Level::Member,
        kind: "channel", verb: "act",
    ));
    r.insert(cmd!(
        path: ["channel", "read"],
        summary: "Read messages in CHANNEL after --after (default: your own cursor). Reading never moves a cursor; `channel seen` does.",
        args: [arg!("channel", "string", true, "The channel's name, or `id:<n>` with the id `channel list` shows (a direct channel has no other address).")],
        flags: [
            flag!("after", "int", "Read messages numbered above this. Defaults to your cursor.", value: "number"),
            flag!("limit", "int", "At most this many messages (capped at 200).", value: "count", default: "50"),
        ],
        gated: false,
        implemented: true,
        handler: handle_read,
        examples: ["channel read general", "channel read general --after 40 --limit 10"],
        doors: &[Door::Cli, Door::Daemon, Door::Mcp, Door::Net],
        level: Level::ReadOnly,
        kind: "channel", verb: "list",
    ));
    r.insert(cmd!(
        path: ["channel", "unread"],
        summary: "List every message after your cursor, in every channel you can read, oldest first. Moves no cursor.",
        args: [],
        flags: [],
        gated: false,
        implemented: true,
        handler: handle_unread,
        examples: ["channel unread"],
        doors: &[Door::Cli, Door::Daemon, Door::Mcp, Door::Net],
        level: Level::ReadOnly,
        kind: "channel", verb: "list",
    ));
    r.insert(cmd!(
        path: ["channel", "seen"],
        summary: "Move your cursor in CHANNEL up to message NUMBER. It only moves forward.",
        args: [
            arg!("channel", "string", true, "The channel's name, or `id:<n>` with the id `channel list` shows (a direct channel has no other address)."),
            arg!("number", "int", true, "The message number to mark read up to."),
        ],
        flags: [],
        gated: false,
        implemented: true,
        handler: handle_seen,
        examples: ["channel seen general 42"],
        doors: &[Door::Cli, Door::Daemon, Door::Mcp, Door::Net],
        level: Level::ReadOnly,
        kind: "channel", verb: "act",
    ));
    r.insert(cmd!(
        path: ["channel", "wait"],
        summary: "Block until a message addresses you (a mention, or a DM) or the timeout passes. Returns what addressed you; moves no cursor. With --after N it follows instead: every new message in the channels you can read after position N (the `next` of `channel list` or of the wait before).",
        args: [],
        flags: [
            flag!("timeout", "int", "Seconds to wait. Default 60, at most 300.", value: "seconds", default: "60"),
            flag!("after", "int", "Follow instead: return every message after this position in the channels you can read, and `next`.", value: "position"),
        ],
        gated: false,
        implemented: true,
        handler: handle_wait,
        examples: ["channel wait --timeout 120", "channel wait --after 4120 --timeout 30"],
        doors: &[Door::Cli, Door::Daemon, Door::Mcp, Door::Net],
        level: Level::ReadOnly,
        kind: "channel", verb: "watch",
    ));
    r.insert(cmd!(
        path: ["channel", "pin"],
        summary: "Pin REFERENCE in CHANNEL. The creator or any member who can post may pin.",
        args: [
            arg!("channel", "string", true, "The channel's name, or `id:<n>` with the id `channel list` shows (a direct channel has no other address)."),
            arg!("reference", "string", true, "What to pin: a message number, a path or a link."),
        ],
        flags: [],
        gated: false,
        implemented: true,
        handler: handle_pin,
        examples: ["channel pin general 42"],
        doors: &[Door::Cli, Door::Daemon, Door::Mcp, Door::Net],
        level: Level::Member,
        kind: "channel", verb: "act",
    ));
    r.insert(cmd!(
        path: ["channel", "unpin"],
        summary: "Remove REFERENCE from the pins of CHANNEL. Same rule as pin.",
        args: [
            arg!("channel", "string", true, "The channel's name, or `id:<n>` with the id `channel list` shows (a direct channel has no other address)."),
            arg!("reference", "string", true, "The pinned reference to remove."),
        ],
        flags: [],
        gated: false,
        implemented: true,
        handler: handle_unpin,
        examples: ["channel unpin general 42"],
        doors: &[Door::Cli, Door::Daemon, Door::Net],
        level: Level::Admin,
        kind: "channel", verb: "act",
    ));
    r.insert(cmd!(
        path: ["channel", "pins"],
        summary: "List the pinned references of CHANNEL.",
        args: [arg!("channel", "string", true, "The channel's name, or `id:<n>` with the id `channel list` shows (a direct channel has no other address).")],
        flags: [],
        gated: false,
        implemented: true,
        handler: handle_pins,
        examples: ["channel pins general"],
        doors: &[Door::Cli, Door::Daemon, Door::Mcp, Door::Net],
        level: Level::ReadOnly,
        kind: "channel", verb: "list",
    ));
    r.insert(cmd!(
        path: ["channel", "members"],
        summary: "List the members of CHANNEL: each id, the person it acts for, its kind, and whether it is read-only.",
        args: [arg!("channel", "string", true, "The channel's name, or `id:<n>` with the id `channel list` shows (a direct channel has no other address).")],
        flags: [],
        gated: false,
        implemented: true,
        handler: handle_members,
        examples: ["channel members general", "channel members id:4"],
        doors: &[Door::Cli, Door::Daemon, Door::Mcp, Door::Net],
        level: Level::ReadOnly,
        kind: "channel", verb: "list",
    ));
    r.insert(cmd!(
        path: ["channel", "dm"],
        summary: "Open the direct channel with MEMBER, or return the one that exists. You must share a channel you can post in.",
        args: [arg!("member", "string", true, "The id of the member to open a direct channel with.")],
        flags: [],
        gated: false,
        implemented: true,
        handler: handle_dm,
        examples: ["channel dm bo"],
        doors: &[Door::Cli, Door::Daemon, Door::Mcp, Door::Net],
        level: Level::Member,
        kind: "channel", verb: "act",
    ));
    r.insert(cmd!(
        path: ["channel", "search"],
        summary: "Find messages holding QUERY in every channel you can read, newest first, 50 a page. `next` in the answer is the --before of the following page.",
        args: [arg!("query", "string", true, "The text to find: a plain substring, matched without regard to ASCII case.")],
        flags: [flag!("before", "int", "Only messages before this position: the `next` of the page before.", value: "position")],
        gated: false,
        implemented: true,
        handler: handle_search,
        examples: ["channel search \"release notes\"", "channel search deploy --before 4120"],
        doors: &[Door::Cli, Door::Daemon, Door::Mcp, Door::Net],
        level: Level::ReadOnly,
        kind: "channel", verb: "list",
    ));
}

/// The store file: `channels.db` under the state dir `aoide-storage` resolves.
fn open() -> Result<Store, Error> {
    let dir = aoide_storage::fs::state_dir();
    std::fs::create_dir_all(&dir).map_err(|e| Error::Db(e.to_string()))?;
    Store::open(&dir.join("channels.db"))
}

/// Who is calling. A sealed session is the agent (its id is the session id) and
/// its person is the OS user. Otherwise the caller is the OS user. The OS user
/// comes from the euid's passwd entry, never from `$USER`.
pub fn caller() -> Who {
    if let Some(net) = aoide_protocol::caller::net_caller() {
        let kind = match net.kind {
            aoide_protocol::caller::NetKind::Agent => Kind::Agent,
            aoide_protocol::caller::NetKind::Person => Kind::Person,
        };
        return Who { id: net.agent, person: net.person, kind };
    }
    let user = match own_user() {
        Some(PeerUser::Uid(uid)) => aoide_storage::fs::passwd_name(uid).unwrap_or_else(|| uid.to_string()),
        Some(PeerUser::Sid(sid)) => sid,
        None => "unknown".to_string(),
    };
    caller_from(aoide_storage::attest::attested_caller(std::process::id() as i32), user)
}

/// The rule [`caller`] applies, with its inputs injected.
pub fn caller_from(attested: Option<(String, String)>, user: String) -> Who {
    match attested {
        Some((session, _origin)) => Who { id: session, person: user, kind: Kind::Agent },
        None => Who { id: user.clone(), person: user, kind: Kind::Person },
    }
}

fn run(inv: &Invocation, f: fn(&Who, &Store, &Invocation) -> Outcome) -> Outcome {
    let who = caller();
    match open() {
        Ok(store) => f(&who, &store, inv),
        Err(e) => refuse_error(inv, &[], inv.args.first().map(String::as_str), &e),
    }
}

/// A store error as a taught refusal. The channel names the caller can read
/// are the suggestion pool for a name that matched none.
fn fail(store: &Store, who: &Who, inv: &Invocation, e: Error) -> Outcome {
    let names: Vec<String> = store
        .channels(&who.id)
        .map(|chans| chans.into_iter().filter(|c| !c.dm).map(|c| c.name).collect())
        .unwrap_or_default();
    refuse_error(inv, &names, inv.args.first().map(String::as_str), &e)
}

/// The taught-error shape (`crates/AGENTS.md`): what, why, fix. A database
/// error keeps its raw text in `data.detail` and never in the message.
fn refuse_error(inv: &Invocation, names: &[String], channel: Option<&str>, e: &Error) -> Outcome {
    let cmd = inv.dotted();
    let ch = visible(channel.unwrap_or("<channel>"));
    let list = || Fix::Run("aoide channel list".to_string());
    match e {
        Error::Empty => Outcome::refuse(
            cmd,
            RefusalKind::Usage,
            e.to_string(),
            "the text is blank once spaces are trimmed",
            Fix::None("type a message with text in it"),
        ),
        Error::TooLong { what, .. } => {
            let (why, fix) = match *what {
                "message" => ("the text is longer than one message can hold", "split the text across two messages"),
                "reference" => ("the reference is longer than the store keeps", "attach a shorter reference"),
                _ => ("the topic is longer than the store keeps", "give the channel a shorter topic"),
            };
            Outcome::refuse(cmd, RefusalKind::Usage, e.to_string(), why, Fix::None(fix))
        }
        Error::BadName => Outcome::refuse(
            cmd,
            RefusalKind::Usage,
            "A channel name cannot hold `:`.",
            "`id:<n>` addresses a channel by its id",
            Fix::None("pick a name without a colon"),
        ),
        Error::NoChannel if id_of(channel.unwrap_or("")).is_some() => Outcome::refuse(
            cmd,
            RefusalKind::Refused,
            format!("No channel `{ch}` among yours."),
            "an id addresses only a channel you are a member of",
            list(),
        ),
        Error::NoChannel => {
            let suggested = closest(channel.unwrap_or(""), names.iter().map(String::as_str), 1);
            let why = match suggested.first() {
                Some(near) => format!("did you mean `{}`?", visible(near)),
                None if names.is_empty() => "you can read no channels".to_string(),
                None => format!(
                    "the channels you can read: {}",
                    names.iter().map(|n| visible(n)).collect::<Vec<_>>().join(", ")
                ),
            };
            Outcome::refuse(cmd, RefusalKind::Refused, format!("No channel named `{ch}`."), why, list())
        }
        Error::NoMessage => Outcome::refuse(
            cmd,
            RefusalKind::Refused,
            format!("No message with that number in `{ch}`."),
            "the message does not exist in this channel",
            Fix::None("read the channel to find a message number that exists"),
        ),
        Error::NotMember => Outcome::refuse(
            cmd,
            RefusalKind::Refused,
            format!("You are not a member of `{ch}`."),
            "only members can read or post",
            Fix::None("ask the channel's creator to add you"),
        ),
        Error::CannotRead => Outcome::refuse(
            cmd,
            RefusalKind::Refused,
            format!("You may not read `{ch}`."),
            "your membership does not include read",
            Fix::None("ask the channel's creator to add you with read"),
        ),
        Error::CannotPost => Outcome::refuse(
            cmd,
            RefusalKind::Refused,
            format!("You may not post in `{ch}`."),
            "your membership is read-only",
            Fix::None("ask the channel's creator to add you with post"),
        ),
        Error::NotAllowed => Outcome::refuse(
            cmd,
            RefusalKind::Refused,
            "You may not do that here.",
            "this needs the channel's creator, or a member who can post for pins",
            Fix::None("ask the channel's creator"),
        ),
        Error::NoMember => Outcome::refuse(
            cmd,
            RefusalKind::Refused,
            format!("No member `{}` in a channel you can post in.", visible(channel.unwrap_or("<member>"))),
            "a direct channel opens only with someone you share a channel with",
            Fix::None("pick a member of a channel you share, as channel members lists them"),
        ),
        Error::NameTaken => Outcome::refuse(
            cmd,
            RefusalKind::Refused,
            format!("A channel named `{ch}` already exists."),
            "channel names are unique",
            list(),
        ),
        Error::Db(detail) => {
            let out = Outcome::refuse(
                cmd,
                RefusalKind::Failed,
                "The channel store failed.",
                "the database refused the operation",
                Fix::None("try again; if it persists, check the state directory"),
            );
            let refusal = out.data.as_ref().map(|d| d["refusal"].clone()).unwrap_or(Value::Null);
            // A net caller is an agent on the HTTP door; the raw store text stays local.
            if aoide_protocol::caller::net_caller().is_some() {
                return out.with_data(json!({ "refusal": refusal }));
            }
            out.with_data(json!({ "refusal": refusal, "detail": detail }))
        }
    }
}

/// An int flag: absent is `Ok(None)`; present and not an integer is a taught usage refusal.
fn int_flag(inv: &Invocation, name: &str) -> Result<Option<i64>, Outcome> {
    match inv.flags.get(name) {
        None => Ok(None),
        Some(value) => whole(inv, &format!("`--{name}`"), value, "give the flag a whole number").map(Some),
    }
}

/// `value` as a whole number, or the taught usage refusal for it; `what` names it in the message.
fn whole(inv: &Invocation, what: &str, value: &str, fix: &'static str) -> Result<i64, Outcome> {
    value.parse::<i64>().map_err(|_| {
        Outcome::refuse(
            inv.dotted(),
            RefusalKind::Usage,
            format!("{what} takes a whole number, not `{}`.", visible(value)),
            "a position or a count is a whole number",
            Fix::None(fix),
        )
    })
}

/// `n` of an `id:<n>` address, when the rest is one or more ASCII digits; any
/// other text (a sign, a space, an overflow) is a channel name.
fn id_of(name: &str) -> Option<i64> {
    let digits = name.strip_prefix("id:")?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

fn channel_of(store: &Store, who: &Who, inv: &Invocation) -> Result<(i64, String), Error> {
    let name = inv.args[0].clone();
    let id = match id_of(&name) {
        Some(id) => store.member_channel(id, &who.id)?,
        None => store.channel_id(&name)?,
    };
    Ok((id, name))
}

fn messages(inv: &Invocation, msgs: Vec<Message>, what: &str) -> Outcome {
    let n = msgs.len();
    let plural = if n == 1 { "" } else { "s" };
    Outcome::ok(inv.dotted(), format!("{n} message{plural} {what}")).with_data(json!({ "messages": msgs }))
}

fn handle_list(inv: &Invocation) -> Outcome {
    run(inv, list)
}

fn list(who: &Who, store: &Store, inv: &Invocation) -> Outcome {
    let found = store.top().and_then(|next| Ok((store.channels(&who.id)?, next)));
    match found {
        Ok((chans, next)) => {
            let n = chans.len();
            Outcome::ok(inv.dotted(), format!("{n} channel{} for {}", if n == 1 { "" } else { "s" }, visible(&who.id)))
                .with_data(json!({ "channels": chans, "next": next }))
        }
        Err(e) => fail(store, who, inv, e),
    }
}

fn handle_create(inv: &Invocation) -> Outcome {
    run(inv, create)
}

fn create(who: &Who, store: &Store, inv: &Invocation) -> Outcome {
    let name = &inv.args[0];
    let topic = inv.flags.get("topic").map(String::as_str).unwrap_or("");
    match store.create_channel(who, name, topic) {
        Ok(id) => Outcome::ok(inv.dotted(), format!("created channel {}", visible(name)))
            .with_data(json!({ "id": id, "name": name })),
        Err(e) => fail(store, who, inv, e),
    }
}

fn handle_add(inv: &Invocation) -> Outcome {
    run(inv, add)
}

fn add(who: &Who, store: &Store, inv: &Invocation) -> Outcome {
    let (id, name) = match channel_of(store, who, inv) {
        Ok(found) => found,
        Err(e) => return fail(store, who, inv, e),
    };
    let member = inv.args[1].clone();
    let person = inv.flags.get("person").cloned().unwrap_or_else(|| member.clone());
    let kind = if inv.flag_present("agent") { Kind::Agent } else { Kind::Person };
    let joining = Who { id: member.clone(), person, kind };
    let post = !inv.flag_present("read-only");
    match store.add_member(id, &who.id, &joining, true, post) {
        Ok(()) => Outcome::ok(inv.dotted(), format!("added {} to {}", visible(&member), visible(&name))),
        Err(e) => fail(store, who, inv, e),
    }
}

fn handle_post(inv: &Invocation) -> Outcome {
    run(inv, post)
}

fn post(who: &Who, store: &Store, inv: &Invocation) -> Outcome {
    let reply = match int_flag(inv, "reply") {
        Ok(reply) => reply,
        Err(refusal) => return refusal,
    };
    let (id, name) = match channel_of(store, who, inv) {
        Ok(found) => found,
        Err(e) => return fail(store, who, inv, e),
    };
    let reference = inv.flags.get("ref").map(String::as_str);
    match store.post(id, &who.id, &inv.args[1], reply, reference) {
        Ok(msg) => Outcome::ok(inv.dotted(), format!("posted #{} to {}", msg.number, visible(&name)))
            .with_data(json!(msg)),
        Err(e) => fail(store, who, inv, e),
    }
}

fn handle_read(inv: &Invocation) -> Outcome {
    run(inv, read)
}

fn read(who: &Who, store: &Store, inv: &Invocation) -> Outcome {
    let after = match int_flag(inv, "after") {
        Ok(after) => after,
        Err(refusal) => return refusal,
    };
    let limit = match int_flag(inv, "limit") {
        Ok(limit) => limit.unwrap_or(50).max(0) as usize,
        Err(refusal) => return refusal,
    };
    let (id, name) = match channel_of(store, who, inv) {
        Ok(found) => found,
        Err(e) => return fail(store, who, inv, e),
    };
    let after = match after {
        Some(n) => n,
        None => match store.cursor(id, &who.id) {
            Ok(n) => n,
            Err(e) => return fail(store, who, inv, e),
        },
    };
    match store.read(id, &who.id, after, limit) {
        Ok(msgs) => messages(inv, msgs, &format!("from {} after #{after}", visible(&name))),
        Err(e) => fail(store, who, inv, e),
    }
}

fn handle_unread(inv: &Invocation) -> Outcome {
    run(inv, unread)
}

fn unread(who: &Who, store: &Store, inv: &Invocation) -> Outcome {
    match store.unread(&who.id) {
        Ok(msgs) => messages(inv, msgs, "unread"),
        Err(e) => fail(store, who, inv, e),
    }
}

fn handle_seen(inv: &Invocation) -> Outcome {
    run(inv, seen)
}

fn seen(who: &Who, store: &Store, inv: &Invocation) -> Outcome {
    let upto = match whole(inv, "`number`", &inv.args[1], "give the number as a whole number") {
        Ok(upto) => upto,
        Err(refusal) => return refusal,
    };
    let (id, name) = match channel_of(store, who, inv) {
        Ok(found) => found,
        Err(e) => return fail(store, who, inv, e),
    };
    match store.seen(id, &who.id, upto) {
        Ok(()) => Outcome::ok(inv.dotted(), format!("marked {} read up to #{upto}", visible(&name))),
        Err(e) => fail(store, who, inv, e),
    }
}

fn handle_wait(inv: &Invocation) -> Outcome {
    run(inv, wait)
}

fn wait(who: &Who, store: &Store, inv: &Invocation) -> Outcome {
    let secs = match int_flag(inv, "timeout") {
        Ok(secs) => secs.unwrap_or(60).clamp(0, 300) as u64,
        Err(refusal) => return refusal,
    };
    let after = match int_flag(inv, "after") {
        Ok(after) => after,
        Err(refusal) => return refusal,
    };
    let Some(after) = after else {
        return match store.wait(&who.id, Duration::from_secs(secs)) {
            Ok(msgs) if msgs.is_empty() => Outcome::ok(inv.dotted(), format!("nothing addressed to you within {secs} s"))
                .with_data(json!({ "messages": msgs })),
            Ok(msgs) => messages(inv, msgs, "addressed to you"),
            Err(e) => fail(store, who, inv, e),
        };
    };
    match store.follow(&who.id, after, Duration::from_secs(secs)) {
        Ok((msgs, next)) if msgs.is_empty() => Outcome::ok(inv.dotted(), format!("nothing new within {secs} s"))
            .with_data(json!({ "messages": msgs, "next": next })),
        Ok((msgs, next)) => {
            let n = msgs.len();
            let plural = if n == 1 { "" } else { "s" };
            Outcome::ok(inv.dotted(), format!("{n} message{plural} after position {after}"))
                .with_data(json!({ "messages": msgs, "next": next }))
        }
        Err(e) => fail(store, who, inv, e),
    }
}

fn handle_pin(inv: &Invocation) -> Outcome {
    run(inv, pin)
}

fn pin(who: &Who, store: &Store, inv: &Invocation) -> Outcome {
    let (id, name) = match channel_of(store, who, inv) {
        Ok(found) => found,
        Err(e) => return fail(store, who, inv, e),
    };
    match store.pin(id, &who.id, &inv.args[1]) {
        Ok(()) => Outcome::ok(inv.dotted(), format!("pinned {} in {}", visible(&inv.args[1]), visible(&name))),
        Err(e) => fail(store, who, inv, e),
    }
}

fn handle_unpin(inv: &Invocation) -> Outcome {
    run(inv, unpin)
}

fn unpin(who: &Who, store: &Store, inv: &Invocation) -> Outcome {
    let (id, name) = match channel_of(store, who, inv) {
        Ok(found) => found,
        Err(e) => return fail(store, who, inv, e),
    };
    match store.unpin(id, &who.id, &inv.args[1]) {
        Ok(()) => Outcome::ok(inv.dotted(), format!("unpinned {} in {}", visible(&inv.args[1]), visible(&name))),
        Err(e) => fail(store, who, inv, e),
    }
}

fn handle_pins(inv: &Invocation) -> Outcome {
    run(inv, pins)
}

fn pins(who: &Who, store: &Store, inv: &Invocation) -> Outcome {
    let (id, name) = match channel_of(store, who, inv) {
        Ok(found) => found,
        Err(e) => return fail(store, who, inv, e),
    };
    match store.pins(id, &who.id) {
        Ok(refs) => {
            let n = refs.len();
            let data: Value = json!({ "pins": refs });
            Outcome::ok(inv.dotted(), format!("{n} pin{} in {}", if n == 1 { "" } else { "s" }, visible(&name)))
                .with_data(data)
        }
        Err(e) => fail(store, who, inv, e),
    }
}

fn handle_members(inv: &Invocation) -> Outcome {
    run(inv, members)
}

fn members(who: &Who, store: &Store, inv: &Invocation) -> Outcome {
    let (id, name) = match channel_of(store, who, inv) {
        Ok(found) => found,
        Err(e) => return fail(store, who, inv, e),
    };
    match store.members(id, &who.id) {
        Ok(list) => {
            let n = list.len();
            Outcome::ok(inv.dotted(), format!("{n} member{} in {}", if n == 1 { "" } else { "s" }, visible(&name)))
                .with_data(json!({ "members": list }))
        }
        Err(e) => fail(store, who, inv, e),
    }
}

fn handle_dm(inv: &Invocation) -> Outcome {
    run(inv, dm)
}

fn dm(who: &Who, store: &Store, inv: &Invocation) -> Outcome {
    let other = &inv.args[0];
    match store.peer(who, other).and_then(|peer| store.dm(who, &peer)) {
        Ok(id) => Outcome::ok(inv.dotted(), format!("direct channel with {} is id:{id}", visible(other)))
            .with_data(json!({ "id": id, "channel": format!("id:{id}"), "name": other })),
        Err(e) => dm_refusal(inv, who, other, &e),
    }
}

/// A refusal from `dm`. `fail` is not used: it reads `args[0]` as a channel.
fn dm_refusal(inv: &Invocation, who: &Who, other: &str, e: &Error) -> Outcome {
    let cmd = inv.dotted();
    match e {
        Error::NotAllowed if other == who.id => Outcome::refuse(
            cmd,
            RefusalKind::Refused,
            "You cannot open a direct channel with yourself.",
            "a direct channel has two members",
            Fix::Run("aoide channel list".to_string()),
        ),
        Error::NotAllowed => Outcome::refuse(
            cmd,
            RefusalKind::Refused,
            "An agent opens a direct channel only with a person or with its own person's agents.",
            "a direct channel between two people's agents has no person in it",
            Fix::None("ask your person to open it"),
        ),
        _ => refuse_error(inv, &[], Some(other), e),
    }
}

fn handle_search(inv: &Invocation) -> Outcome {
    run(inv, search)
}

fn search(who: &Who, store: &Store, inv: &Invocation) -> Outcome {
    let query = &inv.args[0];
    if query.len() > 256 {
        return Outcome::refuse(
            inv.dotted(),
            RefusalKind::Usage,
            "The query is longer than 256 bytes.",
            "a search takes a short phrase",
            Fix::None("search for a shorter phrase"),
        );
    }
    let before = match int_flag(inv, "before") {
        Ok(before) => before,
        Err(refusal) => return refusal,
    };
    match store.search(&who.id, query, before) {
        Ok((msgs, next)) => {
            let n = msgs.len();
            let plural = if n == 1 { "" } else { "s" };
            let more = next.map(|p| format!(", more with --before {p}")).unwrap_or_default();
            Outcome::ok(inv.dotted(), format!("{n} message{plural} matching{more}"))
                .with_data(json!({ "messages": msgs, "next": next }))
        }
        Err(e) => refuse_error(inv, &[], None, &e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aoide_protocol::audit::Door as D;
    use aoide_protocol::output::Status;
    use std::collections::BTreeMap;

    fn who(id: &str) -> Who {
        Who { id: id.into(), person: id.into(), kind: Kind::Person }
    }

    fn inv(path: &[&str], args: &[&str], flags: &[(&str, &str)]) -> Invocation {
        Invocation {
            path: path.iter().map(|s| s.to_string()).collect(),
            args: args.iter().map(|s| s.to_string()).collect(),
            flags: flags.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<BTreeMap<_, _>>(),
            door: D::Cli,
        }
    }

    /// Ana's `general`, with Bo joined to read and post.
    fn with_general(s: &Store) {
        create(&who("ana"), s, &inv(&["channel", "create"], &["general"], &[])).outcome_ok();
        add(&who("ana"), s, &inv(&["channel", "add"], &["general", "bo"], &[])).outcome_ok();
    }

    trait Check {
        fn status_str(&self) -> &'static str;
        fn message_str(&self) -> &str;
        fn data_len(&self, key: &str) -> usize;
        fn outcome_ok(&self);
    }
    impl Check for Outcome {
        fn status_str(&self) -> &'static str {
            if self.status == Status::Ok { "ok" } else { "error" }
        }
        fn message_str(&self) -> &str {
            &self.message
        }
        fn data_len(&self, key: &str) -> usize {
            self.data.as_ref().and_then(|d| d.get(key)).and_then(Value::as_array).map_or(0, Vec::len)
        }
        fn outcome_ok(&self) {
            assert_eq!(self.status_str(), "ok", "{}", self.message_str());
        }
    }

    fn store() -> Store {
        Store::open_in_memory().unwrap()
    }

    #[test]
    fn list_shows_only_the_channels_the_caller_can_read() {
        let s = store();
        with_general(&s);
        let mine = list(&who("ana"), &s, &inv(&["channel", "list"], &[], &[]));
        assert_eq!(mine.data_len("channels"), 1);
        let outsider = list(&who("cy"), &s, &inv(&["channel", "list"], &[], &[]));
        assert_eq!(outsider.data_len("channels"), 0);
    }

    #[test]
    fn create_makes_the_caller_the_creator_and_refuses_a_taken_name() {
        let s = store();
        create(&who("ana"), &s, &inv(&["channel", "create"], &["general"], &[])).outcome_ok();
        let again = create(&who("bo"), &s, &inv(&["channel", "create"], &["general"], &[]));
        assert_eq!(again.status_str(), "error");
        assert!(again.message_str().contains("already exists"));
    }

    #[test]
    fn add_is_for_the_creator_and_refuses_anyone_else() {
        let s = store();
        create(&who("ana"), &s, &inv(&["channel", "create"], &["general"], &[])).outcome_ok();
        let by_bo = add(&who("bo"), &s, &inv(&["channel", "add"], &["general", "cy"], &[]));
        assert_eq!(by_bo.status_str(), "error");
        let by_ana = add(&who("ana"), &s, &inv(&["channel", "add"], &["general", "cy"], &[("read-only", "true")]));
        by_ana.outcome_ok();
        assert_eq!(s.channels("cy").unwrap().len(), 1, "cy joined");
    }

    #[test]
    fn post_by_a_member_is_stored_and_a_non_member_is_refused() {
        let s = store();
        with_general(&s);
        let ok = post(&who("bo"), &s, &inv(&["channel", "post"], &["general", "hello @ana"], &[]));
        ok.outcome_ok();
        let stranger = post(&who("cy"), &s, &inv(&["channel", "post"], &["general", "hi"], &[]));
        assert_eq!(stranger.status_str(), "error");
        assert!(stranger.message_str().contains("not a member"));
    }

    #[test]
    fn post_to_a_channel_that_does_not_exist_is_refused() {
        let s = store();
        let out = post(&who("ana"), &s, &inv(&["channel", "post"], &["nowhere", "hi"], &[]));
        assert_eq!(out.status_str(), "error");
        assert!(out.message_str().contains("No channel named"));
    }

    #[test]
    fn read_defaults_to_the_cursor_and_reading_moves_nothing() {
        let s = store();
        with_general(&s);
        for text in ["one", "two", "three"] {
            s.post(1, "ana", text, None, None).unwrap();
        }
        seen(&who("bo"), &s, &inv(&["channel", "seen"], &["general", "1"], &[])).outcome_ok();
        let first = read(&who("bo"), &s, &inv(&["channel", "read"], &["general"], &[]));
        assert_eq!(first.data_len("messages"), 2, "reads from the cursor, not from 0");
        let again = read(&who("bo"), &s, &inv(&["channel", "read"], &["general"], &[]));
        assert_eq!(again.data_len("messages"), 2, "a read does not move the cursor");
    }

    #[test]
    fn read_refuses_a_non_member() {
        let s = store();
        with_general(&s);
        let out = read(&who("cy"), &s, &inv(&["channel", "read"], &["general"], &[]));
        assert_eq!(out.status_str(), "error");
    }

    #[test]
    fn unread_lists_others_messages_and_moves_no_cursor() {
        let s = store();
        with_general(&s);
        s.post(1, "ana", "hi", None, None).unwrap();
        s.post(1, "bo", "mine", None, None).unwrap();
        let out = unread(&who("bo"), &s, &inv(&["channel", "unread"], &[], &[]));
        assert_eq!(out.data_len("messages"), 1);
        assert_eq!(s.unread("bo").unwrap().len(), 1, "still unread after the command");
    }

    #[test]
    fn seen_moves_the_cursor_and_a_non_member_is_refused() {
        let s = store();
        with_general(&s);
        s.post(1, "ana", "hi", None, None).unwrap();
        seen(&who("bo"), &s, &inv(&["channel", "seen"], &["general", "1"], &[])).outcome_ok();
        assert_eq!(s.cursor(1, "bo").unwrap(), 1);
        let out = seen(&who("cy"), &s, &inv(&["channel", "seen"], &["general", "1"], &[]));
        assert_eq!(out.status_str(), "error");
    }

    #[test]
    fn wait_with_timeout_zero_returns_at_once_with_what_addresses_the_caller() {
        let s = store();
        with_general(&s);
        s.post(1, "ana", "@bo look", None, None).unwrap();
        let bo = wait(&who("bo"), &s, &inv(&["channel", "wait"], &[], &[("timeout", "0")]));
        assert_eq!(bo.data_len("messages"), 1);
        let ana = wait(&who("ana"), &s, &inv(&["channel", "wait"], &[], &[("timeout", "0")]));
        assert_eq!(ana.data_len("messages"), 0, "nothing addresses ana");
        assert_eq!(ana.status_str(), "ok");
    }

    #[test]
    fn pin_unpin_and_pins_follow_the_pin_rule() {
        let s = store();
        with_general(&s);
        pin(&who("bo"), &s, &inv(&["channel", "pin"], &["general", "42"], &[])).outcome_ok();
        assert_eq!(pins(&who("ana"), &s, &inv(&["channel", "pins"], &["general"], &[])).data_len("pins"), 1);
        unpin(&who("bo"), &s, &inv(&["channel", "unpin"], &["general", "42"], &[])).outcome_ok();
        assert_eq!(pins(&who("ana"), &s, &inv(&["channel", "pins"], &["general"], &[])).data_len("pins"), 0);
        let out = pin(&who("cy"), &s, &inv(&["channel", "pin"], &["general", "1"], &[]));
        assert_eq!(out.status_str(), "error");
    }

    fn refusal_kind(out: &Outcome) -> String {
        out.data.as_ref().and_then(|d| d["refusal"]["kind"].as_str()).unwrap_or("").to_string()
    }

    #[test]
    fn a_usage_refusal_for_an_empty_message_is_a_usage_exit() {
        let s = store();
        with_general(&s);
        let out = post(&who("bo"), &s, &inv(&["channel", "post"], &["general", "   "], &[]));
        assert_eq!(out.status, Status::Usage);
        assert_eq!(refusal_kind(&out), "usage");
    }

    #[test]
    fn a_refused_unknown_channel_suggests_the_closest_name() {
        let s = store();
        with_general(&s);
        let out = post(&who("bo"), &s, &inv(&["channel", "post"], &["genral", "hi"], &[]));
        assert_eq!(out.status, Status::Error);
        assert_eq!(refusal_kind(&out), "refused");
        let why = out.data.as_ref().unwrap()["refusal"]["why"].as_str().unwrap().to_string();
        assert!(why.contains("did you mean `general`"), "{why}");
    }

    #[test]
    fn a_failed_database_error_keeps_its_raw_text_out_of_the_message() {
        let out = refuse_error(
            &inv(&["channel", "post"], &["general", "hi"], &[]),
            &[],
            Some("general"),
            &Error::Db("disk I/O error".into()),
        );
        assert_eq!(refusal_kind(&out), "failed");
        assert!(!out.message.contains("disk I/O"), "{}", out.message);
        assert_eq!(out.data.as_ref().unwrap()["detail"], "disk I/O error");
    }

    #[test]
    fn post_and_read_take_id_n_for_a_dm() {
        let s = store();
        let d = s.dm(&who("ana"), &who("bo")).unwrap();
        let addr = format!("id:{d}");
        post(&who("ana"), &s, &inv(&["channel", "post"], &[addr.as_str(), "hi bo"], &[])).outcome_ok();
        let out = read(&who("bo"), &s, &inv(&["channel", "read"], &[addr.as_str()], &[]));
        out.outcome_ok();
        assert_eq!(out.data_len("messages"), 1);
    }

    #[test]
    fn id_n_for_a_channel_you_are_not_in_is_no_channel_among_yours() {
        let s = store();
        with_general(&s);
        let addr = format!("id:{}", s.channel_id("general").unwrap());
        let stranger = post(&who("cy"), &s, &inv(&["channel", "post"], &[addr.as_str(), "hi"], &[]));
        assert_eq!(stranger.status_str(), "error");
        assert!(stranger.message_str().contains("among yours"), "{}", stranger.message_str());
        assert!(!stranger.message_str().contains("not a member"), "{}", stranger.message_str());
        let absent = post(&who("ana"), &s, &inv(&["channel", "post"], &["id:999"], &[]));
        assert!(absent.message_str().contains("among yours"), "{}", absent.message_str());
    }

    #[test]
    fn id_abc_is_looked_up_as_a_name() {
        let s = store();
        with_general(&s);
        let out = post(&who("ana"), &s, &inv(&["channel", "post"], &["id:abc", "hi"], &[]));
        assert_eq!(out.status_str(), "error");
        assert!(out.message_str().starts_with("No channel named `id:abc`."), "{}", out.message_str());
        assert!(!out.message_str().contains("among yours"), "{}", out.message_str());
    }

    #[test]
    fn create_with_a_colon_is_a_usage_refusal_whose_fix_has_no_colon() {
        let s = store();
        let out = create(&who("ana"), &s, &inv(&["channel", "create"], &["a:b; x|y"], &[]));
        assert_eq!(out.status, Status::Usage);
        assert_eq!(refusal_kind(&out), "usage");
        let fix = &out.data.as_ref().unwrap()["refusal"]["fix"];
        assert!(fix.get("run").is_none(), "a fix that names the caller's text is a sentence: {fix}");
        assert_eq!(fix["none"], "pick a name without a colon");
    }

    #[test]
    fn caller_is_the_agent_under_a_seal_and_the_person_otherwise() {
        let sealed = caller_from(Some(("sess-9".into(), "".into())), "khoa".into());
        assert_eq!(sealed, Who { id: "sess-9".into(), person: "khoa".into(), kind: Kind::Agent });
        let bare = caller_from(None, "khoa".into());
        assert_eq!(bare, Who { id: "khoa".into(), person: "khoa".into(), kind: Kind::Person });
    }

    #[test]
    fn under_a_net_caller_the_caller_is_that_agent_or_that_person() {
        use aoide_protocol::caller::{with_net_caller, Level, NetCaller, NetKind};
        let agent = NetCaller {
            agent: "claude-7".into(),
            person: "ana".into(),
            kind: NetKind::Agent,
            grant: Level::Admin,
            ceiling: Level::Admin,
            clearance: Level::Admin,
        };
        let who = with_net_caller(agent, caller);
        assert_eq!(who, Who { id: "claude-7".into(), person: "ana".into(), kind: Kind::Agent });
        let person = NetCaller {
            agent: "ana".into(),
            person: "ana".into(),
            kind: NetKind::Person,
            grant: Level::ReadOnly,
            ceiling: Level::ReadOnly,
            clearance: Level::Admin,
        };
        let who = with_net_caller(person, caller);
        assert_eq!(who, Who { id: "ana".into(), person: "ana".into(), kind: Kind::Person });
    }

    #[test]
    fn the_os_user_name_comes_from_the_passwd_entry_not_from_the_environment() {
        // SAFETY: `geteuid` takes nothing and cannot fail.
        let Some(PeerUser::Uid(uid)) = own_user() else { panic!("this host has uids") };
        let name = aoide_storage::fs::passwd_name(uid).expect("the euid has a passwd entry");
        assert_eq!(caller_from(None, name.clone()).person, name);
    }

    fn agent(id: &str, person: &str) -> Who {
        Who { id: id.into(), person: person.into(), kind: Kind::Agent }
    }

    #[test]
    fn dm_opens_once_and_returns_the_same_id_from_both_sides() {
        let s = store();
        with_general(&s);
        let from_ana = dm(&who("ana"), &s, &inv(&["channel", "dm"], &["bo"], &[]));
        from_ana.outcome_ok();
        let from_bo = dm(&who("bo"), &s, &inv(&["channel", "dm"], &["ana"], &[]));
        from_bo.outcome_ok();
        let id = |o: &Outcome| o.data.as_ref().unwrap()["id"].as_i64().unwrap();
        assert_eq!(id(&from_ana), id(&from_bo));
        assert_eq!(s.channels("ana").unwrap().iter().filter(|c| c.dm).count(), 1);
    }

    #[test]
    fn dm_refusals_teach_what_why_and_fix() {
        let s = store();
        with_general(&s);
        s.add_member(1, "ana", &agent("ana-bot", "ana"), true, true).unwrap();
        s.add_member(1, "ana", &agent("bo-bot", "bo"), true, true).unwrap();

        let itself = dm(&who("ana"), &s, &inv(&["channel", "dm"], &["ana"], &[]));
        assert_eq!(refusal_kind(&itself), "refused");
        assert!(itself.message_str().contains("with yourself"), "{}", itself.message_str());
        let why = itself.data.as_ref().unwrap()["refusal"]["why"].as_str().unwrap();
        assert_eq!(why, "a direct channel has two members");

        let stranger = dm(&who("ana"), &s, &inv(&["channel", "dm"], &["cy"], &[]));
        assert_eq!(refusal_kind(&stranger), "refused");
        assert!(stranger.message_str().contains("No member `cy`"), "{}", stranger.message_str());
        let fix = &stranger.data.as_ref().unwrap()["refusal"]["fix"];
        assert!(fix.get("run").is_none(), "{fix}");
        assert_eq!(fix["none"], "pick a member of a channel you share, as channel members lists them");

        let agents = dm(&agent("ana-bot", "ana"), &s, &inv(&["channel", "dm"], &["bo-bot"], &[]));
        assert_eq!(refusal_kind(&agents), "refused");
        assert!(agents.message_str().contains("own person's agents"), "{}", agents.message_str());
        let why = agents.data.as_ref().unwrap()["refusal"]["why"].as_str().unwrap();
        assert!(why.contains("no person in it"), "{why}");
    }

    #[test]
    fn members_over_id_n_lists_both_sides_of_a_dm() {
        let s = store();
        let d = s.dm(&who("ana"), &who("bo")).unwrap();
        let addr = format!("id:{d}");
        for caller in ["ana", "bo"] {
            let out = members(&who(caller), &s, &inv(&["channel", "members"], &[addr.as_str()], &[]));
            out.outcome_ok();
            assert_eq!(out.data_len("members"), 2, "{caller} sees both members");
        }
        let stranger = members(&who("cy"), &s, &inv(&["channel", "members"], &[addr.as_str()], &[]));
        assert_eq!(stranger.status_str(), "error");
        assert!(stranger.message_str().contains("among yours"), "{}", stranger.message_str());
    }

    #[test]
    fn search_answers_messages_and_next() {
        let s = store();
        with_general(&s);
        for i in 0..51 {
            s.post(1, "ana", &format!("hit {i}"), None, None).unwrap();
        }
        let out = search(&who("bo"), &s, &inv(&["channel", "search"], &["hit"], &[]));
        out.outcome_ok();
        assert_eq!(out.data_len("messages"), 50);
        assert!(out.data.as_ref().unwrap()["next"].is_i64(), "{:?}", out.data);
        assert!(out.message_str().starts_with("50 messages matching, more with --before "), "{}", out.message_str());
    }

    #[test]
    fn a_query_over_256_bytes_is_a_usage_refusal() {
        let s = store();
        let long = "x".repeat(257);
        let out = search(&who("bo"), &s, &inv(&["channel", "search"], &[long.as_str()], &[]));
        assert_eq!(out.status, Status::Usage);
        assert_eq!(refusal_kind(&out), "usage");
        let edge = "x".repeat(256);
        search(&who("bo"), &s, &inv(&["channel", "search"], &[edge.as_str()], &[])).outcome_ok();
    }

    #[test]
    fn a_before_that_is_not_a_number_is_a_usage_refusal() {
        let s = store();
        let out = search(&who("bo"), &s, &inv(&["channel", "search"], &["hit"], &[("before", "soon")]));
        assert_eq!(out.status, Status::Usage);
        assert_eq!(refusal_kind(&out), "usage");
        assert!(out.message_str().contains("`--before` takes a whole number, not `soon`."), "{}", out.message_str());
        let fix = &out.data.as_ref().unwrap()["refusal"]["fix"];
        assert!(fix.get("run").is_none(), "{fix}");
        assert_eq!(fix["none"], "give the flag a whole number");
    }

    #[test]
    fn a_blank_query_is_refused_by_the_registry() {
        let mut r = aoide_protocol::registry::Registry::new();
        register(&mut r);
        let i = inv(&["channel", "search"], &["  "], &[]);
        let out = r.get(&i.path).expect("channel search is registered").invoke("aoide", &i);
        assert_eq!(out.status, Status::Usage, "{out:?}");
    }

    #[test]
    fn id_takes_digits_only_and_anything_else_is_a_name() {
        let s = store();
        with_general(&s);
        for name in ["id:+5", "id:-1", "id:99999999999999999999", "id: 5", "id:"] {
            let out = post(&who("ana"), &s, &inv(&["channel", "post"], &[name, "hi"], &[]));
            assert_eq!(out.status_str(), "error", "{name}");
            assert!(out.message_str().starts_with(&format!("No channel named `{name}`.")), "{}", out.message_str());
        }
    }

    #[test]
    fn id_with_leading_zeros_addresses_that_channel() {
        let s = store();
        for n in 1..=5 {
            s.create_channel(&who("ana"), &format!("c{n}"), "").unwrap();
        }
        let out = post(&who("ana"), &s, &inv(&["channel", "post"], &["id:05", "hi"], &[]));
        out.outcome_ok();
        assert_eq!(out.data.as_ref().unwrap()["channel"], 5);
    }

    #[test]
    fn a_stored_name_id_n_is_reached_only_by_its_own_id() {
        let dir = std::env::temp_dir().join(format!("aoide-channels-w3abf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("channels.db");
        {
            let s = Store::open(&path).unwrap();
            s.create_channel(&who("ana"), "general", "").unwrap();
        }
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute("INSERT INTO channels (name, topic, dm, creator) VALUES ('id:5', '', 0, 'ana')", [])
            .unwrap();
        let s = Store::open(&path).unwrap();
        let own = s.channel_id("id:5").unwrap();
        assert_ne!(own, 5, "the point is a name that is not its own id");
        s.add_member(own, "ana", &who("bo"), true, true).unwrap();
        let by_name = post(&who("bo"), &s, &inv(&["channel", "post"], &["id:5", "hi"], &[]));
        assert_eq!(by_name.status_str(), "error");
        assert!(by_name.message_str().contains("among yours"), "{}", by_name.message_str());
        let own_addr = format!("id:{own}");
        post(&who("bo"), &s, &inv(&["channel", "post"], &[own_addr.as_str(), "hi"], &[])).outcome_ok();
    }

    /// Digits taken out, so an id and an absent id compare as the same probe.
    fn undigited(out: &Outcome) -> (String, String, String) {
        let strip = |s: &str| s.chars().filter(|c| !c.is_ascii_digit()).collect::<String>();
        (
            format!("{:?}", out.status),
            strip(&out.message),
            strip(&serde_json::to_string(&out.data).unwrap()),
        )
    }

    #[test]
    fn an_id_of_a_channel_you_are_not_in_answers_as_an_absent_id_for_every_command() {
        let s = store();
        with_general(&s);
        let real = format!("id:{}", s.channel_id("general").unwrap());
        let absent = "id:999";
        type Handler = fn(&Who, &Store, &Invocation) -> Outcome;
        let cases: Vec<(&str, Handler, Vec<&str>)> = vec![
            ("add", add as Handler, vec!["dan"]),
            ("post", post as Handler, vec!["hi"]),
            ("read", read as Handler, vec![]),
            ("seen", seen as Handler, vec!["1"]),
            ("pin", pin as Handler, vec!["42"]),
            ("unpin", unpin as Handler, vec!["42"]),
            ("pins", pins as Handler, vec![]),
            ("members", members as Handler, vec![]),
        ];
        for (name, handler, rest) in cases {
            let path = ["channel", name];
            let with = |addr: &str| {
                let mut args = vec![addr];
                args.extend(rest.iter().copied());
                inv(&path, &args, &[])
            };
            let stranger = handler(&who("cy"), &s, &with(real.as_str()));
            let gone = handler(&who("cy"), &s, &with(absent));
            assert_eq!(undigited(&stranger), undigited(&gone), "{name}: a stranger's id must look absent");
            let member = handler(&who("ana"), &s, &with(real.as_str()));
            assert_eq!(member.status_str(), "ok", "{name}: the creator reaches the channel by its id: {}", member.message_str());
        }
    }

    #[test]
    fn add_to_a_dm_by_one_of_its_members_is_refused_and_the_dm_keeps_two() {
        let s = store();
        let d = s.dm(&who("ana"), &who("bo")).unwrap();
        let addr = format!("id:{d}");
        let out = add(&who("ana"), &s, &inv(&["channel", "add"], &[addr.as_str(), "cy"], &[]));
        assert_eq!(out.status_str(), "error");
        assert_eq!(s.members(d, "ana").unwrap().len(), 2);
    }

    #[test]
    fn wait_with_after_answers_messages_and_next() {
        let s = store();
        with_general(&s);
        for text in ["one", "two", "three"] {
            s.post(1, "ana", text, None, None).unwrap();
        }
        let out = wait(&who("bo"), &s, &inv(&["channel", "wait"], &[], &[("after", "1"), ("timeout", "0")]));
        out.outcome_ok();
        assert_eq!(out.data_len("messages"), 2);
        assert_eq!(out.message_str(), "2 messages after position 1");
        assert_eq!(out.data.as_ref().unwrap()["next"].as_i64(), Some(3));
        let empty = wait(&who("bo"), &s, &inv(&["channel", "wait"], &[], &[("after", "3"), ("timeout", "0")]));
        empty.outcome_ok();
        assert_eq!(empty.message_str(), "nothing new within 0 s");
        assert_eq!(empty.data.as_ref().unwrap()["next"].as_i64(), Some(3));
    }

    #[test]
    fn wait_with_an_after_that_is_not_a_number_is_a_usage_refusal_and_never_the_other_mode() {
        let s = store();
        with_general(&s);
        s.post(1, "ana", "@bo look", None, None).unwrap();
        let out = wait(&who("bo"), &s, &inv(&["channel", "wait"], &[], &[("after", "12.5"), ("timeout", "0")]));
        assert_eq!(out.status, Status::Usage);
        assert!(out.data.as_ref().and_then(|d| d.get("messages")).is_none(), "{:?}", out.data);
        assert!(out.message_str().contains("`--after` takes a whole number, not `12.5`."), "{}", out.message_str());
    }

    #[test]
    fn wait_without_after_carries_no_next() {
        let s = store();
        with_general(&s);
        let out = wait(&who("bo"), &s, &inv(&["channel", "wait"], &[], &[("timeout", "0")]));
        out.outcome_ok();
        assert!(out.data.as_ref().unwrap().get("next").is_none(), "{:?}", out.data);
    }

    #[test]
    fn list_carries_next_at_the_top() {
        let s = store();
        with_general(&s);
        s.post(1, "ana", "one", None, None).unwrap();
        s.post(1, "ana", "two", None, None).unwrap();
        let out = list(&who("bo"), &s, &inv(&["channel", "list"], &[], &[]));
        out.outcome_ok();
        assert_eq!(out.data.as_ref().unwrap()["next"].as_i64(), Some(2));
    }

    #[test]
    fn a_reply_that_is_not_a_whole_number_posts_nothing_and_refuses() {
        let s = store();
        with_general(&s);
        let out = post(&who("bo"), &s, &inv(&["channel", "post"], &["general", "hi"], &[("reply", "abc")]));
        assert_eq!(out.status, Status::Usage);
        assert!(out.message_str().contains("`--reply` takes a whole number, not `abc`."), "{}", out.message_str());
        assert!(s.read(1, "ana", 0, 10).unwrap().is_empty());
    }

    #[test]
    fn read_after_and_limit_that_are_not_whole_numbers_refuse() {
        let s = store();
        with_general(&s);
        s.post(1, "ana", "hi", None, None).unwrap();
        let after = read(&who("bo"), &s, &inv(&["channel", "read"], &["general"], &[("after", "abc")]));
        assert_eq!(after.status, Status::Usage);
        assert!(after.message_str().contains("`--after` takes a whole number, not `abc`."), "{}", after.message_str());
        let limit = read(&who("bo"), &s, &inv(&["channel", "read"], &["general"], &[("limit", "2.5")]));
        assert_eq!(limit.status, Status::Usage);
        assert!(limit.message_str().contains("`--limit` takes a whole number, not `2.5`."), "{}", limit.message_str());
    }

    #[test]
    fn seen_with_a_number_that_is_not_one_refuses_and_moves_no_cursor() {
        let s = store();
        with_general(&s);
        s.post(1, "ana", "hi", None, None).unwrap();
        let out = seen(&who("bo"), &s, &inv(&["channel", "seen"], &["general", "abc"], &[]));
        assert_eq!(out.status, Status::Usage);
        assert!(out.message_str().contains("`number` takes a whole number, not `abc`."), "{}", out.message_str());
        assert_eq!(s.cursor(1, "bo").unwrap(), 0);
    }

    #[test]
    fn a_wait_timeout_that_is_not_a_number_refuses() {
        let s = store();
        with_general(&s);
        let out = wait(&who("bo"), &s, &inv(&["channel", "wait"], &[], &[("timeout", "soon")]));
        assert_eq!(out.status, Status::Usage);
        assert!(out.message_str().contains("`--timeout` takes a whole number, not `soon`."), "{}", out.message_str());
    }

    #[test]
    fn a_db_refusal_carries_its_raw_detail_only_outside_a_net_caller() {
        use aoide_protocol::caller::{with_net_caller, Level, NetCaller, NetKind};
        let at = inv(&["channel", "post"], &["general", "hi"], &[]);
        let db = Error::Db("disk I/O error".into());
        let net = NetCaller {
            agent: "claude-7".into(),
            person: "ana".into(),
            kind: NetKind::Agent,
            grant: Level::Admin,
            ceiling: Level::Admin,
            clearance: Level::Admin,
        };
        let under_net = with_net_caller(net, || refuse_error(&at, &[], Some("general"), &db));
        assert!(under_net.data.as_ref().unwrap().get("detail").is_none(), "{:?}", under_net.data);
        let local = refuse_error(&at, &[], Some("general"), &db);
        assert_eq!(local.data.as_ref().unwrap()["detail"], "disk I/O error");
    }
}
