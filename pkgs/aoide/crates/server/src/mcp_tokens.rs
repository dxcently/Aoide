//! The MCP HTTP door's tokens: one per agent or per person, minted by a person
//! and stored as SHA-256 hashes in `<state dir>/mcp-tokens.json` (mode 0600).
//!
//! A token is shown once, at `mcp token add`, and never stored. The file is read
//! on every request, so a removed token stops working on the next request.
//!
//! The same file holds each person's levels: a clearance and an agent ceiling,
//! set by `mcp person set`. A token call's level is computed from the file on
//! every request (`caller_of`), so nothing caches it.

use std::io;
use std::path::{Path, PathBuf};

use aoide_protocol::caller::{Level, NetCaller, NetKind};
use aoide_protocol::output::{Fix, Kind, Outcome};
use aoide_protocol::untrusted::visible;
use aoide_protocol::Invocation;
use aoide_storage::node_store::token_bytes_eq;
use aoide_storage::seal::{hex_encode, sha256};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// The file under the state dir that holds every token's hash.
const FILE: &str = "mcp-tokens.json";

/// One minted token, without its text: what `mcp token list` shows, plus the
/// hash `resolve` compares against.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Token {
    /// The agent id, or the person's own id for a person token.
    pub id: String,
    /// The person the caller acts for. Equals `id` for a person token.
    pub person: String,
    /// `"agent"` or `"person"`.
    pub kind: String,
    /// Lowercase hex SHA-256 of the token's text.
    pub hash: String,
    /// Unix milliseconds at minting.
    pub created: i64,
    /// The most an agent token may do, before its person's limits. Read only
    /// for an agent token; a person token stores the floor.
    #[serde(default = "Level::floor")]
    pub grant: Level,
}

/// A person's limits: what the person may do (`clearance`) and the most any
/// agent acting for them may do (`ceiling`). A person with no record holds the
/// floor for both.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub id: String,
    #[serde(default = "Level::floor")]
    pub clearance: Level,
    #[serde(default = "Level::floor")]
    pub ceiling: Level,
}

/// The whole tokens file: every token and every person record.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct File {
    #[serde(default)]
    pub tokens: Vec<Token>,
    #[serde(default)]
    pub people: Vec<Person>,
}

/// `<state dir>/mcp-tokens.json`.
pub fn path() -> PathBuf {
    aoide_storage::fs::state_dir().join(FILE)
}

/// The whole file. A missing file is empty; an unreadable one, or one with a
/// level the file does not know, is an error.
pub fn load(path: &Path) -> io::Result<File> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice::<File>(&bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(File::default()),
        Err(e) => Err(e),
    }
}

fn save(path: &Path, file: &File) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(file).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    aoide_storage::fs::atomic_write_private(path, &bytes)
}

/// Lowercase hex SHA-256 of a token's text.
pub fn hash_of(token: &str) -> String {
    hex_encode(&sha256(token.as_bytes()))
}

/// Why `mint` wrote nothing.
#[derive(Debug)]
pub enum MintError {
    /// An agent's id is a person's id or a person token's id.
    PersonId,
    Io(io::Error),
}

impl From<io::Error> for MintError {
    fn from(e: io::Error) -> Self {
        MintError::Io(e)
    }
}

/// Mint a token for `id`, replacing any token it already holds. `person` makes
/// an agent token acting for that person with `grant`; `None` makes the
/// person's own token, which holds no grant. Keeps the person records as they
/// are. An agent's id may not be a person's id or a person token's id. Returns
/// the token text: the only time it exists in the clear.
pub fn mint(path: &Path, id: &str, person: Option<&str>, grant: Level, now_ms: i64) -> Result<String, MintError> {
    let mut raw = [0u8; 32];
    aoide_protocol::host_random::fill(&mut raw)?;
    let token = hex_encode(&raw);
    let (kind, person, grant) = match person {
        Some(p) => ("agent", p, grant),
        None => ("person", id, Level::floor()),
    };
    let mut file = load(path)?;
    if kind == "agent" && person_id_taken(&file, id) {
        return Err(MintError::PersonId);
    }
    file.tokens.retain(|t| t.id != id);
    file.tokens.push(Token {
        id: id.to_string(),
        person: person.to_string(),
        kind: kind.to_string(),
        hash: hash_of(&token),
        created: now_ms,
        grant,
    });
    save(path, &file)?;
    Ok(token)
}

