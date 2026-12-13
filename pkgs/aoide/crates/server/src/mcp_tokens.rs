//! The MCP HTTP door's tokens: one per agent or per person, minted by a person
//! and stored as SHA-256 hashes in `<state dir>/mcp-tokens.json` (mode 0600).
//!
//! A token is shown once, at `mcp token add`, and never stored. The file is read
//! on every request, so a removed token stops working on the next request.

use std::io;
use std::path::{Path, PathBuf};

use aoide_protocol::output::{Fix, Kind, Outcome};
use aoide_protocol::Invocation;
use aoide_storage::node_store::token_bytes_eq;
use aoide_storage::seal::{hex_encode, sha256};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// The file under the state dir that holds every token's hash.
const FILE: &str = "mcp-tokens.json";

/// One minted token, without its text: what `mcp token list` shows, plus the
/// hash `authenticate` compares against.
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
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    tokens: Vec<Token>,
}

/// `<state dir>/mcp-tokens.json`.
pub fn path() -> PathBuf {
    aoide_storage::fs::state_dir().join(FILE)
}

/// Every stored token. A missing file is an empty list; an unreadable one is an error.
pub fn load(path: &Path) -> io::Result<Vec<Token>> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice::<File>(&bytes)
            .map(|f| f.tokens)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

fn save(path: &Path, tokens: Vec<Token>) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(&File { tokens }).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    aoide_storage::fs::atomic_write_private(path, &bytes)
}

/// Lowercase hex SHA-256 of a token's text.
pub fn hash_of(token: &str) -> String {
    hex_encode(&sha256(token.as_bytes()))
}

/// Mint a token for `id`, replacing any token it already holds. `person` makes
/// an agent token acting for that person; `None` makes the person's own token.
/// Returns the token text: the only time it exists in the clear.
pub fn mint(path: &Path, id: &str, person: Option<&str>, now_ms: i64) -> io::Result<String> {
    let mut raw = [0u8; 32];
    aoide_protocol::host_random::fill(&mut raw)?;
    let token = hex_encode(&raw);
    let (kind, person) = match person {
        Some(p) => ("agent", p),
        None => ("person", id),
    };
    let mut tokens = load(path)?;
    tokens.retain(|t| t.id != id);
    tokens.push(Token {
        id: id.to_string(),
        person: person.to_string(),
        kind: kind.to_string(),
        hash: hash_of(&token),
        created: now_ms,
    });
    save(path, tokens)?;
    Ok(token)
}

/// Drop the token `id` holds. `false` when it held none.
pub fn remove(path: &Path, id: &str) -> io::Result<bool> {
    let mut tokens = load(path)?;
    let before = tokens.len();
    tokens.retain(|t| t.id != id);
    if tokens.len() == before {
        return Ok(false);
    }
    save(path, tokens)?;
    Ok(true)
}

/// The token whose hash matches `presented`, if any. Every stored hash is
/// compared, with no early exit, so the time taken does not say which one matched.
pub fn authenticate(path: &Path, presented: &str) -> io::Result<Option<Token>> {
    let want = hash_of(presented);
    let mut found = None;
    for t in load(path)? {
        if token_bytes_eq(&t.hash, &want) && found.is_none() {
            found = Some(t);
        }
    }
    Ok(found)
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
            "an agent session cannot change MCP tokens",
            "only a person mints or removes a token",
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

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn io_refusal(command: &str, what: &str, e: &io::Error) -> Outcome {
    Outcome::refuse(
        command,
        Kind::Failed,
        what,
        format!("the token file could not be written or read: {}", e.kind()),
        Fix::None("check that the state directory is writable"),
    )
    .with_fields(json!({ "detail": e.to_string() }))
}

pub(crate) fn handle_add(inv: &Invocation) -> Outcome {
    let cmd = inv.dotted();
    if let Some(refusal) = refuse_unless_person(&cmd, seen_caller()) {
        return refusal;
    }
    let id = inv.args.first().map(String::as_str).unwrap_or_default();
    let person = inv.flags.get("person").map(String::as_str);
    if let Some(refusal) = refuse_empty_person(&cmd, person) {
        return refusal;
    }
    match mint(&path(), id, person, now_ms()) {
        Ok(token) => {
            let (kind, person) = match person {
                Some(p) => ("agent", p),
                None => ("person", id),
            };
            Outcome::ok(&cmd, format!("token for {id}: {token} (shown once; store it now)")).with_data(json!({
                "id": id, "person": person, "kind": kind, "token": token,
            }))
        }
        Err(e) => io_refusal(&cmd, "could not mint the token", &e),
    }
}

pub(crate) fn handle_list(inv: &Invocation) -> Outcome {
    match load(&path()) {
        Ok(tokens) => {
            let rows: Vec<serde_json::Value> = tokens
                .iter()
                .map(|t| json!({ "id": t.id, "person": t.person, "kind": t.kind, "created": t.created }))
                .collect();
            Outcome::ok(inv.dotted(), format!("{} token(s)", tokens.len())).with_data(json!({ "tokens": rows }))
        }
        Err(e) => io_refusal(&inv.dotted(), "could not read the tokens", &e),
    }
}

pub(crate) fn handle_remove(inv: &Invocation) -> Outcome {
    let cmd = inv.dotted();
    if let Some(refusal) = refuse_unless_person(&cmd, seen_caller()) {
        return refusal;
    }
    let id = inv.args.first().map(String::as_str).unwrap_or_default();
    match remove(&path(), id) {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let dir = aoide_test_support::unique_tmp(&format!("mcp-tokens-{tag}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(FILE)
    }

    #[test]
    fn add_list_and_remove_round_trip() {
        let p = tmp("round");
        let token = mint(&p, "claude-7", Some("ana"), 1).unwrap();
        assert_eq!(token.len(), 64, "32 random bytes as hex");
        let all = load(&p).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!((all[0].id.as_str(), all[0].person.as_str(), all[0].kind.as_str()), ("claude-7", "ana", "agent"));
        assert_eq!(authenticate(&p, &token).unwrap().map(|t| t.id), Some("claude-7".to_string()));
        assert!(authenticate(&p, "not-the-token").unwrap().is_none());
        assert!(remove(&p, "claude-7").unwrap());
        assert!(authenticate(&p, &token).unwrap().is_none(), "a removed token authenticates nothing");
        assert!(!remove(&p, "claude-7").unwrap(), "removing twice reports nothing held");
    }

    #[test]
    fn the_file_holds_no_token_text() {
        let p = tmp("hash-only");
        let token = mint(&p, "claude-7", Some("ana"), 1).unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(!text.contains(&token), "the token text never reaches the file");
        assert!(text.contains(&hash_of(&token)), "its hash does");
    }

    #[test]
    fn add_for_an_existing_id_replaces_the_token() {
        let p = tmp("replace");
        let first = mint(&p, "claude-7", Some("ana"), 1).unwrap();
        let second = mint(&p, "claude-7", Some("bo"), 2).unwrap();
        assert_ne!(first, second);
        assert!(authenticate(&p, &first).unwrap().is_none(), "the old token dies");
        let now = authenticate(&p, &second).unwrap().expect("the new token works");
        assert_eq!(now.person, "bo");
        assert_eq!(load(&p).unwrap().len(), 1, "one token per id");
    }

    #[test]
    fn a_person_token_is_its_own_id_and_round_trips() {
        let p = tmp("person");
        let token = mint(&p, "ana", None, 1).unwrap();
        let held = authenticate(&p, &token).unwrap().expect("the person's token works");
        assert_eq!((held.id.as_str(), held.person.as_str(), held.kind.as_str()), ("ana", "ana", "person"));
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