/// Whether `id` is a person's record or a person's own token.
fn person_id_taken(file: &File, id: &str) -> bool {
    file.people.iter().any(|p| p.id == id) || file.tokens.iter().any(|t| t.kind == "person" && t.id == id)
}

/// Drop the token `id` holds. `false` when it held none. Keeps the person records.
pub fn remove(path: &Path, id: &str) -> io::Result<bool> {
    let mut file = load(path)?;
    let before = file.tokens.len();
    file.tokens.retain(|t| t.id != id);
    if file.tokens.len() == before {
        return Ok(false);
    }
    save(path, &file)?;
    Ok(true)
}

/// Set `id`'s clearance and agent ceiling. Keeps the tokens.
pub fn set_person(path: &Path, id: &str, clearance: Level, ceiling: Level) -> io::Result<()> {
    let mut file = load(path)?;
    file.people.retain(|p| p.id != id);
    file.people.push(Person { id: id.to_string(), clearance, ceiling });
    save(path, &file)
}

/// The identity a token acts as, with the person's limits. Two records for one
/// person (a hand edit) resolve to the lower of each limit; no record gives the floor.
pub fn caller_of(file: &File, token: &Token) -> NetCaller {
    let kind = if token.kind == "person" { NetKind::Person } else { NetKind::Agent };
    let (clearance, ceiling) = file
        .people
        .iter()
        .filter(|p| p.id == token.person)
        .fold(None, |acc: Option<(Level, Level)>, p| match acc {
            None => Some((p.clearance, p.ceiling)),
            Some((c, k)) => Some((c.min(p.clearance), k.min(p.ceiling))),
        })
        .unwrap_or((Level::floor(), Level::floor()));
    NetCaller {
        agent: token.id.clone(),
        person: token.person.clone(),
        kind,
        grant: token.grant,
        ceiling,
        clearance,
    }
}

/// The caller `presented` names, if a token holds its hash. One load per
/// request. Every stored hash is compared, with no early exit, so the time
/// taken does not say which one matched.
pub fn resolve(path: &Path, presented: &str) -> io::Result<Option<NetCaller>> {
    let file = load(path)?;
    let want = hash_of(presented);
    let mut found = None;
    for t in &file.tokens {
        if token_bytes_eq(&t.hash, &want) && found.is_none() {
            found = Some(t.clone());
        }
    }
    Ok(found.map(|t| caller_of(&file, &t)))
}

/// The caller a session's token acts as now: the token with this id AND this hash.
/// A session holds the id and the hash it was opened with, so a removed or
/// re-minted token matches nothing.
pub fn resolve_held(path: &Path, id: &str, hash: &str) -> io::Result<Option<NetCaller>> {
    let file = load(path)?;
    Ok(file.tokens.iter().find(|t| t.id == id && token_bytes_eq(&t.hash, hash)).map(|t| caller_of(&file, t)))
}

/// Who is asking to mint or remove a token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caller {
    Person,
    AgentSession,
    /// aoided is not answering, so a sealed session cannot be ruled out.
    Unknown,
}

/// Only a person mints or removes a token. An agent session is refused, and so
/// is any caller this process cannot check: the guard fails closed.
pub fn refuse_unless_person(command: &str, seen: Caller) -> Option<Outcome> {
    match seen {
        Caller::Person => None,
        Caller::AgentSession => Some(Outcome::refuse(
            command,
            Kind::Refused,
            "an agent session cannot change MCP tokens or levels",
            "only a person mints or removes a token or sets a level",
            Fix::None("run it from your own shell, outside any conducted session"),
        )),
        Caller::Unknown => Some(Outcome::refuse(
            command,
            Kind::Refused,
            "cannot tell whether a person is calling",
            "aoided is not answering, so this session cannot be checked",
            Fix::None("start aoided, then run it again from your own shell"),
        )),
    }
}

/// The caller as this process can see it: `Unknown` without aoided's seal key,
/// an agent session when a sealed ancestor is found, else a person.
fn seen_caller() -> Caller {
    if aoide_storage::attest::daemon_seal_pubkey_hex().is_none() {
        return Caller::Unknown;
    }
    if aoide_storage::attest::attested_caller(std::process::id() as i32).is_some() {
        Caller::AgentSession
    } else {
        Caller::Person
    }
}

/// `--person` given as the empty string is refused: an agent's token names the
/// person it acts for, so an empty name is no name.
pub fn refuse_empty_person(command: &str, person: Option<&str>) -> Option<Outcome> {
    (person == Some("")).then(|| {
        Outcome::refuse(
            command,
            Kind::Usage,
            "`--person` is empty",
            "an agent's token names the person it acts for",
            Fix::Run("aoide mcp token add <id> --person <person>".to_string()),
        )
    })
}

/// `--grant` belongs to an agent token: a person's own token acts at the
/// person's clearance, so a grant with no `--person` is refused.
pub(crate) fn refuse_grant_without_person(command: &str, person: Option<&str>, grant: Option<&str>) -> Option<Outcome> {
    (person.is_none() && grant.is_some()).then(|| {
        Outcome::refuse(
            command,
            Kind::Usage,
            "`--grant` is for an agent token",
            "a person's own token acts at the person's clearance",
            Fix::Run("aoide mcp person set <id> --clearance <level> --ceiling <level>".to_string()),
        )
    })
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn io_refusal(command: &str, what: &str, e: &io::Error) -> Outcome {
    let fix = if e.kind() == io::ErrorKind::InvalidData {
        "the token file is not valid; repair it by hand or move it away"
    } else {
        "check that the state directory is writable"
    };
    Outcome::refuse(
        command,
        Kind::Failed,
        what,
        format!("the token file could not be written or read: {}", e.kind()),
        Fix::None(fix),
    )
    .with_fields(json!({ "detail": e.to_string() }))
}

pub(crate) fn handle_add(inv: &Invocation) -> Outcome {
    add_in(&path(), inv, seen_caller())
}

/// `mcp token add` over the tokens file at `path`, for a caller seen as `seen`.
fn add_in(path: &Path, inv: &Invocation, seen: Caller) -> Outcome {
    let cmd = inv.dotted();
    if let Some(refusal) = refuse_unless_person(&cmd, seen) {
        return refusal;
    }
    let id = inv.args.first().map(String::as_str).unwrap_or_default();
    let person = inv.flags.get("person").map(String::as_str);
    if let Some(refusal) = refuse_empty_person(&cmd, person) {
        return refusal;
    }
    let grant_flag = inv.flags.get("grant").map(String::as_str);
    if let Some(refusal) = refuse_grant_without_person(&cmd, person, grant_flag) {
        return refusal;
    }
    let grant = grant_flag.and_then(Level::parse).unwrap_or_else(Level::floor);
    match mint(path, id, person, grant, now_ms()) {
        Ok(token) => {
            let (kind, person) = match person {
                Some(p) => ("agent", p),
                None => ("person", id),
            };
            if kind == "person" {
                let message = format!("token for {id}: {token} (shown once; store it now)");
                return Outcome::ok(&cmd, message).with_data(json!({ "id": id, "person": person, "kind": kind, "token": token }));
            }
            let message = format!("token for {id}, grant {}: {token} (shown once; store it now)", grant.as_str());
            Outcome::ok(&cmd, message)
                .with_data(json!({ "id": id, "person": person, "kind": kind, "token": token, "grant": grant.as_str() }))
        }
        Err(MintError::PersonId) => Outcome::refuse(
            &cmd,
            Kind::Usage,
            format!("`{}` is a person's id, so it cannot name an agent's token.", visible(id)),
            "an agent's token id cannot be a person's id or a person's token id",
            Fix::None("pick an agent id that no person holds"),
        ),
        Err(MintError::Io(e)) => io_refusal(&cmd, "could not mint the token", &e),
    }
}

pub(crate) fn handle_list(inv: &Invocation) -> Outcome {
    let cmd = inv.dotted();
    match load(&path()) {
        Ok(file) => {
            let rows: Vec<serde_json::Value> = file
                .tokens
                .iter()
                .map(|t| {
                    let level = caller_of(&file, t).level().as_str();
                    let mut row = json!({ "id": t.id, "person": t.person, "kind": t.kind, "created": t.created, "level": level });
                    if t.kind != "person" {
                        row["grant"] = json!(t.grant.as_str());
                    }
                    row
                })
                .collect();
            let people: Vec<serde_json::Value> = file
                .people
                .iter()
                .map(|p| json!({ "id": p.id, "clearance": p.clearance.as_str(), "ceiling": p.ceiling.as_str() }))
                .collect();
            Outcome::ok(&cmd, format!("{} token(s), {} person record(s)", file.tokens.len(), file.people.len()))
                .with_data(json!({ "tokens": rows, "people": people }))
        }
        Err(e) => io_refusal(&cmd, "could not read the tokens", &e),
    }
}

pub(crate) fn handle_remove(inv: &Invocation) -> Outcome {
    remove_in(&path(), inv, seen_caller())
}

/// `mcp token remove` over the tokens file at `path`, for a caller seen as `seen`.
fn remove_in(path: &Path, inv: &Invocation, seen: Caller) -> Outcome {
    let cmd = inv.dotted();
    if let Some(refusal) = refuse_unless_person(&cmd, seen) {
        return refusal;
    }
    let id = inv.args.first().map(String::as_str).unwrap_or_default();
    match remove(path, id) {
        Ok(true) => Outcome::ok(&cmd, format!("removed the token for {id}")),
        Ok(false) => Outcome::refuse(
            &cmd,
            Kind::Refused,
            format!("No MCP token for `{id}`."),
            "that id holds no token",
            Fix::Run("aoide mcp token list".to_string()),
        ),
        Err(e) => io_refusal(&cmd, "could not remove the token", &e),
    }
}

pub(crate) fn handle_person_set(inv: &Invocation) -> Outcome {
    person_set_in(&path(), inv, seen_caller())
}

/// `mcp person set` over the tokens file at `path`, for a caller seen as `seen`.
fn person_set_in(path: &Path, inv: &Invocation, seen: Caller) -> Outcome {
    let cmd = inv.dotted();
    if let Some(refusal) = refuse_unless_person(&cmd, seen) {
        return refusal;
    }
    let id = inv.args.first().map(String::as_str).unwrap_or_default();
    // The registry checked both values against `Level::NAMES`; the floor is the fail-closed fallback.
    let level = |flag: &str| inv.flags.get(flag).and_then(|v| Level::parse(v)).unwrap_or_else(Level::floor);
    let (clearance, ceiling) = (level("clearance"), level("ceiling"));
    match set_person(path, id, clearance, ceiling) {
        Ok(()) => Outcome::ok(&cmd, format!("{id}: clearance {}, agent ceiling {}", clearance.as_str(), ceiling.as_str()))
            .with_data(json!({ "id": id, "clearance": clearance.as_str(), "ceiling": ceiling.as_str() })),
        Err(e) => io_refusal(&cmd, "could not set the person's levels", &e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aoide_protocol::output::Status;

    fn tmp(tag: &str) -> PathBuf {
        let dir = aoide_test_support::unique_tmp(&format!("mcp-tokens-{tag}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(FILE)
    }

    #[test]
    fn add_list_and_remove_round_trip() {
        let p = tmp("round");
        let token = mint(&p, "claude-7", Some("ana"), Level::Member, 1).unwrap();
        assert_eq!(token.len(), 64, "32 random bytes as hex");
        let file = load(&p).unwrap();
        assert_eq!(file.tokens.len(), 1);
        let t = &file.tokens[0];
        assert_eq!((t.id.as_str(), t.person.as_str(), t.kind.as_str(), t.grant), ("claude-7", "ana", "agent", Level::Member));
        assert_eq!(resolve(&p, &token).unwrap().map(|c| c.agent), Some("claude-7".to_string()));
        assert!(resolve(&p, "not-the-token").unwrap().is_none());
        assert!(remove(&p, "claude-7").unwrap());
        assert!(resolve(&p, &token).unwrap().is_none(), "a removed token authenticates nothing");
        assert!(!remove(&p, "claude-7").unwrap(), "removing twice reports nothing held");
    }

    #[test]
    fn the_file_holds_no_token_text() {
        let p = tmp("hash-only");
        let token = mint(&p, "claude-7", Some("ana"), Level::Admin, 1).unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(!text.contains(&token), "the token text never reaches the file");
        assert!(text.contains(&hash_of(&token)), "its hash does");
    }

    #[test]
    fn add_for_an_existing_id_replaces_the_token() {
        let p = tmp("replace");
        let first = mint(&p, "claude-7", Some("ana"), Level::Admin, 1).unwrap();
        let second = mint(&p, "claude-7", Some("bo"), Level::Admin, 2).unwrap();
        assert_ne!(first, second);
        assert!(resolve(&p, &first).unwrap().is_none(), "the old token dies");
        let now = resolve(&p, &second).unwrap().expect("the new token works");
        assert_eq!(now.person, "bo");
        assert_eq!(load(&p).unwrap().tokens.len(), 1, "one token per id");
    }

    #[test]
    fn a_person_token_is_its_own_id_and_round_trips() {
        let p = tmp("person");
        let token = mint(&p, "ana", None, Level::Admin, 1).unwrap();
        let held = resolve(&p, &token).unwrap().expect("the person's token works");
        assert_eq!((held.agent.as_str(), held.person.as_str(), held.kind), ("ana", "ana", NetKind::Person));
        assert_eq!(load(&p).unwrap().tokens[0].grant, Level::floor(), "a person token holds no grant");
    }

    #[test]
    fn mint_keeps_people_and_set_person_keeps_tokens() {
        let p = tmp("keeps");
        set_person(&p, "ana", Level::Admin, Level::Member).unwrap();
        mint(&p, "claude-7", Some("ana"), Level::Admin, 1).unwrap();
        assert_eq!(load(&p).unwrap().people.len(), 1, "mint keeps the person records");
        set_person(&p, "ana", Level::Member, Level::Member).unwrap();
        let file = load(&p).unwrap();
        assert_eq!(file.tokens.len(), 1, "set_person keeps the tokens");
        assert_eq!(file.people, vec![Person { id: "ana".into(), clearance: Level::Member, ceiling: Level::Member }]);
    }

    #[test]
    fn a_file_without_levels_reads_as_read_only() {
        let p = tmp("old-shape");
        let hash = hash_of("old-token");
        std::fs::write(
            &p,
            format!(r#"{{"tokens":[{{"id":"claude-7","person":"ana","kind":"agent","hash":"{hash}","created":1}}]}}"#),
        )
        .unwrap();
        let caller = resolve(&p, "old-token").unwrap().expect("an old token still resolves");
        assert_eq!(caller.level(), Level::ReadOnly, "no grant, no person record: read-only");
    }

    #[test]
    fn an_unknown_level_fails_the_load() {
        let p = tmp("bad-level");
        std::fs::write(&p, r#"{"tokens":[],"people":[{"id":"ana","clearance":"owner","ceiling":"admin"}]}"#).unwrap();
        let e = load(&p).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData, "{e}");
        assert!(resolve(&p, "anything").is_err(), "the door answers 401 on this");
    }

    #[test]
    fn resolve_joins_the_token_to_its_person() {
        let p = tmp("join");
        set_person(&p, "ana", Level::Admin, Level::Member).unwrap();
        let token = mint(&p, "claude-7", Some("ana"), Level::Admin, 1).unwrap();
        let c = resolve(&p, &token).unwrap().unwrap();
        assert_eq!((c.grant, c.ceiling, c.clearance), (Level::Admin, Level::Member, Level::Admin));
        assert_eq!(c.level(), Level::Member, "the ceiling binds");
    }

    #[test]
    fn two_records_for_one_person_resolve_to_the_lowest() {
        let file = File {
            tokens: vec![Token {
                id: "claude-7".into(),
                person: "ana".into(),
                kind: "agent".into(),
                hash: String::new(),
                created: 1,
                grant: Level::Admin,
            }],
            people: vec![
                Person { id: "ana".into(), clearance: Level::Admin, ceiling: Level::Admin },
                Person { id: "ana".into(), clearance: Level::Member, ceiling: Level::ReadOnly },
            ],
        };
        let c = caller_of(&file, &file.tokens[0]);
        assert_eq!((c.ceiling, c.clearance), (Level::ReadOnly, Level::Member));
    }

    #[test]
    fn resolve_held_needs_the_id_and_the_hash() {
        let p = tmp("held");
        let token = mint(&p, "claude-7", Some("ana"), Level::Member, 1).unwrap();
        let hash = hash_of(&token);
        assert_eq!(resolve_held(&p, "claude-7", &hash).unwrap().map(|c| c.person), Some("ana".to_string()));
        assert!(resolve_held(&p, "claude-7", &hash_of("other")).unwrap().is_none(), "a hash alone of another token");
        assert!(resolve_held(&p, "claude-8", &hash).unwrap().is_none(), "an id alone of another token");
        mint(&p, "claude-7", Some("ana"), Level::Member, 2).unwrap();
        assert!(resolve_held(&p, "claude-7", &hash).unwrap().is_none(), "a re-minted token ends the old hold");
    }

    #[test]
    fn an_agent_token_id_cannot_be_a_person_or_a_person_token_id() {
        let p = tmp("person-id");
        set_person(&p, "ana", Level::Admin, Level::Member).unwrap();
        mint(&p, "cy", None, Level::floor(), 1).unwrap();
        let before = std::fs::read(&p).unwrap();
        assert!(matches!(mint(&p, "ana", Some("bo"), Level::Member, 2), Err(MintError::PersonId)));
        assert!(matches!(mint(&p, "cy", Some("bo"), Level::Member, 2), Err(MintError::PersonId)));
        assert_eq!(std::fs::read(&p).unwrap(), before, "a refused mint writes nothing");
        assert!(mint(&p, "claude-9", Some("ana"), Level::Member, 3).is_ok(), "a fresh id still mints");
    }

    #[test]
    fn a_grant_without_person_is_a_usage_refusal() {
        let refused = refuse_grant_without_person("mcp.token.add", None, Some("member")).expect("a grant with no --person is refused");
        assert_eq!(refused.status, aoide_protocol::output::Status::Usage, "{refused:?}");
        assert!(refused.message.contains("`--grant` is for an agent token"), "{}", refused.message);
        assert!(refuse_grant_without_person("mcp.token.add", Some("ana"), Some("member")).is_none());
        assert!(refuse_grant_without_person("mcp.token.add", None, None).is_none());
    }

    fn inv(path: &[&str], args: &[&str], flags: &[(&str, &str)]) -> Invocation {
        Invocation {
            path: path.iter().map(|s| s.to_string()).collect(),
            args: args.iter().map(|s| s.to_string()).collect(),
            flags: flags.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            door: aoide_protocol::Door::Cli,
        }
    }

    const ADD: &[&str] = &["mcp", "token", "add"];
    const REMOVE: &[&str] = &["mcp", "token", "remove"];
    const PERSON_SET: &[&str] = &["mcp", "person", "set"];

    #[test]
    fn add_with_a_person_and_no_grant_stores_read_only() {
        let p = tmp("add-default");
        let out = add_in(&p, &inv(ADD, &["claude-7"], &[("person", "ana")]), Caller::Person);
        assert_eq!(out.status, Status::Ok, "{out:?}");
        assert_eq!(load(&p).unwrap().tokens[0].grant, Level::ReadOnly);
    }

    #[test]
    fn add_with_a_grant_stores_that_grant() {
        let p = tmp("add-grant");
        let out = add_in(&p, &inv(ADD, &["claude-7"], &[("person", "ana"), ("grant", "member")]), Caller::Person);
        assert_eq!(out.status, Status::Ok, "{out:?}");
        assert_eq!(load(&p).unwrap().tokens[0].grant, Level::Member);
    }

    #[test]
    fn add_from_an_agent_session_or_an_unknown_caller_refuses_and_writes_nothing() {
        for seen in [Caller::AgentSession, Caller::Unknown] {
            let p = tmp("add-refused");
            let out = add_in(&p, &inv(ADD, &["claude-7"], &[("person", "ana")]), seen);
            assert_eq!(out.status, Status::Error, "{seen:?}: {out:?}");
            assert!(!p.exists(), "{seen:?}: a refused add writes no file");
        }
    }

    #[test]
    fn remove_from_an_agent_session_or_an_unknown_caller_refuses_and_writes_nothing() {
        for seen in [Caller::AgentSession, Caller::Unknown] {
            let p = tmp("remove-refused");
            mint(&p, "claude-7", Some("ana"), Level::Member, 1).unwrap();
            let before = std::fs::read(&p).unwrap();
            let out = remove_in(&p, &inv(REMOVE, &["claude-7"], &[]), seen);
            assert_eq!(out.status, Status::Error, "{seen:?}: {out:?}");
            assert_eq!(std::fs::read(&p).unwrap(), before, "{seen:?}: a refused remove writes nothing");
        }
    }

    #[test]
    fn person_set_stores_clearance_as_clearance_and_ceiling_as_ceiling() {
        let p = tmp("person-set");
        let flags = [("clearance", "member"), ("ceiling", "read-only")];
        let out = person_set_in(&p, &inv(PERSON_SET, &["ana"], &flags), Caller::Person);
        assert_eq!(out.status, Status::Ok, "{out:?}");
        assert_eq!(
            load(&p).unwrap().people,
            vec![Person { id: "ana".into(), clearance: Level::Member, ceiling: Level::ReadOnly }]
        );
    }

    #[test]
    fn remove_keeps_the_people_list() {
        let p = tmp("remove-people");
        set_person(&p, "ana", Level::Admin, Level::Member).unwrap();
        mint(&p, "claude-7", Some("ana"), Level::Admin, 1).unwrap();
        let out = remove_in(&p, &inv(REMOVE, &["claude-7"], &[]), Caller::Person);
        assert_eq!(out.status, Status::Ok, "{out:?}");
        let file = load(&p).unwrap();
        assert!(file.tokens.is_empty(), "the token is gone");
        assert_eq!(file.people, vec![Person { id: "ana".into(), clearance: Level::Admin, ceiling: Level::Member }]);
    }

    #[test]
    fn person_set_from_an_unchecked_session_is_refused_and_writes_nothing() {
        let p = tmp("person-set-unknown");
        let flags = [("clearance", "admin"), ("ceiling", "admin")];
        let out = person_set_in(&p, &inv(PERSON_SET, &["ana"], &flags), Caller::Unknown);
        assert_eq!(out.status, Status::Error, "{out:?}");
        assert!(!p.exists(), "a refused set writes no file");
    }

    #[test]
    fn the_mint_guard_admits_a_person_and_refuses_an_agent_session_or_an_unknown_caller() {
        assert!(refuse_unless_person("mcp.token.add", Caller::Person).is_none());
        let agent = refuse_unless_person("mcp.token.add", Caller::AgentSession).expect("an agent session is refused");
        assert_eq!(agent.status, aoide_protocol::output::Status::Error, "{agent:?}");
        assert!(agent.message.contains("cannot change MCP tokens"), "{}", agent.message);
        let unknown = refuse_unless_person("mcp.token.add", Caller::Unknown).expect("an unknown caller is refused");
        assert_eq!(unknown.status, aoide_protocol::output::Status::Error, "{unknown:?}");
        assert!(unknown.message.contains("cannot tell whether a person is calling"), "{}", unknown.message);
    }

    #[test]
    fn an_empty_person_is_a_usage_refusal_and_an_absent_one_is_not() {
        let refused = refuse_empty_person("mcp.token.add", Some("")).expect("an empty --person is refused");
        assert_eq!(refused.status, aoide_protocol::output::Status::Usage, "{refused:?}");
        assert!(refused.message.contains("`--person` is empty"), "{}", refused.message);
        assert!(refuse_empty_person("mcp.token.add", Some("ana")).is_none());
        assert!(refuse_empty_person("mcp.token.add", None).is_none());
    }

    /// An empty id is refused by the registry's own `required` check, before any
    /// handler runs, so it is never minted.
    #[test]
    fn an_empty_id_is_refused_by_the_registry_before_the_handler() {
        let mut r = aoide_protocol::registry::Registry::new();
        crate::commands::register_mcp_tokens(&mut r);
        let inv = Invocation {
            path: vec!["mcp".into(), "token".into(), "add".into()],
            args: vec![String::new()],
            flags: Default::default(),
            door: aoide_protocol::Door::Cli,
        };
        let out = r.get(&inv.path).unwrap().invoke("aoide", &inv);
        assert_eq!(out.status, aoide_protocol::output::Status::Usage, "{out:?}");
    }
}
