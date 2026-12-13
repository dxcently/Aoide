//! `send` — the gated injection door — and the hook door (`session hook`)
//! that maps Claude-Code hook payloads onto the session/
//! sub-agent commands. The one place untrusted agent-bound text and untrusted
//! hook JSON both land, so every outcome is audited and a hook payload never
//! propagates as anything but data.
//!
//! **The gate's sender identity (LANE IDENTITY P-ID2, `docs/architecture/
//! CONTRACTS.md`'s identity section).** `sender_is_parent`/
//! `siblings_share_live_parent` key on a KERNEL-ATTESTED sender session —
//! never `AOIDE_SESSION_ID` (removed from every gate predicate; it remains
//! only as ATTRIBUTION, `resolve_sender`'s own doc). `deliver_local`
//! resolves that identity by walking THIS `aoide send` process's OWN real
//! `/proc` ancestry (`std::process::id()` — as unforgeable a kernel fact as
//! a peercred read of the same real process would be, since neither can
//! lie about the SAME real pid) to find a session whose sealed
//! `(pid, pidStarttime)` matches an ancestor AND whose seal verifies
//! against the daemon's LIVE public key (`real_attested_sender`'s own
//! doc — never cached, never read from a file). **Why the gate did NOT
//! move onto the per-session socket's accept side wholesale**, even though
//! that IS where `SO_PEERCRED` gets read (`graph/conduct.rs`): the socket
//! carries raw injected BYTES with no envelope, so `--yes`/the global
//! autogate switch (argv/env-only signals) cannot be told apart from an
//! ordinary send at the receiving end without inventing a wire protocol,
//! which this phase does not do. Peercred earns its keep at the accept
//! side for a narrower, complementary property instead: refusing a
//! connection that originates from within the TARGET's own session
//! subtree, unconditionally — the un-bypassable replacement for the OLD
//! client-side self-send guard this file used to carry (removed; see
//! `deliver_local`'s own comment on exactly why removing it is sound).
//!
//! **The MCP door is attested the same way.** `aoide mcp serve --stdio`
//! dispatches in its own process, so the process whose ancestry is walked is
//! the MCP server, and a server launched under a sealed session earns that
//! session's parent and sibling rules and delivers. It never earns `--yes`, the
//! autogate switch or an approval: an MCP caller has none of them, and a send
//! with no sealed ancestor, or to a session the sealed one has no rule for,
//! parks. The A2A door runs inside aoided with no sealed ancestor and so
//! parks every send. Attestation names who launched the server, not who writes
//! to its stdin: a network bridge run inside a conducted terminal lends that
//! terminal's rights to its remote callers.
//!
//! `send` has two ways to name a target (messaging plan P-C3):
//! `--id <id>` (the original, unchanged) or `--to <target>` (resolved via
//! `aoide_storage::addr::resolve`, mutually exclusive with `--id` — see
//! [`session_send`]). A LOCAL `--to` match re-drives the exact `--id` path
//! (`deliver_local`); a REMOTE match (`node/<query>`, resolved against that
//! node's CACHED graph — never a live pull) delivers over A2A
//! `message/send` instead (`deliver_remote`) and runs no LOCAL gate at all,
//! since the receiving node's own `message_send` Inject arm is where that
//! gate actually lives — see `deliver_remote`'s doc comment.

use super::common::{self, require_flag, stage_error};
use super::doc::restage_graph;
use super::model::{
    load_stage, resolved_parent, sessions_path, write_stage, SessionRecord, SessionsFile,
    STAGE_GRAPH_VERSION,
};
use super::remote::{node_record, resolve_on_node};
use super::session_store::{stamp_transcript_path, 
    audit_ignored_wrap_hook, clear_stale_parent, do_hook_session_start, do_session_end,
    do_session_phase, protected_wrap, reserved_id_refusal,
    do_session_phase_if, do_subagent_end, do_subagent_rekey,
    do_subagent_spawn, ensure_session_ceiling, live_harness_anchoring, now_iso_utc,
    refresh_subagent_says,
    refresh_transcript_fields, set_owner_activity, stamp_attested_parent,
    stamp_harness_session_id, stamp_session_start_at, stored_phase,
};
use super::window::{ensure_session_chain, hook_chain, pid_ancestry};
use aoide_protocol::agents::{agent_profile, known_agents, AgentProfile, HookClass, CLAUDE_PROFILE};
use aoide_protocol::{Door, Invocation};
use aoide_protocol::output::{Fix, Kind, Outcome};
use aoide_storage::addr::{self, LocalCandidate, Resolution};
use aoide_storage::fs::{conducting_stage_dir, with_stage_lock};
use aoide_storage::session::pid_may_move;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashSet};
#[cfg(unix)]
use std::os::unix::net::UnixStream;
#[cfg(windows)]
use aoide_protocol::win_unix::UnixStream;
#[cfg(all(test, unix))]
use std::os::unix::net::UnixListener;
#[cfg(all(test, windows))]
use aoide_protocol::win_unix::UnixListener;
use std::path::{Path, PathBuf};

/// The gap between the text payload write and the trailing submit-keystroke
/// write in [`deliver_local_with`] (task #124, live-diagnosed on kimi
/// 0.31.1). Kimi's TUI input parser paste-coalesces a `\r` that arrives in
/// the same event batch as preceding text into a composer NEWLINE rather
/// than Enter — the prompt sits unsubmitted; a `\r` arriving as its own
/// LATER read submits correctly. `conduct_multiplex`'s injection relay
/// (`graph/conduct.rs`) does one `read()`-then-pty-`write()` per `poll()`
/// wakeup, so two socket writes this far apart DO land as two distinct pty
/// writes — the relay needs no change. The value itself is empirically
/// pinned, not guessed: a live windowed kimi session on this box reproduced
/// the exact newline-not-submit failure at 120ms (proving the gap must
/// clear more than one syscall-level scheduling tick — kimi's own
/// paste-coalescing window is apparently tied to its input/render tick, not
/// to wall-clock micro-timing) and submitted cleanly, twice, at 300ms —
/// see the task #124 commit body for the screenshot-verified trace. Applied
/// UNIVERSALLY, every profile, one code path: a separately-written `\n` is
/// semantically identical to today's concatenated one for claude/pi, so
/// this is a delay, not a behavior change, for either. Zeroed under
/// `cfg(test)` so the unit suite doesn't pay it — a real delay is only
/// meaningful against a real pty reader; [`write_delivery`]'s own tests
/// pass a real, explicit delay when they need to observe the boundary.
// `pub`: the ring (`graph/doorbell.rs`, P-M5a-2) is a SECOND production
// caller of `write_delivery`, alongside `deliver_local_with` below — both
// raw-inject, both want the exact same submit-keystroke gap. A spawned
// session's opening turn is a pty injection like any other and must not carry
// a keystroke spelling of its own.
#[cfg(not(test))]
pub const SUBMIT_KEYSTROKE_DELAY: std::time::Duration = std::time::Duration::from_millis(300);
/// The admission a hook-named transcript meets before it is recorded: the
/// profile's own check. Returns the admitted path, or the refusal's name.
fn transcript_decision(profile: &AgentProfile, sid: &str, path: &str) -> (Option<String>, Option<&'static str>) {
    match profile.transcript.admit {
        None => (None, Some("no-transcript-admission")),
        Some(admit) => match admit(Path::new(path), sid) {
            None => (Some(path.to_string()), None),
            refusal => (None, refusal),
        },
    }
}

/// Records an admitted hook transcript on the session and returns it, or audits
/// the refusal, records nothing, and returns none. Every later read of the
/// transcript starts from this admitted path, never from the hook's raw one.
fn admit_transcript_path(profile: &AgentProfile, sid: &str, hint: &str) -> Option<String> {
    match transcript_decision(profile, sid, hint) {
        (Some(admitted), _) => {
            stamp_transcript_path(sid, &admitted);
            Some(admitted)
        }
        (None, refusal) => {
            let _ = aoide_protocol::append_audit(
                &aoide_protocol::default_audit_log(),
                &aoide_protocol::AuditRecord {
                    ts: super::conduct::unix_ts(),
                    door: Door::Daemon,
                    class: aoide_protocol::EventClass::Audit,
                    command: "session.transcript-path".to_string(),
                    status: "refused".to_string(),
                    message: format!(
                        "{}: {}",
                        aoide_protocol::untrusted::strip_unsafe(sid),
                        refusal.unwrap_or("refused")
                    ),
                    untrusted_data: Some(hint.chars().take(AUDIT_REFUSED_TEXT_MAX).collect()),
                },
            );
            None
        }
    }
}

#[cfg(test)]
pub const SUBMIT_KEYSTROKE_DELAY: std::time::Duration = std::time::Duration::from_millis(0);

// ── `send`: the gated injection door ──────────────────────────────────

/// A pending (unapproved) injection, staged for the conductor to surface for a
/// one-key approve/deny. Written atomically to `state/stage/pending.json`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PendingSend {
    #[serde(rename = "sessionId", default)]
    pub session_id: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub submit: bool,
    #[serde(rename = "queuedAt", default)]
    pub queued_at: String,
    /// The source of this entry: who the door it arrived through says sent
    /// it (see [`PendingOrigin`]). It is the key the per-source cap counts and
    /// the only identity an approver is shown. `skip_serializing_if` keeps an
    /// unattributed entry's JSON byte-identical to before this field existed;
    /// `default` on read means a LEGACY entry written before this field
    /// existed deserializes with `from: None`, not a parse failure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// The label a caller typed as `--from` on a door that derives its own
    /// source, cleaned. A claim, never an identity: it keys nothing and is
    /// shown only under that name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claimed: Option<String>,
    /// Whether the send was the person's own, judged when it was held over the
    /// process that made the call. A legacy entry reads `false`: a peer, when in
    /// doubt. Approval re-drives with this fact, never the approver's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub operator: bool,
    /// Set on a held spawn, whose `text` is the command line shown to the
    /// approver and whose `session_id` is the id its child will register
    /// under. Nothing is typed for one: approving it launches it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spawn: Option<PendingSpawn>,
}

/// A launch a door held instead of running: the command, argv and flags it
/// was asked for, replayed whole by `session pending approve`. The command is
/// `spawn` or `resurrect`, the two ways an unattested caller would otherwise
/// start a process.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PendingSpawn {
    /// The command path to replay. Absent on an entry written before this
    /// field existed, which was always a `spawn`.
    #[serde(default = "spawn_path")]
    pub path: Vec<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub flags: BTreeMap<String, String>,
    /// What a held resurrect showed its approver: one line per candidate, and
    /// what each would type. Empty for a spawn. Approval launches only a
    /// selection that still reads this way.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shown: Vec<String>,
}

fn spawn_path() -> Vec<String> {
    vec!["spawn".to_string()]
}

impl Default for PendingSpawn {
    fn default() -> Self {
        Self { path: spawn_path(), args: Vec::new(), flags: BTreeMap::new(), shown: Vec::new() }
    }
}

impl PendingSpawn {
    /// The command a held launch replays, as one shell line: `aoide spawn
    /// --flag=value … -- <command>` (or `aoide resurrect --project=<name> …`),
    /// every word quoted. The approver's view spells it through `visible_held`,
    /// so a copy of that view is not a paste.
    pub fn command_line(&self) -> String {
        Invocation {
            path: self.path.clone(),
            args: self.args.clone(),
            flags: self.flags.clone(),
            door: Door::Cli,
        }
        .command_line("aoide", &["windowed", "undying", "all"], !self.args.is_empty())
    }

    /// Is this a command an approval may launch? Anything else in a queue file
    /// is not replayed. The rules a hold applies (a plain id, no `--parent`, a
    /// resurrect that names its project) are judged here too, so an entry held by
    /// an older build, or edited by hand, is listed as malformed and never
    /// launched on a word the hold would have refused.
    pub fn is_known(&self) -> bool {
        match self.path.iter().map(String::as_str).collect::<Vec<_>>()[..] {
            ["spawn"] => {
                !self.flags.contains_key("parent")
                    && self.flags.get("id").is_none_or(|id| super::spawn::spawn_id_is_plain(id))
            }
            ["resurrect"] => self.flags.contains_key("project"),
            _ => false,
        }
    }

    pub fn is_resurrect(&self) -> bool {
        self.path == ["resurrect"]
    }
}

/// `pending.json` container.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PendingFile {
    #[serde(rename = "schemaVersion", default)]
    pub schema_version: String,
    #[serde(default)]
    pub pending: Vec<PendingSend>,
}

/// `pub`, not `pub(in crate::graph)`: `graph/pending.rs` (the read/approve/
/// deny surface over this queue) needs the same path `record_pending`
/// writes, and as of P-D3 (`docs/architecture/AOIDED.md`'s "L1" section)
/// so does `aoide-server`'s #69 hand-edit watcher, which folds
/// `pending.json` into the same watched-file roster as `sessions.json`/
/// `hooks.json`/`projects.json`/`graph.json`/`notifications.json` — reached via
/// `aoide_conduct::graph::pending_path()` rather than a second
/// `conducting_stage_dir().join("pending.json")` literal elsewhere (this
/// crate's own "no cross-crate copying" convention, widen-don't-fork).
///
/// `state/stage/pending.json` (command-defrag S1, 2026-08-27) — core
/// conducting state, moved off `rice/stage/` (strillix's tree).
pub fn pending_path() -> PathBuf {
    conducting_stage_dir().join("pending.json")
}

/// The gate decision for a send.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SendGate {
    /// Explicit `--yes` on this send.
    Yes,
    /// The global orchestration-mode switch authorised it (no human in the loop).
    Autogate,
    /// The sender is the target's parent — an orchestrator freely commanding a
    /// child it spawned (the "freely orchestrated" default). No human in the loop.
    AutogateParent,
    /// The sender and the target are SIBLINGS — same parent, and that parent is
    /// itself still live — talking to each other without going through it. See
    /// [`sibling_autogate_enabled`] for the User's decision and the opt-out.
    AutogateSibling,
    /// No authorisation — held pending for approval.
    Pending,
}
impl SendGate {
    fn delivers(self) -> bool {
        !matches!(self, SendGate::Pending)
    }
    fn label(self) -> &'static str {
        match self {
            SendGate::Yes => "yes",
            SendGate::Autogate => "autogate",
            SendGate::AutogateParent => "autogate-parent",
            SendGate::AutogateSibling => "autogate-sibling",
            SendGate::Pending => "pending",
        }
    }
}

/// Global autogate switch: `AOIDE_CONDUCT_AUTOGATE` in {1,true,yes,all} declares
/// an orchestration-mode where every send delivers without a human (still
/// audited) — the box-wide "freely orchestrated" toggle.
fn autogate_env() -> bool {
    matches!(
        std::env::var("AOIDE_CONDUCT_AUTOGATE").ok().as_deref(),
        Some("1") | Some("true") | Some("yes") | Some("all")
    )
}

/// The parent a gate may honour: a record's `parentSessionId`, but only where
/// `attestedSpawner` names the same id. The stamp is written only at
/// registration, where the kernel backed the edge; a bare `session start
/// --parent` or a `graph link` never carries one, and moving an edge drops
/// its stamp (`SessionRecord::set_parent_session`). An edge with no matching
/// stamp is a caller's word, so it earns no autogate.
fn attested_parent_of(rec: &SessionRecord) -> Option<&str> {
    let parent = rec.parent_session_id.as_deref().filter(|p| !p.is_empty())?;
    (rec.attested_spawner.as_deref() == Some(parent)).then_some(parent)
}

/// What an MCP read may show: the caller's own attested session and every
/// session under it by attested spawn edges (`attested_parent_of`, the stamp
/// the autogate trusts). `None` off MCP, where nothing is clipped. An
/// unattested MCP caller gets the empty set, so it sees nothing at all.
/// `caller` resolves the attested session id; production passes
/// [`real_attested_sender`], tests pass a fixed answer.
pub(in crate::graph) fn read_scope(
    inv: &Invocation,
    sessions: &[SessionRecord],
    caller: impl Fn(&[SessionRecord]) -> Option<String>,
) -> Option<BTreeSet<String>> {
    if inv.door != Door::Mcp {
        return None;
    }
    let Some(me) = caller(sessions) else { return Some(BTreeSet::new()) };
    let mut scope = BTreeSet::from([me]);
    while let Some(child) = sessions
        .iter()
        .find(|rec| attested_parent_of(rec).is_some_and(|p| scope.contains(p)) && !scope.contains(&rec.session_id))
    {
        scope.insert(child.session_id.clone());
    }
    Some(scope)
}

/// Whether a read with `scope` (from [`read_scope`]) may show `id`.
pub(in crate::graph) fn in_read_scope(scope: &Option<BTreeSet<String>>, id: &str) -> bool {
    scope.as_ref().is_none_or(|set| set.contains(id))
}

/// The parent-autogate rule (pure, unit-tested): the sender may freely command a
/// child it spawned. True when the target's ATTESTED parent (see
/// [`attested_parent_of`]) equals the SENDER's own kernel-attested session id —
/// both present and non-empty. A cross-tree or unrelated send (no id, empty id,
/// a mismatch, or a parent edge the spawn never stamped) is NOT autogated and
/// stays pending. This is what lets an orchestrator steer the children it
/// conducted without a prompt while every other send remains gated.
fn sender_is_parent(sender_session: Option<&str>, target_parent: Option<&str>) -> bool {
    match (sender_session, target_parent) {
        (Some(s), Some(p)) => !s.is_empty() && s == p,
        _ => false,
    }
}

/// The sibling-autogate rule (pure, unit-tested): the sender and the target
/// may freely talk to each other when they are SIBLINGS — both ATTESTED under
/// the SAME session (see [`attested_parent_of`]), and that shared parent is
/// itself still live (not `done`). A dead/absent parent, a cross-tree pair, an
/// unattested edge on either side, or either side unparented stays gated.
/// `parent_live` is resolved by the caller against the already-loaded sessions
/// file (no I/O here).
///
/// Deliberately blind to whether sender == target: a self-send trivially
/// satisfies `a == b` here too (same record, same parent field read twice)
/// — the client-side guard that used to refuse this case before the
/// predicate ran is GONE (LANE IDENTITY P-ID2; `deliver_local`'s own
/// comment on exactly why removing it is sound). This predicate can
/// therefore legitimately compute `true` for a genuinely self-attested
/// sender; the protection against a session injecting into its OWN pty
/// moved to the RECEIVING socket instead (`graph/conduct.rs`'s accept
/// loop, kernel-attested and un-bypassable, unlike the old guard here).
fn siblings_share_live_parent(
    sender_parent: Option<&str>,
    target_parent: Option<&str>,
    parent_live: bool,
) -> bool {
    match (sender_parent, target_parent) {
        (Some(a), Some(b)) => !a.is_empty() && a == b && parent_live,
        _ => false,
    }
}

/// The sibling-autogate switch. **The User's decision, 2026-08-20: sibling
/// delivery is ON BY DEFAULT.** Opt out per-box with
/// `AOIDE_CONDUCT_SIBLING_AUTOGATE` set to one of `{0,false,no}`; absent or
/// any other value leaves it enabled. One-line flip to default-off: change the
/// wildcard arm below from `true` to `false`.
fn sibling_autogate_enabled() -> bool {
    match std::env::var("AOIDE_CONDUCT_SIBLING_AUTOGATE").ok().as_deref() {
        Some("0") | Some("false") | Some("no") => false,
        _ => true, // one-line flip to default-off: change this arm to `false`.
    }
}

/// The taught line a send from a door that cannot approve carries back to its
/// caller, and the one `session pending approve` refuses with. One string, so
/// the send outcome, the approve refusal and the A2A audit cannot drift.
pub const DOOR_CANNOT_APPROVE: &str =
    "this door cannot approve a gated send; approval comes from a terminal or the conductor";

/// The two rules that rest on an attested sender and nothing else: the
/// parent-of-target rule, then the sibling rule, else pending. The gate of a
/// door that cannot approve, which has no `--yes` and no autogate switch to
/// consult; [`send_gate`]'s own tail for a door that can.
fn attested_gate(sender_is_parent: bool, is_sibling: bool) -> SendGate {
    if sender_is_parent {
        SendGate::AutogateParent
    } else if is_sibling && sibling_autogate_enabled() {
        SendGate::AutogateSibling
    } else {
        SendGate::Pending
    }
}

/// Resolve the gate: `--yes`, then the global autogate switch, then the
/// parent-of-target rule, then the sibling rule, else pending.
fn send_gate(yes: bool, sender_is_parent: bool, is_sibling: bool) -> SendGate {
    if yes {
        SendGate::Yes
    } else if autogate_env() {
        SendGate::Autogate
    } else {
        attested_gate(sender_is_parent, is_sibling)
    }
}

/// Does this injected text NAME the node? A `send` steer is a task, so it
/// renames; a bare KEYSTROKE answer is not. `session permit` types a single digit
/// to answer a permission prompt (and a human answering a numbered prompt by
/// hand types the same thing), and letting that overwrite the node's title with
/// `1` would erase the one label the dock and the graph tree identify the
/// session by. A title is words: text carrying no letter at all is an answer.
fn names_the_node(text: &str) -> bool {
    text.chars().any(char::is_alphabetic)
}

/// Sanitize a resolved sender string for use in the single-line provenance
/// prefix: every `\n`/`\r` collapses to a single space. Both `--from` (raw
/// argv) and `AOIDE_SESSION_ID` (raw env) may legally contain a newline —
/// neither the shell nor the OS forbids it — but the prefix built from this
/// value is a promise to the delivery path: exactly one line, ever. An
/// unsanitized sender would smuggle an extra `\n` into the payload ahead of
/// the real text, submitting a bogus half-line into the target's TUI before
/// the actual message arrives — exactly the corruption [`provenance_prefix`]
/// exists to prevent.
fn sanitize_sender(raw: &str) -> String {
    raw.replace(['\n', '\r'], " ")
}

/// The sender attribution for THIS invocation — a TRI-STATE read of `--from`,
/// falling back to `AOIDE_SESSION_ID` only when `--from` is ABSENT:
///
/// - `--from` **absent** → fall back to the `AOIDE_SESSION_ID` env (the
///   conducting session's own id, exported by `conduct`/`wrap`/`spawn` into
///   every child's env); an empty/unset env is `None` (no attribution).
/// - `--from` **present and non-empty** → that sender, sanitized (see
///   [`sanitize_sender`]) — the env is never consulted.
/// - `--from` **present but empty** (`--from ""`) → explicit "no
///   attribution": `None`, and the env fallback is deliberately SKIPPED. This
///   is the case [`super::pending::pending_approve`] relies on: it always
///   sets `--from` on its re-drive (the original entry's sender when `Some`,
///   `""` when the entry carried none), so an anonymously-queued send stays
///   anonymous through approval instead of silently inheriting the
///   approver's own live `AOIDE_SESSION_ID`.
///
/// **ATTRIBUTION, NOT SECURITY.** Neither source is proof of identity: `--from`
/// is a plain CLI flag any same-user process can set to whatever string it
/// likes, and `AOIDE_SESSION_ID` is an ordinary env var any same-user process
/// can export before calling `send` — both are trivially spoofable by
/// anyone who can already run `aoide` as this user. This exists so a
/// receiving agent and the audit log can see who CLAIMS to have sent a
/// message, never to gate delivery on that claim — [`deliver_local`]'s gate
/// resolves a SEPARATE, kernel-attested sender identity for that (LANE
/// IDENTITY P-ID2, module doc); this function's output never reaches
/// `send_gate`'s inputs. **The still-wider door, unclosed by this phase:**
/// the per-session control socket (`graph/conduct.rs`) forwards bytes from
/// ANY connection its accept loop does not specifically refuse (P-ID2 adds
/// exactly one such refusal — a connection from within the TARGET's own
/// session subtree, `conduct.rs`'s own doc) — a genuinely unrelated
/// same-uid process connecting directly (bypassing `aoide send`
/// altogether) still injects with no gate and no attribution at all. This
/// label remains strictly additive display information, never a trust
/// boundary, for exactly that reason. For the same reason a send that PARKS
/// on the MCP or the A2A door does not take it as its source:
/// [`pending_origin`] derives the source from the door, and on MCP this label
/// rides only as a cleaned `claimed`.
fn resolve_sender(inv: &Invocation) -> Option<String> {
    match inv.flags.get("from") {
        Some(f) if f.is_empty() => None, // explicit anonymous — env fallback skipped.
        Some(f) => Some(sanitize_sender(f)),
        None => std::env::var("AOIDE_SESSION_ID")
            .ok()
            .filter(|s| !s.is_empty())
            .map(|s| sanitize_sender(&s)),
    }
}

/// A single-line sender-provenance prefix (`from <sender>: `) for a delivered
/// payload, or `None` when there is nothing to attribute or `text` isn't a
/// real message. `None` when `sender` is `None`, or when `!names_the_node
/// (text)` — [`names_the_node`]'s "does this carry a letter" check is exactly
/// the right test here too: a bare keystroke/verdict payload (`graph
/// permit`'s digit, `3\n`) is not an authored message, it's an answer typed
/// into a prompt, and prefixing it would corrupt the exact bytes the target's
/// TUI is waiting to read as a keystroke.
///
/// The returned string carries NO embedded newline — the caller prepends it
/// directly to the front of the payload, which (since the prefix itself is
/// newline-free) lands it on the payload's first line only; an injected
/// newline here would submit a half-line into a TUI composer ahead of the
/// real text. This relies on `sender` already being sanitized (every caller
/// goes through [`resolve_sender`], which does exactly that) — this function
/// does not re-sanitize.
fn provenance_prefix(sender: Option<&str>, text: &str) -> Option<String> {
    let sender = sender?;
    if !names_the_node(text) {
        return None;
    }
    Some(format!("from {sender}: "))
}

/// Map a resolved+sanitized sender id to its TERSE provenance DISPLAY form —
/// `<petname> (…<tail4>)` (petnames plan P3's grammar, minus host/role: the
/// composer prefix stays deliberately narrower than the full bare `graph`/
/// pending-list grammar) — when `sender` resolves against `sessions` (the
/// caller's ALREADY-LOADED roster, no second read) to a record carrying a
/// minted petname. Falls back to `sender` unchanged for an unknown sender or
/// a legacy/petname-less one — `sanitize_sender` already governs the string
/// that reaches here, and this never re-sanitizes.
///
/// DISPLAY ONLY: [`record_pending`]'s `from`, the audit line
/// ([`audit_send`]), and `approve --from` (`pending.rs`) all keep the raw
/// sender id — this resolves fresh, off whatever the CURRENT roster says, at
/// the moment of DELIVERY (not memoized into the queue at hold time, so a
/// petname minted/changed between queueing and approval still shows right).
fn display_sender<'a>(sender: &'a str, sessions: &[SessionRecord]) -> std::borrow::Cow<'a, str> {
    match sessions
        .iter()
        .find(|s| s.session_id == sender)
        .and_then(|s| s.petname.as_deref())
    {
        Some(petname) => std::borrow::Cow::Owned(format!(
            "{petname} (…{})",
            aoide_storage::display::short_tail(sender)
        )),
        None => std::borrow::Cow::Borrowed(sender),
    }
}

/// A one-line, length-bounded form of the injected text — the auto-rename title.
fn one_line_title(text: &str) -> String {
    let first = text.lines().next().unwrap_or("").trim();
    const MAX: usize = 60;
    if first.chars().count() > MAX {
        let mut t: String = first.chars().take(MAX - 1).collect();
        t.push('…');
        t
    } else {
        first.to_string()
    }
}

/// The most entries `pending.json` holds for one source. The source is the
/// `from` an entry records, and the door a send arrived through derives it
/// ([`PendingOrigin`]): `node:<name>` or `addr:<address>` for the network door,
/// `mcp` or `mcp:<session>` for MCP, the attributed session for a local door,
/// and every entry that names none counts as one more source. A send past it
/// is refused and audited, and nothing already queued is touched, so one
/// sender cannot fill a human's approval queue.
pub const PENDING_CAP_PER_SOURCE: usize = 32;

/// The `reason` a send refused at [`PENDING_CAP_PER_SOURCE`] carries, so a
/// door that answers its own callers (`aoide-server`'s `do_inject`) can tell
/// it from any other failure.
pub const PENDING_FULL: &str = "pending-full";

/// The most bytes one queued entry may serialize to, a send's text and a
/// spawn's argv alike. The count cap bounds how many entries a sender holds;
/// this bounds how big each is, so neither a human's screen nor
/// `pending.json`, rewritten whole on every change, can be swollen by a single
/// caller.
pub const PENDING_ENTRY_MAX_BYTES: usize = 64 * 1024;

/// The `reason` an entry refused at [`PENDING_ENTRY_MAX_BYTES`] carries.
pub const PENDING_TOO_LARGE: &str = "pending-too-large";

/// The most bytes `pending.json` may hold in all, measured as `write_stage`
/// writes it. The count and entry caps bound one source and one entry; this
/// bounds the file, which holds every source at once and is rewritten whole on
/// each change.
pub const PENDING_FILE_MAX_BYTES: usize = 8 * 1024 * 1024;

/// The `reason` a send refused at [`PENDING_FILE_MAX_BYTES`] carries.
pub const PENDING_FILE_FULL: &str = "pending-file-full";

/// How much of a refused entry's text the audit line keeps: the head, enough
/// to tell what was tried, never the whole oversize body.
pub(super) const AUDIT_REFUSED_TEXT_MAX: usize = 256;

/// The `reason` a send refused for a `--from` that spells a source only a door
/// derives carries ([`is_door_source`]).
const RESERVED_FROM: &str = "reserved-from";

/// Why a send was not queued.
#[derive(Debug, PartialEq, Eq)]
pub enum HoldRefused {
    /// Its source already holds [`PENDING_CAP_PER_SOURCE`] entries.
    Full,
    /// The entry serializes to this many bytes, over [`PENDING_ENTRY_MAX_BYTES`].
    TooLarge(usize),
    /// Queued, the file would hold more than [`PENDING_FILE_MAX_BYTES`].
    FileFull,
    /// The stage could not be read or written.
    Stage(String),
}

/// Who a held send is recorded as coming from, derived by the door it arrived
/// through and never read off what the caller typed. `from` is the source: the
/// key [`PENDING_CAP_PER_SOURCE`] counts and the only identity an approver is
/// shown. `claimed` is the label a caller on an MCP door typed as `--from`,
/// cleaned: a claim, kept apart, never a key and never shown as the source.
///
/// The spellings a door derives (`node:<name>`, `addr:<address>`, `mcp`,
/// `mcp:<session>`) are its alone. A `--from` that spells one on any other
/// door is refused ([`is_door_source`]), so a caller can neither fill another
/// source's bucket nor show an approver a source it does not have.
#[derive(Debug, PartialEq, Eq)]
struct PendingOrigin {
    from: Option<String>,
    claimed: Option<String>,
}

impl PendingOrigin {
    /// The audit line's account of the caller: the derived source first, the
    /// claim under its own name.
    fn note(&self) -> Option<String> {
        match (&self.from, &self.claimed) {
            (Some(from), Some(claimed)) => Some(format!("from {from}, claims {claimed:?}")),
            (Some(from), None) => Some(format!("from {from}")),
            (None, Some(claimed)) => Some(format!("claims {claimed:?}")),
            (None, None) => None,
        }
    }
}

/// The MCP door's source when no session is attested behind the caller.
const MCP_SOURCE: &str = "mcp";

/// Is `from` spelled the way a door derives its own source? Only that door may
/// record it.
fn is_door_source(from: &str) -> bool {
    from == MCP_SOURCE || ["node:", "addr:", "mcp:"].iter().any(|prefix| from.starts_with(prefix))
}

/// Derive the origin of a send this invocation is about to park. `attested`
/// is the kernel-attested session of the calling process
/// ([`deliver_local_with`]'s resolver), read only on the MCP door.
///
/// - `A2a`: the `from` the door itself put on the invocation
///   (`aoide-server`'s `do_inject`): `node:<name>` for a caller that proved
///   a node, `addr:<address>` for one that did not. No caller of that door can
///   set a flag.
/// - `Mcp`: `mcp:<attested session>`, else `mcp`, one bucket for every caller
///   with no session behind it. The `--from` the caller typed rides as
///   `claimed`.
/// - `Cli`, `Daemon`: the attribution [`resolve_sender`] resolved, as always.
///
/// `Err` carries the `--from` that spells a source only a door derives.
fn pending_origin(inv: &Invocation, attested: impl FnOnce() -> Option<String>) -> Result<PendingOrigin, String> {
    if inv.door == Door::A2a {
        let from = inv.flags.get("from").filter(|f| !f.is_empty()).map(|f| sanitize_sender(f));
        return Ok(PendingOrigin { from, claimed: None });
    }
    let typed = resolve_sender(inv);
    if let Some(spelled) = typed.as_deref().filter(|t| is_door_source(t)) {
        return Err(spelled.to_string());
    }
    if inv.door != Door::Mcp {
        return Ok(PendingOrigin { from: typed, claimed: None });
    }
    let from = match attested() {
        Some(session) => format!("{MCP_SOURCE}:{session}"),
        None => MCP_SOURCE.to_string(),
    };
    let claimed = typed.map(|t| common::clean_line(&t)).filter(|t| !t.is_empty());
    Ok(PendingOrigin { from: Some(from), claimed })
}

/// The bytes `value` takes on disk, as `write_stage` writes it. A value that
/// does not serialize is a refusal, never a zero-byte entry that passes a cap.
fn stored_len<T: Serialize>(value: &T) -> Result<usize, HoldRefused> {
    serde_json::to_string_pretty(value)
        .map(|body| body.len())
        .map_err(|e| HoldRefused::Stage(format!("pending.json: serialize: {e}")))
}

/// How long a held send or spawn waits for its approval, counted from its
/// `queuedAt`. Expiry is derived from the stamp each time an entry is read and
/// is never written down, so no second clock can disagree with it.
const HOLD_TTL_SECS: i64 = 7 * 86_400;

/// Has a hold queued at `queued_at` outlived [`HOLD_TTL_SECS`] at `now`? A stamp
/// that does not parse is expired: nothing says when it was queued, so nothing
/// keeps it.
pub(super) fn is_expired(queued_at: &str, now: i64) -> bool {
    aoide_storage::time::parse_iso_utc(queued_at).is_none_or(|queued| now > queued + HOLD_TTL_SECS)
}

/// The instant a hold expires, as the stamp `list --json` shows, or `None` when
/// its `queuedAt` does not parse.
pub(super) fn expires_stamp(queued_at: &str) -> Option<String> {
    aoide_storage::time::parse_iso_utc(queued_at)
        .map(|queued| aoide_storage::time::iso_utc_from_epoch(queued + HOLD_TTL_SECS))
}

/// Is `entry` an expired hold that [`record_pending`] may drop? An entry the
/// approval list reads as malformed stays put for a human to inspect, so only a
/// well-formed one that has lapsed goes.
fn is_evictable(entry: &PendingSend, now: i64) -> bool {
    !entry.session_id.is_empty()
        && entry.spawn.as_ref().is_none_or(|spawn| spawn.is_known())
        && is_expired(&entry.queued_at, now)
}

/// Where the audit lines for a hold's evictions go: the door that queued it and
/// the log that door writes to.
struct HoldLog {
    door: Door,
    path: PathBuf,
}

impl HoldLog {
    fn of(inv: &Invocation) -> Self {
        Self { door: inv.door, path: audit_log_of(inv) }
    }
}

/// The audit log an invocation writes to: its `audit-log` flag, else the default.
pub(super) fn audit_log_of(inv: &Invocation) -> PathBuf {
    inv.flags.get("audit-log").map(PathBuf::from).unwrap_or_else(aoide_protocol::default_audit_log)
}

/// One audit line for an expired hold that [`record_pending`] dropped while it
/// queued `admitted`. Its text rides as untrusted data, clipped to the head a
/// refusal keeps: no one reads an expired body back whole.
fn audit_eviction(log: &HoldLog, dropped: &PendingSend, admitted: &str) {
    let from = dropped.from.as_deref().unwrap_or("unattributed");
    if let Err(e) = aoide_protocol::append_audit(
        &log.path,
        &aoide_protocol::AuditRecord {
            ts: super::conduct::unix_ts(),
            door: log.door,
            class: aoide_protocol::EventClass::Audit,
            command: "session.pending.evict".to_string(),
            status: "evicted".to_string(),
            message: format!(
                "expired hold {} (from {from}, queued {}) dropped while queueing {admitted}",
                dropped.session_id, dropped.queued_at
            ),
            untrusted_data: Some(dropped.text.chars().take(AUDIT_REFUSED_TEXT_MAX).collect()),
        },
    ) {
        eprintln!("[aoide/conduct] audit line lost for expired hold {}: {e}", dropped.session_id);
    }
}

/// Append `entry` to `file` if it fits: under the entry cap, under its source's
/// cap, and under the file cap once written.
fn admit(file: &mut PendingFile, entry: PendingSend) -> Result<(), HoldRefused> {
    let bytes = stored_len(&entry)?;
    if bytes > PENDING_ENTRY_MAX_BYTES {
        return Err(HoldRefused::TooLarge(bytes));
    }
    if file.pending.iter().filter(|p| p.from == entry.from).count() >= PENDING_CAP_PER_SOURCE {
        return Err(HoldRefused::Full);
    }
    file.schema_version = STAGE_GRAPH_VERSION.to_string();
    file.pending.push(entry);
    let fits = stored_len(&*file).map(|len| len <= PENDING_FILE_MAX_BYTES);
    if !matches!(fits, Ok(true)) {
        file.pending.pop();
    }
    match fits {
        Ok(true) => Ok(()),
        Ok(false) => Err(HoldRefused::FileFull),
        Err(e) => Err(e),
    }
}

/// Queue one held send. Under ONE stage lock, every expired entry is dropped
/// first, so a lapsed hold never counts against a cap, and then the new entry is
/// admitted or refused: the source cap, the file cap and the append all happen
/// under the same lock, so two callers racing for the last slot cannot both take
/// it. A dropped entry is audited once the file that dropped it is written, so a
/// failed write audits nothing it did not remove.
fn record_pending(
    id: &str,
    text: &str,
    submit: bool,
    origin: &PendingOrigin,
    operator: bool,
    spawn: Option<PendingSpawn>,
    log: &HoldLog,
) -> Result<(), HoldRefused> {
    let entry = PendingSend {
        session_id: id.to_string(),
        text: text.to_string(),
        submit,
        queued_at: now_iso_utc(),
        from: origin.from.clone(),
        claimed: origin.claimed.clone(),
        operator,
        spawn,
    };
    let now = super::conduct::unix_ts() as i64;
    let (verdict, dropped) = with_stage_lock(|| -> Result<_, HoldRefused> {
        let mut file: PendingFile = load_stage(&pending_path()).map_err(HoldRefused::Stage)?;
        let (dropped, kept): (Vec<PendingSend>, Vec<PendingSend>) =
            std::mem::take(&mut file.pending).into_iter().partition(|p| is_evictable(p, now));
        file.pending = kept;
        let verdict = admit(&mut file, entry);
        if verdict.is_ok() || !dropped.is_empty() {
            write_stage(&pending_path(), &file).map_err(HoldRefused::Stage)?;
        }
        Ok((verdict, dropped))
    })?;
    for expired in &dropped {
        audit_eviction(log, expired, id);
    }
    verdict
}

/// Park a send in `pending.json` without touching any socket: the one seam the
/// A2A door uses to hold text it was asked to inject outside `session_send`,
/// its spawn's opening turn (`aoide-server`'s `opening_turn_worker`). `from` is
/// that door's own resolution, `node:<name>` for the node whose signature it
/// verified; no other door calls this. Same queue, same cap, so `session
/// pending approve` treats it exactly like any other held send. `audit_log` is
/// the log the door writes to: an eviction this hold causes is audited there.
pub fn hold_pending(
    id: &str,
    text: &str,
    submit: bool,
    from: Option<&str>,
    audit_log: &Path,
) -> Result<(), HoldRefused> {
    let origin = PendingOrigin { from: from.map(str::to_string), claimed: None };
    let log = HoldLog { door: Door::A2a, path: audit_log.to_path_buf() };
    record_pending(id, text, submit, &origin, false, None, &log)
}

/// Park a spawn the MCP door could not attribute, to launch only when a human
/// approves it. `id` is the id its child will register under, `command` the
/// line the approver is shown, and the entry counts against the MCP door's
/// own bucket, the one every unattested MCP send shares. `audit_log` is the log
/// the MCP call writes to: an eviction this hold causes is audited there.
pub fn hold_spawn(id: &str, command: &str, spawn: PendingSpawn, audit_log: &Path) -> Result<(), HoldRefused> {
    let origin = PendingOrigin { from: Some(MCP_SOURCE.to_string()), claimed: None };
    let log = HoldLog { door: Door::Mcp, path: audit_log.to_path_buf() };
    record_pending(id, command, false, &origin, false, Some(spawn), &log)
}

/// Auto-rename: write `title` onto the session record and re-stage the graph so
/// the node relabels. A missing id is a silent no-op (the send still succeeded).
fn set_session_title(id: &str, title: &str) -> Result<(), String> {
    with_stage_lock(|| {
        let mut file: SessionsFile = load_stage(&sessions_path())?;
        let mut found = false;
        for s in file.sessions.iter_mut() {
            if s.session_id == id {
                s.title = Some(title.to_string());
                found = true;
            }
        }
        if !found {
            return Ok(());
        }
        if file.schema_version.is_empty() {
            file.schema_version = STAGE_GRAPH_VERSION.to_string();
        }
        write_stage(&sessions_path(), &file)?;
        restage_graph().map(|_| ())
    })
}

/// Name a session from its FIRST user prompt — set the `title` slot only when it
/// is still empty, so the opening prompt names the session and later prompts do
/// not rename it (a deliberate `send` steer still overwrites via
/// [`set_session_title`] — that IS a rename). Under the stage lock (this runs on
/// every UserPromptSubmit hook, concurrent with conduct ticks). No-op for an
/// unregistered id. Re-stages only when it wrote.
fn set_session_name_if_unset(id: &str, name: &str) {
    if name.is_empty() {
        return;
    }
    with_stage_lock(|| {
        let mut file: SessionsFile = match load_stage(&sessions_path()) {
            Ok(f) => f,
            Err(_) => return,
        };
        let mut changed = false;
        for s in file.sessions.iter_mut() {
            if s.session_id == id && s.title.as_deref().unwrap_or("").is_empty() {
                s.title = Some(name.to_string());
                changed = true;
            }
        }
        if changed {
            if file.schema_version.is_empty() {
                file.schema_version = STAGE_GRAPH_VERSION.to_string();
            }
            if write_stage(&sessions_path(), &file).is_ok() {
                let _ = restage_graph();
            }
        }
    });
}

/// One audit line per send outcome, through aoided's audit path. The injected
/// text rides as `untrusted_data` (never the message) — forwarded agent-bound
/// text is data, never re-interpreted as a command (the house rule). The
/// caller is folded into the audit MESSAGE — never into `untrusted_data`, which
/// stays exactly the injected text. A caller on the MCP door typed its
/// `--from` itself, so the line records it as a claim (`claims "…"`, cleaned),
/// never as `from`: the record names the door the line carries and what the
/// caller said, not an identity nobody checked.
///
/// `pub(in crate::graph)`: the ping-back (`graph/pingback.rs`, P-EIDOLON
/// slice E5b) audits its own automated line through this SAME helper — one
/// audit shape for anything that reaches a session's input, the sibling
/// `audit_pending`/`audit_resurrect` precedent.
pub(in crate::graph) fn audit_send(inv: &Invocation, status: &str, message: &str, text: &str) {
    let note = resolve_sender(inv).map(|sender| match inv.door {
        Door::Mcp => format!("claims {:?}", common::clean_line(&sender)),
        _ => format!("from {sender}"),
    });
    audit_send_noted(inv, status, message, text, note);
}

/// [`audit_send`] with the caller's account already derived: a send that
/// parks has its [`PendingOrigin`], the source the queue will hold it under.
fn audit_send_noted(inv: &Invocation, status: &str, message: &str, text: &str, note: Option<String>) {
    let log = inv
        .flags
        .get("audit-log")
        .map(PathBuf::from)
        .unwrap_or_else(aoide_protocol::default_audit_log);
    let message = match note {
        Some(note) => format!("{message} ({note})"),
        None => message.to_string(),
    };
    let _ = aoide_protocol::append_audit(
        &log,
        &aoide_protocol::AuditRecord {
            ts: super::conduct::unix_ts(),
            door: inv.door,
            class: aoide_protocol::EventClass::Audit,
            command: "send".to_string(),
            status: status.to_string(),
            message,
            untrusted_data: Some(audited_text(status, text)),
        },
    );
}

/// The text an audit line keeps for `status`. A refused send or hold was never
/// queued and no one reads it back whole, so a refusal keeps only its head: enough
/// to tell what was tried, never a body as large as the transport admits.
pub(super) fn audited_text(status: &str, text: &str) -> String {
    if status == "refused" {
        text.chars().take(AUDIT_REFUSED_TEXT_MAX).collect()
    } else {
        text.to_string()
    }
}

/// `aoide send (--id <id> | --to <target>) [--submit] [--yes] -- <text
/// …>` — the one injection door, with two ways to name the target (messaging
/// plan P-C3 added `--to`; mutually exclusive with `--id`, checked before
/// either resolves).
///
/// **`--id <id>`** resolves the target's control socket from sessions.json
/// directly; errors cleanly (exit 1) if the id is unknown or not conductable.
/// Gate: WITHOUT `--yes` and no autogate match, the send is recorded PENDING
/// (atomic stage write) and NOT delivered; WITH `--yes` (or an autogate
/// match — global env, sender-is-target's-parent, or
/// sender-and-target-are-siblings-under-a-live-parent, see
/// [`sibling_autogate_enabled`]) it connects to the socket, writes `<text>`
/// (+ the TARGET's own submit keystroke on `--submit` — `\r` for claude and
/// kimi (Enter sends CR; a bare `\n` only inserts a newline in claude's
/// composer, never submits), resolved from the target session's agent
/// profile at delivery time via [`super::permit::profile_for_agent`], never a
/// fixed byte), auto-renames the node to a one-line form of the text (unless the
/// text is a bare keystroke answer — see [`names_the_node`]), and returns
/// delivered. A delivered payload that names the node also carries a `from
/// <sender>: ` provenance prefix on its first line when a sender resolves
/// (see [`resolve_sender`] / [`provenance_prefix`] — attribution, not
/// authentication) — but only when the target is an AGENT session
/// (`rec.agent` is neither `"shell"` nor empty, #116); a SHELL target's
/// delivered bytes are always verbatim, since a prefix would corrupt the
/// command line the shell reads, the same "delivered bytes arrive
/// verbatim" discipline `resurrect`'s restore delivery already holds. The
/// title, the keystroke check, and the audit `untrusted_data` all still
/// see the unprefixed text either way. Every outcome writes an audit
/// line, the sender folded into its message — the audit trail always
/// records who claimed to send it, regardless of whether the delivered
/// bytes carried a prefix.
///
/// **`--to <target>`** resolves `target` via [`aoide_storage::addr::resolve`]
/// against this box's current local sessions + registered nodes (see
/// [`session_send_to`]):
/// - a LOCAL match re-drives the exact `--id` path above, unchanged (same
///   gate, pending queue, provenance, audit) — `--to brave-otter` behaves
///   identically to `--id <that session's id>`.
/// - a REMOTE match (`node/<query>`) delivers over A2A `message/send`
///   instead of a local socket write — see [`session_send_to`]'s doc for the
///   full remote gating discussion (short version: **remote gating is the
///   RECEIVING node's job**, done inside its own `message_send` Inject arm;
///   this door's `--yes`/pending/autogate machinery above is a LOCAL-socket
///   concept and does not apply to a remote delivery, which always attempts
///   the network send — exactly like the existing `node pull` command
///   already does unconditionally).
///
/// With NEITHER flag, this is a usage error (same as before `--to` existed —
/// `require_flag` below is untouched).
pub fn session_send(inv: &Invocation) -> Outcome {
    let cmd = "send";
    let to = inv
        .flags
        .get("to")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let id_present = inv.flags.get("id").map(|s| !s.trim().is_empty()).unwrap_or(false);
    if to.is_some() && id_present {
        return Outcome::usage(
            cmd,
            "usage: aoide send (--id <id> | --to <target>) [--submit] [--yes] -- <text …> \
             — --id and --to are mutually exclusive",
        );
    }
    if let Some(target) = to {
        return session_send_to(inv, &target);
    }
    let id = match require_flag(inv, "id") {
        Ok(v) => v,
        Err(o) => return o,
    };
    if inv.args.is_empty() {
        return Outcome::usage(
            cmd,
            "usage: aoide send --id <id> [--submit] [--yes] -- <text …>",
        );
    }
    deliver_local(inv, &id)
}

/// The REAL kernel-attested sender resolution [`deliver_local`] uses in
/// production (LANE IDENTITY P-ID2, module doc): fetches the daemon's
/// CURRENT public key over a fresh, ~100ms-bounded `ping` round trip
/// (`aoide_client::daemon::daemon_seal_pubkey_hex` — never cached, never
/// read from a file; that function's own doc explains why) and, if that
/// succeeds, walks THIS process's own real `/proc` ancestry via
/// [`crate::graph::identity::attested_sender`] to find a verified sealed session
/// among it. An unreachable daemon makes EVERY sender unidentified, not a
/// benign fallback: the credential's whole security property rests on a
/// LIVE daemon (OQ1-A, process liveness) — nothing to authenticate against
/// otherwise.
pub(in crate::graph) fn real_attested_sender(sessions: &[SessionRecord]) -> Option<String> {
    let pubkey = aoide_client::daemon::daemon_seal_pubkey_hex()?;
    crate::graph::identity::attested_sender(std::process::id() as i32, sessions, |rec| {
        crate::graph::identity::verify_seal_over(rec, &pubkey)
    })
}

/// Is the process that made this call the person's own, not an agent's? The
/// person is a process with no sealed session in its `/proc` ancestry, judged
/// with the live daemon key. A daemon that cannot be asked, or a call with no
/// process to walk, is an agent: when in doubt, a peer.
fn real_caller_is_person(pid: i32, sessions: &[SessionRecord]) -> bool {
    let Some(pubkey) = aoide_client::daemon::daemon_seal_pubkey_hex() else {
        return false;
    };
    crate::graph::identity::attested_sender(pid, sessions, |rec| {
        crate::graph::identity::verify_seal_over(rec, &pubkey)
    })
    .is_none()
}

/// The person test for one call ([`real_caller_is_person`]) over the process
/// that actually made it: this process on the CLI door, the door's own peer on
/// the daemon door (aoided's ancestry is never the caller's). The MCP, A2A and
/// pair doors act on an agent's behalf, so no process of theirs is the person.
fn production_person(inv: &Invocation) -> impl Fn(&[SessionRecord]) -> bool {
    let pid = match inv.door {
        Door::Cli => Some(std::process::id() as i32),
        Door::Daemon => door_pid(inv),
        Door::Mcp | Door::A2a | Door::Pair | Door::Net => None,
    };
    move |sessions| pid.is_some_and(|pid| real_caller_is_person(pid, sessions))
}

/// The REAL attested-wrap resolution [`hook_ensure_session`] uses in
/// production (P-QOL-C §1): the same live daemon-key fetch
/// [`real_attested_sender`] makes, delegated to
/// [`crate::graph::identity::attested_wrap`] (the conducted-ancestor-only
/// walk) instead of `attested_sender`'s any-sealed-ancestor one, walked from
/// `hook_pid` — the HOOK process's own real pid (the pid the door stamped,
/// `DAEMON_PEER_PID_FLAG`), never this process's own `std::process::id()`
/// when running daemon-side. An unreachable daemon or an unreadable roster
/// makes every hook unattested (`None`), never a benign fallback — same
/// fail-closed posture as `real_attested_sender`.
fn real_attested_wrap(hook_pid: i32) -> Option<String> {
    let pubkey = aoide_client::daemon::daemon_seal_pubkey_hex()?;
    let sessions: SessionsFile = load_stage(&sessions_path()).ok()?;
    crate::graph::identity::attested_wrap(hook_pid, &sessions.sessions, |rec| {
        crate::graph::identity::verify_seal_over(rec, &pubkey)
    })
}

/// `HookAction::Start`'s own parent resolution (P-QOL-C §3): attested kernel
/// evidence outranks the ordinary same-user `AOIDE_SESSION_ID` env var, the
/// SAME order [`hook_ensure_session_with`]'s fresh branch already resolves
/// in. Pure — `attested` and `env_parent` are already-resolved values, not a
/// pid to walk — so the preference order is directly testable without a
/// live daemon: [`real_attested_wrap`] itself always resolves `None` under
/// this crate's fixtures (a dead `AOIDE_DAEMON_SOCKET` by design,
/// `aoide_test_support::isolated_mail_root`'s own doc). `env_parent` is
/// borrowed because on both arms it is the caller's own claim
/// ([`own_parent_claim`] / [`HOOK_PARENT_FLAG`]), never a value this function
/// goes looking for.
fn start_parent(attested: Option<String>, env_parent: Option<&str>) -> Option<String> {
    attested.or_else(|| env_parent.map(str::to_string))
}

/// What a hook's own parent claim resolved to against the hook process's real
/// ancestry — the ruling that a claim is never trusted blindly: the ID is
/// whatever the caller says, but the CHECK is a `/proc` walk of `hook_pid`.
#[derive(Debug, PartialEq, Eq)]
enum ParentClaim {
    /// Nothing claimed, or nothing to check a claim against (the record's own
    /// id, filtered at the call sites), or no walkable pid at all — the
    /// daemon-side "the door stamped no pid" case. Register parentless.
    Unclaimed,
    /// The claim stands. `checked` records WHICH way it stood: `true` when the
    /// claimed record carries a pid that really is in `hook_pid`'s ancestry
    /// (kernel evidence), `false` when there was no pid to compare — a
    /// hook-registered parent is pid-less by construction (`payload_pid`'s own
    /// doc) — or no record to find. The distinction exists only so the audit
    /// note can say which one happened; both accept.
    Linked { id: String, checked: bool },
    /// The claim names a pid-carrying record this hook process is NOT running
    /// under — a stale or fabricated `AOIDE_SESSION_ID`. DROPPED.
    Contradicted(String),
}

impl ParentClaim {
    /// The parent to register, when the claim survived.
    fn linked(&self) -> Option<&str> {
        match self {
            ParentClaim::Linked { id, .. } => Some(id),
            _ => None,
        }
    }
}

/// [`ParentClaim`]'s ONE decision, shared by both arms of the hook door:
/// `session_hook` hands it the same two inputs either way — the hook process's
/// own real pid, and the claim from THAT process's env — so the arms cannot
/// drift. On the CLI arm `hook_pid` is this process (its env is the claim's
/// source too); on the daemon arm both arrive over the dispatch hop, and the
/// pid is the door's own `SO_PEERCRED` stamp rather than anything the caller
/// typed (`DAEMON_PEER_PID_FLAG`).
///
/// The check is [`pid_ancestry`], the same real-`/proc` walk
/// `window::ancestry_parent` and the attested-wrap resolution already stand on,
/// so the answer is kernel evidence about the CLAIMER rather than anything the
/// caller could assert: an ordinary same-user variable can name any session it
/// likes, and a session whose own pid is not in this walking process's ancestry
/// was never this harness's launcher. A pid-less record cannot contradict
/// anything — there is no fact to check, and the CLI arm has always taken it
/// (that is exactly how a hook-registered parent links its child), so it is
/// taken here too. A claim naming no record at all is `Linked` on the same
/// grounds: nothing contradicts it, and refusing it would change the CLI arm's
/// own answer rather than verify it.
///
/// `hook_pid: None` — no walkable pid — is `Unclaimed` for every claim. That
/// is the daemon arm with no door-stamped pid, and it must not be papered over
/// with this process's own pid: daemon-side that is `aoided`, whose ancestry
/// would "verify" whatever the caller asserted about the daemon's own tree.
fn resolve_parent_claim(
    hook_pid: Option<i32>,
    claim: Option<&str>,
    sessions: &[SessionRecord],
) -> ParentClaim {
    let (Some(hook_pid), Some(id)) = (hook_pid, claim) else {
        return ParentClaim::Unclaimed;
    };
    match sessions.iter().find(|s| s.session_id == id).and_then(|s| s.pid) {
        Some(pid) if !pid_ancestry(hook_pid).contains(&(pid as i32)) => {
            ParentClaim::Contradicted(id.to_string())
        }
        Some(_) => ParentClaim::Linked { id: id.to_string(), checked: true },
        None => ParentClaim::Linked { id: id.to_string(), checked: false },
    }
}

/// The one wording for a dropped claim, folded onto the hook's own `Outcome`
/// (and therefore into the audit record every door writes for that outcome) by
/// both action sites that can resolve one.
fn contradicted_claim_note(claim: &str) -> String {
    format!("hook parent claim `{claim}` contradicted by this hook's own /proc ancestry — not used")
}

/// And the one wording for a claim that STOOD, on the daemon arm only: a claim
/// that crossed the hop is a trust decision taken inside this process on
/// another process's word, so it leaves a trace whether or not it was
/// contradicted (the CLI arm's claim is this process's own env — the same
/// process that walks it — and reporting it would say nothing the record does
/// not already say on every launch).
fn linked_claim_note(claim: &str, checked: bool) -> String {
    if checked {
        format!("hook parent claim `{claim}` verified against this hook's own /proc ancestry")
    } else {
        format!("hook parent claim `{claim}` taken unchecked (its record carries no pid)")
    }
}

/// The trace a resolved claim leaves on the outcome — and therefore in the
/// audit record every door writes for it. `daemon_arm` is `may_ring`'s own
/// fact (`inv.door == Door::Daemon`, the only door that serves a hook over the
/// hop): a claim that crossed the hop is reported whether it stood or was
/// dropped, so every cross-process trust decision this door makes is legible
/// after the fact; the local arm's own env claim is not (see
/// [`linked_claim_note`]), while a CONTRADICTION is reported from either arm —
/// a dropped claim is never routine, wherever it was dropped.
fn claim_trace(claim: &ParentClaim, daemon_arm: bool) -> Option<String> {
    match claim {
        ParentClaim::Contradicted(c) => Some(contradicted_claim_note(c)),
        ParentClaim::Linked { id, checked } if daemon_arm => Some(linked_claim_note(id, *checked)),
        _ => None,
    }
}

/// The exact body `--id` has always run, factored out so [`session_send_to`]'s
/// LOCAL resolution branch re-drives it unmodified rather than reimplementing
/// any piece of the gate/pending/provenance/audit path — the phase's SACRED
/// invariant. `id` is re-owned into a `String` immediately so every line
/// below is byte-identical to the pre-P-C3 function body (no `&id`/`id`
/// reference-vs-owned churn to review).
fn deliver_local(inv: &Invocation, id: &str) -> Outcome {
    deliver_local_with(inv, id, real_attested_sender)
}

/// Re-drives a held send on approval. `operator` is the fact the hold recorded
/// about its sender, never the approver's: the approver's own process is not the
/// sender of a send an agent held.
pub(in crate::graph) fn session_send_held(inv: &Invocation, id: &str, operator: bool) -> Outcome {
    deliver_local_as(inv, id, real_attested_sender, move |_| operator)
}

/// The longest a native send may run before its child is killed and reaped.
const NATIVE_DEADLINE: std::time::Duration = std::time::Duration::from_secs(10);

/// Runs a harness's native send (`eidolon send … -`) with `message` on stdin.
/// Exit 0 is accepted; anything else is its stderr, as the refusal.
fn native_deliver(argv: &[String], message: &str) -> Result<(), String> {
    use std::io::Write as _;
    use std::process::{Command, Stdio};
    let mut child = Command::new("eidolon")
        .args(argv)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot run eidolon: {e}"))?;
    let mut stdin = child.stdin.take().expect("piped stdin");
    let text = message.to_owned();
    // The write runs beside the wait: a child that never reads its stdin is
    // held by the deadline, and killing it closes the pipe under the writer.
    let writer = std::thread::spawn(move || stdin.write_all(text.as_bytes()));
    let end = std::time::Instant::now() + NATIVE_DEADLINE;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < end => std::thread::sleep(std::time::Duration::from_millis(20)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = writer.join();
                return Err(format!("eidolon did not return within {}s and was killed", NATIVE_DEADLINE.as_secs()));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = writer.join();
                return Err(e.to_string());
            }
        }
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    writer
        .join()
        .unwrap_or_else(|_| Err(std::io::Error::other("the stdin writer panicked")))
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// Write `payload` to `stream`, then — when `submit` is set — a SEPARATE,
/// LATER write of `submit_key` alone, sleeping `delay` in between (task
/// #124; see [`SUBMIT_KEYSTROKE_DELAY`]'s doc comment for why this must be
/// two writes, never one concatenated write). `delay` is a parameter, not a
/// hardcoded read of the constant, so a test can pass a real, observable gap
/// directly — [`deliver_local_with`] is the one production caller inside this
/// crate, and it always passes [`SUBMIT_KEYSTROKE_DELAY`].
///
/// `pub`: the ring (`graph/doorbell.rs`, P-M5a-2) is the second production
/// caller — raw injection into a target wrap's socket, no gate, no provenance
/// prefix, exactly this function's own contract — and `aoide-server`'s
/// `spawn --prompt` the third, typing a brand-new session's first turn over the
/// same control socket. Every pty injection in the tree goes
/// through here, which is the point: the keystroke shape (payload, flush, the
/// gap, then the TARGET's own submit key alone) has one implementation.
pub fn write_delivery(
    stream: &mut UnixStream,
    payload: &[u8],
    submit: bool,
    submit_key: &str,
    delay: std::time::Duration,
) -> std::io::Result<()> {
    use std::io::Write as _;
    stream.write_all(payload)?;
    stream.flush()?;
    if submit {
        std::thread::sleep(delay);
        stream.write_all(submit_key.as_bytes())?;
        stream.flush()?;
    }
    Ok(())
}

/// [`deliver_local`]'s actual body, parameterized over the sender-identity
/// resolver (LANE IDENTITY P-ID2) so the gate/pending/provenance/audit path
/// stays exhaustively table-testable WITHOUT a live daemon: production
/// wires [`real_attested_sender`]; tests inject a fixed resolver (or the
/// real `attested_sender`/`verify_seal_over` pair against a test keypair,
/// proving the actual cryptographic machinery, not a stub) — see `mod
/// tests` below.
pub(in crate::graph) fn deliver_local_with(
    inv: &Invocation,
    id: &str,
    resolve_sender_id: impl Fn(&[SessionRecord]) -> Option<String>,
) -> Outcome {
    deliver_local_as(inv, id, resolve_sender_id, production_person(inv))
}

/// [`deliver_local_with`] with the person test given: `person` answers whether
/// the sender of this send is the person (`--operator` on a native call, and
/// the fact a hold records). Tests and a re-drive on approval name the answer.
pub(in crate::graph) fn deliver_local_as(
    inv: &Invocation,
    id: &str,
    resolve_sender_id: impl Fn(&[SessionRecord]) -> Option<String>,
    person: impl Fn(&[SessionRecord]) -> bool,
) -> Outcome {
    let cmd = "send";
    // Accept the exact `session:<id>` form `graph --json` emits for a
    // node id, so a copy-pasted id round-trips through `--id` — mirrors
    // `focus_session`'s identical `session:` stripping (strillix `hypr/focus.rs`). Only this
    // known prefix is special-cased; anything else passes through untouched
    // and still falls into the `unknown session` error below, same as
    // before this fix. `--to`'s LOCAL branch already hands in a bare,
    // resolver-produced id (`aoide_storage::addr::resolve`, itself now
    // prefix-tolerant too), so this is a no-op on that path.
    let id = id.strip_prefix("session:").unwrap_or(id).to_string();
    let text = inv.args.join(" ");
    let submit = inv.flag_present("submit");
    let yes = inv.flag_present("yes");

    let file: SessionsFile = match load_stage(&sessions_path()) {
        Ok(f) => f,
        Err(e) => return stage_error(cmd, e),
    };
    let Some(rec) = file.sessions.iter().find(|s| s.session_id == id) else {
        let out = Outcome::error(cmd, format!("unknown session `{id}`"))
            .with_data(json!({ "reason": "session-not-found", "id": id }));
        audit_send(inv, "error", &out.message, &text);
        return out;
    };
    // A `kind:"app"` record (P-CX, `docs/architecture/CODEX-INTEGRATION.md`)
    // is a task inside a desktop app aoide does not conduct — no socket ever
    // exists to fill in, so this must never fall through to the ordinary
    // `not-conductable` refusal below (which implies a retry might work) or
    // to any other executor. Checked before `is_conductable_now` so an
    // app record's absent socket is never misread as the ordinary case.
    if rec.kind.as_deref() == Some("app") {
        let out = Outcome::error(
            cmd,
            format!(
                "session `{id}` lives inside the desktop app that owns its server; aoide has no channel to it"
            ),
        )
        .with_data(json!({ "reason": "codex-app-unsupported", "id": id }));
        audit_send(inv, "error", &out.message, &text);
        return out;
    }
    // `--harness <name>`: the target must be a wrap of that harness. A shell wrap or
    // another harness's wrap is refused here, before the gate, so `--yes` cannot
    // type chat text into a bare shell.
    if let Some(harness) = inv.flags.get("harness").map(|h| h.trim()).filter(|h| !h.is_empty()) {
        if rec.shell || rec.agent != harness {
            let out = Outcome::error(
                cmd,
                format!(
                    "`{id}` is not a `{harness}` session: it runs `{}`{}, so nothing was typed",
                    aoide_protocol::untrusted::strip_unsafe(&rec.agent),
                    if rec.shell { " in a shell" } else { "" }
                ),
            )
            .with_data(json!({ "reason": "not-that-harness", "sessionId": id, "harness": harness, "agent": rec.agent, "shell": rec.shell }));
            audit_send(inv, "not-that-harness", &out.message, &text);
            return out;
        }
    }
    let is_conductable = super::doc::is_conductable_now(rec);
    let socket = rec.socket.clone().filter(|s| !s.is_empty());
    if !is_conductable {
        let message = match (rec.conductable == Some(true), socket.as_deref()) {
            (true, Some(path)) => {
                format!("session `{id}` is not conductable (control socket file `{path}` is gone)")
            }
            _ => format!("session `{id}` is not conductable (no control socket)"),
        };
        let out = Outcome::error(cmd, message)
            .with_data(json!({ "reason": "not-conductable", "id": id }));
        audit_send(inv, "error", &out.message, &text);
        return out;
    }
    let socket = socket.unwrap();

    // The gate (LANE IDENTITY P-ID2, G1/G2 close). `--yes` and the global
    // autogate switch outrank identity entirely in `send_gate`'s own
    // precedence, so the kernel-attested sender resolution — a live daemon
    // round trip, `real_attested_sender`'s own doc — only runs when it can
    // actually change the outcome; skipping it otherwise is both a real
    // cost saving and correct (identity is irrelevant to those two arms).
    // Once resolved, the sender's own session id feeds the SAME
    // parent/sibling predicates as before — only WHERE that id comes from
    // changed: `resolve_sender_id` (module doc), never `AOIDE_SESSION_ID`.
    // The old client-side self-send guard is GONE (send.rs's own former
    // ~566): it existed because the env var could be forged to equal the
    // sender's own id, trivially satisfying "shares a live parent with
    // itself." A kernel-attested id cannot be forged the same way, but a
    // session genuinely running `aoide send --id <its-own-real-id>` from
    // within itself still resolves truthfully to itself — the protection
    // against THAT moved to the RECEIVING end instead
    // (`graph/conduct.rs`'s accept loop refuses any connection whose
    // peercred-derived ancestry roots back to the target's OWN session,
    // unconditionally, un-bypassably — stronger than the old guard, which
    // only ever covered well-behaved callers of `aoide send`).
    // The parent a gate may honour: attested by the spawn stamp (see
    // [`attested_parent_of`]), never a bare `parentSessionId`.
    let target_parent = attested_parent_of(rec).map(str::to_string);
    // What a door earns. The CLI and daemon doors can approve, so `--yes` and
    // the autogate switch outrank identity and identity is read only when
    // neither decides. MCP cannot approve: it earns the two rules that rest on
    // an attested sender and nothing else, so it always walks its own ancestry
    // and never reads `--yes` or the switch. The A2A door runs inside aoided
    // with no sealed ancestor to walk, so it earns nothing.
    let may_approve = inv.door.can_approve();
    let walks_ancestry = may_approve || inv.door == Door::Mcp;
    let attested = if walks_ancestry && !(may_approve && (yes || autogate_env())) {
        resolve_sender_id(&file.sessions)
    } else {
        None
    };
    let is_parent = sender_is_parent(attested.as_deref(), target_parent.as_deref());
    let sender_parent: Option<String> = attested
        .as_deref()
        .and_then(|sid| file.sessions.iter().find(|s| s.session_id == sid))
        .and_then(attested_parent_of)
        .map(str::to_string);
    let parent_live = target_parent
        .as_deref()
        .filter(|p| !p.is_empty())
        .and_then(|p| file.sessions.iter().find(|s| s.session_id == p))
        .map(|r| aoide_protocol::canonical_state(&r.state) != "done")
        .unwrap_or(false);
    let is_sibling = siblings_share_live_parent(sender_parent.as_deref(), target_parent.as_deref(), parent_live);
    let gate = if may_approve {
        send_gate(yes, is_parent, is_sibling)
    } else {
        attested_gate(is_parent, is_sibling)
    };
    // The provenance attribution — `--from` or `AOIDE_SESSION_ID` (see
    // [`resolve_sender`]) — is resolved once here, from the ORIGINAL
    // invocation, and reused for the delivered payload's prefix (below), so a
    // queued-then-approved send still names whoever queued it, not whoever
    // approved it. Over MCP the attested session is the attribution, never the
    // label the caller typed: that rides only as a claim. What a PARKED send
    // is recorded under is not this: the door derives it ([`pending_origin`]),
    // because the queue's cap and the approver's screen must not take a
    // caller's word for who it is.
    let attributed_sender = if inv.door == Door::Mcp { attested.clone() } else { resolve_sender(inv) };
    if !gate.delivers() {
        let origin = match pending_origin(inv, || attested.clone()) {
            Ok(origin) => origin,
            Err(spelled) => {
                let out = Outcome::refuse(
                    cmd,
                    Kind::Refused,
                    format!("send to `{id}` not queued: `--from {spelled}` names a source only a door can derive"),
                    "`node:`, `addr:` and `mcp` sources are recorded by the door a send arrives through, \
                     so a caller cannot claim one",
                    Fix::None("leave --from off, or give a label of your own"),
                )
                .with_fields(json!({ "reason": RESERVED_FROM, "id": id, "from": spelled }));
                audit_send(inv, "refused", &out.message, &text);
                return out;
            }
        };
        match record_pending(&id, &text, submit, &origin, person(&file.sessions), None, &HoldLog::of(inv)) {
            Ok(()) => {}
            Err(HoldRefused::Stage(e)) => return stage_error(cmd, e),
            Err(HoldRefused::Full) => {
                let what = match origin.from.as_deref() {
                    Some(from) => format!(
                        "send to `{id}` not queued: `{from}` already holds {PENDING_CAP_PER_SOURCE} pending sends"
                    ),
                    None => format!(
                        "send to `{id}` not queued: unattributed senders already hold {PENDING_CAP_PER_SOURCE} pending sends"
                    ),
                };
                let out = Outcome::refuse(
                    cmd,
                    Kind::Refused,
                    what,
                    "the approval queue holds a bounded number of sends per sender, so one sender cannot fill it",
                    Fix::Run("aoide session pending list".to_string()),
                )
                .with_fields(json!({
                    "reason": PENDING_FULL,
                    "id": id,
                    "from": origin.from,
                    "cap": PENDING_CAP_PER_SOURCE,
                }));
                audit_send_noted(inv, "refused", &out.message, &text, origin.note());
                return out;
            }
            Err(HoldRefused::TooLarge(bytes)) => {
                // A door that can approve may deliver the text itself, so its
                // refusal names that way out; no other door has one.
                let way_out: &'static str = if may_approve {
                    "send less text at a time, or pass --yes to deliver this one now"
                } else {
                    "send less text at a time"
                };
                let out = Outcome::refuse(
                    cmd,
                    Kind::Refused,
                    format!("send to `{id}` not queued: the entry is {bytes} bytes, over the {PENDING_ENTRY_MAX_BYTES} a held entry may be"),
                    "a human reads every held entry, and the queue file is rewritten whole on each change, \
                     so one entry is bounded in size",
                    Fix::None(way_out),
                )
                .with_fields(json!({
                    "reason": PENDING_TOO_LARGE,
                    "id": id,
                    "from": origin.from,
                    "bytes": bytes,
                    "maxBytes": PENDING_ENTRY_MAX_BYTES,
                }));
                audit_send_noted(inv, "refused", &out.message, &text, origin.note());
                return out;
            }
            Err(HoldRefused::FileFull) => {
                let out = Outcome::refuse(
                    cmd,
                    Kind::Refused,
                    format!("send to `{id}` not queued: the approval queue file is full at {PENDING_FILE_MAX_BYTES} bytes"),
                    "pending.json is rewritten whole on each change, so every source shares one bound",
                    Fix::Run("aoide session pending list".to_string()),
                )
                .with_fields(json!({ "reason": PENDING_FILE_FULL, "id": id, "from": origin.from }));
                audit_send_noted(inv, "refused", &out.message, &text, origin.note());
                return out;
            }
        }
        // `yes` asked for approval this door is not allowed to give: the send
        // still parks, and the caller is told why, in the taught line.
        let refused = yes && !may_approve;
        let message = if refused {
            format!("send to `{id}` held pending approval — {DOOR_CANNOT_APPROVE}")
        } else {
            format!("send to `{id}` held pending approval (no --yes / autogate)")
        };
        let out = Outcome::ok(cmd, message)
            .changed(vec![format!("pending send queued for {id}")])
            .with_data(json!({
                "id": id,
                "state": "pending",
                "delivered": false,
                "submit": submit,
                "gate": gate.label(),
                "approvalRefused": refused,
            }));
        audit_send_noted(inv, "pending", &out.message, &text, origin.note());
        return out;
    }

    // Deliver: connect + write the payload, THEN — on --submit — a SEPARATE
    // later write of the target's own submit keystroke (see
    // SUBMIT_KEYSTROKE_DELAY below for why this is two socket writes, never
    // one concatenated write). Resolved from `rec.agent` through the SAME
    // profile lookup `session permit` uses (`profile_for_agent`, promoted
    // `pub(in crate::graph)` in permit.rs) — an unregistered/empty agent
    // falls back to claude's `\n`, exactly as that lookup already does; no
    // second resolver. The provenance prefix (see [`provenance_prefix`]) is
    // then prepended to the payload as a whole — since the prefix itself is
    // newline-free, that lands it on the payload's first line only, never
    // disturbing a later line. The title (`one_line_title`), the
    // `names_the_node` check, and the audit `untrusted_data` below all keep
    // reading the ORIGINAL `text`, never this prefixed payload.
    let submit_key = super::permit::profile_for_agent(&rec.agent).submit_key;
    let mut payload = text.clone();
    // Display-only: the prefix names the sender by petname+tail when the
    // ALREADY-LOADED roster (`file.sessions`) resolves one, never the raw id
    // — `attributed_sender` itself (the raw id) is what `record_pending` and
    // `audit_send` still see, unaffected by this mapping.
    //
    // A send ATTRIBUTED TO THE TARGET ITSELF (`--from <target-id>`, or a
    // genuine env self-send) is never prefixed: "from yourself:" attributes
    // nothing, and the one caller that legitimately produces this shape —
    // `resurrect`'s restore delivery, putting a session's own prior
    // bytes back at its own prompt — needs those bytes verbatim (a prefixed
    // re-exec is a shell syntax error). Note this keys off the ATTRIBUTED
    // sender, never the gate's own kernel-attested sender identity (LANE
    // IDENTITY P-ID2) — restore is delivered from another session's env,
    // which is exactly why it was mis-prefixed. Not a gate widening:
    // attribution was already caller-asserted (`--from ""` is the
    // documented explicit-anonymous form that also skips the prefix), and
    // the audit line still records the attributed sender either way.
    //
    // A send to a SHELL target (#116) is likewise never prefixed, for the
    // SAME "the delivered bytes must arrive verbatim" reasoning restore
    // delivery already established (this discipline's precedent). A shell
    // has no concept of an attribution comment on its input — `rec.agent`
    // being `"shell"` (a plain terminal, `window.rs`'s auto-registration)
    // or empty (an unregistered/legacy record, the same fallback
    // `profile_for_agent` already treats as shell-shaped) means whatever
    // reaches the socket is read as a COMMAND LINE, not a message a human
    // or agent reads — `from <sender>: rm -rf /tmp/x` is not the command
    // `rm -rf /tmp/x`, corrupting it exactly like an unprefixed restore
    // would have. An AGENT target (any other `rec.agent`) still gets the
    // prefix: a prompt is not a command line, and the agent benefits from
    // seeing who sent it. Either way the audit line ([`audit_send`])
    // records the attributed sender regardless — this only ever changes
    // what rides in the bytes written to the socket.
    let attributed_to_target = attributed_sender.as_deref() == Some(id.as_str());
    let is_shell_target = matches!(rec.agent.as_str(), "" | "shell");
    let prefix_sender = attributed_sender
        .as_deref()
        .filter(|_| !attributed_to_target && !is_shell_target)
        .map(|s| display_sender(s, &file.sessions));
    if let Some(prefix) = provenance_prefix(prefix_sender.as_deref(), &text) {
        payload = format!("{prefix}{payload}");
    }
    // A harness with a native send (eidolon) takes the text through its own CLI,
    // on stdin, never the socket. The attributed sender rides only in the audit
    // line: the native call names the sender `aoide`, and `--operator` marks a
    // send by the person, judged over the calling process ([`production_person`]),
    // never over `AOIDE_SESSION_ID`.
    let native_landing = agent_profile(&rec.agent).and_then(|p| p.native_send).is_some();
    if let Some(native) = agent_profile(&rec.agent).and_then(|p| p.native_send) {
        if let Err(e) = native_deliver(&native(&id, person(&file.sessions)), &text) {
            let out = Outcome::error(cmd, format!("native send to `{id}` failed: {e}"))
                .with_data(json!({ "reason": "native-send-failed", "id": id, "agent": rec.agent }));
            audit_send(inv, "error", &out.message, &text);
            return out;
        }
    } else {
        match UnixStream::connect(&socket) {
            Ok(mut stream) => {
                if let Err(e) =
                    write_delivery(&mut stream, payload.as_bytes(), submit, submit_key, SUBMIT_KEYSTROKE_DELAY)
                {
                    let out = Outcome::error(cmd, format!("failed to inject into `{id}`: {e}"))
                        .with_data(json!({ "reason": "socket-write-failed", "id": id, "socket": socket }));
                    audit_send(inv, "error", &out.message, &text);
                    return out;
                }
            }
            Err(e) => {
                let out = Outcome::error(cmd, format!("control socket for `{id}` unreachable: {e}"))
                    .with_data(json!({ "reason": "socket-unreachable", "id": id, "socket": socket }));
                audit_send(inv, "error", &out.message, &text);
                return out;
            }
        }
    }

    // File this delivered message into the mailbase as a receipt (messaging
    // plan P-M1, `docs/architecture/MAIL.md`, `state/mail/base.jsonl`) —
    // this is the ONE seam that covers every route a message takes to land
    // here: a direct `--id` send, a `--to <local target>` (re-drives this
    // exact function), a `pending approve` re-drive, AND the A2A server's
    // `do_inject` (`crates/server/src/a2a.rs`) — `do_inject` builds a
    // `send --id` invocation and calls `session_send` too, which for a
    // same-box `contextId` can only ever reach THIS branch (it never sets
    // `--to`). See `aoide_storage::mail`'s module doc for the full
    // reasoning and why `do_inject` does not file a second entry of its
    // own.
    //
    // `from` is `attributed_sender` — the SAME resolved sender the audit
    // line and the provenance prefix above already computed, empty string
    // for an anonymous/unresolved sender (`file_receipt`'s `from` is a
    // plain `&str`, not optional). `text` is the ORIGINAL message, not
    // `payload` (which carries the provenance prefix and/or submit
    // keystroke actually written to the socket). `to_name` is `id`: a
    // receipt's `to` is the session it was delivered to, not a mailbox
    // name a human reads by — MAIL.md's ruling that context is dropped,
    // not carried (a receipt is filed and forgotten, never read back by
    // `mail read`).
    //
    // Best-effort by design: a mailbase write failing must never turn an
    // ALREADY-DELIVERED message into a reported failure — any error is
    // folded into `changed` below, the returned status stays `Ok`.
    let mail_note = match aoide_storage::mail::file_receipt(
        attributed_sender.as_deref().unwrap_or(""),
        &id,
        &text,
    ) {
        Ok(()) => None,
        Err(e) => Some(format!("(mail filing failed: {e})")),
    };

    // Auto-rename the node to a one-line form of the delivered task — unless
    // the text is a keystroke answer rather than a task (see [`names_the_node`]).
    let renamed = names_the_node(&text);
    let title = if renamed {
        one_line_title(&text)
    } else {
        String::new()
    };
    let total_bytes = payload.len() + if submit { submit_key.len() } else { 0 };
    let mut changed = vec![format!("injected {total_bytes} byte(s) into {id}")];
    if let Some(note) = mail_note {
        changed.push(note);
    }
    if renamed {
        match set_session_title(&id, &title) {
            Ok(()) => changed.push(format!("session {id}: title → {title}")),
            Err(e) => changed.push(format!("(title update failed: {e})")), // delivery already happened.
        }
    }

    // A native send lands in the harness's own CLI, which reports nothing back:
    // it is `delivered-unverified` here, the word the spawn path uses too.
    let word = if native_landing { "delivered-unverified" } else { "delivered" };
    let out = Outcome::ok(cmd, format!("{word} to `{id}` ({})", gate.label()))
        .changed(changed)
        .with_data(json!({
            "id": id,
            "state": word,
            "delivered": true,
            "submit": submit,
            "title": title,
            "gate": gate.label(),
        }));
    // An MCP send names the session the kernel attested, with the caller's own
    // label beside it as a claim, exactly as a parked one does.
    match inv.door {
        Door::Mcp => {
            let note = pending_origin(inv, || attested.clone()).ok().and_then(|origin| origin.note());
            audit_send_noted(inv, word, &out.message, &text, note);
        }
        _ => audit_send(inv, word, &out.message, &text),
    }
    out
}

// ── `--to <target>`: local-or-remote resolution (messaging plan P-C3) ───────

/// `--to <target>` resolution: turns `target` into either a LOCAL session id
/// (re-drives [`deliver_local`] unchanged — same gate/pending/provenance/
/// audit) or a REMOTE node+session (delivered over A2A `message/send`, see
/// [`deliver_remote`]). Ambiguity is always a hard error at every tier —
/// send is a delivering action, never narrows or guesses (mirrors
/// `aoide_storage::addr`'s own "ambiguity is an error, never first-match"
/// rule in its home context, restated here for send specifically).
fn session_send_to(inv: &Invocation, target: &str) -> Outcome {
    let cmd = "send";
    if inv.args.is_empty() {
        return Outcome::usage(
            cmd,
            "usage: aoide send --to <target> [--submit] [--yes] -- <text …>",
        );
    }
    let text = inv.args.join(" ");

    let file: SessionsFile = match load_stage(&sessions_path()) {
        Ok(f) => f,
        Err(e) => return stage_error(cmd, e),
    };
    let host = aoide_storage::display::local_host_name();
    let ids: HashSet<&str> = file.sessions.iter().map(|s| s.session_id.as_str()).collect();
    let candidates: Vec<LocalCandidate<'_>> = file
        .sessions
        .iter()
        .map(|s| {
            let role = if resolved_parent(s, &ids).is_some() { "child" } else { "root" };
            LocalCandidate { session_id: &s.session_id, petname: s.petname.as_deref(), role }
        })
        .collect();
    let nodes = aoide_storage::node_store::load_nodes();
    let node_names: Vec<&str> = nodes.iter().map(|p| p.name.as_str()).collect();
    // P-D5's hub option, wired at its own ROUTING consumer (P-D6 rider,
    // `docs/architecture/AOIDED.md`'s "The hub option": "address resolution
    // prefers the hub as the default remote target when a --to query
    // matches no local session and names no explicit node") — every OTHER
    // tier (exact id, tail4, petname, host/role/petname, an explicit
    // `node/<rest>` prefix) still wins outright; the hub only ever fills in
    // for an otherwise-`NotFound` query. `who.rs`'s own `apply_filter` is a
    // LISTING/display filter, not a route, and deliberately keeps the plain
    // `addr::resolve` — the design doc names exactly two hub-preference
    // consumers (this `--to` resolution and the mail relay),
    // neither of which is `who`'s display semantics.
    let hub = nodes.iter().find(|p| p.hub).map(|p| p.name.as_str());

    match addr::resolve_with_hub(target, &host, &candidates, &node_names, hub) {
        Resolution::Local(id) => deliver_local(inv, &id),
        Resolution::Remote { node, query } => match node_record(cmd, &nodes, &node) {
            Ok(p) => deliver_remote(inv, p, &query),
            // `addr::resolve` only ever names a node it was HANDED in
            // `node_names` above (built from this SAME `nodes` slice), so a
            // miss here is unreachable in practice — a defensive clean error
            // rather than an unwrap/panic.
            Err(out) => {
                audit_send(inv, "error", &out.message, &text);
                out
            }
        },
        Resolution::Ambiguous(ids) => {
            let out = Outcome::error(
                cmd,
                format!(
                    "`{target}` is ambiguous — {} local session(s) match: {}",
                    ids.len(),
                    ids.join(", ")
                ),
            )
            .with_data(json!({ "reason": "ambiguous", "target": target, "candidates": ids }));
            audit_send(inv, "error", &out.message, &text);
            out
        }
        Resolution::NotFound => {
            // addr.rs's documented "bare known-node-name" decision: a
            // slash-free token that names a registered node but matches no
            // local session is `NotFound`, not `Remote` (there is no
            // `<rest>` to defer without a slash) — hint the `node/<rest>`
            // form the user probably meant instead of leaving them guessing.
            let hint = if !target.contains('/') && node_names.contains(&target) {
                format!(
                    " (`{target}` names a known node, not a local session — did you mean `{target}/<session>`?)"
                )
            } else {
                String::new()
            };
            let out = Outcome::error(cmd, format!("no session matches `{target}`{hint}"))
                .with_data(json!({ "reason": "not-found", "target": target }));
            audit_send(inv, "error", &out.message, &text);
            out
        }
    }
}

/// Which of `--submit`/`--yes` the caller actually passed on THIS
/// invocation — both are accepted-but-unused for a `--to` remote send (see
/// [`deliver_remote`]'s doc), so this is purely for surfacing that fact back
/// to the caller, never for a gating decision. Order matches flag
/// declaration order in `commands/graph.rs`.
fn ignored_remote_flags(inv: &Invocation) -> Vec<&'static str> {
    let mut flags = Vec::new();
    if inv.flag_present("submit") {
        flags.push("submit");
    }
    if inv.flag_present("yes") {
        flags.push("yes");
    }
    flags
}

/// Deliver `text` to ONE remote session on `node`, resolved from `query`
/// against `node`'s CACHED graph (`state/node-cache/<node>.json`) — a live
/// pull is deliberately NOT performed here (the plan's own call: the cache
/// is the addressing source for `send`; `session --hosts` is the probe
/// command). No cache
/// at all (node never pulled) is a clean error pointing at `node pull`,
/// never a silent auto-pull — a send should be predictable, not trigger a
/// network fetch the user didn't ask for.
///
/// **GATING**: unlike [`deliver_local`], this function runs NO gate at all —
/// `--yes`/pending/autogate (`send_gate`, `record_pending`) are a
/// LOCAL-SOCKET concept: they decide whether THIS process writes to a
/// socket it owns. A remote send is always ATTEMPTED over the network,
/// exactly like `node pull` already does unconditionally.
/// It does resolve one identity — the `aoide/from` claim
/// ([`remote_parent_claim`], P-RSA S5) — but that is a CLAIM the far door
/// judges, not a gate here: this side only refuses to sign a value the far
/// door would reject outright.
/// The RECEIVING node's own `message_send` Inject arm
/// (`aoide-server::a2a::message_send` → `do_inject`) is where the real gate
/// lives: every inject it receives parks for a human, whatever this caller's
/// `--submit` flag says (CONTRACTS.md §6). So `--submit`/`--yes` are ACCEPTED
/// but UNUSED here — there is nothing on this side left for them to gate — and
/// NOT silently: [`ignored_remote_flags`] collects whichever of them was
/// actually passed and both delivery-attempt arms below fold a note into the
/// returned `Outcome` (`message` + `data.ignoredFlags`) so a caller who
/// habitually passes them sees they did nothing, rather than guessing.
///
/// No title auto-rename, no local provenance prefix: both are operations on
/// OUR OWN `sessions.json` graph node — a remote node's graph is a
/// projection this box doesn't own (`who.rs`'s own invariant, restated here
/// for the same reason). Authenticated cross-host provenance is #51's
/// scope, not this phase's (messaging plan, "Verified facts").
fn deliver_remote(inv: &Invocation, node: &aoide_storage::node_store::Node, query: &str) -> Outcome {
    deliver_remote_with(inv, node, query, remote_parent_claim)
}

/// The `aoide/from` claim a remote send carries (P-RSA S5) — the
/// KERNEL-ATTESTED sender, i.e. `node spawn`'s own resolution with no
/// `--parent` (`aoide_client::commands::resolve_remote_parent`), because `send`
/// has no `--parent` flag and the parent steering a child it spawned is exactly
/// the caller the spawn path stamped into that child's `remoteParent`. The
/// receiving door reads the claim only to stamp a spawn it admits, and a
/// network door parks the send for a human whatever the claim says. The env is
/// never read (an ambient `AOIDE_SESSION_ID` is the Osaka failure §4.1 closes),
/// so no daemon and no sealed ancestry simply means no claim.
///
/// `Err` is the resolver's own "this node would sign a claim the far door
/// refuses" case, and the two callers answer it differently because they were
/// asked for different things. `node spawn` REFUSES the call (a caller who
/// named a parentage gets one or hears why). A `send` DROPS the claim and sends
/// anyway, naming the reason on one warning line: it was never asked for a
/// parentage — the claim is a label the far door may audit, not the request —
/// and the door applies a malformed claim only to a spawn, so an inject
/// carrying one proceeds as one with none (`a2a.rs`'s `claimed_remote_parent`).
/// An unruly id costs this send its audit label and nothing else. Neither path
/// lets one reach the wire: the one that refuses never signs, the other signs
/// nothing.
fn remote_parent_claim() -> Result<Option<String>, String> {
    aoide_client::commands::resolve_remote_parent(None)
}

/// [`deliver_remote`]'s body, parameterized over the claim resolver for the
/// same reason [`deliver_local_with`] is parameterized over the sender-identity
/// resolver: the whole remote path stays testable with no daemon and no seal
/// key in the picture. Production wires [`remote_parent_claim`]; the test
/// injects a fixed one and reads the bytes the fake transport received.
fn deliver_remote_with(
    inv: &Invocation,
    node: &aoide_storage::node_store::Node,
    query: &str,
    resolve_claim: impl Fn() -> Result<Option<String>, String>,
) -> Outcome {
    let cmd = "send";
    let text = inv.args.join(" ");
    // `--submit`/`--yes` are accepted-but-unused for a remote send (see this
    // function's own doc) — a caller who habitually passes them gets no
    // hint they did nothing unless the Outcome says so. Collected once,
    // folded into BOTH arms of the delivery attempt below (success and
    // failure): the flags were equally inert either way, not just on a
    // success.
    let ignored = ignored_remote_flags(inv);
    let ignored_note = if ignored.is_empty() {
        String::new()
    } else {
        format!(
            " (--{} ignored — gating a remote send is the receiving node's job)",
            ignored.join(", --")
        )
    };

    let resolved = resolve_on_node(cmd, &node.name, query);
    match resolved {
        Ok(remote_id) => {
            // The `aoide/from` claim (P-RSA S5): who this node PROVES it is,
            // resolved before the body is built because the claim rides inside
            // the signed body digest. An unruly claim never stops the send (see
            // [`remote_parent_claim`]) — it is dropped here and reported on its
            // own warning line in BOTH arms below, since the claim was equally
            // absent whichever way the delivery went.
            let (from, claim_note) = match resolve_claim() {
                Ok(from) => (from, String::new()),
                Err(e) => (None, format!("\nnot claiming parent: {e}")),
            };
            // P-CHARTER: the mesh this delivery acts in. `send`'s target is a
            // NODE (`node/query`), so the record resolves it — the `--mesh`
            // typed, else the sole mesh holding `message`, else the home mesh;
            // a genuine tie refuses, naming the meshes.
            let named_mesh = aoide_client::commands::request_mesh(node, inv.flags.get("mesh").map(String::as_str), "message");
            let named_mesh = match named_mesh {
                Ok(m) => Some(m),
                Err(e) => return Outcome::error(cmd, format!("--mesh: {e}")).with_data(serde_json::json!({ "reason": "mesh-ambiguous" })),
            };
            match aoide_client::commands::send_message_to_node(node, &text, &remote_id, from.as_deref(), named_mesh.as_deref())
            {
                Ok(response) => {
                    let out = Outcome::ok(
                        cmd,
                        format!(
                            "delivered to `{remote_id}` on node `{}`{ignored_note}{claim_note}",
                            node.name
                        ),
                    )
                    .changed(vec![format!("sent to {}/{remote_id}", node.name)])
                    .with_data(json!({
                        "node": node.name,
                        "remoteSessionId": remote_id,
                        "delivered": true,
                        "response": response,
                        "ignoredFlags": ignored,
                    }));
                    audit_send(inv, "delivered", &out.message, &text);
                    out
                }
                Err(e) => {
                    // The far node's own words — a peer's bytes, so cleaned
                    // before they reach a terminal (`common::clean_line`: no
                    // control character, no `Cf` mark, one clipped line). Same
                    // rule, same helper, as the watch's `read_refused`.
                    let peer = common::clean_line(&e);
                    let out = Outcome::error(
                        cmd,
                        format!("delivering to `{remote_id}` on node `{}`: {peer}{ignored_note}{claim_note}", node.name),
                    )
                    .with_data(json!({
                        "reason": "node-send-failed", "node": node.name, "remoteSessionId": remote_id,
                        "ignoredFlags": ignored,
                    }));
                    audit_send(inv, "error", &out.message, &text);
                    out
                }
            }
        }
        Err(out) => {
            // Every refusal `resolve_on_node` can build — an unpulled node,
            // and the two query outcomes that name no single session — with
            // this door's own audit line. One arm, because there is one
            // definition of what each of them says (`remote::unresolved_remote`).
            audit_send(inv, "error", &out.message, &text);
            out
        }
    }
}

/// A Task sub-agent to create: its node id (`sub:<tool_use_id>`), a human name
/// (the Task description or subagent type), and the subagent type.
#[derive(Debug)]
struct SubSpawn {
    sub_id: String,
    name: String,
    agent_type: String,
}

/// The action a Claude-Code hook payload maps to (or nothing, for events we
/// deliberately ignore — the door is a no-op for everything unmapped).
#[derive(Debug)]
enum HookAction {
    Start { id: String, cwd: Option<String> },
    /// Set the live phase; `name` carries the first user prompt on
    /// UserPromptSubmit (used to name the session set-once), `None` otherwise.
    Phase {
        id: String,
        phase: String,
        name: Option<String>,
    },
    /// A tool started (PreToolUse). `owner` is the session, or `sub:<parent_
    /// tool_use_id>` when the tool ran inside a Task sub-agent (so a sub-agent's
    /// tool churn updates the sub-node, not its parent). `spawn` is Some when the
    /// tool IS a Task — create that child node.
    ToolStart {
        session: String,
        owner: String,
        activity: Option<String>,
        spawn: Option<SubSpawn>,
    },
    /// A tool finished (PostToolUse). `end_sub` closes the Task's child node.
    ToolEnd {
        session: String,
        owner: String,
        end_sub: Option<String>,
    },
    /// PostToolUse for an ASYNC `Agent` dispatch (`tool_response.isAsync == true`):
    /// the launch returned in single-digit ms but the background sub-agent runs
    /// on. Do NOT tear the node down; RE-KEY it from `sub:<tool_use_id>` to
    /// `sub:<agent_id>` (the only id the later SubagentStart/Stop carry) and clear
    /// the owner's foreground activity like a normal tool boundary.
    SubRekey {
        session: String,
        owner: String,
        from_sub_id: String,
        to_sub_id: String,
    },
    /// SubagentStart backstop: ensure the child node exists. `create` is true for
    /// the classic path (keyed by the Task's tool_use_id via `parent_tool_use_id`)
    /// so a missed PreToolUse(Task) is still recovered; it is false for the async
    /// `Agent` fallback (keyed by `agent_id`), which only confirms the re-keyed
    /// node and must never create a duplicate.
    SubEnsure {
        sub_id: String,
        session: String,
        agent_type: String,
        create: bool,
    },
    /// SubagentStop backstop: close the child node.
    SubEnd {
        sub_id: String,
    },
    /// Conditional phase: set `phase` ONLY if the session is still `working`,
    /// else a no-op. Guards the ambiguous idle Notification — a "waiting for your
    /// input" ping only means `awaiting` when the turn is still mid-flight (an
    /// unanswered AskUserQuestion); a settled `idle`/`done` session must not be
    /// flipped by the ~60s idle heartbeat.
    PhaseIfRunning { id: String, phase: String },
    /// The session ended. `continues`: the payload's `reason` is one the
    /// profile names as leaving the harness process alive under another
    /// session id, so the end is no death and says nothing to a spawner.
    End { id: String, continues: bool },
}

/// Map ONE hook payload (`session_id`, `hook_event_name`, optional `cwd`) to a
/// session-registration action, or `None` when the event is unknown/missing or
/// the `session_id` is absent/empty. Pure over the decoded JSON so the mapping
/// is unit-testable without touching stdin or the stage. The event vocabulary
/// itself lives in the agent's profile (`hook_event_map`); this collapses the
/// semantic classes onto the session commands.
fn map_hook(profile: &AgentProfile, payload: &Value) -> Option<HookAction> {
    let id = payload
        .get("session_id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())?;
    let event = payload.get("hook_event_name").and_then(Value::as_str)?;
    let cwd = payload
        .get("cwd")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    // Is `tool` a sub-agent-dispatch tool for this harness (claude: Task/Agent)?
    let is_subagent_tool = |tool: &str| profile.subagent_tools.contains(&tool);
    match (profile.hook_event_map)(event) {
        HookClass::SessionStart => Some(HookAction::Start { id: id.to_string(), cwd }),
        // A new prompt: the turn is live → `working`, and the prompt text names
        // the session (set-once, downstream).
        HookClass::PromptSubmit => {
            let name = payload
                .get("user_prompt")
                .and_then(Value::as_str)
                .map(one_line_title)
                .filter(|s| !s.is_empty());
            Some(HookAction::Phase {
                id: id.to_string(),
                phase: "working".to_string(),
                name,
            })
        }
        // A tool call. Route it to its OWNER — the session, or the sub-node
        // `sub:<parent_tool_use_id>` when the tool ran inside a Task sub-agent
        // (nesting + activity routing). The Task tool itself spawns/closes a
        // child node; any other tool sets the owner working with the tool as its
        // current `activity`. Both are part of the awaiting-clearing set.
        HookClass::PreToolUse => {
            let tool = payload.get("tool_name").and_then(Value::as_str).unwrap_or("");
            let tuid = payload.get("tool_use_id").and_then(Value::as_str).unwrap_or("");
            let owner = match payload
                .get("parent_tool_use_id")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                Some(p) => format!("sub:{p}"),
                None => id.to_string(),
            };
            if is_subagent_tool(tool) && !tuid.is_empty() {
                let input = payload.get("tool_input");
                let field = |k: &str| {
                    input
                        .and_then(|i| i.get(k))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                };
                let stype = field("subagent_type");
                let desc = field("description");
                let name = one_line_title(if desc.is_empty() { stype } else { desc });
                Some(HookAction::ToolStart {
                    session: id.to_string(),
                    owner,
                    activity: if name.is_empty() { None } else { Some(name.clone()) },
                    spawn: Some(SubSpawn {
                        sub_id: format!("sub:{tuid}"),
                        name,
                        agent_type: stype.to_string(),
                    }),
                })
            } else {
                Some(HookAction::ToolStart {
                    session: id.to_string(),
                    owner,
                    activity: if tool.is_empty() { None } else { Some(tool.to_string()) },
                    spawn: None,
                })
            }
        }
        HookClass::PostToolUse => {
            let tool = payload.get("tool_name").and_then(Value::as_str).unwrap_or("");
            let tuid = payload.get("tool_use_id").and_then(Value::as_str).unwrap_or("");
            let owner = match payload
                .get("parent_tool_use_id")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                Some(p) => format!("sub:{p}"),
                None => id.to_string(),
            };
            // Async `Agent` dispatch: PostToolUse fires the instant the LAUNCH
            // returns (`tool_response.isAsync == true`), NOT when the background
            // agent finishes — so tearing the node down here would kill it within
            // ~4ms of creating it. Instead re-key `sub:<tuid>` → `sub:<agentId>`
            // (this payload's own `tool_response.agentId`, the only place both ids
            // co-occur) so the later SubagentStop can find it. A classic Task (or a
            // synchronous Agent with no `isAsync`) really IS done here — end it.
            let resp = payload.get("tool_response");
            let async_agent_id = if is_subagent_tool(tool)
                && !tuid.is_empty()
                && resp
                    .and_then(|r| r.get("isAsync"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
            {
                resp.and_then(|r| r.get("agentId"))
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
            } else {
                None
            };
            if let Some(aid) = async_agent_id {
                Some(HookAction::SubRekey {
                    session: id.to_string(),
                    owner,
                    from_sub_id: format!("sub:{tuid}"),
                    to_sub_id: format!("sub:{aid}"),
                })
            } else {
                let end_sub = if is_subagent_tool(tool) && !tuid.is_empty() {
                    Some(format!("sub:{tuid}"))
                } else {
                    None
                };
                Some(HookAction::ToolEnd {
                    session: id.to_string(),
                    owner,
                    end_sub,
                })
            }
        }
        // The turn ended and it is the user's move again — but a finished turn is
        // NOT "needs input" (that would make the anxious state the resting face of
        // the whole roster). `awaiting` is reserved strictly for the Notification
        // signals below, so Stop settles to `stopped`: alive, at the prompt, and
        // RECENTLY so. It is not `done` (the session did not end — only the turn),
        // and not `idle` (that is the COLD rest a `stopped` session decays into an
        // hour later, in the reaper's `decay_stopped_sessions` pass).
        HookClass::Stop => Some(HookAction::Phase {
            id: id.to_string(),
            phase: "stopped".to_string(),
            name: None,
        }),
        // The needs-input signal. Prefer the structured `notification_type`
        // (idle_prompt / permission_prompt, confirmed present in the CLI); fall
        // back to the brittle English `message` for older payloads. A permission
        // prompt is an unambiguous mid-turn blocker → `awaiting` at once. The ~60s
        // idle ping is ambiguous — only a still-`working` turn (an unseen
        // AskUserQuestion) becomes `awaiting`; a settled idle/done session is left
        // untouched. Anything else is a no-op. The vocabulary lives in the
        // profile; the unconditional permission tier wins across BOTH sources.
        HookClass::Notification => {
            let ntype = payload
                .get("notification_type")
                .and_then(Value::as_str)
                .unwrap_or("");
            let msg = payload
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();
            let by_type = (profile.hook_event_map)(&format!("ntype:{ntype}"));
            let by_msg = (profile.hook_event_map)(&format!("msg:{msg}"));
            if matches!(by_type, HookClass::Awaiting) || matches!(by_msg, HookClass::Awaiting) {
                Some(HookAction::Phase {
                    id: id.to_string(),
                    phase: "awaiting".to_string(),
                    name: None,
                })
            } else if matches!(by_type, HookClass::AwaitingIfRunning)
                || matches!(by_msg, HookClass::AwaitingIfRunning)
            {
                Some(HookAction::PhaseIfRunning {
                    id: id.to_string(),
                    phase: "awaiting".to_string(),
                })
            } else {
                None
            }
        }
        // Sub-agent lifecycle backstops. The classic path keys on the spawning
        // Task's tool_use_id (carried as `parent_tool_use_id`) — it converges on
        // the same node the PreToolUse/PostToolUse(Task) path manages, whichever
        // fires. This harness's async `Agent` dispatch carries NEITHER
        // tool_use_id NOR parent_tool_use_id here — only `agent_id` — so we fall
        // back to it, keyed `sub:<agent_id>`, which is exactly what the async
        // PostToolUse re-keyed the node to. The classic path may create a node
        // (backstop for a missed PreToolUse); the agent_id fallback only confirms
        // the re-keyed node (never creates a duplicate).
        HookClass::SubagentStart => {
            let via_parent = payload
                .get("parent_tool_use_id")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty());
            let key = via_parent.or_else(|| {
                payload
                    .get("agent_id")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
            });
            key.map(|k| HookAction::SubEnsure {
                sub_id: format!("sub:{k}"),
                session: id.to_string(),
                agent_type: payload
                    .get("agent_type")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                create: via_parent.is_some(),
            })
        }
        HookClass::SubagentStop => {
            let key = payload
                .get("parent_tool_use_id")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    payload
                        .get("agent_id")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                });
            key.map(|k| HookAction::SubEnd {
                sub_id: format!("sub:{k}"),
            })
        }
        HookClass::SessionEnd => Some(HookAction::End {
            id: id.to_string(),
            continues: payload
                .get("reason")
                .and_then(Value::as_str)
                .is_some_and(|reason| profile.session_end_continues.contains(&reason)),
        }),
        // A DEDICATED needs-input event (kimi: `PermissionRequest`) — the same
        // unconditional `awaiting` a permission Notification yields. Claude's
        // map can never produce this class at the top level (its Awaiting only
        // answers prefixed notification-detail queries), so claude is unchanged.
        HookClass::Awaiting => Some(HookAction::Phase {
            id: id.to_string(),
            phase: "awaiting".to_string(),
            name: None,
        }),
        // Unknown events (and the conditional idle class, which only the
        // Notification arm acts on) map to nothing.
        _ => None,
    }
}

/// Drive one hook payload (already read as a string) through the claude
/// profile — the test-facing wrapper (production resolves the profile from
/// `--agent` via [`hook_profile_for`] and calls [`hook_for_profile`]).
#[cfg(test)]
pub(super) fn hook_from_str(buf: &str) -> Outcome {
    let profile = agent_profile(CLAUDE_PROFILE.name).expect("the claude profile is registered");
    hook_for_profile(profile, buf)
}

/// A hook payload's self-reported `pid` — the harness process's OWN pid, when
/// the harness can know it (pi's extension runs INSIDE the pi process and
/// reports `process.pid`). This is the liveness anchor the reaper's `/proc`
/// signal needs for a harness that can die inside a still-open terminal: the
/// door's ancestry walk can only ever find the TERMINAL's owning pid, which
/// outlives the agent, so a killed agent (no SessionEnd, terminal alive) was
/// invisible to every reaper signal. A payload pid flips that: the record's
/// `pid` dies when the agent dies, whatever the terminal does. Accepts a JSON
/// number or a numeric string; anything else is ignored (claude/kimi payloads
/// never carry it).
fn payload_pid(payload: &Value) -> Option<u32> {
    let raw = payload.get("pid")?;
    raw.as_u64()
        .or_else(|| {
            raw.as_str()
                .and_then(|s| s.trim().parse::<u64>().ok())
        })
        .and_then(|p| u32::try_from(p).ok())
}

/// The payload's self-reported pid, kept only when this hook process's own kernel ancestry
/// vouches for it: the harness that fires a hook is the hook's own parent chain, so a pid outside
/// `hook_pid`'s `/proc` ancestry is someone else's process named by whoever wrote the payload, and
/// is dropped. No `hook_pid` (no door-stamped peer) vouches for nothing.
fn vouched_payload_pid(payload: &Value, hook_pid: Option<i32>) -> Option<u32> {
    let reported = payload_pid(payload)?;
    let reported_pid = i32::try_from(reported).ok()?;
    pid_ancestry(hook_pid?).contains(&reported_pid).then_some(reported)
}

/// A hook payload's self-reported `context_ceiling` — the active model's
/// context-window size in tokens, straight from the harness's own model
/// catalog (pi's extension reads `ctx.getContextUsage().contextWindow`).
/// This outranks the aoide catalog: a custom/provider model the catalog has
/// never heard of gets the RIGHT meter instead of the conservative default.
/// Accepts a JSON number or a numeric string; zero/absent is ignored (never a
/// signal to clear — an unknown window simply doesn't overwrite).
fn payload_ceiling(payload: &Value) -> Option<u64> {
    let raw = payload.get("context_ceiling")?;
    let n = raw
        .as_u64()
        .or_else(|| raw.as_str().and_then(|s| s.trim().parse::<u64>().ok()))?;
    (n > 0).then_some(n)
}

/// The parent claim a harness's hook subprocess carries in its own
/// `AOIDE_SESSION_ID` — the id of the wrap that launched the harness
/// (`conduct`'s own `spawn_on_pty` export). Read by whoever IS the hook
/// process, and by nobody else: on the CLI arm that is this process's own
/// env, and on the daemon arm the value arrives on [`HOOK_PARENT_FLAG`].
/// **`aoided`'s own env is never a source** — the G8 accounting
/// (`server/src/daemon.rs::invocation_from_dispatch_request`'s own doc) at
/// this second door: a daemon that inherited an `AOIDE_SESSION_ID` from the
/// terminal that launched IT would hand that session to every
/// hook-registered child, which is a WRONG parent, not a missing one.
fn own_parent_claim() -> Option<String> {
    std::env::var("AOIDE_SESSION_ID").ok().filter(|p| !p.is_empty())
}

/// The profile-parametrized core of [`hook_from_str`].
///
/// Split from `session_hook` so the whole path — parse, map, execute — is
/// testable without a real stdin. Empty/malformed input or an unmapped event is
/// an ok no-op; a mapped action runs the matching core but its outcome is ALWAYS
/// folded into an ok envelope: this door runs inside interactive-session hooks
/// and must never exit non-zero (a stage hiccup must not break the session).
/// Self-heal for the hook door: a live session whose store record was ended
/// or pruned mid-process (an errant SessionEnd payload, a conversation switch
/// that fired End, a store reset, a reap during a hook-silent restart window)
/// re-registers on its NEXT real event — harnesses fire SessionStart only at
/// launch, so without this the session is permanently invisible to the graph
/// until the harness restarts. Mirror of the `Start` arm's registration
/// (window discovery + `AOIDE_SESSION_ID` env-parent threading), inserting a
/// fresh idle record; no-op when the id already exists. `sub:` ids are never
/// implicit-started — they exist only as children of a registered parent.
///
/// An EXISTING record gets one refresh: when the payload self-reports a `pid`
/// (pi), the stored pid is rewritten to it if it differs. This is the
/// self-heal for the liveness anchor — a record born before the payload-pid
/// seam (pid = terminal) converges to the harness's real pid on its very next
/// hook, so a later agent death becomes reapable without a re-registration.
///
/// Attested re-parenting (P-QOL-C §1 built it; this doc states §1's own
/// follow-up restriction): BEFORE the exists/fresh split, walk `attest`'s
/// pid's real `/proc` ancestry for a verified conducted wrap
/// ([`real_attested_wrap`]) and, when found, re-stamp `parentSessionId` onto
/// it (`stamp_attested_parent`, change-only). This is what fixes an EXISTING
/// record: the exists branch below only ever refreshed `pid` and returned,
/// so a record born under an earlier wrap (a harness id that survives
/// `--resume`) never re-parented onto its CURRENT one.
///
/// `attest` decides whether the walk runs AT ALL — `None` skips it outright,
/// `resolve_wrap` never called. The walk is a daemon ping for the seal
/// pubkey, a full sessions.json load, and up to a 64-hop /proc walk; a
/// terminal's wrap only ever changes across a process restart or a
/// `--resume` onto a new wrap, both of which fire `SessionStart` —
/// `HookAction::Start` in `hook_for_profile_gated` runs this SAME attested
/// walk directly (`start_parent`), so a resumed record re-parents right
/// there, not only on the next per-turn hook re-checking — never mid-turn,
/// never mid-tool-call. So `HookAction::Phase`'s registration self-heal and
/// `PhaseIfRunning` (each fires once per turn) pass `Some(hook_pid)`;
/// `ToolStart`/`ToolEnd`/`SubRekey`/`SubEnsure` — PreToolUse/PostToolUse and
/// their subagent siblings, fired on EVERY tool call, the hottest hooks in
/// this file — pass `None` and skip straight to the pid refresh / fresh
/// registration below, unmodified. No daemon or no resolvable ancestor →
/// `None` → nothing touched, no error (fail-closed, never a guess from
/// cwd/title/workspace).
fn hook_ensure_session(
    door: Door,
    profile: &AgentProfile,
    payload: &Value,
    id: &str,
    hook_pid: Option<i32>,
    attest: bool,
    claim: Option<&str>,
) -> Option<ParentClaim> {
    hook_ensure_session_with(
        door,
        profile,
        payload,
        id,
        hook_pid,
        attest,
        real_attested_wrap,
        claim,
    )
}

/// [`hook_ensure_session`]'s actual body, parameterized over the
/// attested-wrap resolver — the exact seam [`deliver_local`]/
/// [`deliver_local_with`] already established for [`real_attested_sender`]
/// (LANE IDENTITY P-ID2), restated here rather than reinvented, so the
/// re-parenting behavior is table-testable without a live daemon: production
/// wires [`real_attested_wrap`] via [`hook_ensure_session`]; tests inject a
/// fixed resolver directly.
///
/// `hook_pid` and `attest` are two questions, deliberately not one: `hook_pid`
/// is the pid the door stamped (or this process on the local arm) — the ancestry
/// fact EVERY arm needs to stamp [`hook_ancestry`] on a fresh record, and the
/// one the claim is checked against — while `attest` is whether THIS arm pays
/// for the attested-wrap walk, a live-daemon round trip the once-per-tool-call
/// arms must not spend (`hook_for_profile_gated`'s own doc has the rate
/// argument). `claim` is the hook's own `AOIDE_SESSION_ID`, as
/// [`own_parent_claim`] resolves it. Returns the decision it reached, or `None`
/// when it never reached one (a `sub:` id, or an existing record) — the caller
/// turns that into the outcome's trace, because only the caller knows which arm
/// this hook arrived on ([`claim_trace`]).
#[allow(clippy::too_many_arguments)]
fn hook_ensure_session_with(
    door: Door,
    profile: &AgentProfile,
    payload: &Value,
    id: &str,
    hook_pid: Option<i32>,
    attest: bool,
    resolve_wrap: impl Fn(i32) -> Option<String>,
    claim: Option<&str>,
) -> Option<ParentClaim> {
    if id.starts_with("sub:") {
        return None;
    }
    let attested = attest.then(|| hook_pid.and_then(&resolve_wrap)).flatten();
    if let Some(w) = attested.as_deref() {
        if live_harness_anchoring(id, hook_pid).is_none() {
            stamp_attested_parent(id, w);
        }
    }
    let reported = vouched_payload_pid(payload, hook_pid);
    let existing = load_stage::<SessionsFile>(&sessions_path()).ok();
    let exists = existing
        .as_ref()
        .map(|f| f.sessions.iter().any(|s| s.session_id == id))
        .unwrap_or(false);
    if exists {
        if let Some(pid) = reported {
            // Moves a pid only where `pid_may_move` allows: a live pid stays.
            // The write takes the SAME stage lock every other stage writer
            // holds (do_session_phase, refresh_transcript_fields, the reaper):
            // an unlocked read-modify-write here raced the locked writers and
            // clobbered their fresh contextTokens/contextCeiling/say updates
            // with this process's stale snapshot (observed: a live session's
            // ceiling flip-flopping between 1M and null as the two writers
            // interleaved).
            aoide_storage::fs::with_stage_lock(|| {
                let mut file: SessionsFile = match load_stage(&sessions_path()) {
                    Ok(f) => f,
                    Err(_) => return,
                };
                if let Some(s) = file
                    .sessions
                    .iter_mut()
                    .find(|s| s.session_id == id && s.pid != Some(pid) && pid_may_move(s, pid))
                {
                    s.pid = Some(pid);
                    if file.schema_version.is_empty() {
                        file.schema_version = STAGE_GRAPH_VERSION.to_string();
                    }
                    let _ = write_stage(&sessions_path(), &file);
                    let _ = restage_graph();
                }
            });
        }
        return None;
    }
    let cwd = payload.get("cwd").and_then(Value::as_str).map(str::to_string);
    let sessions = existing.as_ref().map(|f| f.sessions.as_slice()).unwrap_or(&[]);
    let resolved = resolve_parent_claim(hook_pid, claim.filter(|p| *p != id), sessions);
    // Attested beats env — kernel truth over an ordinary same-user variable
    // a subprocess could set on itself. Same value feeds windowless
    // discovery below AND `do_hook_session_start`: one resolution, no double
    // write (the fresh record doesn't exist yet, so `stamp_attested_parent`
    // above was a no-op; `do_hook_session_start` is what actually stamps it).
    let parent = attested.as_deref().or_else(|| resolved.linked());
    // Windowless by construction (task #89): a hook session whose
    // (about-to-be-set) parent's own lineage runs through an unwindowed
    // conducted wrap must never discover a window at all — that walk would
    // find the ENCLOSING terminal's window, not this session's own (it has
    // none), which is exactly what made the same-window eviction treat two
    // unrelated agents as stale twins.
    // The window is the desktop's to bind (`session window attach`), so the hook stores the
    // chain and the reported pid only. A hook with no harness (`hook_chain`) moves no chain.
    let chain: Vec<i32> = hook_pid.and_then(hook_chain).unwrap_or_default();
    let _ = do_hook_session_start(
        door,
        id,
        Some(profile.name),
        cwd.as_deref(),
        None,
        parent,
        reported,
        &chain,
    );
    Some(resolved)
}

/// Test-only convenience wrapper: every existing test in this module drives
/// `HookAction` handling through here rather than [`session_hook`]'s own
/// door gate, so it always allows the replay — the shape this function held
/// before P-M5a-2c split the gate out. `#[cfg(test)]` because production now
/// has no caller of this arity: [`session_hook`] calls
/// [`hook_for_profile_gated`] directly with the real `may_ring` value.
#[cfg(test)]
fn hook_for_profile(profile: &'static AgentProfile, buf: &str) -> Outcome {
    hook_for_profile_gated(
        Door::Cli,
        profile,
        buf,
        true,
        Some(std::process::id() as i32),
        own_parent_claim().as_deref(),
    )
}

/// `may_ring` gates ONLY the Stop-hook ring replay inside `HookAction::
/// Phase`'s `phase == "stopped"` arm (P-M5a-2c: a ring executes only under
/// `Door::Daemon` — the daemon is the policy and audit boundary for every
/// ring). Every other action, and every other line of this function, is
/// unaffected by it. [`session_hook`] is the one production caller, passing
/// `inv.door == Door::Daemon` straight through — never a global, a
/// thread-local, or an env var. `hook_pid` (P-QOL-C §1) is the pid every
/// [`hook_ensure_session`] call site below could attest from — see
/// [`DAEMON_PEER_PID_FLAG`]'s doc for why it is `None` whenever the door
/// stamped no pid, and why this process's own pid is never a substitute.
/// The claim is the hook
/// process's own parent claim, resolved by whoever IS the hook process and
/// passed in — never read here, so the daemon-routed path can never pick up
/// `aoided`'s own `AOIDE_SESSION_ID` (see [`own_parent_claim`]).
fn hook_for_profile_gated(
    door: Door,
    profile: &'static AgentProfile,
    buf: &str,
    may_ring: bool,
    hook_pid: Option<i32>,
    claim: Option<&str>,
) -> Outcome {
    let cmd = "session.hook";
    let noop = |reason: &str| {
        Outcome::ok(cmd, format!("no-op ({reason})"))
            .with_data(json!({ "action": "none", "reason": reason }))
    };
    let mut payload: Value = match serde_json::from_str(buf.trim()) {
        Ok(v) => v,
        Err(_) => return noop("empty-or-malformed-stdin"),
    };
    // Map harness-native field names onto the canonical contract before
    // mapping (identity for claude; kimi's prompt array, tool_call_id, and
    // agent_name land on user_prompt / tool_use_id / agent_type).
    (profile.normalize_payload)(&mut payload);
    let action = map_hook(profile, &payload);
    // A harness never reports under its wrap's own id: a hook child, which is
    // what a wrap hosts, has an id of its own. So a payload naming a protected
    // live wrap is ignored whole, whatever its event, before any arm or stamp
    // below can act on it. Only a SessionStart is left to its arm, which judges
    // it field by field against the same record ([`protected_wrap`]) and writes
    // nothing either way (CONTRACTS, rule 2).
    if !matches!(action, Some(HookAction::Start { .. })) {
        let named = payload.get("session_id").and_then(Value::as_str).filter(|s| !s.is_empty());
        if let Some(id) = named.filter(|id| protected_wrap(id).is_some()) {
            audit_ignored_wrap_hook(door, id);
            return noop("live-sealed-wrap");
        }
    }
    let Some(action) = action else {
        // Even an event this door has no graph ACTION for (kimi's
        // PreCompact/StopFailure, a Notification whose detail classifies as
        // neither awaiting tier, …) still carries the harness's own raw
        // `session_id` whenever the payload does — capture it here too
        // (P-D7), not only on the mapped path below: a silent no-op for a
        // session that hasn't registered yet (nothing to stamp onto), a
        // same-value refresh for one that already has.
        if let Some(sid) = payload
            .get("session_id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            stamp_harness_session_id(sid, sid);
        }
        return noop("unmapped-or-missing-event");
    };
    // The check lane (task #139 phase 2): "Stop records, the next
    // context-reaching event speaks." SessionStart (below, `HookAction::
    // Start`) drains any pending note and, when settled, runs the lane fresh;
    // `phase == "working"` (the one string only `UserPromptSubmit` produces
    // — see `map_hook`) drains it too, the normal case since a prompt
    // follows every Stop; `phase == "stopped"` (the one string only Stop
    // produces) runs the lane and stores the delta as pending WITHOUT
    // assigning it here — Stop's own stdout never reaches the model
    // (`checklane`'s module doc), so it has nothing to say to this Outcome.
    // Folded onto the final Outcome's message after the match so every OTHER
    // event stays exactly as chatty as it was.
    let mut lane_note: Option<String> = None;
    // The other "the hook learned something the operator must be able to find
    // later" note, on the same channel for the same reason: a parent claim the
    // kernel contradicted (see [`resolve_parent_claim`]) is dropped, and the
    // record of the drop is the outcome every door audits for this event.
    let mut claim_note: Option<String> = None;
    let inner = match action {
        HookAction::Start { id, cwd } => {
            // First, ahead of `clear_stale_parent` and every other write below:
            // a start under the reserved `sub:` prefix is refused before it can
            // touch the sub-agent node that holds the id.
            if let Some(refusal) = reserved_id_refusal("session.start", &id) {
                return fold_hook_outcome(cmd, refusal, None, claim_note);
            }
            // A SessionStart re-chains and re-parents an id that is already
            // registered, so one from outside its live harness is refused
            // whole: nothing moves, and the hook still exits ok and says so
            // only in its audited outcome, which names the session and its
            // harness.
            if let Some(harness) = live_harness_anchoring(&id, hook_pid) {
                return Outcome::ok(
                    cmd,
                    format!("no-op: session `{id}` is anchored to its live harness (pid {harness})"),
                )
                .with_data(json!({
                    "action": "none",
                    "reason": "harness-anchored",
                    "sessionId": id,
                    "harness": harness,
                }));
            }
            // A claude launched INSIDE a conducted session inherits its parent's
            // `AOIDE_SESSION_ID` in the HOOK PROCESS's env — thread it as the
            // parent so a claude-conducting-claude (or a claude-in-a-shell) nests
            // in the graph. `claim` is exactly that env value, read where the hook
            // actually runs (`own_parent_claim`): on the daemon-routed path it
            // arrives on [`HOOK_PARENT_FLAG`] rather than being re-read here, so a
            // daemon whose own env happens to carry an `AOIDE_SESSION_ID` can
            // never pass it off as this harness's launcher.
            let env_parent = claim.filter(|p| *p != id);
            // The claim is CHECKED before it is used (`resolve_parent_claim`):
            // a claimed record carrying a pid this hook process does not run
            // under is a stale or fabricated `AOIDE_SESSION_ID`, and the
            // session registers parentless instead. The roster is loaded once
            // here and reused for the windowless walk below.
            let existing = load_stage::<SessionsFile>(&sessions_path()).ok();
            let resolved = resolve_parent_claim(
                hook_pid,
                env_parent,
                existing.as_ref().map(|f| f.sessions.as_slice()).unwrap_or(&[]),
            );
            claim_note = claim_trace(&resolved, may_ring);
            // Attested kernel evidence outranks `env_parent` (`start_parent`'s
            // own doc): `do_hook_session_start` below re-stamps `parentSessionId`
            // on any EXISTING id whenever `parent` is `Some` (`upsert_session`
            // in `aoide-storage`), so resolving the attested wrap HERE — not
            // only on the next per-turn hook via `hook_ensure_session` — is
            // what closes the window where a `--resume` under a new wrap
            // leaves a `session kill` resolving through the STALE one. The
            // other half of that same window (P-QOL-C4 §2): no attested wrap
            // AND no env parent means no host at all, so the stale parent a
            // resumed record still carries from its PREVIOUS run is cleared
            // below rather than left standing — `session kill` then refuses
            // (`NO_DEDICATED_PROCESS`) instead of resolving through the
            // terminal that hosted that earlier run.
            let parent = start_parent(hook_pid.and_then(real_attested_wrap), resolved.linked());
            if parent.is_none() {
                clear_stale_parent(&id);
            }
            // Windowless by construction (task #89): this (about-to-be-set)
            // parent's own lineage running through an unwindowed conducted
            // wrap means THIS session has no window either — skip discovery
            // outright rather than pid-ancestry-walking to the ENCLOSING
            // terminal's window (the exact same-window collision that made
            // the eviction pass treat two unrelated agents as stale twins).
            // The window is the desktop's to bind (`session window attach`), so the hook stores
            // the chain only. The record's pid is the harness's own self-report (see
            // [`payload_pid`]: pi reports `process.pid`, so a pi that dies inside a still-open
            // terminal still trips the reaper's pid signal). The desktop's window sweep binds the
            // window and keeps its workspace current.
            let chain: Vec<i32> = hook_pid.and_then(hook_chain).unwrap_or_default();
            // The check lane's own settled/mid-turn split (task #139 phase
            // 2): read the STORED phase before either mutating call below
            // touches it — `do_session_phase_if` just past this block is the
            // only thing in this arm that can change `id`'s hooks.json phase
            // — so `mid_turn` reflects the phase as it stood when THIS event
            // fired, never one this same event already moved. `working` is
            // the one canonical phase a turn in flight produces; anything
            // else (a fresh id, `idle`, `stopped`, `done`) is a settled
            // boundary.
            let mid_turn = stored_phase(&id) == "working";
            let pid = vouched_payload_pid(&payload, hook_pid);
            let (out, wrote_nothing) = do_hook_session_start(
                door,
                &id,
                Some(profile.name),
                cwd.as_deref(),
                None,
                parent.as_deref(),
                pid,
                &chain,
            );
            // A start refused or judged on a protected live wrap wrote nothing,
            // so nothing lands after it: no `sessionStartAt`, no lane run, no
            // phase fold, and none of the stamps after this match (CONTRACTS,
            // rule 2).
            if wrote_nothing {
                return fold_hook_outcome(cmd, out, None, claim_note);
            }
            // The harness's own hello, timestamped: the one writer of
            // `sessionStartAt`, and the fact a first-turn injection waits on
            // (`wait_ready`). Stamped AFTER `do_hook_session_start` above, so the
            // record it lands on exists — and on every SessionStart, a resume
            // included, so the stamp always names the most recent launch this
            // harness announced.
            stamp_session_start_at(&id, &now_iso_utc());
            // The check lane's own SessionStart trigger. Settled: run the
            // lane, drain any pending note, flag an already-red or
            // already-.nix-carrying tree. Mid-turn: no lane run, just replay
            // the stored baseline's own message (`checklane`'s module doc —
            // this is the half that closes the compaction-laundering bug).
            // Best-effort (`None` on a missing `cwd`, a disabled lane, or an
            // unloadable config) — never fails this hook.
            if let Some(cwd_str) = cwd.as_deref() {
                lane_note =
                    aoide_upkeep::checklane::on_session_start(&id, Path::new(cwd_str), mid_turn);
            }
            // A FRESH id is inserted `idle` by `upsert_session`. A RESUME (same id,
            // SessionStart source=resume/compact/clear) deliberately preserves the
            // stored state — a working/awaiting session must not be reset — but a
            // session resumed out of `stopped` is by definition "not yet active"
            // again, which is `idle`. Fold exactly that one case, conditionally, so
            // both stage files agree (hooks.json still holds the Stop phase, and
            // `merged_sessions` overlays it — leaving it would resurrect `stopped`).
            do_session_phase_if(&id, "idle", "stopped");
            out
        }
        HookAction::Phase { id, phase, name } => {
            // Self-heal: a live session whose store record was ended or pruned
            // mid-process (an errant SessionEnd payload, a conversation switch,
            // a store reset, a reap during a hook-silent restart window) comes
            // back on its NEXT event — harnesses fire SessionStart only at
            // launch, so without this the session is permanently invisible until
            // the harness restarts. Same registration path as Start (window +
            // env-parent threading), fresh idle. Attested (`Some(hook_pid)`):
            // this arm fires once per turn (Stop/UserPromptSubmit/Awaiting),
            // the rate the re-parenting walk is actually worth paying.
            claim_note = hook_ensure_session(door, profile, &payload, &id, hook_pid, true, claim)
                .and_then(|c| claim_trace(&c, may_ring));
            // Backfill a still-empty windowAddress on any later hook — covers a
            // session that registered before the window mapped (or before this
            // discovery shipped), so it becomes jumpable without a restart.
            ensure_session_chain(&id, hook_pid);
            let out = do_session_phase(&id, &phase);
            // The first user prompt names the session (set-once).
            if let Some(n) = name {
                set_session_name_if_unset(&id, &n);
            }
            // `awaiting` reached THIS arm means an unconditional blocker — a
            // permission prompt (claude's `notification_type: permission_prompt`,
            // kimi's PermissionRequest); the ambiguous idle ping takes
            // PhaseIfRunning instead and never summons. Raise the notifications'
            // approve/deny card, detached, after the phase is on disk so the
            // card's own still-awaiting guard reads the state it was raised for.
            // Best-effort throughout: a notification problem never fails a hook.
            if phase == "awaiting" {
                // The harness's OWN human-readable line ("Claude needs your
                // permission to use Bash") rides along as the card's context
                // tier — passed through verbatim as untrusted display data,
                // never parsed for the tool name (that English-sniffing is
                // exactly what `notification_type` exists to replace).
                super::permit::spawn_summons(
                    &id,
                    payload.get("message").and_then(Value::as_str),
                );
            }
            // The check lane's own PromptSubmit trigger — `phase == "working"`
            // is the one string only `UserPromptSubmit` produces in this arm
            // (`map_hook`; PreToolUse routes through `ToolStart`, idle pings
            // through `PhaseIfRunning`), so this is a clean "new prompt" gate.
            // Drains whatever `on_stop` persisted last turn — no config load,
            // no subprocess, no `cwd` needed (`checklane`'s module doc).
            if phase == "working" {
                lane_note = aoide_upkeep::checklane::on_prompt_submit(&id);
            }
            // The check lane's own Stop trigger — `phase == "stopped"` is the
            // one string `HookClass::Stop` alone produces (`map_hook`), so
            // this never fires on a mere `working`/`awaiting` transition.
            // Re-runs the lane and persists the DELTA against the baseline
            // `on_session_start` recorded as this session's PENDING note, off
            // the raw payload's OWN `cwd` (not a stage lookup — every hook
            // payload carries it) — never assigned to `lane_note`: Stop's own
            // stdout never reaches the model, so there is nothing for this
            // Outcome to carry (`checklane`'s module doc). Best-effort, same
            // as the SessionStart arm: a no-op on a missing `cwd`, a disabled
            // lane, or an unloadable config.
            if phase == "stopped" {
                if let Some(cwd_str) = payload.get("cwd").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                    aoide_upkeep::checklane::on_stop(&id, Path::new(cwd_str));
                }
                // The doorbell's Stop-hook replay trigger (P-M5a-2, MAIL.md
                // "Delivery and the doorbell", trigger (b)): the reader that
                // just went idle asks "what should ring me now" across every
                // mailbox it is armed under, rather than waiting for the next
                // letter to arrive. `id` here is the hook-fed AGENT CHILD,
                // never the wrap itself — a ring targets and injects into the
                // WRAP's own socket, and `armed_names_for_reader` keys on the
                // reader id `enrol_reader`/the petname fallback always enrol
                // (the wrap id), so this walks the child's own
                // `parentSessionId` and replays on the WRAP's behalf. No
                // parent (a bare terminal's own hook-fed session, never
                // conducted) means nothing to replay. Best-effort throughout,
                // exactly like the check lane above: a ring failure here must
                // never change this hook's own outcome, and a session-store
                // read that comes back empty is silently a no-op.
                // Gated on `may_ring` (P-M5a-2c): a ring executes only under
                // `Door::Daemon`, so this hook's local no-daemon fallback
                // must never replay — the latch stays armed for the next
                // daemon-handled trigger instead.
                if may_ring {
                    if let Ok(file) = load_stage::<SessionsFile>(&sessions_path()) {
                        if let Some(parent) = file
                            .sessions
                            .iter()
                            .find(|s| s.session_id == id)
                            .and_then(|s| s.parent_session_id.clone())
                        {
                            if let Ok(armed) = aoide_storage::mail::armed_names_for_reader(&parent) {
                                for (name, _) in armed {
                                    let _ = super::ring(&name, None);
                                }
                            }
                        }
                    }
                }
            }
            out
        }
        HookAction::PhaseIfRunning { id, phase } => {
            // Attested — the other once-per-turn hook (an idle ping outside
            // an active turn), same rate as the `Phase` self-heal above.
            claim_note = hook_ensure_session(door, profile, &payload, &id, hook_pid, true, claim)
                .and_then(|c| claim_trace(&c, may_ring));
            ensure_session_chain(&id, hook_pid);
            do_session_phase_if(&id, &phase, "working")
        }
        HookAction::ToolStart {
            session,
            owner,
            activity,
            spawn,
        } => {
            // Unattested (`attest: false`) — PreToolUse fires on EVERY tool
            // call; the walk buys nothing here (a wrap cannot change
            // mid-tool-call), so only the pid refresh / fresh registration
            // below runs.
            claim_note = hook_ensure_session(
                door, profile, &payload, &session, hook_pid, false, claim,
            )
                .and_then(|c| claim_trace(&c, may_ring));
            ensure_session_chain(&session, hook_pid);
            // Spawn the child FIRST so it exists before its parent's activity
            // points at it, then mark the owner working + its current activity.
            if let Some(sp) = spawn {
                do_subagent_spawn(&sp.sub_id, &owner, &sp.name, &sp.agent_type, true);
            }
            set_owner_activity(&owner, "working", activity.as_deref());
            Outcome::ok("session.hook", format!("tool start → {owner}"))
        }
        HookAction::ToolEnd {
            session,
            owner,
            end_sub,
        } => {
            // Unattested — PostToolUse, the same every-tool-call rate as
            // ToolStart above.
            claim_note = hook_ensure_session(
                door, profile, &payload, &session, hook_pid, false, claim,
            )
                .and_then(|c| claim_trace(&c, may_ring));
            ensure_session_chain(&session, hook_pid);
            if let Some(sub) = end_sub {
                do_subagent_end(&sub);
            }
            // The tool finished; the owner is still in its turn (working) but no
            // longer running that tool — clear its `activity`.
            set_owner_activity(&owner, "working", None);
            Outcome::ok("session.hook", format!("tool end → {owner}"))
        }
        HookAction::SubRekey {
            session,
            owner,
            from_sub_id,
            to_sub_id,
        } => {
            // Unattested — a subagent handoff, not a wrap change.
            claim_note = hook_ensure_session(
                door, profile, &payload, &session, hook_pid, false, claim,
            )
                .and_then(|c| claim_trace(&c, may_ring));
            ensure_session_chain(&session, hook_pid);
            do_subagent_rekey(&from_sub_id, &to_sub_id);
            // The launch returned; the parent is no longer running that tool in
            // the foreground (its sub-agent runs on in the background) — clear the
            // activity, exactly as a normal tool boundary would.
            set_owner_activity(&owner, "working", None);
            Outcome::ok(
                "session.hook",
                format!("subagent rekey {from_sub_id} → {to_sub_id}"),
            )
        }
        HookAction::SubEnsure {
            sub_id,
            session,
            agent_type,
            create,
        } => {
            // Unattested — same reasoning as SubRekey above.
            claim_note = hook_ensure_session(
                door, profile, &payload, &session, hook_pid, false, claim,
            )
                .and_then(|c| claim_trace(&c, may_ring));
            do_subagent_spawn(&sub_id, &session, &agent_type, &agent_type, create);
            Outcome::ok("session.hook", format!("subagent {sub_id}"))
        }
        HookAction::SubEnd { sub_id } => {
            do_subagent_end(&sub_id);
            Outcome::ok("session.hook", format!("subagent end {sub_id}"))
        }
        // A process that lives on has no death to attest: the end is real and
        // says nothing to the spawner.
        HookAction::End { id, continues } => do_session_end(&id, hook_pid, !continues),
    };
    // Publish a harness-reported context-window ceiling onto the record
    // IMMEDIATELY (every hook carries it — pi's extension reads the active
    // model's window on every payload). Covers SessionStart and the
    // high-frequency PreToolUse too, where the transcript refresh below never
    // runs; that refresh prefers this same value over the aoide catalog, so
    // the two writers can never disagree.
    if let Some(ceiling) = payload_ceiling(&payload) {
        if let Some(sid) = payload
            .get("session_id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            ensure_session_ceiling(sid, ceiling);
        }
    }
    // Stamp `harnessSessionId` — the raw hook payload's OWN `session_id` —
    // onto the record NOW that the action above has registered/self-healed
    // it (`do_hook_session_start`/`hook_ensure_session` have already run for this
    // event's `id`), so this covers a session's very first SessionStart, not
    // just later events (P-D7). Stamped regardless of whether it equals the
    // record's own `sessionId` — see `SessionRecord::harness_session_id`'s
    // doc comment for why a same-valued stamp is still meaningful.
    if let Some(sid) = payload
        .get("session_id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        stamp_harness_session_id(sid, sid);
    }
    // After applying the action, refresh the session's transcript `say` at the
    // boundaries where fresh prose has just landed: the turn end (Stop), a tool
    // boundary (PostToolUse), a new prompt (UserPromptSubmit), or an input-needed
    // ping (Notification). Skips the high-frequency PreToolUse (its prose is
    // captured at the matching PostToolUse) and the lifecycle-only events. Only
    // the TOP-LEVEL session speaks — a sub-agent tool call carries
    // `parent_tool_use_id`, and must not overwrite its parent's say.
    if let (Some(sid), Some(evt)) = (
        payload
            .get("session_id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty()),
        payload.get("hook_event_name").and_then(Value::as_str),
    ) {
        let is_sub = payload
            .get("parent_tool_use_id")
            .and_then(Value::as_str)
            .map(|s| !s.is_empty())
            .unwrap_or(false);
        let cwd = payload.get("cwd").and_then(Value::as_str);
        let say_boundary = matches!(
            (profile.hook_event_map)(evt),
            HookClass::Stop | HookClass::PostToolUse | HookClass::PromptSubmit | HookClass::Notification
        );
        let raw = payload.get("transcript_path").and_then(Value::as_str);
        let mut admitted = None;
        if !is_sub {
            if let Some(hint) = raw {
                admitted = admit_transcript_path(profile, sid, hint);
            }
        }
        if !is_sub && say_boundary {
            // A profile with an admission reads only the path it admitted. One
            // without keeps the hook's own path: an open item, see the lane log.
            let hint = if profile.transcript.admit.is_some() { admitted.as_deref() } else { raw };
            refresh_transcript_fields(profile, sid, cwd, hint, payload_ceiling(&payload));
        }
        // A background Task keeps running after the parent's turn settles, so
        // catch its words on every one of the parent's own hooks (not just the
        // set above) — cheap: a no-op unless the session currently has a live
        // sub-node. Deferred/direct children only (see `refresh_subagent_says`).
        if !is_sub {
            refresh_subagent_says(profile, sid, cwd);
        }
    }
    fold_hook_outcome(cmd, inner, lane_note, claim_note)
}

/// Fold the inner outcome into an ok envelope — exit 0, no matter what.
/// The check lane's note (if SessionStart or the PromptSubmit drain
/// produced one — Stop itself never does, see the `phase == "stopped"`
/// gate in [`hook_for_profile_gated`]) rides on the SAME message, separated
/// by an em dash: this is the one text channel that actually reaches the
/// harness (`hooks::door_command`'s claude wrapper stopped swallowing stdout
/// for exactly this reason), so the note has nowhere else to go.
fn fold_hook_outcome(
    cmd: &str,
    inner: Outcome,
    lane_note: Option<String>,
    claim_note: Option<String>,
) -> Outcome {
    let note_for_data = lane_note.clone();
    let claim_for_data = claim_note.clone();
    let message = match (lane_note, claim_note) {
        (None, None) => inner.message,
        (lane, claim) => {
            let notes: Vec<String> = [lane, claim].into_iter().flatten().collect();
            format!("{} — {}", inner.message, notes.join("; "))
        }
    };
    Outcome::ok(cmd, message)
        .changed(inner.changed)
        .with_data(json!({
            "action": "applied",
            "innerStatus": format!("{:?}", inner.status),
            "innerData": inner.data,
            "checkLane": note_for_data,
            "parentClaim": claim_for_data,
        }))
}

/// Resolve the agent profile for a hook invocation: `--agent <name>` selects
/// it (default claude, until harnesses self-report); an unknown name is a
/// structured error naming the registered agents.
fn hook_profile_for(inv: &Invocation) -> Result<&'static AgentProfile, Outcome> {
    let name = inv
        .flags
        .get("agent")
        .map(String::as_str)
        .unwrap_or(CLAUDE_PROFILE.name);
    agent_profile(name).ok_or_else(|| {
        Outcome::error(
            "session.hook",
            format!("unknown agent `{name}` (known: {})", known_agents().join(", ")),
        )
        .with_data(json!({ "reason": "unknown-agent", "agent": name, "known": known_agents() }))
    })
}

/// Internal-only flag key `session_hook`'s own P-D6 routing stamps onto a
/// SYNTHETIC invocation before calling `daemon_dispatch` — never set by a
/// real CLI/MCP/A2A caller, and never registered in this command's own
/// `flags:` list (`commands/graph.rs`), so it carries no schema surface.
/// The daemon `dispatch` wire (`{"op":"dispatch","path":...,"args":...,
/// "flags":...}`) has no channel for forwarding stdin bytes, and this door
/// is the one session-write command whose payload arrives THAT way rather than
/// through `path`/`args`/`flags` — smuggling the already-read payload
/// through the existing `flags` map avoids inventing new wire framing
/// (out of scope this phase, per the phase brief) while still making this
/// command routable: the DAEMON side sees this key present (its own
/// `invocation_from_dispatch_request` copies `flags` verbatim off the wire)
/// and reads the payload from there instead of its own process's stdin,
/// which is never the calling hook's own pipe.
pub(in crate::graph) const STDIN_PAYLOAD_FLAG: &str = "__daemon-stdin-payload";

/// Internal-only flag key carrying the DOOR's own kernel-attested peer pid —
/// stamped by `aoided` on every dispatch request it builds
/// (`server/src/daemon.rs::invocation_from_dispatch_request`, from the same
/// `SO_PEERCRED` read `cross_uid_gate` admits the connection on), and NEVER set
/// by a caller: the wire's value for this key is overwritten before the
/// invocation exists. That is the whole point of it being a door stamp rather
/// than a hook-carried flag — the hook's own pid is a fact about the caller,
/// and only the door can observe it (the review's M1: a hook-carried pid and a
/// hook-carried claim are the same caller's word twice, which verifies
/// nothing).
///
/// Read by `session hook`'s daemon arm as the ONLY pid it will walk
/// (attestation, the ancestry stamp, and the claim check all key on it).
/// Absent or unparsable — an older `aoided`, a non-peercred host, an empty
/// stamp — means NO pid, which means no claim and no ancestry stamp, never
/// `std::process::id()`: daemon-side that is `aoided` itself, and stamping its
/// ancestry onto a harness record is the false fact this door just stopped
/// manufacturing.
///
/// Not registered in `commands/graph.rs`'s `flags:` list and no schema surface,
/// the same posture the payload/claim keys hold; being door-written, it is also
/// the one of the three that is not ordinary same-uid input.
pub const DAEMON_PEER_PID_FLAG: &str = "__daemon-peer-pid";

/// The door's own peer pid on a daemon-run invocation
/// ([`DAEMON_PEER_PID_FLAG`]), or `None` when the door stamped none.
/// `session_end_caller` reads it only on `Door::Daemon`, which the daemon
/// builds literally. `session_hook` reads it wherever the forwarded payload
/// ([`STDIN_PAYLOAD_FLAG`]) rides, and no other door can carry either key: the
/// daemon overwrites the stamp, the CLI refuses a flag its command does not
/// declare, and the MCP and A2A doors build their flags from declared names. So
/// a flag typed by a caller never passes for a kernel fact.
pub(in crate::graph) fn door_pid(inv: &Invocation) -> Option<i32> {
    inv.flags.get(DAEMON_PEER_PID_FLAG).and_then(|s| s.parse::<i32>().ok()).filter(|p| *p > 0)
}

/// Internal-only flag key carrying the HOOK PROCESS's own `AOIDE_SESSION_ID`
/// across the same daemon hop the payload rides — never set by a real
/// CLI/MCP/A2A caller, never registered in `commands/graph.rs`'s `flags:`
/// list, no schema surface. The value is what [`own_parent_claim`] read in the
/// hook process itself; the daemon-side arm takes its parent claim from HERE
/// and never from its own env (`invocation_from_dispatch_request`'s G8
/// accounting), so "the harness's launcher" is a fact about the CALLER in both
/// arms rather than about whichever process happens to answer the door.
///
/// **Ordinary same-uid input, and only as far as the door itself is.** It rides the
/// dispatch socket `cross_uid_gate` (`server/src/daemon.rs`) admits only
/// same-uid peers on — a same-uid process could already export any
/// `AOIDE_SESSION_ID` it likes and take the CLI arm (`session_hook`'s own
/// no-daemon fallback) with it, so carrying the claim over this hop grants no
/// capability that door does not already grant. It is ordinary same-uid input,
/// never kernel evidence: the attested-wrap walk stays FIRST
/// (`start_parent`/`hook_ensure_session_with`), so a conducted parent is proven
/// whenever it can be, and a claim only ever fills the gap the CLI arm's own
/// env fallback fills today.
const HOOK_PARENT_FLAG: &str = "__daemon-hook-parent";

/// `session hook [--agent <name>]` — the hook door for agent harnesses.
/// Reads ONE JSON object from stdin and maps it (through the selected agent
/// profile) to the session commands. Never exits non-zero for a payload problem
/// (see [`hook_for_profile_gated`]); a bogus `--agent` is a plain CLI error.
///
/// P-D6 routing (`docs/architecture/AOIDED.md`'s "L4"): stdin is read FIRST,
/// always, from THIS process's own pipe — a routed call cannot read it a
/// second time on the daemon's side, so the already-read bytes ride along
/// on [`STDIN_PAYLOAD_FLAG`] instead of the wire growing a new field. The
/// daemon-side invocation (flag present) skips both the routing attempt AND
/// the real stdin read, using the forwarded payload directly. Only the CLI
/// door routes ([`hook_as_read`]). A door that cannot approve is refused before
/// any stdin is read, so no other door reaches this arm.
///
/// **The two arms, and the one rule between them.** The hook is the only
/// process that can read what a harness reports about itself — its own pid and
/// the parent claim in its own env ([`HOOK_PARENT_FLAG`]) — and on the daemon
/// arm the DOOR is the only party that can see the pid
/// ([`DAEMON_PEER_PID_FLAG`]). Whichever arm runs the action, the parent resolves
/// the same way — [`start_parent`]'s attested-wrap-first order, then the
/// claim — and the ancestry stamp walks the same pid ([`hook_ancestry`]); the
/// ONLY difference is where those two values come from: daemon-side they
/// arrive on the routed invocation, and locally they ARE this process.
/// Nothing in the action below reads `std::env::var("AOIDE_SESSION_ID")`, so
/// `aoided`'s own ambient session can never be mistaken for the harness's
/// launcher.
pub fn session_hook(inv: &Invocation) -> Outcome {
    use std::io::Read;
    // Refused before stdin is read. A hook registers sessions and re-stamps their
    // parents from a payload its own process reads: that is a harness's hook
    // subprocess, which is the CLI, and a door that cannot approve must not move
    // a session's parent (`reparent_refusal`). Over stdio MCP the stdin is the
    // JSON-RPC stream itself, so reading it would also swallow the caller's
    // next requests.
    if let Some(refusal) = common::refuse_unapproving_door(
        inv,
        "session.hook",
        "the hook door is not open to this door".to_string(),
        "a hook registers sessions and moves their parents from a payload on its own stdin, \
         and moving a parent is approving",
        Fix::None("a harness runs `aoide session hook` itself, from its hook command"),
    ) {
        return refusal;
    }
    let profile = match hook_profile_for(inv) {
        Ok(p) => p,
        Err(o) => return o,
    };
    // P-M5a-2c: the Stop-hook ring replay executes only under `Door::
    // Daemon` — the daemon is the policy and audit boundary for every ring,
    // the same ruling `doorbell.rs`'s own module doc states. `invocation_
    // from_dispatch_request` (`aoide-server`'s `daemon.rs`) builds a
    // `Door::Daemon` invocation LITERALLY, never off the wire, so this is
    // trustworthy on both arms: the STDIN_PAYLOAD_FLAG branch below is
    // exactly that routed invocation, and `hook_as_read`'s `inv` is whatever
    // door the ORIGINAL caller actually used.
    let may_ring = inv.door == Door::Daemon;
    if let Some(payload) = inv.flags.get(STDIN_PAYLOAD_FLAG) {
        // Daemon side: the ONLY pid this arm may walk is the door's own
        // `SO_PEERCRED` stamp (`DAEMON_PEER_PID_FLAG`) — a caller-supplied pid
        // and a caller-supplied claim are one caller's word twice, and the door
        // is holding the real one. Absent/blank/unparsable (an older `aoided`
        // that does not stamp it yet, a host with no peer credentials) means NO
        // pid: `hook_for_profile_gated` then registers the session parentless
        // and stamps no ancestry, never falling back to this process's own —
        // that would be `aoided`'s ancestry, the false fact this door exists to
        // stop recording.
        let door_pid = door_pid(inv);
        // The claim comes off the wire or not at all — deliberately no env
        // fallback here (`own_parent_claim`'s own doc). It is CHECKED against
        // `door_pid`'s ancestry before it is used.
        let claim = inv.flags.get(HOOK_PARENT_FLAG).map(String::as_str).filter(|p| !p.is_empty());
        return hook_for_profile_gated(inv.door, profile, payload, may_ring, door_pid, claim);
    }
    let mut buf = String::new();
    let _ = std::io::stdin().lock().read_to_string(&mut buf);
    hook_as_read(inv, profile, buf)
}

/// The hook process's own arm, once its payload is read: route it to the
/// daemon or run it here. Only the CLI door routes. The daemon runs whatever
/// it receives as `Door::Daemon`, which is the one door whose Stop hook rings
/// a parent's armed mailboxes (`may_ring`), so a hook from MCP or the network
/// door that reached it would ring as the daemon's own.
/// `aoide_client::daemon::daemon_dispatch` answers `None` for every other
/// door. A non-approving door never reaches this function, so `may_ring` is
/// false only where a test calls it directly.
pub(in crate::graph) fn hook_as_read(inv: &Invocation, profile: &'static AgentProfile, buf: String) -> Outcome {
    let may_ring = inv.door == Door::Daemon;
    // THIS process is the hook: its own pid IS the kernel fact, and its own env
    // claim is the harness's launcher. Read once, so a daemon appearing or dying
    // between two events cannot change the answer.
    let hook_pid = std::process::id() as i32;
    let claim = own_parent_claim();
    let routed = Invocation {
        path: inv.path.clone(),
        args: inv.args.clone(),
        flags: {
            let mut f = inv.flags.clone();
            f.insert(STDIN_PAYLOAD_FLAG.to_string(), buf.clone());
            f.insert(HOOK_PARENT_FLAG.to_string(), claim.clone().unwrap_or_default());
            f
        },
        door: inv.door,
    };
    if let Some(outcome) = aoide_client::daemon::daemon_dispatch(&routed) {
        return outcome;
    }
    // Local, no-daemon fallback: THIS process is the hook itself.
    hook_for_profile_gated(inv.door, profile, &buf, may_ring, Some(hook_pid), claim.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::actions::{kill_target, NO_DEDICATED_PROCESS};
    use crate::graph::common::load_inputs;
    use crate::graph::conduct::conduct_socket_path;
    use crate::graph::doc::prune_done;
    use crate::graph::model::{hooks_path, merged_sessions, HooksFile, SessionRecord};
    use crate::graph::testutil::*;
    use aoide_test_support::{accept_one, expect_delivery, read_delivery};
    use crate::graph::session_store::{
        do_hook_session_start, do_session_start, stamp_attested_spawner, stamp_seal,
    };

    /// An eviction whose audit line cannot be written is printed, not dropped.
    /// The print goes to stderr, which an in-process test cannot read, so the
    /// test re-runs itself as a child with the flag set and reads the child's
    /// stderr. Seen to fail with the `eprintln!` removed.
    #[test]
    fn an_unwritable_eviction_audit_is_printed_not_dropped() {
        const CHILD: &str = "AOIDE_EVICTION_PRINT_CHILD";
        if std::env::var_os(CHILD).is_some() {
            let dir = std::env::temp_dir().join(format!("aoide-evict-print-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("blocker"), b"").unwrap();
            let log = HoldLog { door: Door::Cli, path: dir.join("blocker").join("audit.log") };
            let dropped: PendingSend = serde_json::from_value(serde_json::json!({
                "sessionId": "expired-s1",
                "text": "held",
                "queuedAt": "2000-01-01T00:00:00Z",
            }))
            .unwrap();
            audit_eviction(&log, &dropped, "admitted-s2");
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "graph::send::tests::an_unwritable_eviction_audit_is_printed_not_dropped", "--nocapture"])
            .env(CHILD, "1")
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("audit line lost for expired hold expired-s1"),
            "the lost audit line is not printed: {stderr}"
        );
    }

    #[test]
    fn attested_parent_is_honoured_only_where_the_spawn_stamp_names_it() {
        let rec = |parent: Option<&str>, attested: Option<&str>| SessionRecord {
            parent_session_id: parent.map(str::to_string),
            attested_spawner: attested.map(str::to_string),
            ..session("c", "/w", "idle", "t", None)
        };
        assert_eq!(attested_parent_of(&rec(Some("p"), Some("p"))), Some("p"));
        assert_eq!(attested_parent_of(&rec(Some("p"), None)), None, "a bare --parent edge");
        assert_eq!(attested_parent_of(&rec(Some("p"), Some("q"))), None, "a rewritten edge");
        assert_eq!(attested_parent_of(&rec(None, Some("p"))), None, "a stamp with no edge");
        assert_eq!(attested_parent_of(&rec(Some(""), Some(""))), None);
    }

    #[test]
    fn parent_autogate_decision_is_exact_and_guarded() {
        // The sender IS the target's parent → autogated (freely orchestrated).
        assert!(sender_is_parent(Some("orch"), Some("orch")));
        // Mismatched ids (cross-tree / unrelated) → NOT autogated.
        assert!(!sender_is_parent(Some("orch"), Some("other")));
        // A missing sender or a parentless target → NOT autogated.
        assert!(!sender_is_parent(None, Some("orch")));
        assert!(!sender_is_parent(Some("orch"), None));
        // Empty ids never match (a blank env var is not a parent claim).
        assert!(!sender_is_parent(Some(""), Some("")));
        assert!(!sender_is_parent(Some(""), Some("orch")));

        // The gate resolves in priority order: --yes ▸ global env ▸ parent ▸ pending.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["AOIDE_CONDUCT_AUTOGATE"]);
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");
        assert_eq!(send_gate(true, false, false), SendGate::Yes); // --yes wins outright
        assert_eq!(send_gate(false, true, false), SendGate::AutogateParent);
        assert_eq!(send_gate(false, false, false), SendGate::Pending);
        assert!(SendGate::AutogateParent.delivers());
        assert_eq!(SendGate::AutogateParent.label(), "autogate-parent");
        std::env::set_var("AOIDE_CONDUCT_AUTOGATE", "1");
        // The global switch outranks the parent rule (both deliver; label differs).
        assert_eq!(send_gate(false, true, false), SendGate::Autogate);
        assert_eq!(send_gate(false, false, false), SendGate::Autogate);
    }
    #[test]
    fn sibling_autogate_decision_is_exact_and_guarded() {
        // Equal, non-empty parents, parent live → sibling autogate.
        assert!(siblings_share_live_parent(Some("orch"), Some("orch"), true));
        // Equal parent id, but that parent is done (or absent, parent_live=false) → not.
        assert!(!siblings_share_live_parent(Some("orch"), Some("orch"), false));
        // One side missing → not.
        assert!(!siblings_share_live_parent(None, Some("orch"), true));
        assert!(!siblings_share_live_parent(Some("orch"), None, true));
        // Both missing → not.
        assert!(!siblings_share_live_parent(None, None, true));
        // Empty-string parents never match (a blank id is not a parent claim).
        assert!(!siblings_share_live_parent(Some(""), Some(""), true));
        // Different parents (cross-tree) → not, whatever `parent_live` says.
        assert!(!siblings_share_live_parent(Some("orch"), Some("other"), true));

        // The env opt-out: absent/anything-else → enabled; {0,false,no} → disabled.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["AOIDE_CONDUCT_SIBLING_AUTOGATE"]);
        std::env::remove_var("AOIDE_CONDUCT_SIBLING_AUTOGATE");
        assert!(sibling_autogate_enabled());
        for off in ["0", "false", "no"] {
            std::env::set_var("AOIDE_CONDUCT_SIBLING_AUTOGATE", off);
            assert!(!sibling_autogate_enabled(), "{off} should disable it");
        }
        std::env::set_var("AOIDE_CONDUCT_SIBLING_AUTOGATE", "whatever");
        assert!(sibling_autogate_enabled());

        // The gate: --yes ▸ global env ▸ parent-of-target ▸ sibling ▸ pending.
        let _env2 = EnvVars::save(&["AOIDE_CONDUCT_AUTOGATE"]);
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");
        std::env::remove_var("AOIDE_CONDUCT_SIBLING_AUTOGATE");
        assert_eq!(send_gate(false, false, true), SendGate::AutogateSibling);
        assert_eq!(SendGate::AutogateSibling.label(), "autogate-sibling");
        assert!(SendGate::AutogateSibling.delivers());
        // Parent-of-target still outranks sibling when both are true.
        assert_eq!(send_gate(false, true, true), SendGate::AutogateParent);
        // The opt-out env falls the sibling arm through to pending.
        std::env::set_var("AOIDE_CONDUCT_SIBLING_AUTOGATE", "0");
        assert_eq!(send_gate(false, false, true), SendGate::Pending);
    }
    #[test]
    fn send_yes_delivers_and_autorenames_the_title() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[
            "AOIDE_STAGE_DIR",
            "XDG_RUNTIME_DIR",
            "AOIDE_AUDIT_LOG",
            "AOIDE_CONDUCT_AUTOGATE",
            "AOIDE_SESSION_ID",
        ]);

        let root = unique_stage("send-yes");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE"); // no standing autogate.
        // No sender attribution in scope here — a real ambient AOIDE_SESSION_ID
        // (this test may itself be running inside a conducted session) would
        // otherwise leak a provenance prefix into the plain-delivery assertion
        // below.
        std::env::remove_var("AOIDE_SESSION_ID");

        let id = "send-target";
        let socket = conduct_socket_path(id);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        // A stand-in listener plays the conducted process.
        let listener = UnixListener::bind(&socket).unwrap();

        // Register a conductable session pointing at that socket.
        do_session_start(
            id,
            Some("claude"),
            Some("/w"),
            None,
            None,
            Some(true),
            Some(socket.to_str().unwrap()),
            None,
            None,
        );

        // Accept + read the injected payload to EOF in a thread.
        let acc = expect_delivery(listener, "a `--yes` send reaches the target's socket");

        let out = session_send(&send_invocation(
            &["hello", "world"],
            &[("id", id), ("submit", "true"), ("yes", "true")],
        ));
        let got = acc.join().unwrap();

        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "msg: {}", out.message);
        assert_eq!(out.data.as_ref().unwrap()["delivered"], true);
        assert_eq!(out.data.as_ref().unwrap()["gate"], "yes");
        // --submit appended claude's submit key.
        assert_eq!(String::from_utf8(got).unwrap(), "hello world\r");

        // Title auto-renamed on the record + restaged graph node.
        let s: SessionsFile = load_stage(&sessions_path()).unwrap();
        assert_eq!(
            s.sessions.iter().find(|r| r.session_id == id).unwrap().title.as_deref(),
            Some("hello world")
        );

        // An audit line for the delivery was written.
        let log = std::fs::read_to_string(root.join("log")).unwrap_or_default();
        assert!(
            log.contains("send") && log.contains("delivered"),
            "audit log carries the delivered send: {log}"
        );

        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn send_id_accepts_the_session_prefix_graph_view_emits() {
        // `graph --json` emits node ids as `session:<id>` (doc.rs's
        // `render`); an agent copying that field verbatim into `--id`
        // must resolve to the exact same session a bare `--id` would.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[
            "AOIDE_STAGE_DIR",
            "XDG_RUNTIME_DIR",
            "AOIDE_AUDIT_LOG",
            "AOIDE_CONDUCT_AUTOGATE",
            "AOIDE_SESSION_ID",
        ]);

        let root = unique_stage("send-prefixed-id");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");
        std::env::remove_var("AOIDE_SESSION_ID");

        let id = "send-prefixed-target";
        let socket = conduct_socket_path(id);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let listener = UnixListener::bind(&socket).unwrap();
        do_session_start(
            id,
            Some("claude"),
            Some("/w"),
            None,
            None,
            Some(true),
            Some(socket.to_str().unwrap()),
            None,
            None,
        );

        let acc = expect_delivery(listener, "a `session:<id>` target's send is DELIVERED");
        // The exact id `graph --json` would emit for this session.
        let prefixed = format!("session:{id}");
        let out = session_send(&send_invocation(
            &["hi", "there"],
            &[("id", prefixed.as_str()), ("submit", "true"), ("yes", "true")],
        ));
        let got = acc.join().unwrap();

        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "msg: {}", out.message);
        assert_eq!(out.data.as_ref().unwrap()["delivered"], true);
        // The resolved id reported back is the BARE id — bare `graph`'s own
        // emitted contract is untouched, but the resolved target is the same
        // session a bare `--id` would have hit.
        assert_eq!(out.data.as_ref().unwrap()["id"], id);
        assert_eq!(String::from_utf8(got).unwrap(), "hi there\r");

        // An id carrying an UNKNOWN prefix is not special-cased — it still
        // errors as an unknown session, exactly as an unrecognised id always
        // has.
        let out = session_send(&send_invocation(
            &["hi"],
            &[("id", "nodeish:send-prefixed-target"), ("yes", "true")],
        ));
        assert_eq!(out.status, aoide_protocol::output::Status::Error);
        assert_eq!(out.data.as_ref().unwrap()["reason"], "session-not-found");

        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn a_delivered_local_send_is_filed_into_the_mailbase() {
        // Messaging plan P-M1: `deliver_local`'s success path is the one
        // seam that files a delivered message into `state/mail/base.jsonl`
        // as a receipt — see `aoide_storage::mail`'s module doc for why the
        // A2A door's `do_inject` does not need (and must not add) a second
        // append.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[
            "AOIDE_STAGE_DIR",
            "AOIDE_STATE_DIR",
            "XDG_RUNTIME_DIR",
            "AOIDE_AUDIT_LOG",
            "AOIDE_CONDUCT_AUTOGATE",
            "AOIDE_SESSION_ID",
        ]);

        let root = unique_stage("send-mail");
        let stage = root.join("stage");
        let state = root.join("state");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("AOIDE_STATE_DIR", &state);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");
        std::env::set_var("AOIDE_SESSION_ID", "orchestrator-1");

        let id = "send-mail-target";
        let socket = conduct_socket_path(id);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let listener = UnixListener::bind(&socket).unwrap();
        do_session_start(
            id,
            Some("claude"),
            Some("/w"),
            None,
            None,
            Some(true),
            Some(socket.to_str().unwrap()),
            None,
            None,
        );

        let acc = expect_delivery(listener, "a delivered local send reaches the socket and the mailbase");
        let out = session_send(&send_invocation(&["do", "the", "thing"], &[("id", id), ("yes", "true")]));
        let _ = acc.join().unwrap();
        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "msg: {}", out.message);

        let entries = aoide_storage::mail::read_base().unwrap();
        assert_eq!(entries.len(), 1, "one delivered message, one mailbase entry");
        let e = &entries[0];
        assert_eq!(e.kind, aoide_storage::mail::ENTRY_TYPE_RECEIPT);
        assert_eq!(e.envelope.header.from.name, "orchestrator-1");
        assert_eq!(e.envelope.header.to.name, id);
        let digest = e.envelope.text.strip_prefix("sha256:").and_then(|r| r.strip_suffix(" 12B"));
        assert!(
            digest.is_some_and(|d| d.len() == 64 && d.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))),
            "a local receipt keeps the sha256 and length of the RAW text, not the text, got {:?}",
            e.envelope.text
        );

        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn a_send_left_pending_is_not_filed_into_the_mailbase_until_approved() {
        // Only a SUCCESSFUL delivery files — a held-pending send must not
        // appear in the mailbase at all yet.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[
            "AOIDE_STAGE_DIR",
            "AOIDE_STATE_DIR",
            "XDG_RUNTIME_DIR",
            "AOIDE_AUDIT_LOG",
            "AOIDE_CONDUCT_AUTOGATE",
            "AOIDE_SESSION_ID",
        ]);

        let root = unique_stage("send-mail-pending");
        let stage = root.join("stage");
        let state = root.join("state");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("AOIDE_STATE_DIR", &state);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");
        std::env::remove_var("AOIDE_SESSION_ID");

        let id = "send-mail-pending-target";
        let socket = conduct_socket_path(id);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let _listener = UnixListener::bind(&socket).unwrap();
        do_session_start(
            id,
            Some("claude"),
            Some("/w"),
            None,
            None,
            Some(true),
            Some(socket.to_str().unwrap()),
            None,
            None,
        );

        // No --yes, no autogate → held pending, never touches the socket.
        let out = session_send(&send_invocation(&["do", "the", "thing"], &[("id", id)]));
        assert_eq!(out.data.as_ref().unwrap()["state"], "pending");

        let entries = aoide_storage::mail::read_base().unwrap();
        assert!(entries.is_empty(), "a pending (undelivered) send never reaches the mailbase");

        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn a_keystroke_answer_is_delivered_but_never_renames_the_node() {
        // `session permit` types a bare verdict digit through this door; a title
        // of `1` would erase the only label the dock identifies the session by.
        assert!(names_the_node("hello world"));
        assert!(names_the_node("fix the auth test"));
        assert!(names_the_node("見て")); // any script's letters name a node
        assert!(!names_the_node("1"));
        assert!(!names_the_node("3\n"));
        assert!(!names_the_node("  2  "));
        assert!(!names_the_node("")); // an empty send names nothing either

        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[
            "AOIDE_STAGE_DIR",
            "XDG_RUNTIME_DIR",
            "AOIDE_AUDIT_LOG",
            "AOIDE_CONDUCT_AUTOGATE",
            "AOIDE_SESSION_ID",
        ]);

        let root = unique_stage("send-key");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");
        // No sender attribution in scope — this test is about the
        // names_the_node/title distinction, not provenance; guard against a
        // real ambient AOIDE_SESSION_ID leaking a prefix into the steer's
        // plain-text delivery assertion below.
        std::env::remove_var("AOIDE_SESSION_ID");

        let id = "key-t";
        let socket = conduct_socket_path(id);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let listener = UnixListener::bind(&socket).unwrap();
        do_session_start(
            id,
            Some("claude"),
            Some("/w"),
            None,
            None,
            Some(true),
            Some(socket.to_str().unwrap()),
            None,
            None,
        );
        // A real steer names the node first, so the test can prove the digit
        // leaves that name STANDING rather than merely never setting one.
        let acc = std::thread::spawn(move || {
            let mut seen = Vec::new();
            for what in [
                "the steer reaches the target's socket",
                "the verdict keystroke reaches the target's socket",
            ] {
                let mut conn = accept_one(&listener, what);
                let got = read_delivery(&mut conn, what);
                seen.push(String::from_utf8_lossy(&got).into_owned());
            }
            seen
        });
        let steer = session_send(&send_invocation(
            &["fix", "the", "reaper"],
            &[("id", id), ("yes", "true")],
        ));
        assert_eq!(steer.status, aoide_protocol::output::Status::Ok);

        // Now the verdict keystroke: delivered, no newline, no rename.
        let out = session_send(&send_invocation(&["3"], &[("id", id), ("yes", "true")]));
        let seen = acc.join().unwrap();
        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "msg: {}", out.message);
        assert_eq!(out.data.as_ref().unwrap()["delivered"], true);
        assert_eq!(out.data.as_ref().unwrap()["title"], "", "no title was written");
        assert_eq!(seen, vec!["fix the reaper".to_string(), "3".to_string()]);
        assert!(
            !out.changed.iter().any(|c| c.contains("title")),
            "the keystroke reports no rename: {:?}",
            out.changed
        );

        let s: SessionsFile = load_stage(&sessions_path()).unwrap();
        assert_eq!(
            s.sessions.iter().find(|r| r.session_id == id).unwrap().title.as_deref(),
            Some("fix the reaper"),
            "the steer's name survived the verdict keystroke"
        );

        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn provenance_prefix_table() {
        // No sender → no prefix, whatever the text.
        assert_eq!(provenance_prefix(None, "hello world"), None);
        // A keystroke/verdict payload (no letters) is never prefixed, even
        // with a sender resolved — this is the regression that matters most:
        // `session permit`'s bare digit must reach the socket byte-identical.
        assert_eq!(provenance_prefix(Some("orch"), "1"), None);
        assert_eq!(provenance_prefix(Some("orch"), "3\n"), None);
        assert_eq!(provenance_prefix(Some("orch"), "  2  "), None);
        assert_eq!(provenance_prefix(Some("orch"), ""), None);
        // Normal text with a sender → prefixed, single line, no trailing
        // newline of its own.
        assert_eq!(
            provenance_prefix(Some("orch"), "fix the auth test"),
            Some("from orch: ".to_string())
        );
        // Multi-line text: the prefix itself never grows a newline (the
        // caller prepends it to the whole payload, landing it on line one
        // only — proven end-to-end by the delivery test below).
        let p = provenance_prefix(Some("orch"), "line one\nline two").unwrap();
        assert!(!p.contains('\n'), "the prefix itself carries no newline: {p:?}");
        assert_eq!(p, "from orch: ");
    }
    #[test]
    fn resolve_sender_is_tri_state_absent_present_or_explicitly_anonymous() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["AOIDE_SESSION_ID"]);

        // Neither source present → None.
        std::env::remove_var("AOIDE_SESSION_ID");
        assert_eq!(resolve_sender(&send_invocation(&["hi"], &[("id", "x")])), None);

        // `--from` ABSENT → falls through to the env.
        std::env::set_var("AOIDE_SESSION_ID", "env-sid");
        assert_eq!(
            resolve_sender(&send_invocation(&["hi"], &[("id", "x")])),
            Some("env-sid".to_string())
        );

        // `--from` PRESENT and non-empty wins over the env — env never consulted.
        assert_eq!(
            resolve_sender(&send_invocation(&["hi"], &[("id", "x"), ("from", "flag-sid")])),
            Some("flag-sid".to_string())
        );

        // `--from` PRESENT but EMPTY is explicit "no attribution" — the env
        // fallback is SKIPPED (not consulted), even though it's set to a real
        // sender. This is the case `pending_approve` relies on to keep an
        // anonymously-queued entry anonymous through approval (see
        // `graph::pending::tests::pending_round_trip_...`).
        assert_eq!(resolve_sender(&send_invocation(&["hi"], &[("id", "x"), ("from", "")])), None);

        // An empty env with `--from` ABSENT → None too.
        std::env::set_var("AOIDE_SESSION_ID", "");
        assert_eq!(resolve_sender(&send_invocation(&["hi"], &[("id", "x")])), None);
    }
    #[test]
    fn resolve_sender_sanitizes_embedded_newlines_from_either_source() {
        // `--from` and `AOIDE_SESSION_ID` are both raw argv/env data — a
        // newline is legal in either — but the provenance prefix built from
        // this value crosses into a TUI's input stream, where an unsanitized
        // newline would submit a bogus extra line ahead of the real text.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["AOIDE_SESSION_ID"]);

        std::env::remove_var("AOIDE_SESSION_ID");
        assert_eq!(
            resolve_sender(&send_invocation(&["hi"], &[("id", "x"), ("from", "evil\nsender")])),
            Some("evil sender".to_string())
        );
        assert_eq!(
            resolve_sender(&send_invocation(&["hi"], &[("id", "x"), ("from", "cr\rlf\r\nboth")])),
            Some("cr lf  both".to_string())
        );

        std::env::set_var("AOIDE_SESSION_ID", "env\nsender");
        assert_eq!(
            resolve_sender(&send_invocation(&["hi"], &[("id", "x")])),
            Some("env sender".to_string())
        );
    }
    #[test]
    fn delivered_payload_carries_the_provenance_prefix_but_the_title_does_not() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[
            "AOIDE_STAGE_DIR",
            "XDG_RUNTIME_DIR",
            "AOIDE_AUDIT_LOG",
            "AOIDE_CONDUCT_AUTOGATE",
            "AOIDE_SESSION_ID",
        ]);

        let root = unique_stage("send-provenance");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");
        std::env::set_var("AOIDE_SESSION_ID", "the-sender");

        let id = "prov-target";
        let socket = conduct_socket_path(id);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let listener = UnixListener::bind(&socket).unwrap();
        do_session_start(
            id,
            Some("claude"),
            Some("/w"),
            None,
            None,
            Some(true),
            Some(socket.to_str().unwrap()),
            None,
            None,
        );

        let acc = expect_delivery(listener, "the prefixed payload is DELIVERED");

        let out = session_send(&send_invocation(
            &["fix", "the", "reaper"],
            &[("id", id), ("submit", "true"), ("yes", "true")],
        ));
        let got = acc.join().unwrap();

        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "msg: {}", out.message);
        assert_eq!(
            String::from_utf8(got).unwrap(),
            "from the-sender: fix the reaper\r",
            "the delivered bytes carry the provenance prefix"
        );

        // The auto-rename title is the UNPREFIXED text — the sender label
        // must never leak into the node's name.
        let s: SessionsFile = load_stage(&sessions_path()).unwrap();
        assert_eq!(
            s.sessions.iter().find(|r| r.session_id == id).unwrap().title.as_deref(),
            Some("fix the reaper"),
            "the title carries no provenance prefix"
        );
        assert_eq!(out.data.as_ref().unwrap()["title"], "fix the reaper");

        let _ = std::fs::remove_dir_all(&root);
    }

    /// #116: a send to a SHELL target from a DIFFERENT session (so the
    /// `attributed_to_target`/self-attribution exemption above does NOT
    /// apply — this is the general case, not the restore special case) is
    /// STILL delivered with no provenance prefix. Before this fix, this
    /// exact shape delivered `from the-sender: fix the reaper\r` to a shell
    /// socket — a prefix a shell reads as the start of a command line, not
    /// attribution text, corrupting whatever command the sender meant to
    /// run. Same fixture as `delivered_payload_carries_the_provenance_
    /// prefix_but_the_title_does_not` immediately above, with the ONE
    /// difference load-bearing here: the target's `agent` is `"shell"`
    /// instead of `"claude"`.
    #[test]
    fn send_to_a_shell_target_from_another_session_is_delivered_verbatim_no_provenance_prefix() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[
            "AOIDE_STAGE_DIR",
            "XDG_RUNTIME_DIR",
            "AOIDE_AUDIT_LOG",
            "AOIDE_CONDUCT_AUTOGATE",
            "AOIDE_SESSION_ID",
        ]);

        let root = unique_stage("send-shell-verbatim");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");
        std::env::set_var("AOIDE_SESSION_ID", "the-sender");

        let id = "shell-target";
        let socket = conduct_socket_path(id);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let listener = UnixListener::bind(&socket).unwrap();
        do_session_start(
            id,
            Some("shell"),
            Some("/w"),
            None,
            None,
            Some(true),
            Some(socket.to_str().unwrap()),
            None,
            None,
        );

        let acc = expect_delivery(listener, "the shell target's bytes are DELIVERED verbatim");

        let out = session_send(&send_invocation(
            &["fix", "the", "reaper"],
            &[("id", id), ("submit", "true"), ("yes", "true")],
        ));
        let got = acc.join().unwrap();

        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "msg: {}", out.message);
        assert_eq!(
            String::from_utf8(got).unwrap(),
            "fix the reaper\r",
            "a shell target's delivered bytes carry NO provenance prefix, from anyone"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    /// A send ATTRIBUTED TO THE TARGET ITSELF (`--from <target-id>`) delivers
    /// its bytes verbatim — no provenance prefix. This is `resurrect`'s
    /// restore-delivery shape: the session's own prior bytes going back to
    /// its own prompt. Pinned against the live P-C7 finding, where the
    /// restored re-exec arrived as `from quiet-birch (…1892): /run/…/sleep
    /// 900` and bash threw a syntax error instead of restoring anything.
    #[test]
    fn a_send_attributed_to_the_target_itself_is_delivered_unprefixed() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[
            "AOIDE_STAGE_DIR",
            "XDG_RUNTIME_DIR",
            "AOIDE_AUDIT_LOG",
            "AOIDE_CONDUCT_AUTOGATE",
            "AOIDE_SESSION_ID",
        ]);

        let root = unique_stage("send-self-attr");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");
        // The delivering process is some OTHER session — exactly restore's
        // shape: the daemon (or the resurrecting operator's shell) delivers,
        // but the bytes belong to the target. `--from` must beat this env.
        std::env::set_var("AOIDE_SESSION_ID", "the-resurrector");

        let id = "self-attr-target";
        let socket = conduct_socket_path(id);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let listener = UnixListener::bind(&socket).unwrap();
        do_session_start(
            id,
            Some("shell"),
            Some("/w"),
            None,
            None,
            Some(true),
            Some(socket.to_str().unwrap()),
            None,
            None,
        );

        let acc = expect_delivery(listener, "a self-attributed send is DELIVERED unprefixed");

        let out = session_send(&send_invocation(
            &["echo", "hello"],
            &[("id", id), ("from", id), ("yes", "true")],
        ));
        let got = acc.join().unwrap();

        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "msg: {}", out.message);
        assert_eq!(
            String::from_utf8(got).unwrap(),
            "echo hello",
            "self-attributed bytes arrive verbatim — no prefix, no submit key"
        );

        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn a_permit_shaped_keystroke_is_delivered_with_no_prefix_even_with_a_sender() {
        // The regression that matters most: `session permit`'s bare-digit
        // verdict (or a hand-typed answer of the same shape) must reach the
        // socket as EXACTLY the digit + the target's submit key (`\r` for
        // claude) — a provenance prefix here would corrupt the keystroke the
        // target's TUI is waiting to read.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[
            "AOIDE_STAGE_DIR",
            "XDG_RUNTIME_DIR",
            "AOIDE_AUDIT_LOG",
            "AOIDE_CONDUCT_AUTOGATE",
            "AOIDE_SESSION_ID",
        ]);

        let root = unique_stage("send-permit-shaped");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");
        std::env::set_var("AOIDE_SESSION_ID", "the-approver");

        let id = "permit-shaped-target";
        let socket = conduct_socket_path(id);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let listener = UnixListener::bind(&socket).unwrap();
        do_session_start(
            id,
            Some("claude"),
            Some("/w"),
            None,
            None,
            Some(true),
            Some(socket.to_str().unwrap()),
            None,
            None,
        );

        let acc = expect_delivery(listener, "a permit-shaped keystroke is DELIVERED with no prefix");

        let out = session_send(&send_invocation(
            &["2"],
            &[("id", id), ("submit", "true"), ("yes", "true")],
        ));
        let got = acc.join().unwrap();

        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "msg: {}", out.message);
        assert_eq!(
            String::from_utf8(got).unwrap(),
            "2\r",
            "a permit-shaped keystroke delivers with NO provenance prefix"
        );

        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn a_from_flag_with_an_embedded_newline_never_smuggles_an_extra_submitted_line() {
        // Regression: `--from` is raw argv — a newline is legal in it — but an
        // unsanitized sender would inject a second, EARLY-SUBMITTED line into
        // the target's TUI ahead of the real text. The delivered bytes must
        // carry NO embedded newline from `--from`, only the trailing `\r`
        // `--submit` asked for.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[
            "AOIDE_STAGE_DIR",
            "XDG_RUNTIME_DIR",
            "AOIDE_AUDIT_LOG",
            "AOIDE_CONDUCT_AUTOGATE",
            "AOIDE_SESSION_ID",
        ]);

        let root = unique_stage("send-from-newline");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");
        std::env::remove_var("AOIDE_SESSION_ID");

        let id = "from-newline-target";
        let socket = conduct_socket_path(id);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let listener = UnixListener::bind(&socket).unwrap();
        do_session_start(
            id,
            Some("claude"),
            Some("/w"),
            None,
            None,
            Some(true),
            Some(socket.to_str().unwrap()),
            None,
            None,
        );

        let acc = expect_delivery(listener, "the smuggled-newline send is DELIVERED as one submitted line");

        let out = session_send(&send_invocation(
            &["ship", "it"],
            &[("id", id), ("submit", "true"), ("yes", "true"), ("from", "evil\nsender")],
        ));
        let got = acc.join().unwrap();

        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "msg: {}", out.message);
        let delivered = String::from_utf8(got).unwrap();
        assert_eq!(
            delivered.matches('\n').count(),
            0,
            "the embedded newline in --from must collapse to a space, never survive: {delivered:?}"
        );
        assert_eq!(
            delivered, "from evil sender: ship it\r",
            "the embedded newline in --from collapsed to a space, prefix stays single-line, submit is claude's \\r"
        );

        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn send_yes_to_a_kimi_target_submits_with_carriage_return_not_newline() {
        // Kimi's TUI submits on `\r`, not `\n` (KIMI_PROFILE::submit_key) —
        // the delivered payload must carry exactly that byte, resolved from
        // the TARGET's own registered agent, not a fixed `\n` at the call
        // site.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[
            "AOIDE_STAGE_DIR",
            "XDG_RUNTIME_DIR",
            "AOIDE_AUDIT_LOG",
            "AOIDE_CONDUCT_AUTOGATE",
            "AOIDE_SESSION_ID",
        ]);

        let root = unique_stage("s-kimi");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");
        std::env::remove_var("AOIDE_SESSION_ID");

        let id = "kimi-t";
        let socket = conduct_socket_path(id);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let listener = UnixListener::bind(&socket).unwrap();
        do_session_start(
            id,
            Some("kimi"),
            Some("/w"),
            None,
            None,
            Some(true),
            Some(socket.to_str().unwrap()),
            None,
            None,
        );

        let acc = expect_delivery(listener, "a kimi target's send is DELIVERED with CR");

        let out = session_send(&send_invocation(
            &["hello", "world"],
            &[("id", id), ("submit", "true"), ("yes", "true")],
        ));
        let got = acc.join().unwrap();

        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "msg: {}", out.message);
        let delivered = String::from_utf8(got).unwrap();
        assert_eq!(delivered, "hello world\r");
        assert_eq!(delivered.matches('\r').count(), 1);
        assert_eq!(delivered.matches('\n').count(), 0, "no newline for a kimi target");

        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn write_delivery_performs_two_ordered_writes_when_submit_is_set() {
        // Task #124: kimi's TUI paste-coalesces a submit keystroke that
        // arrives in the SAME pty write as preceding text into a composer
        // newline, never Enter — so the fix is two SEPARATE socket writes
        // (text, then the submit key alone), not one concatenated write.
        // Back-to-back writes with NO gap can still coalesce in the kernel's
        // socket buffer before a blocked reader wakes (a stream socket
        // carries no message boundaries of its own) — which is exactly why
        // `delay` is a real, non-zero, injected value here rather than
        // `SUBMIT_KEYSTROKE_DELAY`'s own zeroed `cfg(test)` value: this test
        // needs to actually observe two separate `read()`s land, not merely
        // call `write_delivery` twice. The acceptor's two independent
        // `read()` calls (never `read_to_end`) are what makes a regression
        // back to one concatenated write visible: it would hand the whole
        // payload to the FIRST `read()`, leaving the second empty.
        let root = unique_stage("write-delivery-two-writes");
        std::fs::create_dir_all(&root).unwrap();
        let socket = root.join("s.sock");
        let listener = UnixListener::bind(&socket).unwrap();

        let acc = std::thread::spawn(move || {
            use std::io::Read as _;
            // Bounded accept + a read budget on the stream (`accept_one`), so a
            // write that never lands fails this test rather than parking it.
            let mut conn = accept_one(&listener, "the two ordered writes reach the peer");
            let mut first = [0u8; 256];
            let n1 = conn.read(&mut first).unwrap();
            let mut second = [0u8; 256];
            let n2 = conn.read(&mut second).unwrap();
            (first[..n1].to_vec(), second[..n2].to_vec())
        });

        let mut stream = UnixStream::connect(&socket).unwrap();
        write_delivery(
            &mut stream,
            b"hello world",
            true,
            "\r",
            std::time::Duration::from_millis(30),
        )
        .unwrap();
        let (first, second) = acc.join().unwrap();

        assert_eq!(
            String::from_utf8(first).unwrap(),
            "hello world",
            "the first socket write is the text payload alone, no submit key riding along"
        );
        assert_eq!(
            String::from_utf8(second).unwrap(),
            "\r",
            "the submit key arrives as its OWN later write — kimi's profile, not a fixed \\n"
        );

        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn write_delivery_is_one_write_when_submit_is_not_set() {
        // The non-submit path is untouched: no `submit_key` write happens at
        // all, so an acceptor's read to EOF (blocking until the sender's
        // `UnixStream` drops and closes its half of the connection) sees
        // exactly the text and nothing trails it.
        let root = unique_stage("write-delivery-one-write");
        std::fs::create_dir_all(&root).unwrap();
        let socket = root.join("s.sock");
        let listener = UnixListener::bind(&socket).unwrap();

        let acc = expect_delivery(listener, "the one write arrives as one delivery");

        {
            let mut stream = UnixStream::connect(&socket).unwrap();
            write_delivery(&mut stream, b"hello world", false, "\r", std::time::Duration::ZERO)
                .unwrap();
        } // drop closes the stream, ending the acceptor's read.
        let got = acc.join().unwrap();

        assert_eq!(
            String::from_utf8(got).unwrap(),
            "hello world",
            "no --submit means no submit-key write at all, text arrives unaccompanied"
        );

        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn send_yes_to_an_unregistered_agent_defaults_to_claude_cr_submit() {
        // An unregistered ("shell") or empty agent string falls back to the
        // claude profile's `\r` — the same fallback `profile_for_agent`
        // already applies for `session permit`.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[
            "AOIDE_STAGE_DIR",
            "XDG_RUNTIME_DIR",
            "AOIDE_AUDIT_LOG",
            "AOIDE_CONDUCT_AUTOGATE",
            "AOIDE_SESSION_ID",
        ]);

        for (tag, agent) in [("sh", Some("shell")), ("mt", Some(""))] {
            let root = unique_stage(&format!("s-unk-{tag}"));
            let stage = root.join("stage");
            std::fs::create_dir_all(&stage).unwrap();
            std::env::set_var("AOIDE_STAGE_DIR", &stage);
            std::env::set_var("XDG_RUNTIME_DIR", &root);
            std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
            std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");
            std::env::remove_var("AOIDE_SESSION_ID");

            let id = "unk-t";
            let socket = conduct_socket_path(id);
            std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
            let listener = UnixListener::bind(&socket).unwrap();
            do_session_start(
                id,
                agent,
                Some("/w"),
                None,
                None,
                Some(true),
                Some(socket.to_str().unwrap()),
                None,
                None,
            );

            let acc = expect_delivery(listener, "an unregistered agent's send is DELIVERED with CR");

            let out = session_send(&send_invocation(
                &["hello", "world"],
                &[("id", id), ("submit", "true"), ("yes", "true")],
            ));
            let got = acc.join().unwrap();

            assert_eq!(out.status, aoide_protocol::output::Status::Ok, "msg: {}", out.message);
            assert_eq!(
                String::from_utf8(got).unwrap(),
                "hello world\r",
                "agent {tag:?} defaults to the claude fallback's `\\r` submit"
            );

            let _ = std::fs::remove_dir_all(&root);
        }
    }
    #[test]
    fn a_from_flag_with_an_embedded_carriage_return_never_smuggles_an_extra_submitted_line_for_a_kimi_target(
    ) {
        // Twin of `a_from_flag_with_an_embedded_newline_never_smuggles_an_
        // extra_submitted_line`, against a kimi target: `sanitize_sender`
        // already collapses an embedded `\r` in `--from` to a space, and the
        // ONE `\r` in the delivered payload must be the trailing submit
        // keystroke — never one smuggled in early by an unsanitized sender.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[
            "AOIDE_STAGE_DIR",
            "XDG_RUNTIME_DIR",
            "AOIDE_AUDIT_LOG",
            "AOIDE_CONDUCT_AUTOGATE",
            "AOIDE_SESSION_ID",
        ]);

        let root = unique_stage("s-kimi-cr");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");
        std::env::remove_var("AOIDE_SESSION_ID");

        let id = "kimi-cr-t";
        let socket = conduct_socket_path(id);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let listener = UnixListener::bind(&socket).unwrap();
        do_session_start(
            id,
            Some("kimi"),
            Some("/w"),
            None,
            None,
            Some(true),
            Some(socket.to_str().unwrap()),
            None,
            None,
        );

        let acc = expect_delivery(listener, "the smuggled-CR send is DELIVERED as one submitted line");

        let out = session_send(&send_invocation(
            &["ship", "it"],
            &[("id", id), ("submit", "true"), ("yes", "true"), ("from", "evil\rsender")],
        ));
        let got = acc.join().unwrap();

        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "msg: {}", out.message);
        let delivered = String::from_utf8(got).unwrap();
        assert_eq!(
            delivered.matches('\r').count(),
            1,
            "exactly one \\r (the trailing kimi submit), never an early-smuggled one: {delivered:?}"
        );
        assert!(delivered.ends_with('\r'), "the one \\r sits at the very end: {delivered:?}");
        assert_eq!(
            delivered, "from evil sender: ship it\r",
            "the embedded \\r in --from collapsed to a space, prefix stays single-line"
        );

        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn provenance_prefix_names_a_petnamed_sender_by_petname_and_tail() {
        // Petnames plan P3: the composer prefix is TERSE — `from <petname>
        // (…<tail4>): `, never host/role — and resolves the sender against
        // the ALREADY-LOADED roster at delivery time, not the raw session id
        // `resolve_sender` produced. Every session minted since P2 carries a
        // petname automatically, so a registered sender always hits this path.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[
            "AOIDE_STAGE_DIR",
            "XDG_RUNTIME_DIR",
            "AOIDE_AUDIT_LOG",
            "AOIDE_CONDUCT_AUTOGATE",
            "AOIDE_SESSION_ID",
        ]);

        let root = unique_stage("send-provenance-petname");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");

        let sender_id = "petname-sender";
        std::env::remove_var("AOIDE_SESSION_ID");
        do_session_start(sender_id, Some("claude"), Some("/w"), None, None, None, None, None, None);
        std::env::set_var("AOIDE_SESSION_ID", sender_id);

        let target = "petname-target";
        let socket = conduct_socket_path(target);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let listener = UnixListener::bind(&socket).unwrap();
        do_session_start(
            target,
            Some("claude"),
            Some("/w"),
            None,
            None,
            Some(true),
            Some(socket.to_str().unwrap()),
            None,
            None,
        );

        // Read back the petname `do_session_start` minted for the sender —
        // pinned off the SAME storage helper the prefix build uses, not a
        // hand-guessed literal (the mint is non-deterministic by design).
        let sessions: SessionsFile = load_stage(&sessions_path()).unwrap();
        let sender_rec = sessions.sessions.iter().find(|s| s.session_id == sender_id).unwrap();
        let petname = sender_rec.petname.clone().expect("every minted session carries a petname (P2)");
        let expected_prefix = format!(
            "from {petname} (…{}): ",
            aoide_storage::display::short_tail(sender_id)
        );

        let acc = expect_delivery(listener, "the petnamed sender's prefixed payload is DELIVERED");

        let out = session_send(&send_invocation(
            &["ship", "it"],
            &[("id", target), ("submit", "true"), ("yes", "true")],
        ));
        let got = acc.join().unwrap();

        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "msg: {}", out.message);
        assert_eq!(
            String::from_utf8(got).unwrap(),
            format!("{expected_prefix}ship it\r"),
            "the delivered prefix names the sender by petname+tail, not the raw session id"
        );

        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn provenance_prefix_falls_back_to_the_raw_sender_id_when_unresolvable() {
        // A sender that resolves to nothing in the current roster (never
        // registered, or already pruned/reaped since it sent) degrades to
        // the raw id — the same fallback a legacy/petname-less record would
        // hit, exercised here via the far more common real-world case: an
        // unknown sender.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[
            "AOIDE_STAGE_DIR",
            "XDG_RUNTIME_DIR",
            "AOIDE_AUDIT_LOG",
            "AOIDE_CONDUCT_AUTOGATE",
            "AOIDE_SESSION_ID",
        ]);

        let root = unique_stage("send-provenance-fallback");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");
        std::env::set_var("AOIDE_SESSION_ID", "ghost-sender");

        let target = "fallback-target";
        let socket = conduct_socket_path(target);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let listener = UnixListener::bind(&socket).unwrap();
        do_session_start(
            target,
            Some("claude"),
            Some("/w"),
            None,
            None,
            Some(true),
            Some(socket.to_str().unwrap()),
            None,
            None,
        );

        let acc = expect_delivery(listener, "the raw-id fallback payload is DELIVERED");

        let out = session_send(&send_invocation(
            &["ship", "it"],
            &[("id", target), ("submit", "true"), ("yes", "true")],
        ));
        let got = acc.join().unwrap();

        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "msg: {}", out.message);
        assert_eq!(
            String::from_utf8(got).unwrap(),
            "from ghost-sender: ship it\r",
            "an unresolvable sender falls back to the raw id, exactly as before this change"
        );

        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn send_without_yes_is_held_pending_not_delivered() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[
            "AOIDE_STAGE_DIR",
            "XDG_RUNTIME_DIR",
            "AOIDE_AUDIT_LOG",
            "AOIDE_CONDUCT_AUTOGATE",
        ]);

        let root = unique_stage("send-pending");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");

        let id = "pend-target";
        let socket = conduct_socket_path(id);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let listener = UnixListener::bind(&socket).unwrap();
        listener.set_nonblocking(true).unwrap(); // so we can assert nothing connected.

        do_session_start(
            id,
            Some("claude"),
            Some("/w"),
            None,
            None,
            Some(true),
            Some(socket.to_str().unwrap()),
            None,
            None,
        );

        let out = session_send(&send_invocation(&["do", "a", "thing"], &[("id", id)]));
        assert_eq!(out.status, aoide_protocol::output::Status::Ok);
        assert_eq!(out.data.as_ref().unwrap()["state"], "pending");
        assert_eq!(out.data.as_ref().unwrap()["delivered"], false);

        // Nothing connected to the listener.
        assert!(
            matches!(listener.accept(), Err(e) if e.kind() == std::io::ErrorKind::WouldBlock),
            "a held-pending send delivers nothing"
        );

        // Recorded in pending.json.
        let pf: PendingFile = load_stage(&pending_path()).unwrap();
        assert!(
            pf.pending
                .iter()
                .any(|p| p.session_id == id && p.text == "do a thing"),
            "the send is recorded pending"
        );

        // Title NOT changed (delivery never happened).
        let s: SessionsFile = load_stage(&sessions_path()).unwrap();
        assert!(s.sessions.iter().find(|r| r.session_id == id).unwrap().title.is_none());

        let _ = std::fs::remove_dir_all(&root);
    }

    // ── Approval doors: which door may approve a gated send ─────────────────

    #[test]
    fn a_hook_names_a_transcript_only_through_the_profiles_admission() {
        let root = std::env::temp_dir().join(format!("ao-hook-transcript-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let bucket = root.join("projects").join("-home-u-Aoide");
        std::fs::create_dir_all(&bucket).unwrap();
        let good = bucket.join("sid-1.jsonl");
        std::fs::write(&good, "{}\n").unwrap();
        let claude = aoide_protocol::agents::agent_profile("claude").unwrap();
        assert_eq!(
            transcript_decision(claude, "sid-1", good.to_str().unwrap()),
            (Some(good.display().to_string()), None)
        );
        let other = bucket.join("other.jsonl");
        std::fs::write(&other, "{}\n").unwrap();
        assert_eq!(
            transcript_decision(claude, "sid-1", other.to_str().unwrap()),
            (None, Some("name-is-not-the-session"))
        );
        let kimi = aoide_protocol::agents::agent_profile("kimi").unwrap();
        assert_eq!(
            transcript_decision(kimi, "sid-1", good.to_str().unwrap()),
            (None, Some("no-transcript-admission"))
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// `--harness <name>` checks the wrap before anything is typed: a shell wrap,
    /// or a wrap of another harness, is refused as `not-that-harness`.
    fn set_wrap(id: &str, edit: impl FnOnce(&mut SessionRecord)) {
        let mut f: SessionsFile = load_stage(&sessions_path()).unwrap();
        edit(f.sessions.iter_mut().find(|s| s.session_id == id).unwrap());
        write_stage(&sessions_path(), &f).unwrap();
    }

    #[test]
    fn a_shell_wrap_is_refused_for_harness_claude_even_with_yes() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(DOOR_ENV);
        let (root, id, listener) = door_fixture("harness-shell", None);
        set_wrap(&id, |r| r.shell = true);
        let out = session_send(&send_on(Door::Cli, &["ls"], &[("id", &id), ("harness", "claude"), ("yes", "true")]));
        assert_eq!(out.status, aoide_protocol::output::Status::Error, "{}", out.message);
        assert_eq!(out.data.as_ref().unwrap()["reason"], "not-that-harness", "{}", out.message);
        assert!(nothing_connected(&listener), "a refused send types nothing");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_wrap_of_another_harness_is_refused_for_harness_claude() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(DOOR_ENV);
        let (root, id, listener) = door_fixture("harness-kimi", None);
        set_wrap(&id, |r| r.agent = "kimi".into());
        let out = session_send(&send_on(Door::Cli, &["ls"], &[("id", &id), ("harness", "claude"), ("yes", "true")]));
        assert_eq!(out.data.as_ref().unwrap()["reason"], "not-that-harness", "{}", out.message);
        assert!(nothing_connected(&listener));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_claude_wrap_passes_the_harness_check_and_reaches_its_socket() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(DOOR_ENV);
        let (root, id, listener) = door_fixture("harness-claude", None);
        let out = session_send(&send_on(Door::Cli, &["ls"], &[("id", &id), ("harness", "claude"), ("yes", "true")]));
        assert_ne!(out.data.as_ref().and_then(|d| d["reason"].as_str()), Some("not-that-harness"), "{}", out.message);
        assert!(!nothing_connected(&listener), "a harness wrap takes the delivery: {}", out.message);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A fake `eidolon` on a private PATH that records its argv and its stdin
    /// into `record.argv` and `record.stdin` in its own directory.
    fn fake_eidolon(tag: &str) -> std::path::PathBuf {
        let dir = unique_stage(&format!("fake-eidolon-{tag}"));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("eidolon");
        let rec = dir.display().to_string();
        std::fs::write(
            &script,
            format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > '{rec}/record.argv'\ncat > '{rec}/record.stdin'\necho 'delivered to x'\n"),
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        dir
    }

    /// Runs `f` with the fake `eidolon` first on PATH, restoring PATH after.
    fn with_fake_eidolon(dir: &std::path::Path, f: impl FnOnce()) {
        let old = std::env::var("PATH").unwrap_or_default();
        std::env::set_var("PATH", format!("{}:{old}", dir.display()));
        f();
        std::env::set_var("PATH", old);
    }

    /// The admission-refusal audit names the session by its sid; a hostile sid
    /// reaches the log's message stripped. Red on the base, which wrote it raw.
    #[test]
    fn an_admission_refusal_names_its_session_stripped() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["AOIDE_AUDIT_LOG"]);
        let root = unique_stage("admit-strip");
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        let profile = agent_profile("claude").unwrap();
        assert!(admit_transcript_path(profile, "s\u{1b}9", "/nonexistent/x.jsonl").is_none());
        let log = std::fs::read_to_string(root.join("log")).unwrap();
        let last = log.lines().last().expect("the refusal is audited");
        let message = serde_json::from_str::<serde_json::Value>(last).unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(!message.contains('\u{1b}'), "{message:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A native CLI that never returns is killed at the deadline, and its child
    /// is reaped: its pid is gone from the process table, not left a zombie.
    /// Red on the base, which waited on it without bound.
    #[test]
    fn a_native_send_that_hangs_is_killed_at_the_deadline_and_reaped() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let bin = unique_stage("fake-eidolon-hang");
        std::fs::create_dir_all(&bin).unwrap();
        let script = bin.join("eidolon");
        let pid_file = bin.join("pid");
        std::fs::write(&script, format!("#!/bin/sh\necho $$ > '{}'\nexec sleep 60\n", pid_file.display())).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        with_fake_eidolon(&bin, || {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(native_deliver(&["send".to_string()], "hello"));
            });
            let got = rx.recv_timeout(std::time::Duration::from_secs(30));
            let result = got.expect("a hung native send returns within the deadline");
            assert!(result.is_err(), "a killed native send is an error: {result:?}");
        });
        let pid = std::fs::read_to_string(&pid_file).unwrap();
        assert!(!std::path::Path::new(&format!("/proc/{}", pid.trim())).exists(), "the child is reaped");
        let _ = std::fs::remove_dir_all(&bin);
    }

    #[test]
    fn an_eidolon_send_goes_through_its_native_send_with_the_text_on_stdin() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(DOOR_ENV);
        let (root, id, listener) = door_fixture("eidolon-native", None);
        set_wrap(&id, |r| r.agent = "eidolon".into());
        let bin = fake_eidolon("native");
        let out = {
            let mut out = None;
            with_fake_eidolon(&bin, || {
                let inv = send_on(Door::Cli, &["hello there"], &[("id", &id), ("yes", "true")]);
                out = Some(deliver_local_as(&inv, &id, |_| None, |_| true));
            });
            out.unwrap()
        };
        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "{}", out.message);
        // The person's own send: the process that made it has no sealed ancestor,
        // so `--operator` is on the native call.
        assert_eq!(
            std::fs::read_to_string(bin.join("record.argv")).unwrap(),
            format!("send\n--from\naoide\n--wake\n--operator\n--\n{id}\n-\n")
        );
        assert_eq!(std::fs::read_to_string(bin.join("record.stdin")).unwrap(), "hello there");
        assert!(nothing_connected(&listener), "an eidolon send takes the native path, not the socket");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&bin);
    }

    /// A native send hands the text to the harness's CLI and verifies nothing
    /// about its landing, so the outcome and the audit say `delivered-unverified`,
    /// never `delivered`. Red on the base, which says `delivered`.
    #[test]
    fn a_native_send_reports_delivered_unverified_never_delivered() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(DOOR_ENV);
        let (root, id, _listener) = door_fixture("eidolon-unverified", None);
        set_wrap(&id, |r| r.agent = "eidolon".into());
        let bin = fake_eidolon("unverified");
        with_fake_eidolon(&bin, || {
            let inv = send_on(Door::Cli, &["hello"], &[("id", &id), ("yes", "true")]);
            let out = deliver_local_as(&inv, &id, |_| None, |_| true);
            assert_eq!(out.status, aoide_protocol::output::Status::Ok, "{}", out.message);
            assert_eq!(out.data.as_ref().unwrap()["state"], "delivered-unverified", "{:?}", out.data);
        });
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&bin);
    }

    #[test]
    fn an_eidolon_send_from_an_agent_session_goes_as_a_peer() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(DOOR_ENV);
        let (root, id, _listener) = door_fixture("eidolon-peer", None);
        set_wrap(&id, |r| r.agent = "eidolon".into());
        let bin = fake_eidolon("peer");
        // The env names an agent, but the verdict is the verified process's: an
        // attested sealed ancestor (here, `|_| false`) makes the send a peer.
        std::env::set_var("AOIDE_SESSION_ID", "agent-7");
        with_fake_eidolon(&bin, || {
            let inv = send_on(Door::Cli, &["ping"], &[("id", &id), ("yes", "true")]);
            let out = deliver_local_as(&inv, &id, |_| Some("agent-7".to_string()), |_| false);
            assert_eq!(out.status, aoide_protocol::output::Status::Ok, "{}", out.message);
        });
        std::env::remove_var("AOIDE_SESSION_ID");
        let argv = std::fs::read_to_string(bin.join("record.argv")).unwrap();
        assert!(!argv.contains("--operator"), "an agent's send goes as a peer: {argv}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&bin);
    }

    #[test]
    fn an_agent_send_dispatched_through_the_daemon_goes_as_a_peer() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(DOOR_ENV);
        let (root, id, _listener) = door_fixture("daemon-peer", None);
        set_wrap(&id, |r| r.agent = "eidolon".into());
        let bin = fake_eidolon("daemon-peer");
        let peer_pid = std::process::id().to_string();
        with_fake_eidolon(&bin, || {
            let inv = send_on(
                Door::Daemon,
                &["ping"],
                &[("id", &id), ("yes", "true"), (DAEMON_PEER_PID_FLAG, &peer_pid)],
            );
            let out = session_send(&inv);
            assert_eq!(out.status, aoide_protocol::output::Status::Ok, "{}", out.message);
        });
        let argv = std::fs::read_to_string(bin.join("record.argv")).unwrap();
        assert!(!argv.contains("--operator"), "an agent's send through the daemon goes as a peer: {argv}");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&bin);
    }

    #[test]
    fn a_held_send_records_the_person_fact_it_was_held_as() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(DOOR_ENV);
        let (root, id, _listener) = door_fixture("held-fact", None);
        set_wrap(&id, |r| r.agent = "eidolon".into());
        let person = deliver_local_as(&send_on(Door::Cli, &["from me"], &[("id", &id)]), &id, |_| None, |_| true);
        assert_eq!(person.data.as_ref().unwrap()["state"], "pending", "{}", person.message);
        let agent = deliver_local_as(&send_on(Door::Cli, &["from agent"], &[("id", &id)]), &id, |_| None, |_| false);
        assert_eq!(agent.data.as_ref().unwrap()["state"], "pending", "{}", agent.message);
        let file: PendingFile = load_stage(&pending_path()).unwrap();
        assert_eq!(file.pending.iter().map(|p| p.operator).collect::<Vec<_>>(), vec![true, false]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_eidolon_send_held_for_approval_runs_nothing() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(DOOR_ENV);
        let (root, id, _listener) = door_fixture("eidolon-held", None);
        set_wrap(&id, |r| r.agent = "eidolon".into());
        let bin = fake_eidolon("held");
        with_fake_eidolon(&bin, || {
            let out = session_send(&send_on(Door::Cli, &["later"], &[("id", &id)]));
            assert_eq!(out.data.as_ref().unwrap()["state"], "pending", "{}", out.message);
        });
        assert!(!bin.join("record.argv").exists(), "a held send runs no eidolon");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&bin);
    }

    fn send_on(door: Door, args: &[&str], flags: &[(&str, &str)]) -> Invocation {
        Invocation {
            door,
            ..send_invocation(args, flags)
        }
    }

    /// Stage a conductable target whose socket is a stand-in listener, so a
    /// test can prove by `accept` whether anything reached it. The caller
    /// owns the env (`EnvVars::save` + the stage it points at).
    fn door_fixture(tag: &str, parent: Option<&str>) -> (std::path::PathBuf, String, UnixListener) {
        let root = unique_stage(tag);
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");
        std::env::remove_var("AOIDE_SESSION_ID");
        let id = format!("{tag}-target");
        let socket = conduct_socket_path(&id);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let listener = UnixListener::bind(&socket).unwrap();
        listener.set_nonblocking(true).unwrap();
        do_session_start(
            &id,
            Some("claude"),
            Some("/w"),
            None,
            parent,
            Some(true),
            Some(socket.to_str().unwrap()),
            None,
            None,
        );
        (root, id, listener)
    }

    /// [`door_fixture`] with its parent edge kernel-backed, the way `conduct`
    /// writes it: the parent rule reads an edge only where its stamp names the
    /// same parent (see `attested_parent_of`).
    fn attested_door_fixture(tag: &str, parent: &str) -> (std::path::PathBuf, String, UnixListener) {
        let (root, id, listener) = door_fixture(tag, Some(parent));
        stamp_attested_spawner(&id, Some(parent));
        (root, id, listener)
    }

    fn nothing_connected(listener: &UnixListener) -> bool {
        matches!(listener.accept(), Err(e) if e.kind() == std::io::ErrorKind::WouldBlock)
    }

    const DOOR_ENV: &[&str] = &[
        "AOIDE_STAGE_DIR",
        "XDG_RUNTIME_DIR",
        "AOIDE_AUDIT_LOG",
        "AOIDE_CONDUCT_AUTOGATE",
        "AOIDE_SESSION_ID",
        "AOIDE_CONDUCT_SIBLING_AUTOGATE",
    ];

    /// Path 1 of the audit: `--yes` on a send from an MCP or A2A door. The
    /// send still parks, reaches nothing, and carries the taught line.
    #[test]
    fn a_yes_send_from_a_remote_door_parks_and_never_reaches_the_socket() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(DOOR_ENV);
        for (door, tag) in [(Door::Mcp, "door-yes-mcp"), (Door::A2a, "door-yes-a2a")] {
            let (root, id, listener) = door_fixture(tag, None);
            let out = session_send(&send_on(
                door,
                &["do", "a", "thing"],
                &[("id", &id), ("submit", "true"), ("yes", "true")],
            ));
            assert_eq!(out.status, aoide_protocol::output::Status::Ok, "{door:?}: {}", out.message);
            let data = out.data.as_ref().unwrap();
            assert_eq!(data["state"], "pending", "{door:?}");
            assert_eq!(data["gate"], "pending", "{door:?}");
            assert_eq!(data["approvalRefused"], true, "{door:?}");
            assert!(out.message.contains(DOOR_CANNOT_APPROVE), "{door:?}: {}", out.message);
            assert!(nothing_connected(&listener), "{door:?}: a refused approval delivers nothing");
            let pf: PendingFile = load_stage(&pending_path()).unwrap();
            assert!(pf.pending.iter().any(|p| p.session_id == id && p.text == "do a thing"), "{door:?}");
            let _ = std::fs::remove_dir_all(&root);
        }
    }

    fn queued() -> Vec<PendingSend> {
        load_stage::<PendingFile>(&pending_path()).map(|f| f.pending).unwrap_or_default()
    }

    fn queued_from(from: &str) -> Vec<String> {
        queued().into_iter().filter(|p| p.from.as_deref() == Some(from)).map(|p| p.text).collect()
    }

    fn audit_lines(root: &Path) -> Vec<Value> {
        std::fs::read_to_string(root.join("log"))
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .collect()
    }

    /// Fill `from`'s bucket the way the A2A door does, through the one seam it
    /// uses for text it holds outside `session_send`.
    fn fill_bucket(id: &str, from: &str) -> Vec<String> {
        let texts: Vec<String> = (0..PENDING_CAP_PER_SOURCE).map(|n| format!("{from} #{n}")).collect();
        for text in &texts {
            hold_pending(id, text, true, Some(from), &aoide_protocol::default_audit_log()).unwrap();
        }
        texts
    }

    /// The pending queue holds at most `PENDING_CAP_PER_SOURCE` sends per
    /// source. On the CLI door the source is the attribution the send resolved.
    /// The next one from a full source is refused and audited, the first N stay
    /// exactly as queued, and another source still queues.
    #[test]
    fn a_full_source_is_refused_and_audited_and_another_source_still_queues() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(DOOR_ENV);
        let (root, id, listener) = door_fixture("pending-cap", None);
        let send_from = |from: &str, text: &str| {
            session_send(&send_on(Door::Cli, &[text], &[("id", &id), ("from", from)]))
        };
        let first: Vec<String> = (0..PENDING_CAP_PER_SOURCE).map(|n| format!("send {n}")).collect();
        for text in &first {
            let out = send_from("flooder", text);
            assert_eq!(out.data.as_ref().unwrap()["state"], "pending", "{}", out.message);
        }

        let out = send_from("flooder", "one too many");
        assert_eq!(out.status, aoide_protocol::output::Status::Error, "{}", out.message);
        let data = out.data.as_ref().unwrap();
        assert_eq!(data["reason"], PENDING_FULL);
        assert_eq!(data["from"], "flooder");
        assert_eq!(data["cap"], PENDING_CAP_PER_SOURCE);
        assert_eq!(queued_from("flooder"), first, "the first N are intact, in order");
        let refused = audit_lines(&root)
            .into_iter()
            .find(|r| r["status"] == "refused")
            .expect("the refusal is audited");
        assert_eq!(refused["untrusted_data"], "one too many", "{refused}");
        assert!(refused["message"].as_str().unwrap().contains("flooder"), "{refused}");

        let out = send_from("someone-else", "still welcome");
        assert_eq!(out.data.as_ref().unwrap()["state"], "pending", "{}", out.message);
        assert_eq!(queued_from("someone-else"), ["still welcome"]);
        assert!(nothing_connected(&listener), "a door that cannot approve delivers nothing");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// One entry is bounded in size as well as in number: a send whose entry
    /// serializes past `PENDING_ENTRY_MAX_BYTES` is refused with a taught
    /// refusal and audited with only the head of its text, the queue is
    /// untouched, and one just under the cap still queues. The A2A door's seam
    /// (`hold_pending`) answers `TooLarge` too, so it can tell its caller.
    #[test]
    fn an_entry_over_the_byte_cap_is_refused_audited_and_leaves_the_queue_alone() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(DOOR_ENV);
        let (root, id, listener) = door_fixture("pending-bytes", None);
        let near = "a".repeat(PENDING_ENTRY_MAX_BYTES - 1024);
        let out = session_send(&send_on(Door::Mcp, &[near.as_str()], &[("id", &id)]));
        assert_eq!(out.data.as_ref().unwrap()["state"], "pending", "under the cap queues: {}", out.message);
        assert_eq!(queued().len(), 1);

        let big = format!("head-of-it {}", "b".repeat(PENDING_ENTRY_MAX_BYTES));
        for door in [Door::Mcp, Door::Cli, Door::A2a] {
            let out = session_send(&send_on(door, &[big.as_str()], &[("id", &id), ("from", "flooder")]));
            assert_eq!(out.status, aoide_protocol::output::Status::Error, "{door:?}: {}", out.message);
            let data = out.data.as_ref().unwrap();
            assert_eq!(data["reason"], PENDING_TOO_LARGE, "{door:?}: {data}");
            assert_eq!(data["maxBytes"], PENDING_ENTRY_MAX_BYTES);
            assert!(data["bytes"].as_u64().unwrap() as usize > PENDING_ENTRY_MAX_BYTES);
            assert!(data["refusal"]["why"].is_string() && data["refusal"]["fix"]["none"].is_string(), "taught: {data}");
            // A door that can approve has a way out, and the line names it: the
            // refusal would otherwise leave a human with no path to deliver.
            let fix = data["refusal"]["fix"]["none"].as_str().unwrap();
            assert_eq!(fix.contains("--yes"), matches!(door, Door::Cli), "{door:?}: {fix}");
        }
        assert_eq!(queued().len(), 1, "nothing of an oversize send was queued");
        let refused: Vec<Value> = audit_lines(&root).into_iter().filter(|r| r["status"] == "refused").collect();
        assert_eq!(refused.len(), 3, "each refusal is audited: {refused:?}");
        for r in &refused {
            let kept = r["untrusted_data"].as_str().unwrap();
            assert!(kept.starts_with("head-of-it"), "the audit keeps the head: {r}");
            assert!(kept.chars().count() <= AUDIT_REFUSED_TEXT_MAX, "and only the head: {}", kept.len());
        }

        let held = hold_pending(&id, &big, true, Some("node:big"), &aoide_protocol::default_audit_log());
        assert!(matches!(held, Err(HoldRefused::TooLarge(n)) if n > PENDING_ENTRY_MAX_BYTES), "{held:?}");
        assert_eq!(queued().len(), 1);
        assert!(nothing_connected(&listener), "a door that cannot approve delivers nothing");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The MCP door derives its own source, so an MCP caller cannot name
    /// another's. `--from node:victim` is refused with a taught refusal: nothing
    /// of it is queued, the victim's bucket (full, written by the A2A door's own
    /// seam) is exactly as it was, and the approver is shown no `node:victim`
    /// entry the victim did not send. The refusal is audited with the door and
    /// the claim, not as a `from`.
    #[test]
    fn an_mcp_caller_cannot_name_a_node_as_its_source() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(DOOR_ENV);
        let (root, id, listener) = door_fixture("mcp-node-claim", None);
        let victim = fill_bucket(&id, "node:victim");

        let out = session_send(&send_on(Door::Mcp, &["phish"], &[("id", &id), ("from", "node:victim")]));
        assert_eq!(out.status, aoide_protocol::output::Status::Error, "{}", out.message);
        let data = out.data.as_ref().unwrap();
        assert_eq!(data["reason"], RESERVED_FROM);
        assert!(out.message.contains("node:victim"), "{}", out.message);
        assert!(data["refusal"]["why"].as_str().unwrap().contains("door"), "taught why: {data}");
        assert!(data["refusal"]["fix"]["none"].is_string(), "taught fix: {data}");
        assert_eq!(queued_from("node:victim"), victim, "the victim's bucket is exactly as it was");
        assert!(queued().iter().all(|p| p.text != "phish"), "nothing of the refused send is queued");

        let refused = audit_lines(&root)
            .into_iter()
            .find(|r| r["status"] == "refused")
            .expect("the refusal is audited");
        let message = refused["message"].as_str().unwrap();
        assert_eq!(refused["door"], "mcp", "{refused}");
        assert!(message.contains("claims \"node:victim\""), "the claim is named as a claim: {message}");
        assert!(!message.contains("(from node:victim)"), "and never as the sender: {message}");

        let out = session_send(&send_on(Door::Mcp, &["honest"], &[("id", &id)]));
        assert_eq!(out.data.as_ref().unwrap()["state"], "pending", "{}", out.message);
        assert_eq!(queued_from("mcp"), ["honest"], "an MCP caller is queued under the MCP door");
        assert!(nothing_connected(&listener));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Every other door is held to the same rule for the spellings a door
    /// derives: a CLI caller cannot claim a node, an address, or the MCP door.
    #[test]
    fn a_cli_send_cannot_spell_a_source_only_a_door_derives() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(DOOR_ENV);
        let (root, id, _listener) = door_fixture("cli-door-source", None);
        for spelled in ["node:victim", "addr:192.0.2.9", "mcp", "mcp:some-session"] {
            let out = session_send(&send_on(Door::Cli, &["phish"], &[("id", &id), ("from", spelled)]));
            assert_eq!(out.status, aoide_protocol::output::Status::Error, "{spelled}: {}", out.message);
            assert_eq!(out.data.as_ref().unwrap()["reason"], RESERVED_FROM, "{spelled}");
        }
        assert!(queued().is_empty(), "none of them queued");

        let out = session_send(&send_on(Door::Cli, &["fine"], &[("id", &id), ("from", "orchestrator-1")]));
        assert_eq!(out.data.as_ref().unwrap()["state"], "pending", "{}", out.message);
        assert_eq!(queued_from("orchestrator-1"), ["fine"], "an ordinary label still keys its own bucket");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Rotating `--from` over MCP escapes nothing: the cap key is the door's,
    /// so every label lands in one bucket and the next send is refused. The
    /// labels survive as claims, a node's own bucket is not touched, and the
    /// refusal names the bucket the caller really sits in.
    #[test]
    fn rotating_from_over_mcp_does_not_escape_the_cap() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(DOOR_ENV);
        let (root, id, _listener) = door_fixture("mcp-rotate", None);
        for n in 0..PENDING_CAP_PER_SOURCE {
            let out = session_send(&send_on(
                Door::Mcp,
                &[&format!("send {n}")],
                &[("id", &id), ("from", &format!("label-{n}"))],
            ));
            assert_eq!(out.data.as_ref().unwrap()["state"], "pending", "{n}: {}", out.message);
        }
        let held = queued();
        assert!(held.iter().all(|p| p.from.as_deref() == Some("mcp")), "one bucket for every label");
        assert_eq!(held[3].claimed.as_deref(), Some("label-3"), "the label is kept, as a claim");

        let out = session_send(&send_on(Door::Mcp, &["one more"], &[("id", &id), ("from", "label-fresh")]));
        assert_eq!(out.status, aoide_protocol::output::Status::Error, "{}", out.message);
        let data = out.data.as_ref().unwrap();
        assert_eq!(data["reason"], PENDING_FULL);
        assert_eq!(data["from"], "mcp");
        assert_eq!(queued().len(), PENDING_CAP_PER_SOURCE, "nothing was added");

        hold_pending(&id, "from a node", true, Some("node:peer"), &aoide_protocol::default_audit_log()).expect("a node's own bucket is unaffected");
        assert_eq!(queued_from("node:peer"), ["from a node"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// An MCP caller with an attested session behind it is bucketed by that
    /// session, so one agent filling its bucket does not turn another away.
    /// A caller with none shares the MCP bucket.
    #[test]
    fn an_mcp_callers_attested_session_has_a_bucket_of_its_own() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(DOOR_ENV);
        let (root, id, _listener) = door_fixture("mcp-attested", None);
        let send_as = |attested: Option<&str>, text: &str| {
            let attested = attested.map(str::to_string);
            deliver_local_with(&send_on(Door::Mcp, &[text], &[("id", &id), ("from", "same-label")]), &id, move |_| {
                attested.clone()
            })
        };
        for n in 0..PENDING_CAP_PER_SOURCE {
            send_as(Some("sess-a"), &format!("a {n}"));
        }
        assert_eq!(queued_from("mcp:sess-a").len(), PENDING_CAP_PER_SOURCE);

        let out = send_as(Some("sess-a"), "a too many");
        assert_eq!(out.data.as_ref().unwrap()["reason"], PENDING_FULL, "{}", out.message);
        assert_eq!(out.data.as_ref().unwrap()["from"], "mcp:sess-a");

        send_as(Some("sess-b"), "b 0");
        send_as(None, "nobody 0");
        assert_eq!(queued_from("mcp:sess-b"), ["b 0"]);
        assert_eq!(queued_from("mcp"), ["nobody 0"]);

        let log = audit_lines(&root);
        let pending = log.iter().find(|r| r["status"] == "pending").expect("a parked send is audited");
        assert!(
            pending["message"].as_str().unwrap().contains("from mcp:sess-a, claims \"same-label\""),
            "the audit names the derived source first and the claim as a claim: {pending}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The label an MCP caller typed is cleaned before it is stored, so it
    /// cannot carry a control sequence or a second line to an approver's screen.
    #[test]
    fn an_mcp_claim_is_cleaned_and_never_the_source() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(DOOR_ENV);
        let (root, id, _listener) = door_fixture("mcp-claim-clean", None);
        let out = session_send(&send_on(
            Door::Mcp,
            &["hi"],
            &[("id", &id), ("from", "boss\u{1b}[2J\nsecond line\u{202e}")],
        ));
        assert_eq!(out.data.as_ref().unwrap()["state"], "pending", "{}", out.message);
        let held = queued();
        assert_eq!(held[0].from.as_deref(), Some("mcp"));
        assert_eq!(held[0].claimed.as_deref(), Some("boss[2J second line"), "control and bidi marks gone, one line");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The A2A door's own resolution is recorded as the door gave it, and it
    /// never falls back to the serving process's environment.
    #[test]
    fn the_a2a_doors_own_source_is_recorded_as_given() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(DOOR_ENV);
        let (root, id, _listener) = door_fixture("a2a-own-source", None);
        std::env::set_var("AOIDE_SESSION_ID", "a-stray-session");
        for (from, text) in [("node:peer", "from a node"), ("addr:192.0.2.9", "from an address")] {
            let out = session_send(&send_on(Door::A2a, &[text], &[("id", &id), ("from", from)]));
            assert_eq!(out.data.as_ref().unwrap()["state"], "pending", "{}", out.message);
            assert_eq!(queued_from(from), [text]);
        }
        let out = session_send(&send_on(Door::A2a, &["no source"], &[("id", &id)]));
        assert_eq!(out.data.as_ref().unwrap()["state"], "pending", "{}", out.message);
        let held = queued();
        assert_eq!(held.last().unwrap().from, None, "no source stays none; the ambient session is not one");
        assert!(held.iter().all(|p| p.claimed.is_none()));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Path 2 of the audit: the box-wide autogate environment. It is read from
    /// the dispatching process's own env (`autogate_env`), and it must not
    /// approve a remote door's send. Controls: the same env still delivers
    /// from the local CLI, so the door is what changed, not the env rule.
    #[test]
    fn the_autogate_env_never_approves_a_send_from_a_remote_door() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(DOOR_ENV);
        for (door, tag) in [(Door::Mcp, "env-mcp"), (Door::A2a, "env-a2a")] {
            let (root, id, listener) = door_fixture(tag, None);
            std::env::set_var("AOIDE_CONDUCT_AUTOGATE", "1"); // after the fixture, which clears it.
            let out = session_send(&send_on(door, &["hi"], &[("id", &id), ("submit", "true")]));
            let data = out.data.as_ref().unwrap();
            assert_eq!(data["state"], "pending", "{door:?}: {}", out.message);
            assert_eq!(data["approvalRefused"], false, "{door:?}: nothing was asked for");
            assert!(nothing_connected(&listener), "{door:?}");
            let _ = std::fs::remove_dir_all(&root);
        }
        let (root, id, listener) = door_fixture("env-control-cli", None);
        std::env::set_var("AOIDE_CONDUCT_AUTOGATE", "1");
        let acc = expect_delivery(listener, "the autogate env still delivers from the local CLI");
        let out = session_send(&send_invocation(&["hi"], &[("id", &id), ("submit", "true")]));
        let _ = acc.join().unwrap();
        assert_eq!(out.data.as_ref().unwrap()["gate"], "autogate");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The resolver of a caller the kernel attests as session `who`.
    fn attested(who: &'static str) -> impl Fn(&[SessionRecord]) -> Option<String> {
        move |_| Some(who.to_string())
    }

    /// The MCP door is attested the way the CLI is: a caller whose ancestry
    /// walks to a sealed session that parents the target earns the parent rule
    /// and delivers, with no `--yes`. The provenance names the attested session,
    /// never the label the caller typed, and the audit line records both, the
    /// label as a claim. `deliver_local_with` takes the resolver as a parameter
    /// so the test can name the parent without a live daemon.
    #[test]
    fn an_attested_mcp_parent_sends_to_its_own_child_and_it_delivers() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(DOOR_ENV);
        let (root, id, listener) = attested_door_fixture("parent-mcp", "the-parent");
        let acc = expect_delivery(listener, "an attested MCP parent's send reaches its child");
        let out = deliver_local_with(
            &send_on(Door::Mcp, &["hi"], &[("id", &id), ("submit", "true"), ("from", "boss")]),
            &id,
            attested("the-parent"),
        );
        let got = acc.join().unwrap();
        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "{}", out.message);
        let data = out.data.as_ref().unwrap();
        assert_eq!(data["state"], "delivered", "{}", out.message);
        assert_eq!(data["gate"], "autogate-parent");
        assert_eq!(String::from_utf8(got).unwrap(), "from the-parent: hi\r", "the attested session, not `boss`");
        assert!(queued().is_empty(), "a delivered send parks nothing");
        let delivered = audit_lines(&root)
            .into_iter()
            .find(|r| r["status"] == "delivered")
            .expect("the delivery is audited");
        assert_eq!(delivered["door"], "mcp", "{delivered}");
        let message = delivered["message"].as_str().unwrap();
        assert!(message.contains("from mcp:the-parent, claims \"boss\""), "{message}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Attestation buys the rules, not a pass: a caller the kernel names but who
    /// neither parents nor shares a live parent with the target parks, in the
    /// bucket of the session it proved.
    #[test]
    fn an_attested_mcp_sender_to_an_unrelated_session_parks() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(DOOR_ENV);
        let (root, id, listener) = door_fixture("unrelated-mcp", Some("the-parent"));
        let out = deliver_local_with(
            &send_on(Door::Mcp, &["hi"], &[("id", &id), ("submit", "true")]),
            &id,
            attested("a-stranger"),
        );
        let data = out.data.as_ref().unwrap();
        assert_eq!(data["state"], "pending", "{}", out.message);
        assert_eq!(data["gate"], "pending");
        assert!(nothing_connected(&listener));
        assert_eq!(queued_from("mcp:a-stranger"), ["hi"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A caller with no sealed ancestor earns nothing, even for a target that
    /// has a parent: it parks in the MCP door's shared bucket.
    #[test]
    fn an_unattested_mcp_send_parks() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(DOOR_ENV);
        let (root, id, listener) = door_fixture("unattested-mcp", Some("the-parent"));
        let out = deliver_local_with(&send_on(Door::Mcp, &["hi"], &[("id", &id)]), &id, |_| None);
        assert_eq!(out.data.as_ref().unwrap()["state"], "pending", "{}", out.message);
        assert!(nothing_connected(&listener));
        assert_eq!(queued_from("mcp"), ["hi"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The network door has no sealed ancestor to attest, so the parent rule is
    /// closed to it whatever a resolver would say; the CLI is the control.
    #[test]
    fn the_a2a_door_parks_for_the_parent_a_resolver_would_name_and_the_cli_delivers() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(DOOR_ENV);
        let (root, id, listener) = attested_door_fixture("parent-a2a", "the-parent");
        let out = deliver_local_with(
            &send_on(Door::A2a, &["hi"], &[("id", &id), ("submit", "true")]),
            &id,
            attested("the-parent"),
        );
        assert_eq!(out.data.as_ref().unwrap()["state"], "pending", "{}", out.message);
        assert!(nothing_connected(&listener));
        let _ = std::fs::remove_dir_all(&root);

        let (root, id, listener) = attested_door_fixture("parent-cli", "the-parent");
        let acc = expect_delivery(listener, "the parent rule still delivers from the local CLI");
        let out = deliver_local_with(
            &send_on(Door::Cli, &["hi"], &[("id", &id), ("submit", "true")]),
            &id,
            attested("the-parent"),
        );
        let _ = acc.join().unwrap();
        assert_eq!(out.data.as_ref().unwrap()["gate"], "autogate-parent");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The sibling rule is the CLI's too: an attested MCP sender and the target
    /// share a live parent, so the send delivers, and the opt-out env parks it.
    #[test]
    fn an_attested_mcp_sibling_delivers_and_the_opt_out_parks() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(DOOR_ENV);
        let (root, id, listener) = attested_door_fixture("sibling-mcp", "orch");
        do_session_start("orch", Some("claude"), Some("/w"), None, None, None, None, None, None);
        do_session_start("sib-a", Some("claude"), Some("/w"), None, Some("orch"), None, None, None, None);
        stamp_attested_spawner("sib-a", Some("orch"));

        let acc = expect_delivery(listener, "an attested MCP sibling's send is delivered");
        let out = deliver_local_with(&send_on(Door::Mcp, &["hey"], &[("id", &id)]), &id, attested("sib-a"));
        let _ = acc.join().unwrap();
        assert_eq!(out.data.as_ref().unwrap()["gate"], "autogate-sibling", "{}", out.message);

        std::env::set_var("AOIDE_CONDUCT_SIBLING_AUTOGATE", "0");
        let out = deliver_local_with(&send_on(Door::Mcp, &["again"], &[("id", &id)]), &id, attested("sib-a"));
        assert_eq!(out.data.as_ref().unwrap()["state"], "pending", "{}", out.message);
        assert_eq!(queued_from("mcp:sib-a"), ["again"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// MCP never approves, however well attested. `--yes` is refused with the
    /// taught line and the box-wide autogate switch is not read, so a caller the
    /// kernel names but who is neither parent nor sibling parks exactly as an
    /// unattested one does.
    #[test]
    fn an_attested_mcp_send_still_cannot_approve_with_yes_or_the_autogate_env() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(DOOR_ENV);
        let (root, id, listener) = door_fixture("approve-mcp", Some("the-parent"));
        let out = deliver_local_with(
            &send_on(Door::Mcp, &["hi"], &[("id", &id), ("yes", "true")]),
            &id,
            attested("a-stranger"),
        );
        let data = out.data.as_ref().unwrap();
        assert_eq!(data["state"], "pending", "{}", out.message);
        assert_eq!(data["approvalRefused"], true);
        assert!(out.message.contains(DOOR_CANNOT_APPROVE), "{}", out.message);

        std::env::set_var("AOIDE_CONDUCT_AUTOGATE", "1");
        let out = deliver_local_with(&send_on(Door::Mcp, &["hi again"], &[("id", &id)]), &id, attested("a-stranger"));
        assert_eq!(out.data.as_ref().unwrap()["state"], "pending", "{}", out.message);
        assert!(nothing_connected(&listener));
        assert_eq!(queued_from("mcp:a-stranger"), ["hi", "hi again"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    fn start_on(door: Door, id: &str, parent: &str) -> Invocation {
        Invocation {
            path: vec!["session".to_string(), "start".to_string()],
            args: Vec::new(),
            flags: [("id", id), ("parent", parent)].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            door,
        }
    }

    fn link_on(door: Door, child: &str, parent: &str) -> Invocation {
        Invocation {
            path: vec!["graph".to_string(), "link".to_string()],
            args: vec![child.to_string(), parent.to_string()],
            flags: BTreeMap::new(),
            door,
        }
    }

    fn parent_of(id: &str) -> Option<String> {
        load_stage::<SessionsFile>(&sessions_path())
            .unwrap()
            .sessions
            .into_iter()
            .find(|s| s.session_id == id)
            .and_then(|s| s.parent_session_id)
    }

    /// An attested MCP caller cannot adopt a session by writing itself in as its
    /// parent: `session start --id T --parent me` is an upsert and `graph link`
    /// a plain write, and the parent rule reads the field they set, so either
    /// would turn "the parent may command its child" into "anyone may". Neither
    /// door that cannot approve changes a record that exists, both refusals are
    /// audited, and the send that follows parks. The CLI is the control: it
    /// re-parents, and then the rule delivers.
    #[test]
    fn an_attested_mcp_caller_cannot_adopt_a_session_by_reparenting_it() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[DOOR_ENV, &["AOIDE_DAEMON_SOCKET"]].concat());
        let (root, id, listener) = door_fixture("reparent-mcp", Some("the-parent"));
        std::env::set_var("AOIDE_DAEMON_SOCKET", root.join("dead.sock"));

        for door in [Door::Mcp, Door::A2a] {
            for out in [
                crate::graph::session_start(&start_on(door, &id, "me")),
                crate::graph::link(&link_on(door, &id, "me")),
            ] {
                assert_eq!(out.status, aoide_protocol::output::Status::Error, "{door:?}: {}", out.message);
                assert_eq!(out.data.as_ref().unwrap()["reason"], "door-cannot-approve", "{door:?}");
                assert_eq!(parent_of(&id).as_deref(), Some("the-parent"), "{door:?}: the parent moved");
            }
        }
        let refused: Vec<(String, String)> = audit_lines(&root)
            .into_iter()
            .filter(|r| r["status"] == "refused")
            .map(|r| (r["command"].as_str().unwrap().to_string(), r["door"].as_str().unwrap().to_string()))
            .collect();
        for expected in [
            ("session.start", "mcp"), ("graph.link", "mcp"), ("session.start", "a2a"), ("graph.link", "a2a"),
        ] {
            assert!(refused.contains(&(expected.0.to_string(), expected.1.to_string())), "{expected:?} in {refused:?}");
        }

        let out = deliver_local_with(&send_on(Door::Mcp, &["hi"], &[("id", &id)]), &id, attested("me"));
        assert_eq!(out.data.as_ref().unwrap()["state"], "pending", "{}", out.message);
        assert!(nothing_connected(&listener), "the adoption did not take, so nothing was typed");

        // The same value again is not a change, so no door is refused for it.
        let out = crate::graph::session_start(&start_on(Door::Mcp, &id, "the-parent"));
        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "{}", out.message);

        // A door that can approve moves it, and the rule it feeds then delivers.
        let out = crate::graph::session_start(&start_on(Door::Cli, &id, "me"));
        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "{}", out.message);
        assert_eq!(parent_of(&id).as_deref(), Some("me"));
        let out = crate::graph::link(&link_on(Door::Cli, &id, "the-parent"));
        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "{}", out.message);
        assert_eq!(parent_of(&id).as_deref(), Some("the-parent"));
        let out = crate::graph::session_start(&start_on(Door::Daemon, &id, "me"));
        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "{}", out.message);
        // The edge the rule reads is the kernel-backed stamp a spawn writes; a
        // re-parent by a door that can approve moves the field, not the stamp.
        stamp_attested_spawner(&id, Some("me"));
        let acc = expect_delivery(listener, "the parent rule delivers once a door that can approve made it so");
        let out = deliver_local_with(&send_on(Door::Mcp, &["now"], &[("id", &id)]), &id, attested("me"));
        let _ = acc.join().unwrap();
        assert_eq!(out.data.as_ref().unwrap()["gate"], "autogate-parent", "{}", out.message);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Registering is not re-parenting: a session that does not exist yet takes
    /// its parent from any door that registers today, so an orchestrator's MCP
    /// server still builds its tree.
    #[test]
    fn a_new_session_registers_under_a_parent_over_mcp() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[DOOR_ENV, &["AOIDE_DAEMON_SOCKET"]].concat());
        let (root, _id, _listener) = door_fixture("register-mcp", None);
        std::env::set_var("AOIDE_DAEMON_SOCKET", root.join("dead.sock"));
        for (door, fresh) in [(Door::Mcp, "fresh-mcp"), (Door::A2a, "fresh-a2a")] {
            let out = crate::graph::session_start(&start_on(door, fresh, "me"));
            assert_eq!(out.status, aoide_protocol::output::Status::Ok, "{door:?}: {}", out.message);
            assert_eq!(out.data.as_ref().unwrap()["inserted"], true);
            assert_eq!(parent_of(fresh).as_deref(), Some("me"), "{door:?}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The hook door registers sessions and re-stamps their parents from a
    /// payload on its own stdin, so it is a re-parenting path of its own. A door
    /// that cannot approve is refused before the payload is read, and nothing it
    /// carried is applied: a SessionStart for an existing session, with the
    /// parent claim the process's own environment would supply, leaves it where
    /// it was. The daemon door, which a harness's hook reaches, still applies it.
    #[test]
    fn a_hook_from_a_door_that_cannot_approve_moves_no_parent() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[DOOR_ENV, &["AOIDE_DAEMON_SOCKET"]].concat());
        let (root, id, _listener) = door_fixture("hook-mcp", Some("the-parent"));
        std::env::set_var("AOIDE_DAEMON_SOCKET", root.join("dead.sock"));
        let payload = format!(r#"{{"session_id":"{id}","hook_event_name":"SessionStart","cwd":"/w","source":"resume"}}"#);
        let hook_on = |door| Invocation {
            path: vec!["session".to_string(), "hook".to_string()],
            args: Vec::new(),
            flags: [(STDIN_PAYLOAD_FLAG, payload.as_str()), (HOOK_PARENT_FLAG, "me")]
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            door,
        };
        for door in [Door::Mcp, Door::A2a] {
            let out = session_hook(&hook_on(door));
            assert_eq!(out.status, aoide_protocol::output::Status::Error, "{door:?}: {}", out.message);
            assert_eq!(out.data.as_ref().unwrap()["reason"], "door-cannot-approve", "{door:?}");
            assert_eq!(parent_of(&id).as_deref(), Some("the-parent"), "{door:?}: the hook moved the parent");
        }
        // The control: the door a real hook reaches runs it. With no peer pid to
        // check the claim against, the resumed session registers parentless and
        // its stale parent is cleared, which is what the refused doors must not do.
        let out = session_hook(&hook_on(Door::Daemon));
        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "{}", out.message);
        assert_eq!(parent_of(&id).as_deref(), Some("the-parent"), "the daemon door is not refused");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// `conduct` registers its child under any `--parent` and over any
    /// non-conductable `--id`, and runs its command at once; it is not a door
    /// that cannot approve may reach. Nothing launches and nothing registers.
    #[cfg(unix)]
    #[test]
    fn conduct_from_a_door_that_cannot_approve_launches_nothing() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(DOOR_ENV);
        let (root, id, _listener) = door_fixture("conduct-mcp", Some("the-parent"));
        let marker = root.join("ran");
        let touch = format!("touch {}", marker.display());
        for door in [Door::Mcp, Door::A2a] {
            let out = crate::graph::conduct::session_conduct(&Invocation {
                path: vec!["conduct".to_string()],
                args: vec!["sh".to_string(), "-c".to_string(), touch.clone()],
                flags: [("id", id.as_str()), ("parent", "me")]
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect(),
                door,
            });
            assert_eq!(out.status, aoide_protocol::output::Status::Error, "{door:?}: {}", out.message);
            assert_eq!(out.data.as_ref().unwrap()["reason"], "door-cannot-approve", "{door:?}");
        }
        assert!(!marker.exists(), "the command ran");
        assert_eq!(parent_of(&id).as_deref(), Some("the-parent"));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The same, with the production resolver and no injection: a fake daemon
    /// answers the key fetch, this test process is the sealed session that
    /// parents the target, and `session_send` over MCP walks its own ancestry to
    /// it. Without the seal the identical send parks, and so does the network
    /// door with it.
    #[cfg(unix)]
    #[test]
    fn the_real_resolver_attests_an_mcp_send_by_the_callers_sealed_ancestor() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[DOOR_ENV, &["AOIDE_DAEMON_SOCKET"]].concat());
        let (root, id, listener) = attested_door_fixture("real-mcp", "orch");
        let kp = aoide_storage::identity::mint_ephemeral().unwrap();
        std::env::set_var("AOIDE_DAEMON_SOCKET", fake_seal_daemon(&kp.info().pubkey_hex));
        let me = std::process::id();
        do_session_start("orch", Some("claude"), Some("/w"), None, None, None, None, None, Some(me));

        let out = session_send(&send_on(Door::Mcp, &["unsealed"], &[("id", &id)]));
        assert_eq!(out.data.as_ref().unwrap()["state"], "pending", "an unsealed ancestor attests nothing");
        assert!(nothing_connected(&listener));

        seal_record("orch", &kp);
        let out = session_send(&send_on(Door::A2a, &["network"], &[("id", &id)]));
        assert_eq!(out.data.as_ref().unwrap()["state"], "pending", "the network door has no ancestry to walk");
        assert!(nothing_connected(&listener));

        let acc = expect_delivery(listener, "a sealed ancestor attests the MCP send");
        let out = session_send(&send_on(Door::Mcp, &["sealed"], &[("id", &id)]));
        let got = acc.join().unwrap();
        assert_eq!(out.data.as_ref().unwrap()["gate"], "autogate-parent", "{}", out.message);
        assert!(String::from_utf8(got).unwrap().ends_with("sealed"));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The local CLI's `send --yes` still approves and delivers (the local
    /// case is unchanged by this lane). The Daemon arm is the other local
    /// door, which the conductor and notifications reach through aoided.
    #[test]
    fn the_local_cli_send_yes_still_approves_and_delivers() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(DOOR_ENV);
        for (door, tag) in [(Door::Cli, "local-yes-cli"), (Door::Daemon, "local-yes-daemon")] {
            let (root, id, listener) = door_fixture(tag, None);
            let acc = expect_delivery(listener, "a local `--yes` send reaches the target's socket");
            let out = session_send(&send_on(door, &["go"], &[("id", &id), ("submit", "true"), ("yes", "true")]));
            let got = acc.join().unwrap();
            assert_eq!(out.data.as_ref().unwrap()["gate"], "yes", "{door:?}: {}", out.message);
            assert_eq!(String::from_utf8(got).unwrap(), "go\r", "{door:?}");
            let _ = std::fs::remove_dir_all(&root);
        }
    }

    // ── LANE IDENTITY P-ID2: the kernel-attested gate ───────────────────────

    /// Seal an ALREADY-REGISTERED session record (`do_session_start`'s own
    /// `pid` param) with a REAL signature under `kp`, over its own live
    /// `pid` — mirrors exactly what `stamp_seal` writes in production
    /// (`server::daemon::mint_seal`/`seal_freshly_registered_session`).
    /// `pid` must be a real, live pid so `pid_starttime` resolves — every
    /// caller below passes `std::process::id()`, since `attested_sender`
    /// walks the CALLING TEST PROCESS's own real ancestry. `origin` is
    /// STAMPED onto the record first (`stamp_origin`, never just baked
    /// into the signed identity) — `verify_seal_over` reads `originClass`
    /// straight off the record's OWN `origin` field, so sealing over a
    /// value the record doesn't actually carry would mismatch the
    /// canonical string and silently fail verification (the exact bug
    /// this comment exists to keep from regressing: an earlier revision
    /// sealed over a caller-supplied string no `stamp_origin` call ever
    /// wrote, which verified against nothing and hung every caller's
    /// `accept()` join waiting for a delivery that could never happen).
    fn seal_test_session(id: &str, pid: i32, origin: &str, kp: &aoide_storage::identity::Keypair) {
        if !origin.is_empty() {
            crate::graph::session_store::stamp_origin(id, origin);
        }
        let starttime =
            crate::graph::window::pid_starttime(pid).expect("test pid must be a real, live pid");
        let issued_at = 1_700_000_000;
        let identity = aoide_storage::sealed_id::SealedIdentity {
            session_id: id.to_string(),
            pid,
            pid_starttime: starttime,
            origin_class: origin.to_string(),
            issued_at,
        };
        let seal_hex = aoide_storage::sealed_id::mint_seal(kp, &identity);
        crate::graph::session_store::stamp_seal(id, &seal_hex, issued_at, starttime);
    }

    /// The REAL `attested_sender`/`verify_seal_over` pipeline (module doc
    /// on why this is not a stub) pinned to a fixed test keypair — every
    /// "genuine" gate test below wires this in place of
    /// `real_attested_sender`'s live daemon ping, exercising the actual
    /// cryptographic verification without needing a running `aoided`.
    fn test_resolver(pubkey_hex: String) -> impl Fn(&[SessionRecord]) -> Option<String> {
        move |sessions| {
            crate::graph::identity::attested_sender(std::process::id() as i32, sessions, |rec| {
                crate::graph::identity::verify_seal_over(rec, &pubkey_hex)
            })
        }
    }

    #[test]
    fn send_delivers_when_sender_is_the_targets_parent() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["AOIDE_STAGE_DIR", "XDG_RUNTIME_DIR", "AOIDE_AUDIT_LOG", "AOIDE_CONDUCT_AUTOGATE"]);

        let root = unique_stage("send-parent");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE"); // no global autogate.

        let me = std::process::id() as i32;
        let kp = aoide_storage::identity::mint_ephemeral().unwrap();
        // The SENDER is the orchestrator session `orch` — sealed over THIS
        // TEST PROCESS's own real pid, since `attested_sender` walks the
        // calling process's own ancestry (self included).
        do_session_start("orch", Some("claude"), Some("/w"), None, None, None, None, None, Some(me as u32));
        seal_test_session("orch", me, "local", &kp);

        let id = "child-of-orch";
        let socket = conduct_socket_path(id);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let listener = UnixListener::bind(&socket).unwrap();

        // Register a conductable CHILD whose parent is the sender (`orch`),
        // and stamp the spawn-time edge the way conduct's own registration does
        // (`attestedSpawner`, kernel-backed): only a stamped edge autogates.
        do_session_start(
            id,
            Some("claude"),
            Some("/w"),
            None,
            Some("orch"),
            Some(true),
            Some(socket.to_str().unwrap()),
            None,
            None,
        );
        stamp_attested_spawner(id, Some("orch"));

        let acc = expect_delivery(listener, "a parent's send is DELIVERED without `--yes`");

        // No --yes: delivery is authorised purely by the parent relationship,
        // resolved via the REAL sealed-ancestry pipeline.
        let out = deliver_local_with(
            &send_invocation(&["go"], &[("id", id), ("submit", "true")]),
            id,
            test_resolver(kp.info().pubkey_hex.clone()),
        );
        let got = acc.join().unwrap();

        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "msg: {}", out.message);
        assert_eq!(out.data.as_ref().unwrap()["delivered"], true);
        assert_eq!(out.data.as_ref().unwrap()["gate"], "autogate-parent");
        // The attested sender (`orch`) doubles as the provenance attribution
        // ONLY when `--from`/`AOIDE_SESSION_ID` also names it — attribution
        // stays a SEPARATE axis from the gate (module doc); with neither set
        // here, no prefix is added.
        assert_eq!(String::from_utf8(got).unwrap(), "go\r");

        // An UNIDENTIFIED caller (the resolver finds no seal in its
        // ancestry at all — P-ID2's "no seal in ancestry" case, e.g. a
        // bare shell running `aoide send` with no conducted session above
        // it) stays pending, even for the SAME target `orch` genuinely
        // parents. An injected `None` resolver stands in — the crypto
        // `test_resolver` would keep finding `orch` regardless of what
        // OTHER unsealed sessions exist, since it walks THIS test
        // process's own real, unchanging ancestry; identity resolution
        // itself is exhaustively covered by `graph::identity`'s own tests.
        let out = deliver_local_with(
            &send_invocation(&["hi"], &[("id", id)]),
            id,
            |_sessions| None,
        );
        assert_eq!(out.data.as_ref().unwrap()["state"], "pending");
        assert_eq!(out.data.as_ref().unwrap()["delivered"], false);

        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn send_delivers_between_siblings_of_a_live_parent() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[
            "AOIDE_STAGE_DIR",
            "XDG_RUNTIME_DIR",
            "AOIDE_AUDIT_LOG",
            "AOIDE_CONDUCT_AUTOGATE",
            "AOIDE_CONDUCT_SIBLING_AUTOGATE",
        ]);

        let root = unique_stage("send-sibling");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE"); // no global autogate.
        std::env::remove_var("AOIDE_CONDUCT_SIBLING_AUTOGATE"); // default: enabled.

        let me = std::process::id() as i32;
        let kp = aoide_storage::identity::mint_ephemeral().unwrap();

        // A live parent `orch`, and two of its children: `sib-a` (the sender,
        // sealed over THIS test process's own pid, NOT conductable — it
        // never receives) and `sib-b` (the conductable TARGET). Neither is
        // the other's parent — only their shared, live parent makes this a
        // sibling send.
        do_session_start("orch", Some("claude"), Some("/w"), None, None, None, None, None, None);
        do_session_start(
            "sib-a", Some("claude"), Some("/w"), None, Some("orch"), None, None, None, Some(me as u32),
        );
        seal_test_session("sib-a", me, "local", &kp);
        let target = "sib-b";
        let socket = conduct_socket_path(target);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let listener = UnixListener::bind(&socket).unwrap();
        do_session_start(
            target,
            Some("claude"),
            Some("/w"),
            None,
            Some("orch"),
            Some(true),
            Some(socket.to_str().unwrap()),
            None,
            None,
        );
        stamp_attested_spawner(target, Some("orch"));
        stamp_attested_spawner("sib-a", Some("orch"));

        // (a) sender and target share a live parent, no --yes, no env autogate,
        // sender is NOT the target's parent → DELIVERED, sibling label.
        let acc = expect_delivery(listener, "a sibling's send is DELIVERED");
        let out = deliver_local_with(
            &send_invocation(&["hey", "sib"], &[("id", target)]),
            target,
            test_resolver(kp.info().pubkey_hex.clone()),
        );
        let got = acc.join().unwrap();
        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "msg: {}", out.message);
        assert_eq!(out.data.as_ref().unwrap()["delivered"], true);
        assert_eq!(out.data.as_ref().unwrap()["gate"], "autogate-sibling");
        // No attribution set (`--from`/`AOIDE_SESSION_ID`) → no prefix, even
        // though the gate's sealed sender resolved successfully — attribution
        // and the gate are separate axes (module doc).
        assert_eq!(String::from_utf8(got).unwrap(), "hey sib");

        // (b) same pair, but the opt-out env is set → held pending, not delivered.
        std::env::set_var("AOIDE_CONDUCT_SIBLING_AUTOGATE", "0");
        let out = deliver_local_with(
            &send_invocation(&["hey", "again"], &[("id", target)]),
            target,
            test_resolver(kp.info().pubkey_hex.clone()),
        );
        assert_eq!(out.data.as_ref().unwrap()["state"], "pending");
        assert_eq!(out.data.as_ref().unwrap()["delivered"], false);
        std::env::remove_var("AOIDE_CONDUCT_SIBLING_AUTOGATE"); // back to enabled.

        // (c) a cross-tree sender — the resolver truthfully attests to a
        // REAL, sealed session whose parent differs from the target's own
        // → pending: `siblings_share_live_parent` refuses it on the
        // parent-mismatch, not on identity. An INJECTED resolver stands in
        // here (not the crypto `test_resolver`, which would keep finding
        // `sib-a` — this test process's own real ancestry doesn't change
        // just because an unrelated record exists) — the identity
        // resolution itself is already exhaustively covered by
        // `graph::identity`'s own table tests; this proves the GATE
        // correctly refuses a genuinely different sender once resolved.
        do_session_start(
            "cross-sender", Some("claude"), Some("/w"), None, Some("other-parent"), None, None,
            None, None,
        );
        let out = deliver_local_with(
            &send_invocation(&["nope"], &[("id", target)]),
            target,
            |_sessions| Some("cross-sender".to_string()),
        );
        assert_eq!(out.data.as_ref().unwrap()["state"], "pending");
        assert_eq!(out.data.as_ref().unwrap()["delivered"], false);

        // (d) an unidentified caller (the resolver finds nothing at all —
        // the P-ID2 "no seal in ancestry" case) → pending.
        let out = deliver_local_with(
            &send_invocation(&["nope"], &[("id", target)]),
            target,
            |_sessions| None,
        );
        assert_eq!(out.data.as_ref().unwrap()["state"], "pending");
        assert_eq!(out.data.as_ref().unwrap()["delivered"], false);

        let _ = std::fs::remove_dir_all(&root);
    }
    /// LANE IDENTITY P-ID2: the OLD client-side `is_self_send` guard is
    /// gone (`send.rs`'s own module doc on where the protection moved).
    /// This pins the NEW split honestly: the GATE alone, fed a resolver
    /// that (truthfully) attests the sender AS the target itself, computes
    /// `autogate-sibling` and proceeds to connect+write — exactly what a
    /// genuinely-self-identified sender's gate arithmetic produces. The
    /// actual block now lives at the RECEIVING socket, proven by
    /// `conduct.rs`'s own `accept_refuses_a_connection_from_within_its_own_
    /// session_subtree` integration test — this test exists so a reader
    /// sees the responsibility named here, not silently missing.
    #[test]
    fn send_to_self_gate_arithmetic_would_deliver_the_block_now_lives_at_the_socket() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[
            "AOIDE_STAGE_DIR",
            "XDG_RUNTIME_DIR",
            "AOIDE_AUDIT_LOG",
            "AOIDE_CONDUCT_AUTOGATE",
            "AOIDE_CONDUCT_SIBLING_AUTOGATE",
        ]);

        let root = unique_stage("send-self");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");
        std::env::remove_var("AOIDE_CONDUCT_SIBLING_AUTOGATE"); // default: enabled.

        do_session_start("orch", Some("claude"), Some("/w"), None, None, None, None, None, None);
        let id = "self-target";
        let socket = conduct_socket_path(id);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let listener = UnixListener::bind(&socket).unwrap();
        do_session_start(
            id,
            Some("claude"),
            Some("/w"),
            None,
            Some("orch"), // a live parent — the sibling predicate DOES fire.
            Some(true),
            Some(socket.to_str().unwrap()),
            None,
            None,
        );

        // The spawn-time edge, as conduct stamps it: only a stamped parent edge
        // is one the sibling predicate may read.
        stamp_attested_spawner(id, Some("orch"));
        let acc = expect_delivery(listener, "a self-attested sender's payload still reaches the socket");

        // The resolver truthfully attests the sender AS the target itself —
        // exactly what a genuinely self-connecting process's kernel identity
        // would resolve to.
        let out = deliver_local_with(
            &send_invocation(&["do", "a", "thing"], &[("id", id)]),
            id,
            |_sessions| Some(id.to_string()),
        );
        acc.join().unwrap(); // the stand-in listener takes the delivery — this test is
                              // about the GATE's own arithmetic, not the real receiver's block.

        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "msg: {}", out.message);
        assert_eq!(
            out.data.as_ref().unwrap()["gate"],
            "autogate-sibling",
            "the gate itself no longer special-cases a self-attested sender — the guard moved"
        );
        assert_eq!(out.data.as_ref().unwrap()["delivered"], true);

        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn global_autogate_env_outranks_the_sibling_label_even_when_both_apply() {
        // Precedence lock-in: when the global switch is on AND the sibling
        // predicate is true, the label must be the global arm's ("autogate"),
        // never "autogate-sibling" — a future refactor that reorders the `if`
        // chain in `send_gate` should trip this, not silently relabel deliveries.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["AOIDE_CONDUCT_AUTOGATE"]);
        std::env::set_var("AOIDE_CONDUCT_AUTOGATE", "1");
        let gate = send_gate(false, false, true);
        assert_eq!(gate, SendGate::Autogate);
        assert_eq!(gate.label(), "autogate");
    }
    #[test]
    fn sibling_send_queues_when_the_shared_parent_record_is_done() {
        // Integration-level: the pure predicate's `parent_live=false` arm is
        // already unit-tested; this proves the RESOLUTION through a real
        // SessionsFile record actually feeds it — a parent whose on-disk state
        // is `done` must gate the sibling send, not just the bool parameter.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[
            "AOIDE_STAGE_DIR",
            "XDG_RUNTIME_DIR",
            "AOIDE_AUDIT_LOG",
            "AOIDE_CONDUCT_AUTOGATE",
            "AOIDE_CONDUCT_SIBLING_AUTOGATE",
        ]);

        let root = unique_stage("send-sibling-done-parent");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");
        std::env::remove_var("AOIDE_CONDUCT_SIBLING_AUTOGATE"); // default: enabled.

        let me = std::process::id() as i32;
        let kp = aoide_storage::identity::mint_ephemeral().unwrap();

        do_session_start("orch", Some("claude"), Some("/w"), None, None, None, None, None, None);
        do_session_start(
            "sib-a", Some("claude"), Some("/w"), None, Some("orch"), None, None, None, Some(me as u32),
        );
        seal_test_session("sib-a", me, "local", &kp);
        let target = "sib-b";
        let socket = conduct_socket_path(target);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let listener = UnixListener::bind(&socket).unwrap();
        listener.set_nonblocking(true).unwrap();
        do_session_start(
            target,
            Some("claude"),
            Some("/w"),
            None,
            Some("orch"),
            Some(true),
            Some(socket.to_str().unwrap()),
            None,
            None,
        );
        // The shared parent ends — its on-disk sessions.json record flips to
        // `done` (sib-a/sib-b are not `kind: subagent`, so they survive intact).
        do_session_end("orch", None, true);

        let out = deliver_local_with(
            &send_invocation(&["nope"], &[("id", target)]),
            target,
            test_resolver(kp.info().pubkey_hex),
        );
        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "msg: {}", out.message);
        assert_eq!(out.data.as_ref().unwrap()["state"], "pending");
        assert_eq!(out.data.as_ref().unwrap()["delivered"], false);
        assert!(
            matches!(listener.accept(), Err(e) if e.kind() == std::io::ErrorKind::WouldBlock),
            "a dead-parent sibling send delivers nothing"
        );

        let _ = std::fs::remove_dir_all(&root);
    }
    /// The G1 close, end to end, through the REAL production entry point
    /// (`session_send` → `deliver_local` → `real_attested_sender`, NOT the
    /// test-injected resolver every other test above uses): a forged
    /// `AOIDE_SESSION_ID` naming a genuine, live parent no longer flips
    /// pending → deliver, because the gate never reads it at all. No daemon
    /// is listening in this test environment, so `real_attested_sender`'s
    /// own live `ping` round trip returns `None` — the honest, fail-closed
    /// consequence of "the credential's security rests on a live daemon"
    /// (module doc), not a special case carved out for the test.
    #[test]
    fn send_ignores_a_forged_aoide_session_id_env_the_real_production_path() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[
            "AOIDE_STAGE_DIR",
            "XDG_RUNTIME_DIR",
            "AOIDE_AUDIT_LOG",
            "AOIDE_CONDUCT_AUTOGATE",
            "AOIDE_DAEMON_SOCKET",
            "AOIDE_SESSION_ID",
        ]);

        let root = unique_stage("send-forged-env");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");
        // No daemon listening on this socket — `daemon_seal_pubkey_hex`
        // must fail closed (`None`), never fall back to trusting the env.
        std::env::set_var("AOIDE_DAEMON_SOCKET", root.join("no-such-daemon.sock"));

        do_session_start("orch", Some("claude"), Some("/w"), None, None, None, None, None, None);
        let id = "child-of-orch";
        let socket = conduct_socket_path(id);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let listener = UnixListener::bind(&socket).unwrap();
        listener.set_nonblocking(true).unwrap(); // prove nothing connects.
        do_session_start(
            id,
            Some("claude"),
            Some("/w"),
            None,
            Some("orch"), // a genuine, live parent — the exact shape the forgery targets.
            Some(true),
            Some(socket.to_str().unwrap()),
            None,
            None,
        );

        // Forge the env to claim the real parent's identity — no seal
        // backs this claim.
        std::env::set_var("AOIDE_SESSION_ID", "orch");
        let out = session_send(&send_invocation(&["go"], &[("id", id), ("submit", "true")]));

        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "msg: {}", out.message);
        assert_eq!(out.data.as_ref().unwrap()["state"], "pending", "a forged env must never flip pending → deliver");
        assert_eq!(out.data.as_ref().unwrap()["delivered"], false);
        assert!(
            matches!(listener.accept(), Err(e) if e.kind() == std::io::ErrorKind::WouldBlock),
            "a forged-env send delivers nothing"
        );

        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn send_unknown_or_unconductable_is_a_clean_error() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["AOIDE_STAGE_DIR", "AOIDE_AUDIT_LOG"]);

        let root = unique_stage("send-err");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));

        // Unknown id.
        let out = session_send(&send_invocation(&["hi"], &[("id", "ghost"), ("yes", "true")]));
        assert_eq!(out.status, aoide_protocol::output::Status::Error);
        assert_eq!(out.data.as_ref().unwrap()["reason"], "session-not-found");

        // Registered but not conductable (a plain wrap/hook session).
        do_session_start("plain", Some("claude"), None, None, None, None, None, None, None);
        let out = session_send(&send_invocation(&["hi"], &[("id", "plain"), ("yes", "true")]));
        assert_eq!(out.status, aoide_protocol::output::Status::Error);
        assert_eq!(out.data.as_ref().unwrap()["reason"], "not-conductable");

        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn send_to_a_wrap_whose_socket_file_is_gone_is_not_conductable() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["AOIDE_STAGE_DIR", "AOIDE_AUDIT_LOG"]);

        let root = unique_stage("send-socket-gone");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));

        // `conductable: true` and a stored socket path — but nothing ever
        // bound that path, the shellbridge-rebuild scenario `is_conductable_now`
        // exists to catch.
        let never_bound = root.join("never-bound.sock");
        do_session_start(
            "gone",
            Some("claude"),
            Some("/w"),
            None,
            None,
            Some(true),
            Some(never_bound.to_str().unwrap()),
            None,
            None,
        );

        let out = session_send(&send_invocation(&["hi"], &[("id", "gone"), ("yes", "true")]));
        assert_eq!(out.status, aoide_protocol::output::Status::Error);
        assert_eq!(out.data.as_ref().unwrap()["reason"], "not-conductable");
        assert!(out.message.contains("is gone"), "msg: {}", out.message);

        let _ = std::fs::remove_dir_all(&root);
    }
    // ── P-CX: a desktop Codex/ChatGPT `kind:"app"` record refuses `send` ──
    #[test]
    fn a_codex_app_record_refuses_a_send_as_unsupported_not_not_conductable() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["AOIDE_STAGE_DIR", "AOIDE_AUDIT_LOG"]);

        let root = unique_stage("send-codex-app");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));

        let mut app = session("01a07d89-app", "/home/khoa/Aoide", "idle", "1", None);
        app.agent = "codex".to_string();
        app.kind = Some("app".to_string());
        let sf = SessionsFile { schema_version: "0".to_string(), sessions: vec![app] };
        write_stage(&sessions_path(), &sf).unwrap();

        let out = session_send(&send_invocation(&["hi"], &[("id", "01a07d89-app"), ("yes", "true")]));
        assert_eq!(out.status, aoide_protocol::output::Status::Error);
        assert_eq!(out.data.as_ref().unwrap()["reason"], "codex-app-unsupported");
        assert_ne!(
            out.data.as_ref().unwrap()["reason"], "not-conductable",
            "an app record's refusal must never read as the ordinary retryable case"
        );

        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn a_codex_app_record_in_working_state_also_refuses_a_send() {
        // P-CX-5 S3: an app record's `state` now reads real `working`/`idle`
        // off its own rollout instead of a hard-coded `idle` — the refusal
        // is keyed on `kind`, not `state`, and must hold exactly the same
        // for a record whose turn is actually open.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["AOIDE_STAGE_DIR", "AOIDE_AUDIT_LOG"]);

        let root = unique_stage("send-codex-app-working");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));

        let mut app = session(
            "01a07d89-app-working",
            "/home/khoa/Aoide",
            "working",
            "1",
            None,
        );
        app.agent = "codex".to_string();
        app.kind = Some("app".to_string());
        let sf = SessionsFile {
            schema_version: "0".to_string(),
            sessions: vec![app],
        };
        write_stage(&sessions_path(), &sf).unwrap();

        let out = session_send(&send_invocation(
            &["hi"],
            &[("id", "01a07d89-app-working"), ("yes", "true")],
        ));
        assert_eq!(out.status, aoide_protocol::output::Status::Error);
        assert_eq!(
            out.data.as_ref().unwrap()["reason"],
            "codex-app-unsupported"
        );

        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn the_unsupported_refusal_names_the_app_as_the_server_owner() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["AOIDE_STAGE_DIR", "AOIDE_AUDIT_LOG"]);

        let root = unique_stage("send-codex-app-msg");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));

        let mut app = session("01a08a23-app", "/home/khoa/Documents", "idle", "1", None);
        app.agent = "codex".to_string();
        app.kind = Some("app".to_string());
        let sf = SessionsFile { schema_version: "0".to_string(), sessions: vec![app] };
        write_stage(&sessions_path(), &sf).unwrap();

        let out = session_send(&send_invocation(&["hi"], &[("id", "01a08a23-app"), ("yes", "true")]));
        assert_eq!(out.status, aoide_protocol::output::Status::Error);
        assert!(out.message.contains("desktop app"), "msg: {}", out.message);
        assert!(out.message.contains("no channel"), "msg: {}", out.message);

        let _ = std::fs::remove_dir_all(&root);
    }

    // ── `--to` resolution (messaging plan P-C3) ───────────────────────────

    fn test_node(name: &str, url: &str) -> aoide_storage::node_store::Node {
        aoide_storage::node_store::Node {
            name: name.to_string(),
            url: url.to_string(),
            token_file: None,
            bearer_secret: None,
            hub: false,
            pubkey: None,
            verified: false,
            grants: aoide_storage::node_store::Grants::new(),
            narrowed: aoide_storage::node_store::Grants::new(),
            via: None,
            added_at: "2026-08-21T00:00:00Z".to_string(),
        }
    }

    fn test_cache(name: &str, graph: Value) -> aoide_storage::node_store::NodeCacheEntry {
        aoide_storage::node_store::NodeCacheEntry {
            schema_version: "0".to_string(),
            name: name.to_string(),
            instance: None,
            graph: Some(graph),
            fetched_at: Some("2026-08-21T00:00:00Z".to_string()),
            stale: false,
            last_error: None,
        }
    }

    /// `(sessionId, petname, role)` triples → a minimal cached-graph
    /// document `node_cached_sessions` can extract back out of — a `role:
    /// "child"` entry gets a synthetic `spawned` edge so the role-derivation
    /// half of the extraction is exercised too, mirroring `who.rs`'s own
    /// `node_graph` test fixture.
    fn node_graph_json(sessions: &[(&str, Option<&str>, &str)]) -> Value {
        let nodes: Vec<Value> = sessions
            .iter()
            .map(|(id, petname, _role)| {
                let mut n = json!({
                    "id": format!("session:{id}"), "kind": "session",
                    "state": "working", "cwd": "/x", "agent": "claude",
                });
                if let Some(p) = petname {
                    n["petname"] = json!(p);
                }
                n
            })
            .collect();
        let edges: Vec<Value> = sessions
            .iter()
            .filter(|(_, _, role)| *role == "child")
            .map(|(id, _, _)| json!({ "from": "session:parent", "to": format!("session:{id}"), "kind": "spawned" }))
            .collect();
        json!({ "schemaVersion": "0", "nodes": nodes, "edges": edges })
    }

    #[test]
    fn to_and_id_together_is_a_usage_error() {
        let out = session_send(&send_invocation(&["hi"], &[("id", "x"), ("to", "y"), ("yes", "true")]));
        assert_eq!(out.status, aoide_protocol::output::Status::Usage);
        assert!(out.message.contains("mutually exclusive"), "msg: {}", out.message);
    }

    #[test]
    fn to_local_petname_redrives_the_exact_id_path() {
        // Same assertions `send_yes_delivers_and_autorenames_the_title` makes
        // for `--id`, driven through `--to` instead — proving resolution
        // funnels into `deliver_local` unmodified, not a parallel
        // reimplementation of the gate/delivery/rename path.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[
            "AOIDE_STAGE_DIR",
            "XDG_RUNTIME_DIR",
            "AOIDE_AUDIT_LOG",
            "AOIDE_CONDUCT_AUTOGATE",
            "AOIDE_SESSION_ID",
        ]);

        let root = unique_stage("to-local");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");
        std::env::remove_var("AOIDE_SESSION_ID");

        let id = "to-target";
        let socket = conduct_socket_path(id);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let listener = UnixListener::bind(&socket).unwrap();

        do_session_start(
            id, Some("claude"), Some("/w"), None, None, Some(true), Some(socket.to_str().unwrap()), None, None,
        );
        // Mint a petname directly on the stage record — the send path
        // resolves against whatever `sessions.json` says, not through the
        // real minting machinery (not this phase's concern).
        {
            let mut f: SessionsFile = load_stage(&sessions_path()).unwrap();
            f.sessions.iter_mut().find(|s| s.session_id == id).unwrap().petname =
                Some("brave-otter".to_string());
            write_stage(&sessions_path(), &f).unwrap();
        }

        let acc = expect_delivery(listener, "a `--to <petname>` send is DELIVERED down the `--id` path");

        let out = session_send(&send_invocation(
            &["hello", "world"],
            &[("to", "brave-otter"), ("submit", "true"), ("yes", "true")],
        ));
        let got = acc.join().unwrap();

        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "msg: {}", out.message);
        assert_eq!(out.data.as_ref().unwrap()["delivered"], true);
        assert_eq!(out.data.as_ref().unwrap()["id"], id);
        assert_eq!(String::from_utf8(got).unwrap(), "hello world\r");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn to_local_ambiguous_petname_is_a_hard_error_never_first_match() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["AOIDE_STAGE_DIR", "AOIDE_AUDIT_LOG"]);

        let root = unique_stage("to-ambiguous");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));

        let mut a = session("dup-a", "/x", "working", "1", None);
        a.petname = Some("brave-otter".to_string());
        let mut b = session("dup-b", "/x", "idle", "2", None);
        b.petname = Some("brave-otter".to_string());
        let sf = SessionsFile { schema_version: "0".to_string(), sessions: vec![a, b] };
        write_stage(&sessions_path(), &sf).unwrap();

        let out = session_send(&send_invocation(&["hi"], &[("to", "brave-otter"), ("yes", "true")]));
        assert_eq!(out.status, aoide_protocol::output::Status::Error);
        assert_eq!(out.data.as_ref().unwrap()["reason"], "ambiguous");
        assert_eq!(out.data.as_ref().unwrap()["candidates"].as_array().unwrap().len(), 2);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn to_unknown_bare_node_name_hints_the_slash_form() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["AOIDE_STAGE_DIR", "AOIDE_STATE_DIR", "AOIDE_AUDIT_LOG"]);

        let root = unique_stage("to-bare-node");
        let stage = root.join("stage");
        let state = root.join("state");
        std::fs::create_dir_all(&stage).unwrap();
        std::fs::create_dir_all(&state).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("AOIDE_STATE_DIR", &state);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));

        aoide_storage::node_store::save_nodes(&[test_node("yomi-strix", "http://127.0.0.1:9/")]).unwrap();

        // A slash-free query naming a KNOWN node but no local session is
        // `NotFound` (`addr.rs`'s documented bare-known-node-name decision,
        // never a whole-node `Remote`) — the error should hint the
        // `node/<rest>` form instead of leaving the user guessing.
        let out = session_send(&send_invocation(&["hi"], &[("to", "yomi-strix"), ("yes", "true")]));
        assert_eq!(out.status, aoide_protocol::output::Status::Error);
        assert_eq!(out.data.as_ref().unwrap()["reason"], "not-found");
        assert!(out.message.contains("did you mean"), "msg: {}", out.message);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn to_unknown_target_not_found_with_no_hint_when_it_matches_no_known_node_either() {
        // The plain branch of `Resolution::NotFound`: `target` names neither
        // a local session nor a known node at all (no registered nodes, and
        // not slash-shaped), so the "did you mean `node/<rest>`?" hint must
        // NOT fire — a bare, unrecognized token gets the plain message.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["AOIDE_STAGE_DIR", "AOIDE_STATE_DIR", "AOIDE_AUDIT_LOG"]);

        let root = unique_stage("to-plain-notfound");
        let stage = root.join("stage");
        let state = root.join("state");
        std::fs::create_dir_all(&stage).unwrap();
        std::fs::create_dir_all(&state).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("AOIDE_STATE_DIR", &state);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        // No nodes registered at all, no local sessions either.

        let out = session_send(&send_invocation(&["hi"], &[("to", "ghost-target"), ("yes", "true")]));
        assert_eq!(out.status, aoide_protocol::output::Status::Error);
        assert_eq!(out.data.as_ref().unwrap()["reason"], "not-found");
        assert_eq!(out.message, "no session matches `ghost-target`", "msg: {}", out.message);
        assert!(!out.message.contains("did you mean"), "msg: {}", out.message);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn ignored_remote_flags_table() {
        // Pure — the flags a caller passed on a `--to` invocation, in
        // declaration order, with neither/one/both present.
        assert_eq!(ignored_remote_flags(&send_invocation(&["hi"], &[])), Vec::<&str>::new());
        assert_eq!(
            ignored_remote_flags(&send_invocation(&["hi"], &[("submit", "true")])),
            vec!["submit"]
        );
        assert_eq!(
            ignored_remote_flags(&send_invocation(&["hi"], &[("yes", "true")])),
            vec!["yes"]
        );
        assert_eq!(
            ignored_remote_flags(&send_invocation(&["hi"], &[("submit", "true"), ("yes", "true")])),
            vec!["submit", "yes"]
        );
    }

    #[test]
    fn to_remote_with_no_cache_points_at_node_pull() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["AOIDE_STAGE_DIR", "AOIDE_STATE_DIR", "AOIDE_AUDIT_LOG"]);

        let root = unique_stage("to-remote-no-cache");
        let stage = root.join("stage");
        let state = root.join("state");
        std::fs::create_dir_all(&stage).unwrap();
        std::fs::create_dir_all(&state).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("AOIDE_STATE_DIR", &state);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));

        aoide_storage::node_store::save_nodes(&[test_node("yomi-strix", "http://127.0.0.1:9/")]).unwrap();

        // Node registered but NEVER pulled — no `state/node-cache/…` file at
        // all. Never an auto-pull: a clean error pointing at `node pull`.
        let out = session_send(&send_invocation(
            &["hi"],
            &[("to", "yomi-strix/brave-otter"), ("yes", "true")],
        ));
        assert_eq!(out.status, aoide_protocol::output::Status::Error);
        assert_eq!(out.data.as_ref().unwrap()["reason"], "node-never-pulled");
        assert!(out.message.contains("node pull"), "msg: {}", out.message);

        let _ = std::fs::remove_dir_all(&root);
    }

    /// P-D6 rider (`docs/architecture/AOIDED.md`'s "The hub option"): a
    /// `--to` query that matches no local session and names no node at all
    /// (no local candidates, no `node/` prefix, not even a bare known-node
    /// name) falls through every tier of `addr::resolve` to `NotFound` —
    /// with a hub node registered, `resolve_with_hub` fills that `NotFound`
    /// in as `Remote { node: <hub>, .. }` rather than leaving it an error.
    /// Proven unit-level with no live network, exactly as the phase's own
    /// test list asks: two nodes are registered, only one `hub: true`, and
    /// the assertion is that resolution reached THAT node specifically (its
    /// name shows up in the deterministic, network-free `node-never-pulled`
    /// error — same proof-shape `to_remote_with_no_cache_points_at_node_pull`
    /// already uses right above) — not the non-hub node, and not a plain
    /// "not-found" error.
    #[test]
    fn send_to_an_unmatched_target_routes_via_the_hub_node() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["AOIDE_STAGE_DIR", "AOIDE_STATE_DIR", "AOIDE_AUDIT_LOG"]);

        let root = unique_stage("to-hub-fallback");
        let stage = root.join("stage");
        let state = root.join("state");
        std::fs::create_dir_all(&stage).unwrap();
        std::fs::create_dir_all(&state).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("AOIDE_STATE_DIR", &state);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));

        let mut hub_node = test_node("beacon-hub", "http://127.0.0.1:9/");
        hub_node.hub = true;
        aoide_storage::node_store::save_nodes(&[test_node("yomi-strix", "http://127.0.0.1:9/"), hub_node]).unwrap();

        // No local sessions, and the target names neither node — every tier
        // of plain `addr::resolve` misses, so ONLY the hub preference can
        // explain the outcome naming `beacon-hub`.
        let out = session_send(&send_invocation(
            &["hi"],
            &[("to", "nothing-else-matches-this"), ("yes", "true")],
        ));
        assert_eq!(out.status, aoide_protocol::output::Status::Error);
        assert_eq!(out.data.as_ref().unwrap()["reason"], "node-never-pulled");
        assert_eq!(out.data.as_ref().unwrap()["node"], "beacon-hub", "{out:?}");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn to_remote_resolves_against_the_cache_and_attempts_delivery() {
        // No mock HTTP server: `node.url` names a closed loopback port so
        // the underlying curl POST fails FAST and deterministically. This
        // proves resolution reached exactly ONE remote session and the door
        // actually attempted the network delivery (the part THIS phase
        // owns) — not that the delivery succeeds, which is `aoide-client`'s
        // own transport, untouched here beyond threading `context_id`.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["AOIDE_STAGE_DIR", "AOIDE_STATE_DIR", "AOIDE_AUDIT_LOG"]);

        let root = unique_stage("to-remote-deliver");
        let stage = root.join("stage");
        let state = root.join("state");
        std::fs::create_dir_all(&stage).unwrap();
        std::fs::create_dir_all(&state).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("AOIDE_STATE_DIR", &state);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));

        aoide_storage::node_store::save_nodes(&[test_node("yomi-strix", "http://127.0.0.1:9/")]).unwrap();
        aoide_storage::node_store::save_node_cache(&test_cache(
            "yomi-strix",
            node_graph_json(&[("sess-remote-1", Some("misty-comet"), "root")]),
        ))
        .unwrap();

        // `--submit`/`--yes` both passed too — accepted-but-unused for a
        // remote send; the Outcome must say so rather than leaving a caller
        // who habitually passes them guessing (review nit).
        let out = session_send(&send_invocation(
            &["hi", "there"],
            &[("to", "yomi-strix/misty-comet"), ("yes", "true"), ("submit", "true")],
        ));
        assert_eq!(
            out.status,
            aoide_protocol::output::Status::Error,
            "the closed loopback port refuses the POST: {}",
            out.message
        );
        assert_eq!(out.data.as_ref().unwrap()["reason"], "node-send-failed");
        assert_eq!(out.data.as_ref().unwrap()["remoteSessionId"], "sess-remote-1");
        assert_eq!(
            out.data.as_ref().unwrap()["ignoredFlags"],
            json!(["submit", "yes"]),
        );
        assert!(
            out.message.contains("--submit, --yes ignored"),
            "msg: {}", out.message
        );

        let log = std::fs::read_to_string(root.join("log")).unwrap_or_default();
        assert!(log.contains("send"), "audit line written even on a failed remote delivery: {log}");

        let _ = std::fs::remove_dir_all(&root);
    }

    // ── P-RSA S5: the `aoide/from` claim a remote send carries ────────────

    /// A fake `curl` at the front of `PATH` that CAPTURES the body handed to
    /// it on stdin and answers like a door (`{response}` + curl's
    /// `-w "\n%{http_code}"` trailer, `run_curl_with_timeout`'s own protocol).
    /// The two claim tests below are the only readers: this is where the bytes
    /// `deliver_remote_with` would put on the wire are actually inspectable,
    /// with no network, no daemon and no real `curl` process. Same shim
    /// technique `aoide-client`'s transport tests use; kept local because a
    /// remote send's BODY is built in this crate and the conduct suite should
    /// not reach into that crate's test-only helpers.
    ///
    /// The stdin redirect is load-bearing twice: `post_json` always writes the
    /// body to curl's stdin (`--data-binary @-`), so a shim that exits without
    /// reading turns a descheduled caller's write into an EPIPE
    /// (`crates/AGENTS.md`) — and the captured copy IS the assertion.
    ///
    /// GATED on Unix with its reason (its callers are gated with it): the shim
    /// is a `#!/bin/sh` SCRIPT made executable by a mode, and `CreateProcess`
    /// understands neither a shebang nor an extension-less name — the same
    /// gate and the same reason the client crate's own curl-shim group
    /// carries. What keeps this off Windows is the FIXTURE, not the subject.
    #[cfg(unix)]
    fn install_capturing_curl(
        tag: &str,
        capture: &Path,
        response: &str,
    ) -> (PathBuf, Option<String>) {
        let shim_dir = std::env::temp_dir().join(format!(
            "aoide-conduct-curlshim-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        std::fs::create_dir_all(&shim_dir).unwrap();
        let shim = shim_dir.join("curl");
        std::fs::write(
            &shim,
            format!(
                "#!/bin/sh\ncat > '{capture}'\ncat <<'JSONBODY'\n{response}\nJSONBODY\nprintf '200'\n",
                capture = capture.display(),
            ),
        )
        .unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let saved_path = std::env::var("PATH").ok();
        std::env::set_var(
            "PATH",
            format!("{}:{}", shim_dir.display(), saved_path.clone().unwrap_or_default()),
        );
        (shim_dir, saved_path)
    }

    /// GATED on Unix with its reason (see [`install_capturing_curl`]): the
    /// teardown half of the curl-shim fixture, gated with the shim it serves.
    #[cfg(unix)]
    fn uninstall_capturing_curl(shim_dir: &Path, saved_path: Option<String>) {
        match saved_path {
            Some(p) => std::env::set_var("PATH", p),
            None => std::env::remove_var("PATH"),
        }
        let _ = std::fs::remove_dir_all(shim_dir);
    }

    /// The fixture both claim tests share — GATED on Unix with its reason (see
    /// [`install_capturing_curl`]): isolated stage/state, a VERIFIED
    /// node record and that node's cached graph naming one session. Isolation
    /// is what makes the verified node signable with no daemon anywhere —
    /// `sign_headers_for_node` mints its identity under `AOIDE_STATE_DIR`,
    /// which is this temp dir. Straight at `deliver_remote_with`, so no node
    /// registry is involved (the record is passed in) and `--to` resolution
    /// reads only the cache written here.
    /// GATED on Unix with its reason (see [`install_capturing_curl`]): the two
    /// claim tests it serves are gated with it.
    #[cfg(unix)]
    fn remote_claim_fixture(tag: &str) -> (PathBuf, aoide_storage::node_store::Node) {
        let root = unique_stage(tag);
        let stage = root.join("stage");
        let state = root.join("state");
        std::fs::create_dir_all(&stage).unwrap();
        std::fs::create_dir_all(&state).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("AOIDE_STATE_DIR", &state);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));

        let mut node = test_node("yomi-strix", "http://127.0.0.1:9/");
        node.verified = true;
        node.pubkey = Some("aa11".to_string());
        aoide_storage::node_store::save_node_cache(&test_cache(
            "yomi-strix",
            node_graph_json(&[("sess-remote-1", Some("misty-comet"), "child")]),
        ))
        .unwrap();
        (root, node)
    }

    /// The client half of S5: `send --to <node>/<query>` carries the
    /// KERNEL-ATTESTED parent as its `aoide/from` claim, inside the body it
    /// signs. That is the same resolution `node spawn` stamps into a child's
    /// `remoteParent`, which is the whole point — the door's Inject arm can
    /// only recognise the parent steering the child it spawned if the two
    /// sides read ONE resolution. The injected claim resolver is the seam (no
    /// daemon, no seal key in the picture); the captured stdin is the proof
    /// the value actually rides the wire, on an ordinary inject to the
    /// resolved remote session.
    /// GATED on Unix with its reason (see [`install_capturing_curl`]): the
    /// fixture is a `#!/bin/sh` shim `CreateProcess` cannot launch — the
    /// subject (the signed `from` claim on the wire) is host-neutral.
    #[cfg(unix)]
    #[test]
    fn send_to_carries_the_attested_parent_as_its_from_claim() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["AOIDE_STAGE_DIR", "AOIDE_STATE_DIR", "AOIDE_AUDIT_LOG"]);
        let (root, node) = remote_claim_fixture("to-remote-claim");

        let capture = root.join("captured.json");
        let (shim_dir, saved_path) = install_capturing_curl("claim", &capture, "{}");
        let out = deliver_remote_with(
            &send_invocation(&["hi", "there"], &[]),
            &node,
            "misty-comet",
            || Ok(Some("parent-1".to_string())),
        );
        uninstall_capturing_curl(&shim_dir, saved_path);

        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "{out:?}");
        assert!(!out.message.contains("not claiming parent"), "msg: {}", out.message);

        let sent: Value = serde_json::from_str(&std::fs::read_to_string(&capture).unwrap()).unwrap();
        assert_eq!(
            sent["params"]["message"]["metadata"][aoide_protocol::wire::FROM_SESSION_KEY],
            "parent-1",
            "the attested parent is the claim the door reads: {sent}",
        );
        assert_eq!(sent["params"]["message"]["contextId"], "sess-remote-1");
        assert_eq!(sent["params"]["message"]["parts"][0]["text"], "hi there");

        let _ = std::fs::remove_dir_all(&root);
    }

    /// The ruling on S5's client half: an UNRULY attested id does not refuse
    /// the send. `node spawn` would — its caller named a parentage — but a
    /// `send --to` was never asked for one: the claim is a label, and the door
    /// applies a malformed claim only to a spawn, so an inject carrying one
    /// proceeds as one with none (`claimed_remote_parent`). So the send goes
    /// out with NO claim (the same delivery it gets today with no daemon to
    /// attest against) and names the reason on one warning line, rather than
    /// failing a send that works.
    /// GATED on Unix with its reason (see [`install_capturing_curl`]): the
    /// fixture is a `#!/bin/sh` shim `CreateProcess` cannot launch — the
    /// subject (an unruly claim degrades to no claim) is host-neutral.
    #[cfg(unix)]
    #[test]
    fn an_unruly_claim_still_sends_without_claiming_a_parent() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["AOIDE_STAGE_DIR", "AOIDE_STATE_DIR", "AOIDE_AUDIT_LOG"]);
        let (root, node) = remote_claim_fixture("to-remote-unruly");

        let capture = root.join("captured.json");
        let (shim_dir, saved_path) = install_capturing_curl("unruly", &capture, "{}");
        let out = deliver_remote_with(
            &send_invocation(&["hi"], &[]),
            &node,
            "misty-comet",
            || Err("`bogus/1` is not a legal claim".to_string()),
        );
        uninstall_capturing_curl(&shim_dir, saved_path);

        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "{out:?}");
        assert!(
            out.message.contains("not claiming parent: `bogus/1` is not a legal claim"),
            "one warning line naming the reason: {}",
            out.message
        );
        assert!(
            out.message.contains("delivered to `sess-remote-1`"),
            "the send itself still succeeded: {}",
            out.message
        );

        let sent: Value = serde_json::from_str(&std::fs::read_to_string(&capture).unwrap()).unwrap();
        assert!(
            sent["params"]["message"].get("metadata").is_none(),
            "no claim reaches the wire at all: {sent}",
        );
        assert_eq!(sent["params"]["message"]["contextId"], "sess-remote-1");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn to_remote_ambiguous_in_the_cache_lists_node_session_labels() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["AOIDE_STAGE_DIR", "AOIDE_STATE_DIR", "AOIDE_AUDIT_LOG"]);

        let root = unique_stage("to-remote-ambiguous");
        let stage = root.join("stage");
        let state = root.join("state");
        std::fs::create_dir_all(&stage).unwrap();
        std::fs::create_dir_all(&state).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("AOIDE_STATE_DIR", &state);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));

        aoide_storage::node_store::save_nodes(&[test_node("yomi-strix", "http://127.0.0.1:9/")]).unwrap();
        aoide_storage::node_store::save_node_cache(&test_cache(
            "yomi-strix",
            node_graph_json(&[
                ("sess-remote-1", Some("misty-comet"), "root"),
                ("sess-remote-2", Some("misty-comet"), "child"),
            ]),
        ))
        .unwrap();

        let out = session_send(&send_invocation(
            &["hi"],
            &[("to", "yomi-strix/misty-comet"), ("yes", "true")],
        ));
        assert_eq!(out.status, aoide_protocol::output::Status::Error);
        assert_eq!(out.data.as_ref().unwrap()["reason"], "ambiguous");
        assert_eq!(out.data.as_ref().unwrap()["candidates"].as_array().unwrap().len(), 2);
        assert!(out.message.contains("misty-comet"), "msg: {}", out.message);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn to_remote_not_found_in_the_cache_lists_available_sessions() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["AOIDE_STAGE_DIR", "AOIDE_STATE_DIR", "AOIDE_AUDIT_LOG"]);

        let root = unique_stage("to-remote-notfound");
        let stage = root.join("stage");
        let state = root.join("state");
        std::fs::create_dir_all(&stage).unwrap();
        std::fs::create_dir_all(&state).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("AOIDE_STATE_DIR", &state);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));

        aoide_storage::node_store::save_nodes(&[test_node("yomi-strix", "http://127.0.0.1:9/")]).unwrap();
        aoide_storage::node_store::save_node_cache(&test_cache(
            "yomi-strix",
            node_graph_json(&[("sess-remote-1", Some("misty-comet"), "root")]),
        ))
        .unwrap();

        let out = session_send(&send_invocation(
            &["hi"],
            &[("to", "yomi-strix/ghost-name"), ("yes", "true")],
        ));
        assert_eq!(out.status, aoide_protocol::output::Status::Error);
        assert_eq!(out.data.as_ref().unwrap()["reason"], "not-found");
        assert!(out.message.contains("misty-comet"), "msg: {}", out.message);

        let _ = std::fs::remove_dir_all(&root);
    }

    /// HIGH-1's `send` twin: what a peer answers with is its OWN bytes, so a
    /// hostile error message (an OSC-52 clipboard write) must be cleaned
    /// before this door prints it — one sanitizer, both doors. Driven against a
    /// REAL curl POST to a fake door (never a mocked transport), because the
    /// point is the text that actually arrives from the wire.
    #[test]
    fn a_remote_send_failure_cleans_the_far_node_s_own_error_text() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["AOIDE_STAGE_DIR", "AOIDE_STATE_DIR", "AOIDE_AUDIT_LOG"]);

        let root = unique_stage("to-remote-hostile-error");
        let stage = root.join("stage");
        let state = root.join("state");
        std::fs::create_dir_all(&stage).unwrap();
        std::fs::create_dir_all(&state).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("AOIDE_STATE_DIR", &state);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));

        let hostile = format!("\u{1b}]52;c;{}\u{7}\u{202e}gniddec\r", "QkFTRTY0".repeat(20));
        let body = json!({ "jsonrpc": "2.0", "id": 1, "error": { "code": -32000, "message": hostile } })
            .to_string();
        let (listener, url) = crate::graph::testutil::fake_door(body);

        aoide_storage::node_store::save_nodes(&[test_node("yomi-strix", &url)]).unwrap();
        aoide_storage::node_store::save_node_cache(&test_cache(
            "yomi-strix",
            node_graph_json(&[("sess-remote-1", Some("misty-comet"), "root")]),
        ))
        .unwrap();

        let out = session_send(&send_invocation(&["hi"], &[("to", "yomi-strix/misty-comet")]));
        assert_eq!(out.status, aoide_protocol::output::Status::Error, "{}", out.message);
        assert_eq!(out.data.as_ref().unwrap()["reason"], "node-send-failed");
        assert!(out.message.contains("node returned an error:"), "{}", out.message);
        for forbidden in ['\u{1b}', '\u{7}', '\r', '\u{202e}'] {
            assert!(!out.message.contains(forbidden), "{forbidden:?} reached the message: {}", out.message);
        }
        assert!(out.message.contains("QkFTRTY0"), "the peer's text is shown as text: {}", out.message);

        drop(listener);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn hook_event_mapping_covers_the_lifecycle_and_ignores_the_rest() {
        let start = map_hook(
            &CLAUDE_PROFILE,
            &json!({ "session_id": "s", "hook_event_name": "SessionStart", "cwd": "/w" }),
        )
        .unwrap();
        assert!(matches!(start, HookAction::Start { cwd: Some(_), .. }));
        assert!(matches!(
            map_hook(&CLAUDE_PROFILE, &json!({ "session_id": "s", "hook_event_name": "UserPromptSubmit" })).unwrap(),
            HookAction::Phase { ref phase, .. } if phase == "working"
        ));
        // A non-Task tool → ToolStart on the session (owner), tool as activity.
        assert!(matches!(
            map_hook(&CLAUDE_PROFILE, &json!({ "session_id": "s", "hook_event_name": "PreToolUse", "tool_name": "Bash" }))
                .unwrap(),
            HookAction::ToolStart { ref owner, ref activity, spawn: None, .. }
                if owner == "s" && activity.as_deref() == Some("Bash")
        ));
        // PostToolUse → ToolEnd on the same owner (part of the awaiting-clearing set).
        assert!(matches!(
            map_hook(&CLAUDE_PROFILE, &json!({ "session_id": "s", "hook_event_name": "PostToolUse", "tool_name": "Bash" }))
                .unwrap(),
            HookAction::ToolEnd { ref owner, end_sub: None, .. } if owner == "s"
        ));
        // A Task tool → ToolStart carrying a SubSpawn (the child node to create),
        // keyed by its tool_use_id, named from the description.
        assert!(matches!(
            map_hook(&CLAUDE_PROFILE, &json!({
                "session_id": "s", "hook_event_name": "PreToolUse", "tool_name": "Task",
                "tool_use_id": "tuABC",
                "tool_input": { "description": "explore the auth module", "subagent_type": "Explore" }
            })).unwrap(),
            HookAction::ToolStart { spawn: Some(ref sp), .. }
                if sp.sub_id == "sub:tuABC" && sp.name == "explore the auth module" && sp.agent_type == "Explore"
        ));
        // A tool fired INSIDE a sub-agent (parent_tool_use_id present) routes to
        // the sub-node, not the session — the nesting/activity-routing rule.
        assert!(matches!(
            map_hook(&CLAUDE_PROFILE, &json!({
                "session_id": "s", "hook_event_name": "PreToolUse", "tool_name": "Grep",
                "parent_tool_use_id": "tuABC"
            })).unwrap(),
            HookAction::ToolStart { ref owner, .. } if owner == "sub:tuABC"
        ));
        // PostToolUse(Task) closes the child; SubagentStop is the backstop.
        assert!(matches!(
            map_hook(&CLAUDE_PROFILE, &json!({
                "session_id": "s", "hook_event_name": "PostToolUse", "tool_name": "Task",
                "tool_use_id": "tuABC"
            })).unwrap(),
            HookAction::ToolEnd { end_sub: Some(ref e), .. } if e == "sub:tuABC"
        ));
        // This harness's own dispatch tool is named `Agent`, not `Task`. It must
        // spawn/close the sub-node identically — same tool_input field names
        // (`description`, `subagent_type`), so the child is named the same way.
        assert!(matches!(
            map_hook(&CLAUDE_PROFILE, &json!({
                "session_id": "s", "hook_event_name": "PreToolUse", "tool_name": "Agent",
                "tool_use_id": "tuAG",
                "tool_input": { "description": "explore the auth module", "subagent_type": "Explore" }
            })).unwrap(),
            HookAction::ToolStart { spawn: Some(ref sp), .. }
                if sp.sub_id == "sub:tuAG" && sp.name == "explore the auth module" && sp.agent_type == "Explore"
        ));
        assert!(matches!(
            map_hook(&CLAUDE_PROFILE, &json!({
                "session_id": "s", "hook_event_name": "PostToolUse", "tool_name": "Agent",
                "tool_use_id": "tuAG"
            })).unwrap(),
            HookAction::ToolEnd { end_sub: Some(ref e), .. } if e == "sub:tuAG"
        ));
        assert!(matches!(
            map_hook(&CLAUDE_PROFILE, &json!({
                "session_id": "s", "hook_event_name": "SubagentStop", "parent_tool_use_id": "tuABC"
            })).unwrap(),
            HookAction::SubEnd { ref sub_id } if sub_id == "sub:tuABC"
        ));
        assert!(matches!(
            map_hook(&CLAUDE_PROFILE, &json!({
                "session_id": "s", "hook_event_name": "SubagentStart",
                "parent_tool_use_id": "tuABC", "agent_type": "Explore"
            })).unwrap(),
            HookAction::SubEnsure { ref sub_id, ref agent_type, create, .. }
                if sub_id == "sub:tuABC" && agent_type == "Explore" && create
        ));
        // ASYNC `Agent` dispatch: its PostToolUse fires at LAUNCH
        // (`tool_response.isAsync == true`), NOT at completion. It must NOT end the
        // node — it re-keys `sub:<tool_use_id>` → `sub:<agentId>` (the only place
        // both ids co-occur) so the later SubagentStop can find it.
        assert!(matches!(
            map_hook(&CLAUDE_PROFILE, &json!({
                "session_id": "s", "hook_event_name": "PostToolUse", "tool_name": "Agent",
                "tool_use_id": "tuAsync",
                "tool_response": { "isAsync": true, "status": "async_launched", "agentId": "agz1" }
            })).unwrap(),
            HookAction::SubRekey { ref from_sub_id, ref to_sub_id, .. }
                if from_sub_id == "sub:tuAsync" && to_sub_id == "sub:agz1"
        ));
        // The async lifecycle events carry ONLY `agent_id` (no parent_tool_use_id):
        // SubagentStart falls back to it as an enrich-only ensure (create=false);
        // SubagentStop falls back to it to close the re-keyed node.
        assert!(matches!(
            map_hook(&CLAUDE_PROFILE, &json!({
                "session_id": "s", "hook_event_name": "SubagentStart",
                "agent_id": "agz1", "agent_type": "general-purpose"
            })).unwrap(),
            HookAction::SubEnsure { ref sub_id, create, .. }
                if sub_id == "sub:agz1" && !create
        ));
        assert!(matches!(
            map_hook(&CLAUDE_PROFILE, &json!({
                "session_id": "s", "hook_event_name": "SubagentStop", "agent_id": "agz1"
            })).unwrap(),
            HookAction::SubEnd { ref sub_id } if sub_id == "sub:agz1"
        ));
        // Stop settles the turn to `stopped` — a finished turn is not "needs
        // input" (not `awaiting`), not a finished SESSION (not `done`), and not
        // yet cold (`idle` is where the reaper ages it an hour later).
        assert!(matches!(
            map_hook(&CLAUDE_PROFILE, &json!({ "session_id": "s", "hook_event_name": "Stop" })).unwrap(),
            HookAction::Phase { ref phase, .. } if phase == "stopped"
        ));
        assert!(matches!(
            map_hook(&CLAUDE_PROFILE, &json!({ "session_id": "s", "hook_event_name": "SessionEnd" })).unwrap(),
            HookAction::End { .. }
        ));
        // Notification with a permission message → an unconditional `awaiting`.
        assert!(matches!(
            map_hook(&CLAUDE_PROFILE, &json!({
                "session_id": "s",
                "hook_event_name": "Notification",
                "message": "Claude needs your permission to use Bash"
            }))
            .unwrap(),
            HookAction::Phase { ref phase, .. } if phase == "awaiting"
        ));
        // The structured notification_type is honoured too (permission_prompt).
        assert!(matches!(
            map_hook(&CLAUDE_PROFILE, &json!({
                "session_id": "s",
                "hook_event_name": "Notification",
                "notification_type": "permission_prompt"
            }))
            .unwrap(),
            HookAction::Phase { ref phase, .. } if phase == "awaiting"
        ));
        // The ambiguous idle ping → the CONDITIONAL variant (guarded downstream).
        assert!(matches!(
            map_hook(&CLAUDE_PROFILE, &json!({
                "session_id": "s",
                "hook_event_name": "Notification",
                "message": "Claude is waiting for your input"
            }))
            .unwrap(),
            HookAction::PhaseIfRunning { ref phase, .. } if phase == "awaiting"
        ));
        // …and via notification_type idle_prompt.
        assert!(matches!(
            map_hook(&CLAUDE_PROFILE, &json!({
                "session_id": "s",
                "hook_event_name": "Notification",
                "notification_type": "idle_prompt"
            }))
            .unwrap(),
            HookAction::PhaseIfRunning { ref phase, .. } if phase == "awaiting"
        ));
        // "permission" match is case-insensitive.
        assert!(matches!(
            map_hook(&CLAUDE_PROFILE, &json!({
                "session_id": "s",
                "hook_event_name": "Notification",
                "message": "PERMISSION required"
            }))
            .unwrap(),
            HookAction::Phase { ref phase, .. } if phase == "awaiting"
        ));
        // A Notification with an unrecognised or absent message → no action.
        assert!(map_hook(
            &CLAUDE_PROFILE,
            &json!({ "session_id": "s", "hook_event_name": "Notification", "message": "hello" })
        )
        .is_none());
        assert!(map_hook(&CLAUDE_PROFILE, &json!({ "session_id": "s", "hook_event_name": "Notification" })).is_none());
        // Unknown event, missing event, and empty/absent session_id → no action.
        assert!(map_hook(&CLAUDE_PROFILE, &json!({ "session_id": "s", "hook_event_name": "Zzz" })).is_none());
        assert!(map_hook(&CLAUDE_PROFILE, &json!({ "session_id": "s" })).is_none());
        assert!(map_hook(&CLAUDE_PROFILE, &json!({ "hook_event_name": "SessionStart" })).is_none());
        assert!(map_hook(&CLAUDE_PROFILE, &json!({ "session_id": "", "hook_event_name": "SessionStart" })).is_none());
    }
    /// Whether a SessionEnd leaves the harness process alive is the profile's
    /// word on the payload's raw `reason`: claude names `clear` and `resume`,
    /// compared exactly; a harness that names none never skips on the field.
    #[test]
    fn a_session_end_continues_only_for_a_reason_the_profile_names() {
        let continues = |profile: &AgentProfile, reason: Option<Value>| {
            let mut payload = json!({ "session_id": "s", "hook_event_name": "SessionEnd" });
            if let Some(reason) = reason {
                payload["reason"] = reason;
            }
            match map_hook(profile, &payload) {
                Some(HookAction::End { id, continues }) if id == "s" => continues,
                other => panic!("a SessionEnd maps to End, got {other:?}"),
            }
        };
        for reason in ["clear", "resume"] {
            assert!(continues(&CLAUDE_PROFILE, Some(json!(reason))), "{reason}");
        }
        let gone = [
            Some(json!("logout")),
            Some(json!("prompt_input_exit")),
            Some(json!("other")),
            Some(json!("clear\u{200b}")),
            Some(json!("CLEAR")),
            Some(json!(["clear"])),
            Some(json!(null)),
            None,
        ];
        for reason in gone {
            assert!(!continues(&CLAUDE_PROFILE, reason.clone()), "{reason:?}");
        }
        for name in ["kimi", "pi"] {
            let profile = agent_profile(name).unwrap();
            assert!(!continues(profile, Some(json!("clear"))), "{name} documents no reason");
        }
    }
    #[test]
    fn hook_garbage_stdin_is_an_ok_noop_never_nonzero() {
        // Every one of these is empty/garbage/unmapped: an ok no-op that touches
        // no stage file (so the live stage is safe even without an override).
        for bad in [
            "",
            "   ",
            "not json at all",
            "{",
            "[]",
            "42",
            "\"a string\"",
            r#"{ "session_id": "x" }"#,                       // no event
            r#"{ "hook_event_name": "SessionStart" }"#,        // no id
            r#"{ "session_id": "x", "hook_event_name": "Zzz" }"#, // unmapped
        ] {
            let out = hook_from_str(bad);
            assert_eq!(out.status, aoide_protocol::output::Status::Ok, "input: {bad:?}");
            assert_eq!(out.render(false).1, aoide_protocol::output::exit::OK);
            assert_eq!(out.data.unwrap()["action"], "none", "input: {bad:?}");
        }
    }
    #[test]
    fn hook_lifecycle_start_running_waiting_end() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let saved = std::env::var("AOIDE_STAGE_DIR").ok();
        let stage = unique_stage("sess-hook");
        std::env::set_var("AOIDE_STAGE_DIR", &stage);

        // SessionStart registers the session (agent claude, cwd from payload).
        let out = hook_from_str(
            r#"{ "session_id": "h1", "hook_event_name": "SessionStart", "cwd": "/proj", "extra": 9 }"#,
        );
        assert_eq!(out.status, aoide_protocol::output::Status::Ok);
        let s: SessionsFile = load_stage(&sessions_path()).unwrap();
        assert_eq!(s.sessions.len(), 1);
        assert_eq!(s.sessions[0].agent, "claude");
        assert_eq!(s.sessions[0].cwd, "/proj");

        // A FRESH registration is at rest and cold: `idle`, never `stopped`.
        assert_eq!(s.sessions[0].state, "idle");

        // PreToolUse → working, Stop → stopped (latest hook phase wins). The
        // canonical live state now lands on sessions.json too (the widget file).
        hook_from_str(r#"{ "session_id": "h1", "hook_event_name": "PreToolUse" }"#);
        let s_working: SessionsFile = load_stage(&sessions_path()).unwrap();
        assert_eq!(s_working.sessions[0].state, "working");
        hook_from_str(r#"{ "session_id": "h1", "hook_event_name": "Stop" }"#);
        let (_, ss, hh) = load_inputs("test").unwrap();
        assert_eq!(merged_sessions(&ss.sessions, &hh.hooks)[0].state, "stopped");
        let s_stopped: SessionsFile = load_stage(&sessions_path()).unwrap();
        assert_eq!(s_stopped.sessions[0].state, "stopped");

        // A RESUME (SessionStart on the SAME id) folds that `stopped` back to
        // `idle` — resumed and not yet active — in BOTH files, so the merge agrees.
        hook_from_str(
            r#"{ "session_id": "h1", "hook_event_name": "SessionStart", "cwd": "/proj", "source": "resume" }"#,
        );
        let s_resumed: SessionsFile = load_stage(&sessions_path()).unwrap();
        assert_eq!(s_resumed.sessions.len(), 1, "a resume never duplicates");
        assert_eq!(s_resumed.sessions[0].state, "idle");
        let (_, ss_r, hh_r) = load_inputs("test").unwrap();
        assert_eq!(merged_sessions(&ss_r.sessions, &hh_r.hooks)[0].state, "idle");

        // A resume must still NOT reset a live turn: back to working, resume again.
        hook_from_str(r#"{ "session_id": "h1", "hook_event_name": "PreToolUse" }"#);
        hook_from_str(
            r#"{ "session_id": "h1", "hook_event_name": "SessionStart", "cwd": "/proj", "source": "resume" }"#,
        );
        let s_live: SessionsFile = load_stage(&sessions_path()).unwrap();
        assert_eq!(s_live.sessions[0].state, "working");
        hook_from_str(r#"{ "session_id": "h1", "hook_event_name": "Stop" }"#);

        // SessionEnd → done in both files.
        hook_from_str(r#"{ "session_id": "h1", "hook_event_name": "SessionEnd" }"#);
        let s2: SessionsFile = load_stage(&sessions_path()).unwrap();
        assert_eq!(s2.sessions[0].state, "done");
        let h2: HooksFile = load_stage(&hooks_path()).unwrap();
        assert_eq!(h2.hooks.iter().find(|h| h.session_id == "h1").unwrap().phase, "done");

        match saved {
            Some(v) => std::env::set_var("AOIDE_STAGE_DIR", v),
            None => std::env::remove_var("AOIDE_STAGE_DIR"),
        }
        let _ = std::fs::remove_dir_all(&stage);
    }
    /// A path, ESCAPED for embedding inside a hand-built JSON string literal.
    /// A Windows path carries `\`, and `format!`-ing it raw into a `r#"…
    /// "cwd": "{}" …"#` template makes the payload invalid JSON there (measured:
    /// the hook answers `no-op (empty-or-malformed-stdin)`, and a transcript
    /// refresh resolves no model at all) — the same fixture defect the eidolon
    /// presence files carried. Every payload in this module goes through here.
    fn jp(p: &std::path::Path) -> String {
        p.display().to_string().replace('\\', r"\\")
    }

    #[test]
    fn check_lane_note_flows_from_a_configured_verify_command_through_the_hook_outcome() {
        // Task #139: proves the WIRING — that `aoide_upkeep::checklane`'s note
        // actually reaches the `Outcome` `session hook` returns — not the
        // lane's own logic (covered exhaustively in `aoide-upkeep`'s own
        // tests). Isolates BOTH the conduct stage (`AOIDE_STAGE_DIR`, the
        // usual convention here) AND the config root (`AOIDE_ROOT`) — the
        // check lane reads `aoide_storage::config`, which every OTHER test in
        // this module never touches and must not start touching by accident.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["AOIDE_STAGE_DIR", "AOIDE_ROOT", "AOIDE_CONFIG", "AOIDE_SESSION_ID"]);
        std::env::remove_var("AOIDE_SESSION_ID");
        std::env::remove_var("AOIDE_CONFIG");
        let stage = unique_stage("check-lane-wiring-stage");
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        let config_root = unique_stage("check-lane-wiring-config");
        std::env::set_var("AOIDE_ROOT", &config_root);
        std::env::set_var("STRILLIX_ROOT", &config_root);
        // An always-failing command, spelled in BOTH hosts' shell language:
        // `sh -c "exit 1"` and `cmd /C "exit 1"` are the same verdict, where
        // the literal `false` is a POSIX program native Windows does not have
        // (the lane hands this string to `protocol::host_shell`).
        aoide_storage::config::set("upkeep.verifyCommand", "exit 1").unwrap();

        // A real git repo the lane can actually scan (unlike this file's other
        // hook tests, which use a fictional, nonexistent `cwd` since they
        // never exercise anything that reads the tree).
        let tree = unique_stage("check-lane-wiring-tree");
        let run_git = |args: &[&str]| {
            let status =
                std::process::Command::new("git").arg("-C").arg(&tree).args(args).status().unwrap();
            assert!(status.success(), "git {args:?} failed");
        };
        run_git(&["init", "-q"]);
        run_git(&["config", "user.email", "test@example.invalid"]);
        run_git(&["config", "user.name", "test"]);
        std::fs::write(tree.join("README.md"), "x\n").unwrap();
        run_git(&["add", "README.md"]);
        run_git(&["commit", "-q", "-m", "init"]);

        // SessionStart: the configured command is `false`, so the baseline is
        // red — the Outcome's own message carries the note, joined onto
        // whatever `do_session_start` already said.
        let out = hook_from_str(&format!(
            r#"{{ "session_id": "wire1", "hook_event_name": "SessionStart", "cwd": "{}" }}"#,
            jp(&tree)
        ));
        assert_eq!(out.status, aoide_protocol::output::Status::Ok);
        assert!(out.message.contains("already red"), "{}", out.message);
        assert!(out.message.contains("inherited"), "{}", out.message);
        let data = out.data.unwrap();
        assert!(
            data["checkLane"].as_str().unwrap().contains("already red"),
            "{data}"
        );

        // Stop: silent to the harness UNCONDITIONALLY now — even with nothing
        // changed since the baseline, `on_stop` never assigns `lane_note`
        // (task #139 phase 2), so the message and `checkLane` read exactly
        // as they would with the lane off.
        let out2 = hook_from_str(&format!(
            r#"{{ "session_id": "wire1", "hook_event_name": "Stop", "cwd": "{}" }}"#,
            jp(&tree)
        ));
        assert!(!out2.message.contains("check lane"), "{}", out2.message);
        assert!(out2.data.unwrap()["checkLane"].is_null());

        let _ = std::fs::remove_dir_all(&stage);
        let _ = std::fs::remove_dir_all(&config_root);
        let _ = std::fs::remove_dir_all(&tree);
    }
    #[test]
    fn check_lane_delta_at_stop_stays_silent_until_the_next_prompt_delivers_it_once() {
        // Task #139 phase 2: the delivery sequence itself. `Stop` computes a
        // REAL delta (a fresh untracked `.nix` file) and must stay silent to
        // the harness regardless — the note only surfaces at the next
        // `UserPromptSubmit`, and only once.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["AOIDE_STAGE_DIR", "AOIDE_ROOT", "AOIDE_CONFIG", "AOIDE_SESSION_ID"]);
        std::env::remove_var("AOIDE_SESSION_ID");
        std::env::remove_var("AOIDE_CONFIG");
        let stage = unique_stage("check-lane-delivery-stage");
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        let config_root = unique_stage("check-lane-delivery-config");
        std::env::set_var("AOIDE_ROOT", &config_root);
        std::env::set_var("STRILLIX_ROOT", &config_root);
        // A GREEN baseline, spelled in BOTH hosts' shell language: the POSIX
        // `true` builtin does not exist as a program on native Windows, where
        // `cmd /C true` exits 1 — which reads as an already-RED verify command
        // and makes a settled start speak when this test asserts it stays
        // silent. `exit 0` is the same verdict under `sh -c` and `cmd /C`.
        aoide_storage::config::set("upkeep.verifyCommand", "exit 0").unwrap();

        let tree = unique_stage("check-lane-delivery-tree");
        let run_git = |args: &[&str]| {
            let status =
                std::process::Command::new("git").arg("-C").arg(&tree).args(args).status().unwrap();
            assert!(status.success(), "git {args:?} failed");
        };
        run_git(&["init", "-q"]);
        run_git(&["config", "user.email", "test@example.invalid"]);
        run_git(&["config", "user.name", "test"]);
        std::fs::write(tree.join("README.md"), "x\n").unwrap();
        run_git(&["add", "README.md"]);
        run_git(&["commit", "-q", "-m", "init"]);

        // Settled start: green baseline, nothing to flag.
        let start = hook_from_str(&format!(
            r#"{{ "session_id": "wire2", "hook_event_name": "SessionStart", "cwd": "{}" }}"#,
            jp(&tree)
        ));
        assert!(!start.message.contains("check lane"), "{}", start.message);

        // A prompt with nothing pending: silent.
        let prompt_silent = hook_from_str(
            r#"{ "session_id": "wire2", "hook_event_name": "UserPromptSubmit", "user_prompt": "go" }"#,
        );
        assert!(!prompt_silent.message.contains("check lane"), "{}", prompt_silent.message);

        // The agent drops a fresh, untracked `.nix` file mid-turn.
        std::fs::write(tree.join("new-module.nix"), "{ }\n").unwrap();

        // Stop: computes the delta but stays silent to the harness — no
        // `check lane` text, no `checkLane` data.
        let stop = hook_from_str(&format!(
            r#"{{ "session_id": "wire2", "hook_event_name": "Stop", "cwd": "{}" }}"#,
            jp(&tree)
        ));
        assert!(!stop.message.contains("check lane"), "{}", stop.message);
        assert!(stop.data.unwrap()["checkLane"].is_null());

        // The NEXT prompt drains it — the Outcome's own message carries the
        // note, naming the file, and `checkLane` carries it separately.
        let delivered = hook_from_str(
            r#"{ "session_id": "wire2", "hook_event_name": "UserPromptSubmit", "user_prompt": "continue" }"#,
        );
        assert!(delivered.message.contains("new-module.nix"), "{}", delivered.message);
        let data = delivered.data.unwrap();
        assert!(
            data["checkLane"].as_str().unwrap().contains("new-module.nix"),
            "{data}"
        );

        // A further prompt with nothing new pending: silent — drained exactly
        // once, never re-delivered.
        let prompt_again = hook_from_str(
            r#"{ "session_id": "wire2", "hook_event_name": "UserPromptSubmit", "user_prompt": "once more" }"#,
        );
        assert!(!prompt_again.message.contains("check lane"), "{}", prompt_again.message);

        let _ = std::fs::remove_dir_all(&stage);
        let _ = std::fs::remove_dir_all(&config_root);
        let _ = std::fs::remove_dir_all(&tree);
    }
    #[test]
    fn a_mid_turn_session_start_runs_no_lane_and_writes_no_baseline() {
        // Task #139 phase 2: the settled/mid-turn split. A `SessionStart`
        // firing while the stored phase is `working` (an auto-compact
        // mid-turn) must not touch the baseline file at all — proven here by
        // flipping the configured verify command between the settled start
        // and the mid-turn one: if the mid-turn arm ran the lane fresh, the
        // flip would flow straight into a different message and a rewritten
        // file. Neither happens.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["AOIDE_STAGE_DIR", "AOIDE_ROOT", "AOIDE_CONFIG", "AOIDE_SESSION_ID"]);
        std::env::remove_var("AOIDE_SESSION_ID");
        std::env::remove_var("AOIDE_CONFIG");
        let stage = unique_stage("check-lane-midturn-stage");
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        let config_root = unique_stage("check-lane-midturn-config");
        std::env::set_var("AOIDE_ROOT", &config_root);
        std::env::set_var("STRILLIX_ROOT", &config_root);
        // An always-failing command, spelled in BOTH hosts' shell language:
        // `sh -c "exit 1"` and `cmd /C "exit 1"` are the same verdict, where
        // the literal `false` is a POSIX program native Windows does not have
        // (the lane hands this string to `protocol::host_shell`).
        aoide_storage::config::set("upkeep.verifyCommand", "exit 1").unwrap();

        let tree = unique_stage("check-lane-midturn-tree");
        std::fs::create_dir_all(&tree).unwrap();

        // Settled start: baseline is red, flagged and inherited.
        let start = hook_from_str(&format!(
            r#"{{ "session_id": "wire3", "hook_event_name": "SessionStart", "cwd": "{}" }}"#,
            jp(&tree)
        ));
        assert!(start.message.contains("already red"), "{}", start.message);

        // A real prompt moves the stored phase to `working` — a turn is now
        // in flight (this also drains the empty pending note; a no-op).
        hook_from_str(
            r#"{ "session_id": "wire3", "hook_event_name": "UserPromptSubmit", "user_prompt": "go" }"#,
        );

        let lane_file = aoide_storage::fs::state_dir().join("checklane").join("wire3.json");
        let bytes_before = std::fs::read(&lane_file).unwrap();

        // Flip the command green — a fresh lane run would see this and go
        // quiet; the recorded baseline must not.
        // A GREEN baseline, spelled in BOTH hosts' shell language: the POSIX
        // `true` builtin does not exist as a program on native Windows, where
        // `cmd /C true` exits 1 — which reads as an already-RED verify command
        // and makes a settled start speak when this test asserts it stays
        // silent. `exit 0` is the same verdict under `sh -c` and `cmd /C`.
        aoide_storage::config::set("upkeep.verifyCommand", "exit 0").unwrap();

        // An auto-compact fires SessionStart mid-turn (stored phase is still
        // `working`).
        let midturn = hook_from_str(&format!(
            r#"{{ "session_id": "wire3", "hook_event_name": "SessionStart", "cwd": "{}" }}"#,
            jp(&tree)
        ));
        assert!(
            midturn.message.contains("already red"),
            "mid-turn must replay the STORED (red) baseline, not a fresh (now-green) run: {}",
            midturn.message
        );

        let bytes_after = std::fs::read(&lane_file).unwrap();
        assert_eq!(
            bytes_before, bytes_after,
            "a mid-turn SessionStart must not write the baseline file at all"
        );

        let _ = std::fs::remove_dir_all(&stage);
        let _ = std::fs::remove_dir_all(&config_root);
        let _ = std::fs::remove_dir_all(&tree);
    }
    #[test]
    fn hook_notification_blocks_and_the_clearing_set_lifts_it() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let saved = std::env::var("AOIDE_STAGE_DIR").ok();
        let stage = unique_stage("sess-blocked");
        std::env::set_var("AOIDE_STAGE_DIR", &stage);

        let live_phase = |id: &str| -> String {
            let h: HooksFile = load_stage(&hooks_path()).unwrap();
            h.hooks
                .iter()
                .find(|r| r.session_id == id)
                .map(|r| r.phase.clone())
                .unwrap_or_default()
        };

        // Register, then drive to a live turn.
        hook_from_str(r#"{ "session_id": "b1", "hook_event_name": "SessionStart", "cwd": "/p" }"#);
        hook_from_str(r#"{ "session_id": "b1", "hook_event_name": "PreToolUse" }"#);
        assert_eq!(live_phase("b1"), "working");

        // A permission Notification → awaiting, unconditionally.
        hook_from_str(
            r#"{ "session_id": "b1", "hook_event_name": "Notification",
                 "message": "Claude needs your permission to use Bash" }"#,
        );
        assert_eq!(live_phase("b1"), "awaiting");

        // PostToolUse (the approval → tool-ran edge) lifts the fermata → working.
        hook_from_str(r#"{ "session_id": "b1", "hook_event_name": "PostToolUse" }"#);
        assert_eq!(live_phase("b1"), "working");

        // The ambiguous idle ping, mid-turn (working), is a real mid-turn
        // question → awaiting.
        hook_from_str(
            r#"{ "session_id": "b1", "hook_event_name": "Notification",
                 "message": "Claude is waiting for your input" }"#,
        );
        assert_eq!(live_phase("b1"), "awaiting");

        // Stop settles the turn → stopped.
        hook_from_str(r#"{ "session_id": "b1", "hook_event_name": "Stop" }"#);
        assert_eq!(live_phase("b1"), "stopped");

        // The SAME idle ping on a SETTLED (stopped) session is a no-op — the ~60s
        // heartbeat must NOT flip a quietly-finished turn to awaiting.
        let out = hook_from_str(
            r#"{ "session_id": "b1", "hook_event_name": "Notification",
                 "message": "Claude is waiting for your input" }"#,
        );
        assert_eq!(out.status, aoide_protocol::output::Status::Ok);
        assert_eq!(live_phase("b1"), "stopped");

        // A garbage/absent-message Notification is an ok no-op (action:none), and
        // never touches the phase.
        let noop = hook_from_str(
            r#"{ "session_id": "b1", "hook_event_name": "Notification", "message": "hi" }"#,
        );
        assert_eq!(noop.data.unwrap()["action"], "none");
        assert_eq!(live_phase("b1"), "stopped");

        // awaiting flows through the merge opaquely as the node state.
        hook_from_str(
            r#"{ "session_id": "b1", "hook_event_name": "Notification",
                 "message": "permission needed" }"#,
        );
        let (_, ss, hh) = load_inputs("test").unwrap();
        assert_eq!(merged_sessions(&ss.sessions, &hh.hooks)[0].state, "awaiting");

        match saved {
            Some(v) => std::env::set_var("AOIDE_STAGE_DIR", v),
            None => std::env::remove_var("AOIDE_STAGE_DIR"),
        }
        let _ = std::fs::remove_dir_all(&stage);
    }
    #[test]
    fn first_user_prompt_names_the_session_set_once() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let saved = std::env::var("AOIDE_STAGE_DIR").ok();
        let stage = unique_stage("name");
        std::env::set_var("AOIDE_STAGE_DIR", &stage);

        hook_from_str(r#"{ "session_id": "n1", "hook_event_name": "SessionStart", "cwd": "/p" }"#);
        // First prompt names the session.
        hook_from_str(
            r#"{ "session_id": "n1", "hook_event_name": "UserPromptSubmit",
                 "prompt": "fix the flaky auth test\nand rerun CI" }"#,
        );
        let s: SessionsFile = load_stage(&sessions_path()).unwrap();
        assert_eq!(s.sessions[0].title.as_deref(), Some("fix the flaky auth test"));

        // A LATER prompt must NOT rename it (set-once).
        hook_from_str(
            r#"{ "session_id": "n1", "hook_event_name": "UserPromptSubmit",
                 "prompt": "now do something else entirely" }"#,
        );
        let s2: SessionsFile = load_stage(&sessions_path()).unwrap();
        assert_eq!(
            s2.sessions[0].title.as_deref(),
            Some("fix the flaky auth test"),
            "the first prompt names the session; later prompts don't rename it"
        );

        match saved {
            Some(v) => std::env::set_var("AOIDE_STAGE_DIR", v),
            None => std::env::remove_var("AOIDE_STAGE_DIR"),
        }
        let _ = std::fs::remove_dir_all(&stage);
    }
    #[test]
    fn subagent_task_builds_nests_and_collapses_the_tree() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let saved = std::env::var("AOIDE_STAGE_DIR").ok();
        let stage = unique_stage("subagent");
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        let load = || -> SessionsFile { load_stage(&sessions_path()).unwrap() };
        let find = |ss: &SessionsFile, id: &str| ss.sessions.iter().find(|s| s.session_id == id).cloned();

        // A claude session runs, then spawns a Task sub-agent.
        hook_from_str(r#"{ "session_id": "a", "hook_event_name": "SessionStart", "cwd": "/p" }"#);
        hook_from_str(
            r#"{ "session_id": "a", "hook_event_name": "UserPromptSubmit", "prompt": "audit the repo" }"#,
        );
        hook_from_str(
            r#"{ "session_id": "a", "hook_event_name": "PreToolUse", "tool_name": "Task",
                 "tool_use_id": "t1",
                 "tool_input": { "description": "map the bridge", "subagent_type": "Explore" } }"#,
        );
        let ss = load();
        let sub = find(&ss, "sub:t1").expect("the Task sub-node is created");
        assert_eq!(sub.parent_session_id.as_deref(), Some("a"));
        assert_eq!(sub.kind.as_deref(), Some("subagent"));
        assert_eq!(sub.state, "working");
        assert_eq!(sub.title.as_deref(), Some("map the bridge"));
        assert_eq!(sub.agent, "Explore");
        // The parent's activity reflects what its child is doing.
        assert_eq!(find(&ss, "a").unwrap().activity.as_deref(), Some("map the bridge"));

        // A tool fired INSIDE the sub-agent routes to the sub-node, not the session.
        hook_from_str(
            r#"{ "session_id": "a", "hook_event_name": "PreToolUse", "tool_name": "Grep",
                 "parent_tool_use_id": "t1" }"#,
        );
        assert_eq!(find(&load(), "sub:t1").unwrap().activity.as_deref(), Some("Grep"));

        // The Task returns → the sub-node is removed (the tree collapses).
        hook_from_str(
            r#"{ "session_id": "a", "hook_event_name": "PostToolUse", "tool_name": "Task",
                 "tool_use_id": "t1" }"#,
        );
        assert!(
            find(&load(), "sub:t1").is_none(),
            "the sub-node is removed when its Task returns"
        );

        // SessionEnd cascades: a still-open sub-node is cleaned with its session.
        hook_from_str(
            r#"{ "session_id": "a", "hook_event_name": "PreToolUse", "tool_name": "Task",
                 "tool_use_id": "t2", "tool_input": { "subagent_type": "Plan" } }"#,
        );
        assert!(find(&load(), "sub:t2").is_some());
        hook_from_str(r#"{ "session_id": "a", "hook_event_name": "SessionEnd" }"#);
        let end = load();
        assert!(
            find(&end, "sub:t2").is_none(),
            "SessionEnd removes the sub-agent subtree"
        );
        assert_eq!(find(&end, "a").unwrap().state, "done");

        // The `Agent` tool (this harness's dispatch name) drives the tree the
        // same way `Task` does: spawn a sub-node on PreToolUse, collapse it on
        // PostToolUse — identical tool_input field names.
        hook_from_str(r#"{ "session_id": "b", "hook_event_name": "SessionStart", "cwd": "/p" }"#);
        hook_from_str(
            r#"{ "session_id": "b", "hook_event_name": "PreToolUse", "tool_name": "Agent",
                 "tool_use_id": "g1",
                 "tool_input": { "description": "map the bridge", "subagent_type": "Explore" } }"#,
        );
        let ss = load();
        let sub = find(&ss, "sub:g1").expect("the Agent sub-node is created");
        assert_eq!(sub.parent_session_id.as_deref(), Some("b"));
        assert_eq!(sub.kind.as_deref(), Some("subagent"));
        assert_eq!(sub.state, "working");
        assert_eq!(sub.title.as_deref(), Some("map the bridge"));
        assert_eq!(sub.agent, "Explore");
        assert_eq!(find(&ss, "b").unwrap().activity.as_deref(), Some("map the bridge"));
        hook_from_str(
            r#"{ "session_id": "b", "hook_event_name": "PostToolUse", "tool_name": "Agent",
                 "tool_use_id": "g1" }"#,
        );
        assert!(
            find(&load(), "sub:g1").is_none(),
            "the sub-node is removed when its Agent dispatch returns"
        );

        match saved {
            Some(v) => std::env::set_var("AOIDE_STAGE_DIR", v),
            None => std::env::remove_var("AOIDE_STAGE_DIR"),
        }
        let _ = std::fs::remove_dir_all(&stage);
    }
    #[test]
    fn async_agent_dispatch_survives_launch_and_dies_on_subagent_stop() {
        // The live-captured async `Agent` lifecycle (the reason the earlier fix
        // did nothing on the box): PreToolUse spawns `sub:<tool_use_id>`, but the
        // Agent's PostToolUse fires ~4ms later at LAUNCH (isAsync), NOT at
        // completion — so it must NOT tear the node down. It re-keys the node to
        // `sub:<agentId>`, and only the much-later SubagentStop (agent_id only)
        // ends it.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let saved = std::env::var("AOIDE_STAGE_DIR").ok();
        let stage = unique_stage("async-agent");
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        let load = || -> SessionsFile { load_stage(&sessions_path()).unwrap() };
        let find = |ss: &SessionsFile, id: &str| ss.sessions.iter().find(|s| s.session_id == id).cloned();

        hook_from_str(r#"{ "session_id": "a", "hook_event_name": "SessionStart", "cwd": "/p" }"#);

        // 1) PreToolUse → the node is born under the tool_use_id.
        hook_from_str(
            r#"{ "session_id": "a", "hook_event_name": "PreToolUse", "tool_name": "Agent",
                 "tool_use_id": "toolu_X",
                 "tool_input": { "description": "diagnostic probe", "subagent_type": "general-purpose" } }"#,
        );
        let sub = find(&load(), "sub:toolu_X").expect("PreToolUse spawns the node under tool_use_id");
        assert_eq!(sub.parent_session_id.as_deref(), Some("a"));
        assert_eq!(sub.title.as_deref(), Some("diagnostic probe"));

        // 2) SubagentStart (agent_id only, fires BEFORE PostToolUse) is enrich-only:
        // the re-key has not landed, so it is a harmless no-op — it must NOT create
        // a second, bare `sub:<agentId>` node.
        hook_from_str(
            r#"{ "session_id": "a", "hook_event_name": "SubagentStart",
                 "agent_id": "agentX", "agent_type": "general-purpose" }"#,
        );
        assert!(
            find(&load(), "sub:agentX").is_none(),
            "SubagentStart must not create a node before the re-key lands"
        );
        assert!(find(&load(), "sub:toolu_X").is_some(), "the original node still stands");

        // 3) PostToolUse (isAsync) re-keys in place: same node, new id, every field
        // preserved. It must NOT be removed (the ~4ms teardown bug).
        hook_from_str(
            r#"{ "session_id": "a", "hook_event_name": "PostToolUse", "tool_name": "Agent",
                 "tool_use_id": "toolu_X",
                 "tool_response": { "isAsync": true, "status": "async_launched", "agentId": "agentX" } }"#,
        );
        let ss = load();
        assert!(
            find(&ss, "sub:toolu_X").is_none(),
            "the tool_use_id key is gone (renamed, not removed)"
        );
        let renamed = find(&ss, "sub:agentX").expect("the node is now reachable by agent_id");
        assert_eq!(renamed.parent_session_id.as_deref(), Some("a"), "parent preserved");
        assert_eq!(renamed.title.as_deref(), Some("diagnostic probe"), "title preserved");
        assert_eq!(renamed.kind.as_deref(), Some("subagent"), "kind preserved");
        assert_eq!(renamed.state, "working", "state preserved (NOT torn down)");

        // 4) A late SubagentStart on the re-keyed node just confirms it (no dup).
        hook_from_str(
            r#"{ "session_id": "a", "hook_event_name": "SubagentStart",
                 "agent_id": "agentX", "agent_type": "general-purpose" }"#,
        );
        assert_eq!(
            load().sessions.iter().filter(|s| s.session_id == "sub:agentX").count(),
            1,
            "the confirming SubagentStart never duplicates the node"
        );

        // 5) SubagentStop (agent_id only, the REAL completion) closes the node.
        hook_from_str(
            r#"{ "session_id": "a", "hook_event_name": "SubagentStop", "agent_id": "agentX" }"#,
        );
        assert!(
            find(&load(), "sub:agentX").is_none(),
            "SubagentStop ends the re-keyed node — the tree collapses at real completion"
        );

        match saved {
            Some(v) => std::env::set_var("AOIDE_STAGE_DIR", v),
            None => std::env::remove_var("AOIDE_STAGE_DIR"),
        }
        let _ = std::fs::remove_dir_all(&stage);
    }
    #[test]
    fn two_concurrent_async_agents_never_cross_attribute() {
        // Two Agent dispatches in ONE turn (parallel). They share a prompt_id, so
        // it is NOT a reliable correlator — the tool_use_id ↔ agent_id link is
        // established per-dispatch by each call's OWN PostToolUse. Prove each node
        // re-keys to its own agent_id with zero cross-contamination, and each
        // SubagentStop ends only its own node.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let saved = std::env::var("AOIDE_STAGE_DIR").ok();
        let stage = unique_stage("async-concurrent");
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        let load = || -> SessionsFile { load_stage(&sessions_path()).unwrap() };
        let find = |ss: &SessionsFile, id: &str| ss.sessions.iter().find(|s| s.session_id == id).cloned();

        hook_from_str(r#"{ "session_id": "a", "hook_event_name": "SessionStart", "cwd": "/p" }"#);

        // Both PreToolUse events (same prompt_id, distinct tool_use_ids).
        hook_from_str(
            r#"{ "session_id": "a", "hook_event_name": "PreToolUse", "tool_name": "Agent",
                 "tool_use_id": "tuidA", "prompt_id": "P",
                 "tool_input": { "description": "task A", "subagent_type": "Explore" } }"#,
        );
        hook_from_str(
            r#"{ "session_id": "a", "hook_event_name": "PreToolUse", "tool_name": "Agent",
                 "tool_use_id": "tuidB", "prompt_id": "P",
                 "tool_input": { "description": "task B", "subagent_type": "Plan" } }"#,
        );
        assert!(find(&load(), "sub:tuidA").is_some());
        assert!(find(&load(), "sub:tuidB").is_some());

        // Each PostToolUse pairs its OWN tool_use_id with its OWN agentId. Deliver
        // them interleaved with the SubagentStarts to stress the ordering.
        hook_from_str(
            r#"{ "session_id": "a", "hook_event_name": "SubagentStart",
                 "agent_id": "aidA", "agent_type": "Explore" }"#,
        );
        hook_from_str(
            r#"{ "session_id": "a", "hook_event_name": "PostToolUse", "tool_name": "Agent",
                 "tool_use_id": "tuidB",
                 "tool_response": { "isAsync": true, "agentId": "aidB" } }"#,
        );
        hook_from_str(
            r#"{ "session_id": "a", "hook_event_name": "PostToolUse", "tool_name": "Agent",
                 "tool_use_id": "tuidA",
                 "tool_response": { "isAsync": true, "agentId": "aidA" } }"#,
        );

        // Each node re-keyed to ITS OWN agent_id, carrying ITS OWN title — no swap.
        let ss = load();
        assert!(find(&ss, "sub:tuidA").is_none() && find(&ss, "sub:tuidB").is_none());
        let a = find(&ss, "sub:aidA").expect("dispatch A reachable by aidA");
        let b = find(&ss, "sub:aidB").expect("dispatch B reachable by aidB");
        assert_eq!(a.title.as_deref(), Some("task A"), "A kept its own title");
        assert_eq!(b.title.as_deref(), Some("task B"), "B kept its own title");
        assert_eq!(a.agent, "Explore");
        assert_eq!(b.agent, "Plan");

        // SubagentStop for A ends ONLY A; B survives until its own stop.
        hook_from_str(
            r#"{ "session_id": "a", "hook_event_name": "SubagentStop", "agent_id": "aidA" }"#,
        );
        let ss = load();
        assert!(find(&ss, "sub:aidA").is_none(), "A's stop removes A");
        assert!(find(&ss, "sub:aidB").is_some(), "B is untouched by A's stop");
        hook_from_str(
            r#"{ "session_id": "a", "hook_event_name": "SubagentStop", "agent_id": "aidB" }"#,
        );
        assert!(find(&load(), "sub:aidB").is_none(), "B's stop removes B");

        match saved {
            Some(v) => std::env::set_var("AOIDE_STAGE_DIR", v),
            None => std::env::remove_var("AOIDE_STAGE_DIR"),
        }
        let _ = std::fs::remove_dir_all(&stage);
    }
    #[test]
    fn kimi_hook_lifecycle_start_prompt_permission_end() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let saved = std::env::var("AOIDE_STAGE_DIR").ok();
        let stage = unique_stage("kimi-hook");
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        let kimi = agent_profile("kimi").unwrap();
        let live_state = || -> String {
            let s: SessionsFile = load_stage(&sessions_path()).unwrap();
            s.sessions[0].state.clone()
        };

        // SessionStart registers the session — agent recorded as kimi.
        let out = hook_for_profile(
            kimi,
            r#"{ "session_id": "k1", "hook_event_name": "SessionStart", "cwd": "/proj" }"#,
        );
        assert_eq!(out.status, aoide_protocol::output::Status::Ok);
        let s: SessionsFile = load_stage(&sessions_path()).unwrap();
        assert_eq!(s.sessions.len(), 1);
        assert_eq!(s.sessions[0].agent, "kimi");
        assert_eq!(s.sessions[0].cwd, "/proj");
        assert_eq!(s.sessions[0].state, "idle");

        // UserPromptSubmit → working.
        hook_for_profile(
            kimi,
            r#"{ "session_id": "k1", "hook_event_name": "UserPromptSubmit", "user_prompt": "do the thing" }"#,
        );
        assert_eq!(live_state(), "working");

        // PermissionRequest → awaiting (kimi's dedicated needs-input event).
        hook_for_profile(kimi, r#"{ "session_id": "k1", "hook_event_name": "PermissionRequest" }"#);
        assert_eq!(live_state(), "awaiting");

        // Kimi-only observational events are ok no-ops that never move the phase.
        for evt in ["Interrupt", "PreCompact", "PostCompact", "PermissionResult", "StopFailure", "PostToolUseFailure"] {
            let out = hook_for_profile(
                kimi,
                &format!(r#"{{ "session_id": "k1", "hook_event_name": "{evt}" }}"#),
            );
            assert_eq!(out.status, aoide_protocol::output::Status::Ok, "event: {evt}");
            assert_eq!(out.data.unwrap()["action"], "none", "event: {evt}");
        }
        assert_eq!(live_state(), "awaiting", "observational events never move the phase");

        // A kimi Notification carries background-task status, NOT a permission
        // prompt — no vocab, no awaiting.
        let out = hook_for_profile(
            kimi,
            r#"{ "session_id": "k1", "hook_event_name": "Notification", "notification_type": "task.completed" }"#,
        );
        assert_eq!(out.data.unwrap()["action"], "none");
        assert_eq!(live_state(), "awaiting");

        // Stop settles the turn; SessionEnd ends the session.
        hook_for_profile(kimi, r#"{ "session_id": "k1", "hook_event_name": "Stop" }"#);
        assert_eq!(live_state(), "stopped");
        hook_for_profile(kimi, r#"{ "session_id": "k1", "hook_event_name": "SessionEnd" }"#);
        assert_eq!(live_state(), "done");

        match saved {
            Some(v) => std::env::set_var("AOIDE_STAGE_DIR", v),
            None => std::env::remove_var("AOIDE_STAGE_DIR"),
        }
        let _ = std::fs::remove_dir_all(&stage);
    }
    #[test]
    fn kimi_hook_normalizes_native_fields_and_drives_the_subagent_lifecycle() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let saved = std::env::var("AOIDE_STAGE_DIR").ok();
        let stage = unique_stage("kimi-norm");
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        let kimi = agent_profile("kimi").unwrap();
        let load = || -> SessionsFile { load_stage(&sessions_path()).unwrap() };
        let find = |ss: &SessionsFile, id: &str| ss.sessions.iter().find(|s| s.session_id == id).cloned();

        hook_for_profile(kimi, r#"{ "session_id": "k1", "hook_event_name": "SessionStart", "cwd": "/p" }"#);

        // UserPromptSubmit with kimi's content-block ARRAY names the session
        // (set-once) and moves it to working.
        hook_for_profile(
            kimi,
            r#"{ "session_id": "k1", "hook_event_name": "UserPromptSubmit",
                 "prompt": [{"type":"text","text":"fix the flaky auth test"}] }"#,
        );
        let s = load();
        assert_eq!(s.sessions[0].title.as_deref(), Some("fix the flaky auth test"));
        assert_eq!(s.sessions[0].state, "working");
        hook_for_profile(
            kimi,
            r#"{ "session_id": "k1", "hook_event_name": "UserPromptSubmit",
                 "prompt": [{"type":"text","text":"renamed? no"}] }"#,
        );
        assert_eq!(
            load().sessions[0].title.as_deref(),
            Some("fix the flaky auth test"),
            "set-once survives normalization"
        );

        // PreToolUse(Agent) with kimi's tool_call_id spawns the child node —
        // this is kimi's ONLY sub-spawn path (its SubagentStart carries no ids).
        hook_for_profile(
            kimi,
            r#"{ "session_id": "k1", "hook_event_name": "PreToolUse",
                 "tool_name": "Agent", "tool_call_id": "tool_VvbM0",
                 "tool_input": { "description": "probe the repo", "prompt": "…" } }"#,
        );
        let s = load();
        let sub = find(&s, "sub:tool_VvbM0").expect("PreToolUse(Agent) spawns sub:<tool_call_id>");
        assert_eq!(sub.title.as_deref(), Some("probe the repo"));

        // Kimi's SubagentStart (agent_name only, no tool/agent id) is an ok
        // no-op: it must neither error nor mint a second node.
        let out = hook_for_profile(
            kimi,
            r#"{ "session_id": "k1", "hook_event_name": "SubagentStart",
                 "agent_name": "coder", "prompt": "do the child thing" }"#,
        );
        assert_eq!(out.status, aoide_protocol::output::Status::Ok);
        assert_eq!(out.data.unwrap()["action"], "none");
        assert_eq!(
            load().sessions.iter().filter(|x| x.session_id.starts_with("sub:")).count(),
            1,
            "no id-less SubagentStart duplicate"
        );

        // PostToolUse(Agent) closes the node: kimi's Agent is SYNCHRONOUS
        // (status: completed in tool_output) and 0.31.1's SubagentStop is
        // unreliable/never fired — the tool boundary IS the close path.
        hook_for_profile(
            kimi,
            r#"{ "session_id": "k1", "hook_event_name": "PostToolUse",
                 "tool_name": "Agent", "tool_call_id": "tool_VvbM0",
                 "tool_input": { "description": "probe the repo", "prompt": "…" },
                 "tool_output": "agent_id: agent-0\nstatus: completed\n\n[summary]\ndone" }"#,
        );
        assert!(find(&load(), "sub:tool_VvbM0").is_none(), "PostToolUse(Agent) closed the sub node");
        assert_eq!(load().sessions[0].state, "working", "the parent's turn runs on");

        match saved {
            Some(v) => std::env::set_var("AOIDE_STAGE_DIR", v),
            None => std::env::remove_var("AOIDE_STAGE_DIR"),
        }
        let _ = std::fs::remove_dir_all(&stage);
    }
    #[test]
    fn pi_hook_lifecycle_start_prompt_tools_stop_end() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let saved = std::env::var("AOIDE_STAGE_DIR").ok();
        let stage = unique_stage("pi-hook");
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        let pi = agent_profile("pi").unwrap();
        let live_state = || -> String {
            let s: SessionsFile = load_stage(&sessions_path()).unwrap();
            s.sessions[0].state.clone()
        };

        // SessionStart registers the session — agent recorded as pi, idle.
        let out = hook_for_profile(
            pi,
            r#"{ "session_id": "p1", "hook_event_name": "SessionStart", "cwd": "/proj" }"#,
        );
        assert_eq!(out.status, aoide_protocol::output::Status::Ok);
        let s: SessionsFile = load_stage(&sessions_path()).unwrap();
        assert_eq!(s.sessions.len(), 1);
        assert_eq!(s.sessions[0].agent, "pi");
        assert_eq!(s.sessions[0].cwd, "/proj");
        assert_eq!(s.sessions[0].state, "idle");

        // UserPromptSubmit names the session (set-once) and → working.
        hook_for_profile(
            pi,
            r#"{ "session_id": "p1", "hook_event_name": "UserPromptSubmit", "user_prompt": "do the thing" }"#,
        );
        assert_eq!(live_state(), "working");
        assert_eq!(
            load_stage::<SessionsFile>(&sessions_path()).unwrap().sessions[0].title.as_deref(),
            Some("do the thing")
        );

        // PreToolUse sets the tool as activity; PostToolUse clears it — with
        // pi's empty subagent_tools, no sub-node is ever spawned.
        hook_for_profile(
            pi,
            r#"{ "session_id": "p1", "hook_event_name": "PreToolUse", "tool_name": "bash", "tool_use_id": "call_1" }"#,
        );
        let s: SessionsFile = load_stage(&sessions_path()).unwrap();
        assert_eq!(s.sessions[0].activity.as_deref(), Some("bash"));
        assert_eq!(
            s.sessions.iter().filter(|x| x.session_id.starts_with("sub:")).count(),
            0,
            "pi never spawns sub-nodes"
        );
        assert_eq!(live_state(), "working");
        hook_for_profile(
            pi,
            r#"{ "session_id": "p1", "hook_event_name": "PostToolUse", "tool_name": "bash", "tool_use_id": "call_1" }"#,
        );
        let s: SessionsFile = load_stage(&sessions_path()).unwrap();
        assert!(s.sessions[0].activity.is_none(), "activity cleared at the tool end");
        assert_eq!(live_state(), "working");

        // pi events with no pi vocabulary are ok no-ops (never an error).
        for evt in ["Notification", "SubagentStart", "SubagentStop", "PermissionRequest"] {
            let out = hook_for_profile(
                pi,
                &format!(r#"{{ "session_id": "p1", "hook_event_name": "{evt}" }}"#),
            );
            assert_eq!(out.status, aoide_protocol::output::Status::Ok, "event: {evt}");
            assert_eq!(out.data.unwrap()["action"], "none", "event: {evt}");
        }
        assert_eq!(live_state(), "working", "no-op events never move the phase");

        // Stop settles the turn; SessionEnd ends the session.
        hook_for_profile(pi, r#"{ "session_id": "p1", "hook_event_name": "Stop" }"#);
        assert_eq!(live_state(), "stopped");
        hook_for_profile(pi, r#"{ "session_id": "p1", "hook_event_name": "SessionEnd" }"#);
        assert_eq!(live_state(), "done");

        match saved {
            Some(v) => std::env::set_var("AOIDE_STAGE_DIR", v),
            None => std::env::remove_var("AOIDE_STAGE_DIR"),
        }
        let _ = std::fs::remove_dir_all(&stage);
    }
    /// A self-report is vouched by the hook's own ancestry alone: an ancestor is kept, and a pid
    /// outside that ancestry is refused. No compositor is asked.
    #[cfg(unix)]
    #[test]
    fn a_self_report_is_vouched_only_by_the_hooks_own_ancestry() {
        let me = std::process::id() as i32;
        let parent = pid_ancestry(me)[1];
        assert_eq!(vouched_payload_pid(&json!({ "pid": me }), Some(me)), Some(me as u32));
        assert_eq!(vouched_payload_pid(&json!({ "pid": parent }), Some(me)), Some(parent as u32));
        assert_eq!(vouched_payload_pid(&json!({ "pid": 2_000_000_000u32 }), Some(me)), None);
    }

    #[test]
    fn pi_payload_pid_anchors_liveness_to_the_agent_process() {
        // THE pi regression: the door's ancestry walk can only discover the
        // TERMINAL's owning pid, which outlives a pi killed inside a
        // still-open terminal — the record then carries no signal that dies
        // with the agent, and the reaper can never reap it. The pi extension
        // self-reports `process.pid`; the door must store THAT as the
        // session's pid (at Start AND as a refresh on any later hook), so the
        // reaper's /proc signal fires when the agent dies, terminal or not.
        // The pid is only taken when it names the hook process or one of its
        // ancestors (`vouched_payload_pid`): here the test process is the hook
        // and its parent stands in for the harness.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let saved = std::env::var("AOIDE_STAGE_DIR").ok();
        let stage = unique_stage("pi-pid");
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        let pi = agent_profile("pi").unwrap();

        // SessionStart with a self-reported pid: the record anchors on it (the
        // discovered terminal window is still stamped; the payload only
        // overrides the pid).
        let me = std::process::id();
        let harness = pid_ancestry(me as i32).get(1).copied().expect("a parent") as u32;
        hook_for_profile(
            pi,
            &format!(r#"{{ "session_id": "p9", "hook_event_name": "SessionStart", "cwd": "/proj", "pid": {harness} }}"#),
        );
        let s: SessionsFile = load_stage(&sessions_path()).unwrap();
        assert_eq!(s.sessions[0].pid, Some(harness));

        // Refresh: a record born with a terminal pid converges to the reported
        // pid on its next hook — the self-heal for pre-seam records, so a live
        // pi session becomes reapable without waiting for a fresh registration.
        // (A numeric-string pid is accepted too; pi's `process.pid` is a
        // number, this just pins the tolerant parse.)
        let mut f: SessionsFile = load_stage(&sessions_path()).unwrap();
        f.sessions.push(SessionRecord {
            session_id: "old".into(),
            agent: "pi".into(),
            state: "idle".into(),
            pid: Some(2_000_000_000),
            ..Default::default()
        });
        write_stage(&sessions_path(), &f).unwrap();
        hook_for_profile(
            pi,
            &format!(r#"{{ "session_id": "old", "hook_event_name": "UserPromptSubmit", "user_prompt": "hi", "pid": "{harness}" }}"#),
        );
        let s: SessionsFile = load_stage(&sessions_path()).unwrap();
        assert_eq!(
            s.sessions.iter().find(|x| x.session_id == "old").unwrap().pid,
            Some(harness)
        );

        // A payload WITHOUT pid (claude/kimi) never rewrites the stored pid.
        hook_for_profile(pi, r#"{ "session_id": "old", "hook_event_name": "Stop" }"#);
        let s: SessionsFile = load_stage(&sessions_path()).unwrap();
        assert_eq!(
            s.sessions.iter().find(|x| x.session_id == "old").unwrap().pid,
            Some(harness)
        );

        match saved {
            Some(v) => std::env::set_var("AOIDE_STAGE_DIR", v),
            None => std::env::remove_var("AOIDE_STAGE_DIR"),
        }
        let _ = std::fs::remove_dir_all(&stage);
    }
    /// The repoint attack, step 1 (pid-trust lane): a payload naming ANOTHER
    /// live process's pid must not move a live record's pid — even when that
    /// pid is a real ancestor of the hook — and a pid outside the hook's own
    /// ancestry is ignored outright, on a fresh registration too.
    #[test]
    fn a_hook_payload_cannot_repoint_a_live_records_pid() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let saved = std::env::var("AOIDE_STAGE_DIR").ok();
        let stage = unique_stage("hook-repoint");
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        let me = std::process::id();
        let parent = pid_ancestry(me as i32).get(1).copied().expect("a parent") as u32;
        let pid_of = |id: &str| {
            load_stage::<SessionsFile>(&sessions_path())
                .unwrap()
                .sessions
                .iter()
                .find(|s| s.session_id == id)
                .and_then(|s| s.pid)
        };
        let seed = |id: &str, pid: Option<u32>| {
            let mut f: SessionsFile = load_stage(&sessions_path()).unwrap_or_default();
            f.sessions.push(SessionRecord {
                session_id: id.into(),
                agent: "claude".into(),
                state: "idle".into(),
                pid,
                conductable: Some(true),
                seal: pid.map(|_| "seal".to_string()),
                sealed_issued_at: pid.map(|_| 1),
                ..Default::default()
            });
            write_stage(&sessions_path(), &f).unwrap();
        };

        // A live wrap `w` at `me`; the "attacker" payload names the parent.
        seed("w", Some(me));
        hook_from_str(&format!(
            r#"{{ "session_id": "w", "hook_event_name": "UserPromptSubmit", "pid": {parent} }}"#
        ));
        assert_eq!(pid_of("w"), Some(me), "a live pid never moves by payload");
        hook_from_str(&format!(
            r#"{{ "session_id": "w", "hook_event_name": "SessionStart", "cwd": "/p", "pid": {parent} }}"#
        ));
        assert_eq!(pid_of("w"), Some(me), "nor through the Start arm's upsert");

        // A payload pid outside the hook's ancestry is ignored: a fresh
        // registration falls back to discovery (none here), a pid-less record
        // stays pid-less.
        seed("loose", None);
        hook_from_str(
            r#"{ "session_id": "loose", "hook_event_name": "UserPromptSubmit", "pid": 2000000000 }"#,
        );
        assert_eq!(pid_of("loose"), None, "a pid the hook does not run under is ignored");
        hook_from_str(
            r#"{ "session_id": "fresh", "hook_event_name": "SessionStart", "cwd": "/p", "pid": 2000000000 }"#,
        );
        assert_ne!(pid_of("fresh"), Some(2_000_000_000), "nor taken at registration");

        // The legit fill: the same record, a pid the hook DOES run under.
        hook_from_str(&format!(
            r#"{{ "session_id": "loose", "hook_event_name": "UserPromptSubmit", "pid": {parent} }}"#
        ));
        assert_eq!(pid_of("loose"), Some(parent), "a pid-less record takes its harness pid");

        match saved {
            Some(v) => std::env::set_var("AOIDE_STAGE_DIR", v),
            None => std::env::remove_var("AOIDE_STAGE_DIR"),
        }
        let _ = std::fs::remove_dir_all(&stage);
    }
    /// The dead-wrap claim: kill a sealed conductable wrap's process, then hook
    /// with this process's own (vouched) pid. The pid does not move and the
    /// seal stays as it was, so nothing is left to re-seal over the claimant.
    #[test]
    fn a_dead_conducted_wrap_cannot_be_claimed_by_a_hook() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let saved = std::env::var("AOIDE_STAGE_DIR").ok();
        let stage = unique_stage("hook-dead-wrap");
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        let mut child = std::process::Command::new("sleep").arg("30").spawn().unwrap();
        let dead = child.id();
        child.kill().unwrap();
        child.wait().unwrap();
        let mut f: SessionsFile = load_stage(&sessions_path()).unwrap_or_default();
        f.sessions.push(SessionRecord {
            session_id: "w".into(),
            agent: "claude".into(),
            state: "idle".into(),
            pid: Some(dead),
            conductable: Some(true),
            seal: Some("seal".into()),
            sealed_issued_at: Some(1),
            ever_sealed: Some(true),
            ..Default::default()
        });
        write_stage(&sessions_path(), &f).unwrap();
        let me = std::process::id();
        for event in ["UserPromptSubmit", "SessionStart"] {
            hook_from_str(&format!(
                r#"{{ "session_id": "w", "hook_event_name": "{event}", "cwd": "/p", "pid": {me} }}"#
            ));
            let rec = load_stage::<SessionsFile>(&sessions_path())
                .unwrap()
                .sessions
                .into_iter()
                .find(|s| s.session_id == "w")
                .unwrap();
            assert_eq!(rec.pid, Some(dead), "{event}: a dead wrap's pid is not handed out");
            assert_eq!(rec.seal.as_deref(), Some("seal"), "{event}: the seal is untouched");
        }
        match saved {
            Some(v) => std::env::set_var("AOIDE_STAGE_DIR", v),
            None => std::env::remove_var("AOIDE_STAGE_DIR"),
        }
        let _ = std::fs::remove_dir_all(&stage);
    }

    #[test]
    fn pi_payload_ceiling_publishes_and_outranks_the_catalog() {
        // pi's extension reports its active model's `contextWindow` on every
        // hook payload. The door must publish it immediately (SessionStart
        // included) and the transcript refresh must PREFER it over the aoide
        // catalog — a custom/provider model the catalog has never heard of
        // gets the right meter instead of the conservative default.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let saved = std::env::var("AOIDE_STAGE_DIR").ok();
        let stage = unique_stage("pi-ceil");
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        let pi = agent_profile("pi").unwrap();
        let ceil = |f: &SessionsFile| {
            f.sessions
                .iter()
                .find(|s| s.session_id == "pc1")
                .and_then(|s| s.context_ceiling)
        };

        // SessionStart carries the harness-reported window — published at once.
        hook_for_profile(
            pi,
            r#"{ "session_id": "pc1", "hook_event_name": "SessionStart", "cwd": "/proj", "context_ceiling": 1500000 }"#,
        );
        assert_eq!(ceil(&load_stage(&sessions_path()).unwrap()), Some(1_500_000));

        // A hook WITHOUT the field never clears the stored ceiling.
        hook_for_profile(
            pi,
            r#"{ "session_id": "pc1", "hook_event_name": "PreToolUse", "tool_name": "bash" }"#,
        );
        assert_eq!(ceil(&load_stage(&sessions_path()).unwrap()), Some(1_500_000));

        // The transcript refresh (say_boundary) prefers the reported ceiling:
        // the fixture's model resolves to 200k in the aoide catalog, but the
        // payload's 1.5M must win.
        let tx = std::path::Path::new(&stage).join("pc1.jsonl");
        std::fs::write(
            &tx,
            [
                r#"{"type":"model_change","provider":"claude","modelId":"claude-haiku-4-5"}"#,
                r#"{"type":"message","message":{"role":"assistant","content":[{"type":"text","text":"hi"}],"provider":"claude","model":"claude-haiku-4-5","usage":{"input":10,"output":5,"cacheRead":1,"cacheWrite":0}}}"#,
            ]
            .join("\n"),
        )
        .unwrap();
        let pay = format!(
            r#"{{ "session_id": "pc1", "hook_event_name": "PostToolUse", "tool_name": "bash", "cwd": "/proj", "transcript_path": "{}", "context_ceiling": 1500000 }}"#,
            jp(&tx)
        );
        hook_for_profile(pi, &pay);
        let f: SessionsFile = load_stage(&sessions_path()).unwrap();
        assert_eq!(ceil(&f), Some(1_500_000));
        assert_eq!(
            f.sessions
                .iter()
                .find(|s| s.session_id == "pc1")
                .unwrap()
                .model
                .as_deref(),
            Some("claude/claude-haiku-4-5"),
            "the refresh ran and read the fixture"
        );

        // WITHOUT the field, the same refresh falls back to the aoide catalog
        // (claude-haiku-4-5 → 200k).
        let pay = format!(
            r#"{{ "session_id": "pc1", "hook_event_name": "PostToolUse", "tool_name": "bash", "cwd": "/proj", "transcript_path": "{}" }}"#,
            jp(&tx)
        );
        hook_for_profile(pi, &pay);
        assert_eq!(ceil(&load_stage(&sessions_path()).unwrap()), Some(200_000));

        match saved {
            Some(v) => std::env::set_var("AOIDE_STAGE_DIR", v),
            None => std::env::remove_var("AOIDE_STAGE_DIR"),
        }
        let _ = std::fs::remove_dir_all(&stage);
    }
    #[test]
    fn hook_stamps_harness_session_id_from_the_raw_payload_on_every_carrying_event() {
        // P-D7: `harnessSessionId` is stamped from the raw hook payload's own
        // `session_id`, regardless of whether the event maps to a graph
        // action — both the registering SessionStart itself AND a later
        // event this door has no action for (kimi's PreCompact) must land
        // it, but an unmapped event for a session that never registered
        // must stay a silent no-op (no ghost record).
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let saved = std::env::var("AOIDE_STAGE_DIR").ok();
        let stage = unique_stage("harness-sid");
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        let kimi = agent_profile("kimi").unwrap();
        let hsid = |f: &SessionsFile| {
            f.sessions
                .iter()
                .find(|s| s.session_id == "hs1")
                .and_then(|s| s.harness_session_id.clone())
        };

        // SessionStart: the record is created AND stamped in the SAME
        // event — not deferred to a later hook.
        hook_for_profile(
            kimi,
            r#"{ "session_id": "hs1", "hook_event_name": "SessionStart", "cwd": "/proj" }"#,
        );
        assert_eq!(
            hsid(&load_stage(&sessions_path()).unwrap()).as_deref(),
            Some("hs1")
        );

        // PreCompact maps to no graph action at all for kimi (an ok
        // observational no-op — ground-truthed in agents.rs's own
        // kimi_hook_event tests) but still carries session_id, and must
        // still stamp: the mapped/unmapped split is invisible to this
        // field.
        let out = hook_for_profile(
            kimi,
            r#"{ "session_id": "hs1", "hook_event_name": "PreCompact" }"#,
        );
        assert_eq!(out.data.as_ref().unwrap()["reason"], "unmapped-or-missing-event");
        assert_eq!(
            hsid(&load_stage(&sessions_path()).unwrap()).as_deref(),
            Some("hs1")
        );

        // An unmapped event naming a session that never registered stays a
        // silent no-op — never a ghost record.
        hook_for_profile(
            kimi,
            r#"{ "session_id": "hs-never-registered", "hook_event_name": "PreCompact" }"#,
        );
        assert!(
            !load_stage::<SessionsFile>(&sessions_path())
                .unwrap()
                .sessions
                .iter()
                .any(|s| s.session_id == "hs-never-registered"),
            "an unmapped event must never register a ghost session"
        );

        match saved {
            Some(v) => std::env::set_var("AOIDE_STAGE_DIR", v),
            None => std::env::remove_var("AOIDE_STAGE_DIR"),
        }
        let _ = std::fs::remove_dir_all(&stage);
    }
    #[test]
    fn hook_self_heals_a_pruned_session_on_its_next_event() {
        // The kimi regression: a live session got a SessionEnd payload (the
        // process never exited), was pruned as `done`, and no further event
        // could ever re-register it — SessionStart fires only at harness
        // launch. The door must treat the first event for an unknown id as an
        // implicit start.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let saved = std::env::var("AOIDE_STAGE_DIR").ok();
        let stage = unique_stage("hook-heal");
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        let kimi = agent_profile("kimi").unwrap();
        let pay = |name: &str, extra: serde_json::Value| {
            let mut m = serde_json::Map::new();
            m.insert("hook_event_name".into(), name.into());
            m.insert("session_id".into(), "ghost-1".into());
            m.insert("cwd".into(), "/proj".into());
            for (k, v) in extra.as_object().unwrap() {
                m.insert(k.clone(), v.clone());
            }
            serde_json::Value::Object(m).to_string()
        };

        // SessionStart -> SessionEnd -> prune: the store record is GONE.
        hook_for_profile(kimi, &pay("SessionStart", json!({})));
        hook_for_profile(kimi, &pay("SessionEnd", json!({})));
        let mut f: SessionsFile = load_stage(&sessions_path()).unwrap();
        let mut h: HooksFile = load_stage(&hooks_path()).unwrap();
        let (kept, kept_h, _removed, _cleared) = prune_done(f.sessions, h.hooks);
        f.sessions = kept;
        h.hooks = kept_h;
        write_stage(&sessions_path(), &f).unwrap();
        write_stage(&hooks_path(), &h).unwrap();
        assert!(
            load_stage::<SessionsFile>(&sessions_path()).unwrap().sessions.is_empty(),
            "precondition: the session record is gone"
        );

        // The next real event (a prompt) re-registers it, working + named.
        let out =
            hook_for_profile(kimi, &pay("UserPromptSubmit", json!({ "user_prompt": "revive" })));
        assert_eq!(out.status, aoide_protocol::output::Status::Ok);
        let s: SessionsFile = load_stage(&sessions_path()).unwrap();
        assert_eq!(s.sessions.len(), 1);
        assert_eq!(s.sessions[0].agent, "kimi");
        assert_eq!(s.sessions[0].state, "working");
        assert_eq!(s.sessions[0].title.as_deref(), Some("revive"));
        assert_eq!(s.sessions[0].cwd, "/proj");

        match saved {
            Some(v) => std::env::set_var("AOIDE_STAGE_DIR", v),
            None => std::env::remove_var("AOIDE_STAGE_DIR"),
        }
        let _ = std::fs::remove_dir_all(&stage);
    }
    #[test]
    fn hook_end_for_an_unknown_session_stays_a_noop() {
        // SessionEnd must NOT create a session — ending something that never
        // existed is a no-op, not an implicit start.
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let saved = std::env::var("AOIDE_STAGE_DIR").ok();
        let stage = unique_stage("hook-end-noop");
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        let kimi = agent_profile("kimi").unwrap();
        let payload = json!({
            "hook_event_name": "SessionEnd",
            "session_id": "ghost-2",
            "cwd": "/proj",
        })
        .to_string();
        let out = hook_for_profile(kimi, &payload);
        assert_eq!(out.status, aoide_protocol::output::Status::Ok);
        let s: SessionsFile = load_stage(&sessions_path()).unwrap();
        assert!(
            s.sessions.is_empty(),
            "SessionEnd for an unknown id never creates a session"
        );

        match saved {
            Some(v) => std::env::set_var("AOIDE_STAGE_DIR", v),
            None => std::env::remove_var("AOIDE_STAGE_DIR"),
        }
        let _ = std::fs::remove_dir_all(&stage);
    }

    #[test]
    fn hook_agent_flag_selects_the_profile_or_errors() {
        // No flag → the claude default.
        let inv = flag_invocation(&["session", "hook"], &[]);
        assert_eq!(hook_profile_for(&inv).unwrap().name, "claude");
        // --agent kimi → the kimi profile.
        let inv = flag_invocation(&["session", "hook"], &[("agent", "kimi")]);
        assert_eq!(hook_profile_for(&inv).unwrap().name, "kimi");
        // --agent pi → the pi profile.
        let inv = flag_invocation(&["session", "hook"], &[("agent", "pi")]);
        assert_eq!(hook_profile_for(&inv).unwrap().name, "pi");
        // --agent bogus → a structured error (exit 1, reason + the known list).
        let inv = flag_invocation(&["session", "hook"], &[("agent", "bogus")]);
        let out = match hook_profile_for(&inv) {
            Err(o) => o,
            Ok(p) => panic!("bogus agent resolved to {}", p.name),
        };
        assert_eq!(out.status, aoide_protocol::output::Status::Error);
        assert_eq!(out.render(false).1, aoide_protocol::output::exit::ERROR);
        let data = out.data.unwrap();
        assert_eq!(data["reason"], "unknown-agent");
        assert_eq!(data["agent"], "bogus");
        assert_eq!(data["known"], json!(["claude", "kimi", "pi", "eidolon"]));
    }

    /// P-QOL-C §1's composed positive path (hook → attested wrap →
    /// re-stamp) needs a live daemon to prove end to end — out of scope for
    /// this crate's fixtures, which guarantee a DEAD daemon socket
    /// (`isolated_mail_root`'s own doc). What IS provable here, in-crate: no
    /// daemon reachable means [`real_attested_wrap`] resolves `None`, so
    /// `hook_ensure_session` touches neither `parentSessionId` nor the
    /// existing pid-refresh behavior — the fail-closed half of the seam,
    /// exercised through two real hooks: a fresh SessionStart, whose Start
    /// arm walks and resolves `None` with no daemon, then a PreToolUse that
    /// passes `attest: None` and hits the now-existing record's self-heal
    /// branch without ever calling the resolver.
    #[test]
    fn hook_leaves_the_parent_untouched_when_no_wrap_is_attested() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env_sid = EnvVars::save(&["AOIDE_SESSION_ID"]);
        // No sender attribution in scope here — a real ambient
        // `AOIDE_SESSION_ID` (this test may itself be running inside a
        // conducted session) is exactly the ENV fallback `parent` falls
        // back to, and would otherwise leak that real session id into the
        // "no attested parent" assertions below (`send_yes_delivers_and_
        // autorenames_the_title`'s own doc comment states the same hazard).
        std::env::remove_var("AOIDE_SESSION_ID");
        let (_env, _root) = aoide_test_support::isolated_mail_root("hook-no-attested-wrap");
        let profile = agent_profile(CLAUDE_PROFILE.name).unwrap();

        let out = hook_for_profile(
            profile,
            r#"{ "session_id": "c1", "hook_event_name": "SessionStart", "cwd": "/p" }"#,
        );
        assert_eq!(out.status, aoide_protocol::output::Status::Ok);
        let s: SessionsFile = load_stage(&sessions_path()).unwrap();
        let rec = s.sessions.iter().find(|s| s.session_id == "c1").unwrap();
        assert_eq!(rec.parent_session_id, None, "no daemon means no attested parent");
        let pid_before = rec.pid;

        // PreToolUse on the now-EXISTING record hits `hook_ensure_session`'s
        // self-heal branch — the exact path §0 identified as never
        // re-parenting. With no daemon reachable it must still be a no-op.
        let out = hook_for_profile(
            profile,
            r#"{ "session_id": "c1", "hook_event_name": "PreToolUse" }"#,
        );
        assert_eq!(out.status, aoide_protocol::output::Status::Ok);
        let s: SessionsFile = load_stage(&sessions_path()).unwrap();
        let rec = s.sessions.iter().find(|s| s.session_id == "c1").unwrap();
        assert_eq!(
            rec.parent_session_id, None,
            "an existing record's parent stays untouched with no daemon to attest against"
        );
        assert_eq!(rec.pid, pid_before, "the existing-record pid refresh is unaffected");
    }

    /// The gate itself (`hook_ensure_session`'s own doc has the rate
    /// argument): `attest: true` on the Start-shaped self-heal and
    /// PhaseIfRunning arms runs the walk, `false` on a tool/sub arm never
    /// even calls the resolver. Driven straight at [`hook_ensure_session_with`]
    /// with each arm's actual `attest` argument shape — the SAME injection
    /// seam [`deliver_local_with`]'s own tests use for
    /// [`real_attested_sender`] — rather than a live daemon (out of scope
    /// for this crate's fixtures, `isolated_mail_root`'s own doc).
    #[test]
    fn attested_walk_fires_only_where_the_arm_asks_for_it() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env_sid = EnvVars::save(&["AOIDE_SESSION_ID"]);
        std::env::remove_var("AOIDE_SESSION_ID");
        let (_env, _root) = aoide_test_support::isolated_mail_root("hook-attest-gate");
        let profile = agent_profile(CLAUDE_PROFILE.name).unwrap();

        let calls = std::cell::Cell::new(0u32);
        let resolve_wrap_x = |_pid: i32| {
            calls.set(calls.get() + 1);
            Some("wrap-x".to_string())
        };
        let restage_stale = |id: &str| {
            aoide_storage::fs::with_stage_lock(|| {
                let mut f: SessionsFile = load_stage(&sessions_path()).unwrap();
                f.sessions.iter_mut().find(|s| s.session_id == id).unwrap().parent_session_id =
                    Some("old-wrap".to_string());
                write_stage(&sessions_path(), &f).unwrap();
            });
        };
        let parent_of = |id: &str| -> Option<String> {
            let s: SessionsFile = load_stage(&sessions_path()).unwrap();
            s.sessions.iter().find(|s| s.session_id == id).unwrap().parent_session_id.clone()
        };

        // An EXISTING record, stale-parented onto an earlier wrap — the
        // exact shape a resumed harness id leaves behind.
        do_session_start(
            "c1", Some(profile.name), Some("/p"), None, Some("old-wrap"), None, None, None, None,
        );
        let payload = json!({ "session_id": "c1", "hook_event_name": "Stop" });

        // (i) Start-shaped: the `Phase` arm's registration self-heal asks for
        // the walk (`attest: true`) — re-stamps the stale parent onto it.
        hook_ensure_session_with(aoide_protocol::Door::Cli, profile, &payload, "c1", Some(4242), true, resolve_wrap_x, None);
        assert_eq!(parent_of("c1"), Some("wrap-x".to_string()), "Start-shaped re-stamps");
        assert_eq!(calls.get(), 1);

        // (ii) PhaseIfRunning-shaped: same `attest: true`, same treatment.
        restage_stale("c1");
        hook_ensure_session_with(aoide_protocol::Door::Cli, profile, &payload, "c1", Some(4242), true, resolve_wrap_x, None);
        assert_eq!(parent_of("c1"), Some("wrap-x".to_string()), "PhaseIfRunning-shaped re-stamps");
        assert_eq!(calls.get(), 2);

        // (iii) ToolStart-shaped: `attest: false` — the resolver is never even
        // invoked (the call count does not move), so the stale parent from
        // ToolStart/ToolEnd/SubRekey/SubEnsure's shared shape survives untouched.
        restage_stale("c1");
        hook_ensure_session_with(aoide_protocol::Door::Cli, profile, &payload, "c1", Some(4242), false, resolve_wrap_x, None);
        assert_eq!(parent_of("c1"), Some("old-wrap".to_string()), "ToolStart-shaped never re-stamps");
        assert_eq!(calls.get(), 2, "attest: false must never call the resolver");
    }

    /// (iv) The FRESH branch's own resolution order — `attested.or(env_parent)`
    /// — survives the `attest` gate: an attested wrap still outranks the
    /// caller's `AOIDE_SESSION_ID` claim when both are present, exactly as it
    /// did when the walk ran unconditionally. The claim is PASSED here rather
    /// than set in the ambient env: since the daemon arm has no env of the
    /// hook's to read, the claim is a value the caller hands in
    /// (`own_parent_claim` / [`HOOK_PARENT_FLAG`]), and that is what this test
    /// is asserting the precedence against.
    #[test]
    fn attested_wins_over_env_parent_on_the_fresh_branch() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let (_env, _root) = aoide_test_support::isolated_mail_root("hook-attest-fresh");
        let profile = agent_profile(CLAUDE_PROFILE.name).unwrap();

        let payload = json!({ "session_id": "c2", "hook_event_name": "Stop" });
        hook_ensure_session_with(aoide_protocol::Door::Cli, profile, &payload, "c2", Some(4242), true, |_| Some("wrap-x".to_string()), Some("env-parent"));

        let s: SessionsFile = load_stage(&sessions_path()).unwrap();
        let rec = s.sessions.iter().find(|s| s.session_id == "c2").unwrap();
        assert_eq!(
            rec.parent_session_id.as_deref(),
            Some("wrap-x"),
            "the fresh branch still prefers an attested wrap over AOIDE_SESSION_ID"
        );
    }

    /// P-QOL-C §3's own resolution order, isolated from any daemon or hook
    /// plumbing — [`start_parent`] takes already-resolved values, so this is
    /// a plain unit test needing no env/stage fixture (kept anyway for the
    /// suite's own convention — see the guard on the next test's doc).
    #[test]
    fn start_parent_prefers_attested_over_env_and_falls_back() {
        assert_eq!(
            start_parent(Some("wrap-x".to_string()), Some("env-parent")),
            Some("wrap-x".to_string()),
            "an attested wrap outranks the env parent"
        );
        assert_eq!(
            start_parent(None, Some("env-parent")),
            Some("env-parent".to_string()),
            "no attested wrap falls back to the env parent"
        );
        assert_eq!(start_parent(None, None), None, "neither present resolves to no parent");
    }

    /// The claim gate itself (`resolve_parent_claim`'s own doc): a claim is
    /// accepted on kernel evidence about the CLAIMER — this walking process's
    /// own real ancestry — never on the claim's text.
    #[test]
    fn a_parent_claim_is_accepted_only_against_the_hooks_own_ancestry() {
        let me = std::process::id() as i32;
        let rec = |id: &str, pid: Option<u32>| SessionRecord {
            session_id: id.to_string(),
            pid,
            ..Default::default()
        };
        let sessions = vec![
            // This very process IS self-first in its own chain — the CLI arm's
            // own shape (hook process == the claimed wrap's descendant).
            rec("self-wrap", Some(me as u32)),
            // A real-looking pid this process does not run under: the shape a
            // stale `AOIDE_SESSION_ID` from an earlier run leaves behind, and
            // the shape a fabricated claim has.
            rec("elsewhere-wrap", Some(2_000_000_000)),
            // A hook-registered parent: no pid, so nothing to contradict.
            rec("hook-parent", None),
        ];
        assert_eq!(
            resolve_parent_claim(Some(me), Some("self-wrap"), &sessions),
            ParentClaim::Linked { id: "self-wrap".to_string(), checked: true },
            "a pid-carrying claim inside the hook's own ancestry stands"
        );
        assert_eq!(
            resolve_parent_claim(Some(me), Some("elsewhere-wrap"), &sessions),
            ParentClaim::Contradicted("elsewhere-wrap".to_string()),
            "a pid-carrying claim OUTSIDE the hook's own ancestry is dropped"
        );
        assert_eq!(
            resolve_parent_claim(Some(me), Some("hook-parent"), &sessions),
            ParentClaim::Linked { id: "hook-parent".to_string(), checked: false },
            "a pid-less record cannot be contradicted — the CLI arm's own long-standing answer"
        );
        assert_eq!(
            resolve_parent_claim(Some(me), Some("names-no-record"), &sessions),
            ParentClaim::Linked { id: "names-no-record".to_string(), checked: false },
            "and a claim naming no record is not contradicted either: nothing checkable refuses it"
        );
        assert_eq!(
            resolve_parent_claim(Some(me), None, &sessions), ParentClaim::Unclaimed,
            "no claim at all"
        );
        // L2: no walkable pid means no decision, whatever the claim says — the
        // daemon arm with no door-stamped pid. Falling back to this process's
        // own pid here would be `aoided` checking a claim against its OWN tree.
        assert_eq!(
            resolve_parent_claim(None, Some("self-wrap"), &sessions),
            ParentClaim::Unclaimed,
            "with no door pid, even a claim that would verify is Unclaimed"
        );
        assert_eq!(
            resolve_parent_claim(None, Some("hook-parent"), &sessions),
            ParentClaim::Unclaimed,
            "and the pid-less arm is Unclaimed too — the arm an attacker would pick"
        );
        assert_eq!(ParentClaim::Unclaimed.linked(), None);
        assert_eq!(ParentClaim::Contradicted("x".to_string()).linked(), None);
    }

    /// The trace side of the same decision: what each resolved claim leaves on
    /// the outcome (and therefore in the audit record every door writes). A
    /// claim that crossed the hop is reported whether it stood or was dropped;
    /// the local arm's own env claim is reported only when it was dropped.
    #[test]
    fn a_claim_leaves_a_trace_on_the_arm_that_had_to_trust_it() {
        let checked = ParentClaim::Linked { id: "w".to_string(), checked: true };
        let unchecked = ParentClaim::Linked { id: "w".to_string(), checked: false };
        let dropped = ParentClaim::Contradicted("w".to_string());

        let daemon_checked = claim_trace(&checked, true).expect("the daemon arm reports a linked claim");
        assert!(daemon_checked.contains("verified against"), "{daemon_checked}");
        let daemon_unchecked = claim_trace(&unchecked, true).expect("...including one it could not check");
        assert!(daemon_unchecked.contains("taken unchecked"), "{daemon_unchecked}");
        let daemon_dropped = claim_trace(&dropped, true).expect("a drop is always reported");
        assert!(daemon_dropped.contains("contradicted"), "{daemon_dropped}");

        assert_eq!(claim_trace(&checked, false), None, "the local arm's own verified claim is routine");
        assert_eq!(claim_trace(&unchecked, false), None, "...and so is its unchecked one");
        let local_dropped = claim_trace(&dropped, false).expect("but a drop is news on either arm");
        assert!(local_dropped.contains("contradicted"), "{local_dropped}");
        assert_eq!(claim_trace(&ParentClaim::Unclaimed, true), None, "nothing claimed, nothing to say");
    }

    /// The daemon arm walks the DOOR's pid for its window and its chain, never its
    /// own (`aoided`'s): the window's owner is not stamped as the session's pid,
    /// and a door with no pid walks nothing. A per-turn hook backfills a windowless
    /// session through the door's pid, and still stamps no pid.
    #[cfg(unix)]
    #[test]
    fn a_daemon_served_hook_walks_the_door_pid_for_its_chain_never_its_own() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let (_root_env, _root) = aoide_test_support::isolated_mail_root("hook-door-window");
        let profile = agent_profile(CLAUDE_PROFILE.name).unwrap();
        let me = std::process::id() as i32;
        let mut child = std::process::Command::new("sleep").arg("30").spawn().unwrap();
        let c = child.id() as i32;
        // The client (app window) is owned by the child `c`: the door's pid.

        let load = |id: &str| {
            load_stage::<SessionsFile>(&sessions_path())
                .unwrap()
                .sessions
                .into_iter()
                .find(|r| r.session_id == id)
                .unwrap()
        };
        let door = |flags: &[(&str, String)]| {
            let flags = flags
                .iter()
                .map(|(k, v)| (k.to_string(), v.clone()))
                .collect();
            session_hook(&Invocation {
                path: vec!["session".into(), "hook".into()],
                args: vec![],
                flags,
                door: Door::Daemon,
            })
        };
        let start = |id: &str| {
            format!(r#"{{ "session_id": "{id}", "hook_event_name": "SessionStart", "cwd": "/p" }}"#)
        };

        // 1. The door's peer pid is the hook: its window, and its own chain.
        let out = door(&[
            (STDIN_PAYLOAD_FLAG, start("hd")),
            (DAEMON_PEER_PID_FLAG, c.to_string()),
        ]);
        assert_eq!(out.status, aoide_protocol::output::Status::Ok);
        let rec = load("hd");
        assert!(rec.window_address.is_empty(), "the hook binds no window: the desktop's sweep does");
        assert_eq!(rec.pid, None, "the hook never stamps a pid from the door");
        assert_eq!(rec.hook_ancestry.first(), Some(&me), "the chain starts at the door's harness, this process");
        assert!(!rec.hook_ancestry.contains(&c), "the door process itself is never stored");

        // 2. No door pid (an older aoided): nothing is walked, even though this
        // process is a client owner of the shim.
        door(&[(STDIN_PAYLOAD_FLAG, start("hd2"))]);
        let rec = load("hd2");
        assert!(rec.window_address.is_empty(), "no door pid, no chain");
        assert!(rec.hook_ancestry.is_empty(), "and no chain either");

        // 3. The CLI arm walks itself: the client is the child `c`, which is not
        // one of this process's ancestors, so no window.
        hook_for_profile_gated(aoide_protocol::Door::Cli, profile, &start("hc"), false, Some(me), None);
        assert!(load("hc").window_address.is_empty(), "the child is not this process's ancestor");

        // 4. Backfill through the door: a windowless session, then a per-turn hook
        // with the door's pid fills the window and never a pid.
        do_session_start("hb", Some("claude"), Some("/p"), None, None, None, None, None, None);
        door(&[
            (
                STDIN_PAYLOAD_FLAG,
                r#"{ "session_id": "hb", "hook_event_name": "UserPromptSubmit", "cwd": "/p", "prompt": "hi" }"#
                    .to_string(),
            ),
            (DAEMON_PEER_PID_FLAG, c.to_string()),
        ]);
        let rec = load("hb");
        assert!(rec.window_address.is_empty(), "the per-turn hook binds no window");
        assert_eq!(rec.pid, None, "and it stamps no pid");
        assert_eq!(rec.hook_ancestry.first(), Some(&me), "and the bind lands the door's harness chain");

        // 5. A pid-less record with a stale stored chain binds through the door, and
        // the chain of the process that bound it replaces the stale one.
        do_hook_session_start(aoide_protocol::Door::Cli,
            "hs", Some("claude"), Some("/p"), None, None, None,
            &[2_000_000_000, 2_000_000_001],
        );
        door(&[
            (
                STDIN_PAYLOAD_FLAG,
                r#"{ "session_id": "hs", "hook_event_name": "UserPromptSubmit", "cwd": "/p", "prompt": "hi" }"#
                    .to_string(),
            ),
            (DAEMON_PEER_PID_FLAG, c.to_string()),
        ]);
        let rec = load("hs");
        assert!(rec.window_address.is_empty(), "a stale chain heals without a bind");
        assert_eq!(rec.hook_ancestry.first(), Some(&me), "the bind replaces the stale chain");

        let _ = child.kill();
        let _ = child.wait();
    }

    /// A per-turn hook takes a record's stored chain for its caller only where
    /// the stored harness is dead. A live harness outside the caller's chain
    /// holds it, and so does a live pid on a chainless record, since that pid is
    /// its harness.
    #[cfg(unix)]
    #[test]
    fn a_per_turn_hook_never_takes_the_chain_of_a_live_harness() {
        const DEAD: i32 = 2_000_000_000;
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let (_root_env, _root) = aoide_test_support::isolated_mail_root("live-chain");
        let profile = agent_profile(CLAUDE_PROFILE.name).unwrap();
        let me = std::process::id() as i32;
        let mut owner = std::process::Command::new("sleep").arg("30").spawn().unwrap();
        let mut harness = std::process::Command::new("sleep").arg("30").spawn().unwrap();
        let chain_of = |id: &str| {
            let file: SessionsFile = load_stage(&sessions_path()).unwrap();
            file.sessions.into_iter().find(|r| r.session_id == id).unwrap().hook_ancestry
        };
        let held = vec![harness.id() as i32, DEAD];
        let free = vec![DEAD, DEAD + 1];
        for (id, stored) in [("held", &held), ("free", &free)] {
            do_hook_session_start(aoide_protocol::Door::Cli, id, Some("claude"), Some("/p"), None, None, None, stored);
            let payload = json!({ "session_id": id, "hook_event_name": "UserPromptSubmit", "prompt": "go" });
            hook_for_profile_gated(aoide_protocol::Door::Cli, profile, &payload.to_string(), false, Some(owner.id() as i32), None);
        }
        assert_eq!(chain_of("held"), held, "a live harness outside the caller's chain holds it");
        assert_eq!(chain_of("free").first(), Some(&me), "a dead one lets the caller's chain land");

        for (id, pid) in [("pid-held", harness.id()), ("pid-free", DEAD as u32)] {
            do_session_start(id, Some("claude"), Some("/p"), None, None, None, None, None, Some(pid));
            let payload = json!({ "session_id": id, "hook_event_name": "UserPromptSubmit", "prompt": "go" });
            hook_for_profile_gated(aoide_protocol::Door::Cli, profile, &payload.to_string(), false, Some(owner.id() as i32), None);
        }
        assert!(chain_of("pid-held").is_empty(), "a live pid is the harness of a chainless record, and holds it");
        assert_eq!(chain_of("pid-free").first(), Some(&me), "a dead pid lets the caller's chain land");
        for c in [&mut owner, &mut harness] {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    /// A SessionStart refreshes the stored hook chain only where trust allows. A
    /// dead chain moves. A pid-less record's chain moves even over a live shell
    /// or terminal outside the new one, but not over its live harness, and a
    /// record anchored to a live pid of its own outside the new chain is
    /// refused. A sealed record's chain moves but its pid does not (pid trust).
    /// An unsealed record whose pid is dead takes the pi payload's pid (the
    /// unchanged `pid_may_move` path).
    #[test]
    fn a_fresh_session_start_refreshes_the_chain_only_where_trust_allows() {
        const DEAD: i32 = 2_000_000_000;
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _window_env = EnvVars::save(&["HYPRLAND_INSTANCE_SIGNATURE"]);
        std::env::remove_var("HYPRLAND_INSTANCE_SIGNATURE");
        let (_root_env, _root) = aoide_test_support::isolated_mail_root("chain-trust");
        let claude = agent_profile(CLAUDE_PROFILE.name).unwrap();
        let pi = agent_profile("pi").unwrap();
        let me = std::process::id() as i32;
        let mine: Vec<i32> = hook_chain(me).expect("the test process has a harness above it");
        let ancestry = pid_ancestry(me);
        let at = ancestry.iter().position(|p| *p == mine[0]).unwrap();
        assert!(at >= 1 && ancestry[at..].starts_with(&mine), "the chain is the ancestry from the harness up");
        let load = |id: &str| {
            load_stage::<SessionsFile>(&sessions_path())
                .unwrap()
                .sessions
                .into_iter()
                .find(|r| r.session_id == id)
                .unwrap()
        };
        let claude_start = |id: &str| {
            format!(r#"{{ "session_id": "{id}", "hook_event_name": "SessionStart", "cwd": "/p" }}"#)
        };
        let pi_start = |id: &str, pid: i32| {
            format!(
                r#"{{ "session_id": "{id}", "hook_event_name": "SessionStart", "cwd": "/p", "pid": {pid} }}"#
            )
        };

        // r1: a dead chain, unsealed. The chain moves to this hook's own ancestry.
        do_hook_session_start(aoide_protocol::Door::Cli, "r1", Some("claude"), Some("/p"), None, None, None, &[DEAD, DEAD + 1, DEAD + 2]);
        hook_for_profile_gated(aoide_protocol::Door::Cli, claude, &claude_start("r1"), false, Some(me), None);
        assert_eq!(load("r1").hook_ancestry, mine, "a dead chain is replaced");

        // r2: pid-less, and the stored chain holds a live process outside the new
        // one. A pid-less record follows its latest SessionStart, so the chain moves.
        let mut live = std::process::Command::new("sleep").arg("30").spawn().unwrap();
        let l = live.id() as i32;
        do_hook_session_start(aoide_protocol::Door::Cli, "r2", Some("claude"), Some("/p"), None, None, None, &[DEAD, l]);
        hook_for_profile_gated(aoide_protocol::Door::Cli, claude, &claude_start("r2"), false, Some(me), None);
        assert_eq!(load("r2").hook_ancestry, mine, "a pid-less record follows its latest SessionStart");
        let _ = live.kill();
        let _ = live.wait();

        // r2b: pid-less, and the live process outside the new chain is its
        // harness. The SessionStart is a stranger's and is refused whole: the
        // chain stays.
        let mut harness = std::process::Command::new("sleep").arg("30").spawn().unwrap();
        let held = vec![harness.id() as i32, DEAD];
        do_hook_session_start(aoide_protocol::Door::Cli, "r2b", Some("claude"), Some("/p"), None, None, None, &held);
        let out = hook_for_profile_gated(aoide_protocol::Door::Cli, claude, &claude_start("r2b"), false, Some(me), None);
        assert_eq!(out.status, aoide_protocol::output::Status::Ok, "a refusal never fails the hook");
        let data = out.data.as_ref().unwrap();
        assert_eq!(data["reason"], "harness-anchored");
        assert_eq!(data["harness"], held[0]);
        assert!(
            out.message.contains("`r2b`") && out.message.contains(&held[0].to_string()),
            "the audited message names the session and its harness: {}",
            out.message
        );
        assert_eq!(load("r2b").hook_ancestry, held, "a live harness outside the new chain holds it");
        let _ = harness.kill();
        let _ = harness.wait();

        // r3: sealed, dead pid, dead chain. The pi payload's pid is refused by
        // `pid_may_move`, and the chain still refreshes.
        do_hook_session_start(aoide_protocol::Door::Cli,
            "r3", Some("pi"), Some("/p"), None, None, Some(DEAD as u32),
            &[DEAD, DEAD + 1, DEAD + 2],
        );
        stamp_seal("r3", "seal-r3", 1, 1);
        hook_for_profile_gated(aoide_protocol::Door::Cli, pi, &pi_start("r3", me), false, Some(me), None);
        let r3 = load("r3");
        assert_eq!(r3.hook_ancestry, mine, "a sealed record's chain may still refresh");
        assert_eq!(r3.pid, Some(DEAD as u32), "its pid never moves by request");

        // r4: unsealed, dead pid. The pi payload's pid takes it (the unchanged path).
        do_hook_session_start(aoide_protocol::Door::Cli, "r4", Some("pi"), Some("/p"), None, None, Some(DEAD as u32), &[DEAD]);
        hook_for_profile_gated(aoide_protocol::Door::Cli, pi, &pi_start("r4", me), false, Some(me), None);
        assert_eq!(load("r4").pid, Some(me as u32), "an unsealed dead pid is replaced");
    }

    /// A per-turn hook follows its session to the wrap that hosts it now, as a
    /// `--resume` under a new wrap needs, but only for a hook that runs under
    /// the session's harness or whose harness has exited. A stranger's hook,
    /// attested to a wrap of its own, does not re-parent a session whose
    /// harness lives.
    #[cfg(unix)]
    #[test]
    fn a_per_turn_hook_from_outside_the_live_harness_does_not_re_parent_the_session() {
        const DEAD: i32 = 2_000_000_000;
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let (_root_env, _root) = aoide_test_support::isolated_mail_root("anchor-parent");
        let claude = agent_profile(CLAUDE_PROFILE.name).unwrap();
        let me = std::process::id() as i32;
        let mut live = std::process::Command::new("sleep").arg("30").spawn().unwrap();
        for wrap in ["wrapk", "wrapa"] {
            do_session_start(wrap, Some("claude"), Some("/w"), None, None, Some(true), None, None, None);
        }
        let parent = |id: &str| {
            let file: SessionsFile = load_stage(&sessions_path()).unwrap();
            file.sessions.into_iter().find(|r| r.session_id == id).unwrap().parent_session_id
        };
        let prompt = |id: &str| json!({ "session_id": id, "hook_event_name": "UserPromptSubmit", "prompt": "go" });
        for (id, harness, want) in [("held", live.id() as i32, "wrapk"), ("free", DEAD, "wrapa")] {
            do_hook_session_start(aoide_protocol::Door::Cli, id, Some("claude"), Some("/w"), None, Some("wrapk"), None, &[harness, 4242]);
            hook_ensure_session_with(aoide_protocol::Door::Cli, claude, &prompt(id), id, Some(me), true, |_| Some("wrapa".to_string()), None);
            assert_eq!(parent(id).as_deref(), Some(want), "{id}");
        }
        let _ = live.kill();
        let _ = live.wait();
    }

    /// L2, at the door's own entry point: a `session hook` served with a payload
    /// but NO door-stamped pid registers the session parentless and stamps no
    /// `hookAncestry` — it must not fall back to this process's own pid, which
    /// on the daemon arm is `aoided` and would "verify" a claim against the
    /// daemon's own process tree. The same claim on the local arm (this very
    /// process IS the hook) links normally, because the difference is the pid,
    /// not the claim: one rule, two arms.
    /// A target whose record is `done` (the reaper writes `done` into both files)
    /// and registers again under its id: a hook SessionStart and a `session start`
    /// both keep the record `done`, so its hold still lists `gone`.
    #[test]
    fn a_done_target_that_registers_again_still_lists_gone() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _window_env = EnvVars::save(&["HYPRLAND_INSTANCE_SIGNATURE"]);
        std::env::remove_var("HYPRLAND_INSTANCE_SIGNATURE");
        let (_root_env, _root) = aoide_test_support::isolated_mail_root("done-reregister");
        let claude = agent_profile(CLAUDE_PROFILE.name).unwrap();
        let id = "done-reregister-target";
        let start = format!(r#"{{ "session_id": "{id}", "hook_event_name": "SessionStart", "cwd": "/p" }}"#);
        let hold_state = || {
            let list = Invocation {
                path: vec!["session".into(), "pending".into(), "list".into()],
                args: vec![],
                flags: BTreeMap::new(),
                door: aoide_protocol::Door::Cli,
            };
            crate::graph::pending_list(&list).data.unwrap()["pending"][0]["state"].clone()
        };
        let record_state = || {
            load_stage::<SessionsFile>(&sessions_path())
                .unwrap()
                .sessions
                .into_iter()
                .find(|s| s.session_id == id)
                .unwrap()
                .state
        };

        let first = hook_for_profile_gated(aoide_protocol::Door::Cli, claude, &start, false, None, None);
        assert!(!first.message.contains("no-op"), "{}", first.message);
        crate::graph::hold_pending(
            id,
            "held for a session that ends",
            true,
            Some("node:peer"),
            &aoide_protocol::default_audit_log(),
        )
        .unwrap();
        assert_eq!(hold_state(), "pending", "a registered, not done target holds pending");
        let mut sessions: SessionsFile = load_stage(&sessions_path()).unwrap();
        for s in sessions.sessions.iter_mut().filter(|s| s.session_id == id) {
            s.state = "done".to_string();
        }
        write_stage(&sessions_path(), &sessions).unwrap();
        let mut hooks: HooksFile = load_stage(&hooks_path()).unwrap_or_default();
        aoide_storage::session::upsert_hook(&mut hooks.hooks, id, "done", "2026-10-22T10:00:00Z");
        write_stage(&hooks_path(), &hooks).unwrap();
        assert_eq!(hold_state(), "gone", "a done target lists as gone");

        let again = hook_for_profile_gated(aoide_protocol::Door::Cli, claude, &start, false, None, None);
        assert!(!again.message.contains("no-op"), "{}", again.message);
        assert_eq!(hold_state(), "gone", "a hook re-registration keeps the done record gone");
        assert_eq!(record_state(), "done", "a hook re-registration writes no state");

        let started = crate::graph::session_store::do_session_start(id, Some("claude"), Some("/p"), None, None, None, None, None, None);
        assert_eq!(started.status, aoide_protocol::output::Status::Ok, "{}", started.message);
        assert_eq!(hold_state(), "gone", "a session start keeps the done record gone");
        assert_eq!(record_state(), "done", "a session start writes no state");
    }

    #[test]
    fn a_daemon_served_hook_with_no_door_pid_links_nothing_and_stamps_no_ancestry() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let (_env, _root) = aoide_test_support::isolated_mail_root("hook-no-door-pid");
        let profile = agent_profile(CLAUDE_PROFILE.name).unwrap();
        // A pid-LESS parent — the arm that is normally "taken" (a
        // hook-registered session), so only the missing pid can stop it.
        do_session_start(
            "w", Some("claude"), Some("/p"), None, None, Some(true), None, None, None,
        );

        let start = |id: &str| {
            format!(
                r#"{{ "session_id": "{id}", "hook_event_name": "SessionStart", "cwd": "/p" }}"#
            )
        };

        // The daemon arm (`may_ring` is `inv.door == Door::Daemon`) with the
        // door's pid absent.
        let out = hook_for_profile_gated(aoide_protocol::Door::Cli, profile, &start("d1"), true, None, Some("w"));
        assert_eq!(out.status, aoide_protocol::output::Status::Ok);
        let file: SessionsFile = load_stage(&sessions_path()).unwrap();
        let rec = file.sessions.iter().find(|s| s.session_id == "d1").unwrap();
        assert_eq!(rec.parent_session_id, None, "no pid to check a claim against ⇒ parentless");
        assert!(rec.hook_ancestry.is_empty(), "and no ancestry stamp at all: got {:?}", rec.hook_ancestry);
        assert_eq!(out.data.as_ref().unwrap()["parentClaim"], json!(null));

        // The local arm, the same claim, its own real pid: linked.
        let out = hook_for_profile_gated(aoide_protocol::Door::Cli,
            profile,
            &start("d2"),
            false,
            Some(std::process::id() as i32),
            Some("w"),
        );
        assert_eq!(out.status, aoide_protocol::output::Status::Ok);
        let file: SessionsFile = load_stage(&sessions_path()).unwrap();
        let rec = file.sessions.iter().find(|s| s.session_id == "d2").unwrap();
        assert_eq!(
            rec.parent_session_id.as_deref(),
            Some("w"),
            "the local arm's own pid is a real fact, so the pid-less record links"
        );
        assert!(!rec.hook_ancestry.is_empty(), "and the ancestry is this process's own chain");
    }

    /// The CLI arm's half of the ruling, through the real hook door: a claim
    /// contradicted by this process's OWN ancestry registers the session
    /// parentless — and says so, on the one text channel the audit record for
    /// this event is written from. Same rule, same answer as the daemon arm's
    /// (driven end to end in `crates/cli/tests/daemon_dispatch_door.rs`).
    #[test]
    fn a_claim_the_hooks_own_ancestry_contradicts_registers_parentless() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env_sid = EnvVars::save(&["AOIDE_SESSION_ID"]);
        let (_env, _root) = aoide_test_support::isolated_mail_root("hook-claim-contradicted");

        // A live wrap from an EARLIER run, still on the roster, with a pid this
        // test process does not run under — exactly what a leaked
        // `AOIDE_SESSION_ID` points at.
        do_session_start(
            "stale-wrap",
            Some("claude"),
            Some("/p"),
            None,
            None,
            Some(true),
            None,
            None,
            Some(2_000_000_000),
        );
        std::env::set_var("AOIDE_SESSION_ID", "stale-wrap");

        let out = hook_from_str(
            r#"{ "session_id": "c9", "hook_event_name": "SessionStart", "cwd": "/p" }"#,
        );
        assert_eq!(out.status, aoide_protocol::output::Status::Ok);
        let file: SessionsFile = load_stage(&sessions_path()).unwrap();
        let rec = file.sessions.iter().find(|s| s.session_id == "c9").unwrap();
        assert_eq!(
            rec.parent_session_id, None,
            "a contradicted claim must not become the parent"
        );
        assert_eq!(
            rec.harness_session_id.as_deref(),
            Some("c9"),
            "the session still registers normally — only the parent was dropped"
        );
        assert!(
            out.message.contains("stale-wrap") && out.message.contains("contradicted"),
            "the drop must be reported, not silent: {}",
            out.message
        );
        assert_eq!(
            out.data.as_ref().unwrap()["parentClaim"].as_str().map(|s| s.contains("stale-wrap")),
            Some(true),
            "and on the outcome's own data, which is the text the audit record carries"
        );
    }

    /// The exact upsert path the `HookAction::Start` arm now relies on
    /// (`do_session_start` → `aoide_storage::session::upsert_session`): a
    /// re-`session_start` on an EXISTING id, given a DIFFERENT parent,
    /// re-stamps `parentSessionId` — the shape a `--resume` under a newly
    /// attested wrap now produces, since the arm passes `start_parent`'s
    /// resolved value straight through. No separate cycle-guard test needed
    /// here — `session_start_refuses_a_cyclic_parent` (`session_store.rs`)
    /// already pins that half of this same call.
    #[test]
    fn do_session_start_reparents_an_existing_record_with_a_stale_parent() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env_sid = EnvVars::save(&["AOIDE_SESSION_ID"]);
        std::env::remove_var("AOIDE_SESSION_ID");
        let (_env, _root) = aoide_test_support::isolated_mail_root("do-session-start-reparent");

        do_session_start(
            "resumed", Some("claude"), Some("/p"), None, Some("old-wrap"), None, None, None, None,
        );
        let s: SessionsFile = load_stage(&sessions_path()).unwrap();
        assert_eq!(
            s.sessions.iter().find(|s| s.session_id == "resumed").unwrap().parent_session_id.as_deref(),
            Some("old-wrap"),
            "setup: the stale-parented shape a --resume leaves behind"
        );

        do_session_start(
            "resumed", Some("claude"), Some("/p"), None, Some("new-wrap"), None, None, None, None,
        );
        let s: SessionsFile = load_stage(&sessions_path()).unwrap();
        assert_eq!(
            s.sessions.iter().find(|s| s.session_id == "resumed").unwrap().parent_session_id.as_deref(),
            Some("new-wrap"),
            "an existing record re-parents onto the newly attested wrap"
        );
    }

    /// P-QOL-C4 §2: outside any wrap there is no host, so a `--resume` must
    /// not leave a resumed record following the terminal that hosted its
    /// PREVIOUS run. `real_attested_wrap` resolves `None` under this crate's
    /// fixtures (`isolated_mail_root`'s dead `AOIDE_DAEMON_SOCKET`), and with
    /// `AOIDE_SESSION_ID` unset `env_parent` is `None` too — the exact "both
    /// sources empty" case [`clear_stale_parent`] exists for.
    #[test]
    fn a_resume_outside_any_wrap_clears_the_stale_parent_so_kill_refuses() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env_sid = EnvVars::save(&["AOIDE_SESSION_ID"]);
        std::env::remove_var("AOIDE_SESSION_ID");
        let (_env, _root) = aoide_test_support::isolated_mail_root("resume-outside-wrap-clears");

        do_session_start(
            "w", Some("claude"), Some("/p"), None, None, Some(true), None, None, Some(4242),
        );
        do_session_start(
            "c1", Some("claude"), Some("/p"), None, Some("w"), None, None, None, None,
        );
        let s: SessionsFile = load_stage(&sessions_path()).unwrap();
        assert_eq!(
            s.sessions.iter().find(|s| s.session_id == "c1").unwrap().parent_session_id.as_deref(),
            Some("w"),
            "setup: c1 starts parented under the wrap that hosted it"
        );

        hook_from_str(
            r#"{ "session_id": "c1", "hook_event_name": "SessionStart", "cwd": "/p", "source": "resume" }"#,
        );

        let s: SessionsFile = load_stage(&sessions_path()).unwrap();
        assert_eq!(
            s.sessions.iter().find(|s| s.session_id == "c1").unwrap().parent_session_id,
            None,
            "a resume outside any wrap clears the stale parent from c1's previous run"
        );
        assert_eq!(
            kill_target("c1", &s.sessions).unwrap_err(),
            NO_DEDICATED_PROCESS,
            "with the stale parent gone, session kill refuses c1 outright"
        );
    }

    /// The other half of the same window: a `--resume` fired INSIDE a wrap
    /// (`AOIDE_SESSION_ID` set) still resolves `env_parent` and must not
    /// have its parent cleared out from under it — `session kill` keeps
    /// resolving `c1` to the wrap that hosts it.
    #[test]
    fn a_resume_inside_a_wrap_keeps_the_env_parent() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env_sid = EnvVars::save(&["AOIDE_SESSION_ID"]);
        std::env::set_var("AOIDE_SESSION_ID", "w");
        let (_env, _root) = aoide_test_support::isolated_mail_root("resume-inside-wrap-keeps");

        // `w` carries one of THIS process's own real ancestors (its parent) —
        // the claim check (`resolve_parent_claim`) asks whether the claimed
        // wrap's pid really is in the claiming process's ancestry, and a fixture
        // wrap this process is not running under would be — correctly — refused.
        // Not this process's OWN pid: the kill guard below declines a target
        // that is the caller itself (a shared app, not a dedicated wrap).
        let host = pid_ancestry(std::process::id() as i32)
            .get(1)
            .copied()
            .expect("the test process has a parent") as u32;
        do_session_start(
            "w", Some("claude"), Some("/p"), None, None, Some(true), None, None, Some(host),
        );
        do_session_start(
            "c1", Some("claude"), Some("/p"), None, Some("w"), None, None, None, None,
        );

        hook_from_str(
            r#"{ "session_id": "c1", "hook_event_name": "SessionStart", "cwd": "/p", "source": "resume" }"#,
        );

        let s: SessionsFile = load_stage(&sessions_path()).unwrap();
        assert_eq!(
            s.sessions.iter().find(|s| s.session_id == "c1").unwrap().parent_session_id.as_deref(),
            Some("w"),
            "a resume inside a wrap keeps the env parent"
        );
        let (target, _chain) = kill_target("c1", &s.sessions)
            .expect("c1 must still resolve through the wrap that hosts it");
        assert_eq!(target.session_id, "w");
    }

    /// A hook process inside one sealed wrap, carrying another conducted
    /// wrap's id, may not give that wrap a parent edge: a send to it from the
    /// sealed wrap is held pending, never autogated.
    #[test]
    fn a_hook_naming_a_foreign_conducted_wrap_earns_no_autogate() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[
            "AOIDE_STAGE_DIR",
            "XDG_RUNTIME_DIR",
            "AOIDE_AUDIT_LOG",
            "AOIDE_CONDUCT_AUTOGATE",
        ]);
        let root = unique_stage("send-hook-foreign-wrap");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");

        let me = std::process::id() as i32;
        let kp = aoide_storage::identity::mint_ephemeral().unwrap();
        do_session_start(
            "attacker", Some("claude"), Some("/w"), None, None, None, None, None, Some(me as u32),
        );
        seal_test_session("attacker", me, "", &kp);
        let victim = "victim";
        let socket = conduct_socket_path(victim);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let _listener = UnixListener::bind(&socket).unwrap();
        do_session_start(
            victim,
            Some("claude"),
            Some("/w"),
            None,
            None,
            Some(true),
            Some(socket.to_str().unwrap()),
            None,
            None,
        );

        let payload = json!({ "session_id": victim, "hook_event_name": "UserPromptSubmit", "cwd": "/w" });
        hook_ensure_session_with(aoide_protocol::Door::Cli, &CLAUDE_PROFILE, &payload, victim, Some(me), true, |_| {
            Some("attacker".to_string())
        }, None);

        let rec = load_stage::<SessionsFile>(&sessions_path())
            .unwrap()
            .sessions
            .into_iter()
            .find(|s| s.session_id == victim)
            .unwrap();
        assert_eq!(rec.parent_session_id, None, "a hook names no edge of a conducted wrap");
        assert_eq!(rec.attested_spawner, None);

        let out = deliver_local_with(
            &send_invocation(&["go"], &[("id", victim)]),
            victim,
            test_resolver(kp.info().pubkey_hex.clone()),
        );
        assert_eq!(out.data.as_ref().unwrap()["gate"], "pending", "{}", out.message);
        assert_eq!(out.data.as_ref().unwrap()["delivered"], false);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A spawn-time stamp that a rewrite moved away from and then back to the
    /// same parent is not the spawn-time edge any more: the send is held
    /// pending. The first send proves the stamp did autogate while it stood.
    #[test]
    fn a_rewritten_edge_does_not_revive_its_old_stamp() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[
            "AOIDE_STAGE_DIR",
            "XDG_RUNTIME_DIR",
            "AOIDE_AUDIT_LOG",
            "AOIDE_CONDUCT_AUTOGATE",
        ]);
        let root = unique_stage("send-rewrite-revives-nothing");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");

        let me = std::process::id() as i32;
        let kp = aoide_storage::identity::mint_ephemeral().unwrap();
        do_session_start("orch", Some("claude"), Some("/w"), None, None, None, None, None, Some(me as u32));
        seal_test_session("orch", me, "", &kp);
        let id = "spawned";
        let socket = conduct_socket_path(id);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let _listener = UnixListener::bind(&socket).unwrap();
        do_session_start(
            id,
            Some("claude"),
            Some("/w"),
            None,
            Some("orch"),
            Some(true),
            Some(socket.to_str().unwrap()),
            None,
            None,
        );
        stamp_attested_spawner(id, Some("orch"));
        let send = || {
            deliver_local_with(
                &send_invocation(&["go"], &[("id", id)]),
                id,
                test_resolver(kp.info().pubkey_hex.clone()),
            )
        };

        let stamped = send();
        assert_eq!(stamped.data.as_ref().unwrap()["gate"], "autogate-parent", "{}", stamped.message);

        do_session_start(id, Some("claude"), Some("/w"), None, Some("elsewhere"), None, None, None, None);
        do_session_start(id, Some("claude"), Some("/w"), None, Some("orch"), None, None, None, None);
        let rewritten = send();
        assert_eq!(rewritten.data.as_ref().unwrap()["gate"], "pending", "{}", rewritten.message);
        assert_eq!(rewritten.data.as_ref().unwrap()["delivered"], false);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A parent edge the caller wrote with `session start
    /// --parent` carries no spawn-time stamp, so it earns no autogate. The
    /// send is held pending, exactly as an unrelated send is.
    #[test]
    fn bare_session_start_parent_earns_no_autogate() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[
            "AOIDE_STAGE_DIR",
            "XDG_RUNTIME_DIR",
            "AOIDE_AUDIT_LOG",
            "AOIDE_CONDUCT_AUTOGATE",
        ]);
        let root = unique_stage("send-high3-bare-parent");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");

        let me = std::process::id() as i32;
        let kp = aoide_storage::identity::mint_ephemeral().unwrap();
        do_session_start("orch", Some("claude"), Some("/w"), None, None, None, None, None, Some(me as u32));
        seal_test_session("orch", me, "local", &kp);

        let id = "bare-child";
        let socket = conduct_socket_path(id);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let _listener = UnixListener::bind(&socket).unwrap();
        do_session_start(
            id,
            Some("claude"),
            Some("/w"),
            None,
            Some("orch"),
            Some(true),
            Some(socket.to_str().unwrap()),
            None,
            None,
        );

        let out = deliver_local_with(
            &send_invocation(&["go"], &[("id", id)]),
            id,
            test_resolver(kp.info().pubkey_hex.clone()),
        );

        assert_eq!(
            out.data.as_ref().unwrap()["gate"],
            "pending",
            "a bare --parent edge is a caller's word, not a spawn: {}",
            out.message
        );
        assert_eq!(out.data.as_ref().unwrap()["delivered"], false);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The grant side keeps verifying: a spawn-time
    /// stamp earns the autogate only while the daemon's key verifies the
    /// parent's seal. A restarted daemon's key verifies nothing, so the send is
    /// held pending.
    #[test]
    fn autogate_refuses_a_spawn_stamp_whose_seal_does_not_verify() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[
            "AOIDE_STAGE_DIR",
            "XDG_RUNTIME_DIR",
            "AOIDE_AUDIT_LOG",
            "AOIDE_CONDUCT_AUTOGATE",
        ]);
        let root = unique_stage("send-autogate-unverified");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");

        let me = std::process::id() as i32;
        let kp = aoide_storage::identity::mint_ephemeral().unwrap();
        let restarted = aoide_storage::identity::mint_ephemeral().unwrap();
        do_session_start("orch", Some("claude"), Some("/w"), None, None, None, None, None, Some(me as u32));
        seal_test_session("orch", me, "", &kp);
        let id = "spawned-unverified";
        let socket = conduct_socket_path(id);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let _listener = UnixListener::bind(&socket).unwrap();
        do_session_start(
            id,
            Some("claude"),
            Some("/w"),
            None,
            Some("orch"),
            Some(true),
            Some(socket.to_str().unwrap()),
            None,
            None,
        );
        stamp_attested_spawner(id, Some("orch"));

        let out = deliver_local_with(
            &send_invocation(&["go"], &[("id", id)]),
            id,
            test_resolver(restarted.info().pubkey_hex.clone()),
        );

        assert_eq!(out.data.as_ref().unwrap()["gate"], "pending", "{}", out.message);
        assert_eq!(out.data.as_ref().unwrap()["delivered"], false);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The sibling form: two bare `--parent` edges naming one live
    /// parent are not siblings for the gate. Both sides must carry the stamp.
    #[test]
    fn bare_sibling_edges_earn_no_autogate() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[
            "AOIDE_STAGE_DIR",
            "XDG_RUNTIME_DIR",
            "AOIDE_AUDIT_LOG",
            "AOIDE_CONDUCT_AUTOGATE",
            "AOIDE_CONDUCT_SIBLING_AUTOGATE",
        ]);
        let root = unique_stage("send-high3-bare-sibling");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");
        std::env::remove_var("AOIDE_CONDUCT_SIBLING_AUTOGATE");

        let me = std::process::id() as i32;
        let kp = aoide_storage::identity::mint_ephemeral().unwrap();
        do_session_start("orch", Some("claude"), Some("/w"), None, None, None, None, None, None);
        do_session_start(
            "sib-a", Some("claude"), Some("/w"), None, Some("orch"), None, None, None, Some(me as u32),
        );
        seal_test_session("sib-a", me, "", &kp);
        let target = "sib-b";
        let socket = conduct_socket_path(target);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let _listener = UnixListener::bind(&socket).unwrap();
        do_session_start(
            target,
            Some("claude"),
            Some("/w"),
            None,
            Some("orch"),
            Some(true),
            Some(socket.to_str().unwrap()),
            None,
            None,
        );

        let out = deliver_local_with(
            &send_invocation(&["hey"], &[("id", target)]),
            target,
            test_resolver(kp.info().pubkey_hex.clone()),
        );

        assert_eq!(out.data.as_ref().unwrap()["gate"], "pending", "{}", out.message);
        assert_eq!(out.data.as_ref().unwrap()["delivered"], false);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A pruned spawner's id registered again is not the spawner. The protected
    /// survivor keeps its edge to that id, but the prune dropped its spawn
    /// stamp, so a send from the id's new holder is held pending. The first
    /// send proves the stamp did autogate while the spawner stood.
    #[test]
    fn a_spawner_id_registered_again_after_a_prune_earns_no_autogate() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&[
            "AOIDE_STAGE_DIR",
            "XDG_RUNTIME_DIR",
            "AOIDE_AUDIT_LOG",
            "AOIDE_CONDUCT_AUTOGATE",
            "AOIDE_DAEMON_SOCKET",
        ]);
        let root = unique_stage("send-pruned-spawner-reused");
        let stage = root.join("stage");
        std::fs::create_dir_all(&stage).unwrap();
        std::env::set_var("AOIDE_STAGE_DIR", &stage);
        std::env::set_var("XDG_RUNTIME_DIR", &root);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("log"));
        std::env::set_var("AOIDE_DAEMON_SOCKET", root.join("no-such-aoided.sock"));
        std::env::remove_var("AOIDE_CONDUCT_AUTOGATE");

        let me = std::process::id() as i32;
        let kp = aoide_storage::identity::mint_ephemeral().unwrap();
        let register_spawner = || {
            do_session_start("P", Some("claude"), Some("/w"), None, None, None, None, None, Some(me as u32));
            seal_test_session("P", me, "", &kp);
        };
        register_spawner();
        // The survivor runs as a child of this process, so the sender walk from
        // this process finds `P` and never the survivor.
        let mut child = std::process::Command::new("sleep").arg("30").spawn().unwrap();
        let wrap_pid = child.id() as i32;
        let id = "survivor";
        let socket = conduct_socket_path(id);
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let _listener = UnixListener::bind(&socket).unwrap();
        do_session_start(
            id,
            Some("claude"),
            Some("/w"),
            None,
            Some("P"),
            Some(true),
            Some(socket.to_str().unwrap()),
            None,
            Some(wrap_pid as u32),
        );
        stamp_attested_spawner(id, Some("P"));
        seal_test_session(id, wrap_pid, "", &kp);
        let load = |sid: &str| {
            load_stage::<SessionsFile>(&sessions_path())
                .unwrap()
                .sessions
                .into_iter()
                .find(|s| s.session_id == sid)
        };
        assert!(crate::graph::identity::is_protected_live_wrap(&load(id).unwrap()), "control: protected");
        let send = || {
            deliver_local_with(
                &send_invocation(&["go"], &[("id", id)]),
                id,
                test_resolver(kp.info().pubkey_hex.clone()),
            )
        };
        let stamped = send();
        assert_eq!(stamped.data.as_ref().unwrap()["gate"], "autogate-parent", "{}", stamped.message);

        let mut file: SessionsFile = load_stage(&sessions_path()).unwrap();
        file.sessions.iter_mut().find(|s| s.session_id == "P").unwrap().state = "done".into();
        write_stage(&sessions_path(), &file).unwrap();
        let pruned = crate::graph::prune(&flag_invocation(&["session", "prune"], &[]));
        assert_eq!(pruned.data.as_ref().unwrap()["removed"], json!(["P"]), "{}", pruned.message);
        register_spawner();

        let reused = send();
        assert_eq!(reused.data.as_ref().unwrap()["gate"], "pending", "{}", reused.message);
        assert_eq!(reused.data.as_ref().unwrap()["delivered"], false);
        let survivor = load(id).expect("the protected survivor is kept");
        assert_eq!(survivor.parent_session_id.as_deref(), Some("P"), "it keeps its edge");
        assert_eq!(survivor.attested_spawner, None, "and the prune dropped its spawn stamp");
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A protected live wrap registered as this process, with its `hooks.json`
    /// phase `stopped`, for the hook start tests below.
    fn protected_wrap_for_hook_start(kp: &aoide_storage::identity::Keypair) {
        protected_wrap_named("wrap", kp);
    }

    fn protected_wrap_named(id: &str, kp: &aoide_storage::identity::Keypair) {
        let me = std::process::id() as i32;
        do_session_start(
            id,
            Some("claude"),
            Some("/w"),
            None,
            None,
            Some(true),
            Some("/nonexistent/wrap.sock"),
            None,
            Some(me as u32),
        );
        seal_test_session(id, me, "", kp);
        let mut hooks: HooksFile = load_stage(&hooks_path()).unwrap_or_default();
        crate::graph::upsert_hook(&mut hooks.hooks, id, "stopped", &now_iso_utc());
        write_stage(&hooks_path(), &hooks).unwrap();
    }

    /// The whole hook door's SessionStart on a protected wrap, with `cwd`: the
    /// verdict is `inner`, and nothing lands after it. No `sessionStartAt`, no
    /// `harnessSessionId`, no `contextCeiling`, no phase fold, and both roster
    /// files byte-identical.
    fn assert_a_protected_hook_start_lands_nothing(tag: &str, cwd: &str, inner: &str) {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["HYPRLAND_INSTANCE_SIGNATURE", "AOIDE_AUDIT_LOG"]);
        std::env::remove_var("HYPRLAND_INSTANCE_SIGNATURE");
        let (_root_env, root) = aoide_test_support::isolated_mail_root(tag);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("audit.log"));
        let kp = aoide_storage::identity::mint_ephemeral().unwrap();
        protected_wrap_for_hook_start(&kp);
        let sessions = std::fs::read(sessions_path()).unwrap();
        let phases = std::fs::read(hooks_path()).unwrap();
        let payload = format!(
            r#"{{ "session_id": "wrap", "hook_event_name": "SessionStart", "cwd": "{cwd}", "context_ceiling": 200000 }}"#
        );

        let me = std::process::id() as i32;
        let claude = agent_profile(CLAUDE_PROFILE.name).unwrap();
        let out = hook_for_profile_gated(Door::Cli, claude, &payload, false, Some(me), None);

        assert_eq!(out.data.as_ref().unwrap()["innerStatus"], inner, "{}", out.message);
        let rec = load_stage::<SessionsFile>(&sessions_path())
            .unwrap()
            .sessions
            .into_iter()
            .find(|s| s.session_id == "wrap")
            .unwrap();
        assert_eq!(rec.session_start_at, None, "no sessionStartAt");
        assert_eq!(rec.harness_session_id, None, "no harnessSessionId");
        assert_eq!(rec.context_ceiling, None, "no contextCeiling");
        assert_eq!(std::fs::read(sessions_path()).unwrap(), sessions, "sessions.json is byte-identical");
        assert_eq!(std::fs::read(hooks_path()).unwrap(), phases, "the stopped phase is not folded");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_refused_hook_start_on_a_protected_wrap_lands_nothing() {
        assert_a_protected_hook_start_lands_nothing("hook-start-refused-lands", "/elsewhere", "Error");
    }

    #[test]
    fn a_same_fields_hook_start_on_a_protected_wrap_lands_nothing() {
        assert_a_protected_hook_start_lands_nothing("hook-start-no-op-lands", "/w", "Ok");
    }

    /// The world a hook naming a protected wrap runs in: the wrap, an audit log
    /// of its own, and no compositor. The caller holds `env_lock`.
    fn forged_hook_world(tag: &str) -> (EnvVars, aoide_test_support::EnvSaver, PathBuf) {
        forged_hook_world_for(tag, "wrap")
    }

    fn forged_hook_world_for(
        tag: &str,
        wrap_id: &str,
    ) -> (EnvVars, aoide_test_support::EnvSaver, PathBuf) {
        let env = EnvVars::save(&["HYPRLAND_INSTANCE_SIGNATURE", "AOIDE_AUDIT_LOG"]);
        std::env::remove_var("HYPRLAND_INSTANCE_SIGNATURE");
        let (root_env, root) = aoide_test_support::isolated_mail_root(tag);
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("audit.log"));
        let kp = aoide_storage::identity::mint_ephemeral().unwrap();
        protected_wrap_named(wrap_id, &kp);
        (env, root_env, root)
    }

    fn wrap_audit_lines(root: &std::path::Path) -> Vec<String> {
        std::fs::read_to_string(root.join("audit.log"))
            .unwrap_or_default()
            .lines()
            .filter(|l| l.contains("live-sealed-wrap"))
            .map(str::to_string)
            .collect()
    }

    fn stage_bytes() -> (Vec<u8>, Vec<u8>) {
        (std::fs::read(sessions_path()).unwrap(), std::fs::read(hooks_path()).unwrap())
    }

    fn hook_phase(id: &str) -> Option<String> {
        load_stage::<HooksFile>(&hooks_path())
            .unwrap_or_default()
            .hooks
            .into_iter()
            .find(|h| h.session_id == id)
            .map(|h| h.phase)
    }

    fn stored(id: &str) -> Option<SessionRecord> {
        load_stage::<SessionsFile>(&sessions_path())
            .unwrap()
            .sessions
            .into_iter()
            .find(|s| s.session_id == id)
    }

    /// A permission prompt reported under a protected wrap's own id is ignored
    /// whole: the phase is not written, which also keeps the notifications summons from
    /// being raised (it is spawned from that arm, after the phase). The refusal
    /// is audited on the door the hook arrived on.
    #[test]
    fn a_forged_awaiting_naming_a_protected_wrap_writes_nothing_and_is_audited() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let (_env, _root_env, root) = forged_hook_world("forged-awaiting");
        let me = std::process::id() as i32;
        let claude = agent_profile(CLAUDE_PROFILE.name).unwrap();
        let payload = |id: &str| {
            format!(
                r#"{{ "session_id": "{id}", "hook_event_name": "Notification", "notification_type": "permission_prompt", "message": "Claude needs your permission to use Bash", "cwd": "/w" }}"#
            )
        };

        hook_for_profile_gated(Door::Cli, claude, &payload("plain"), false, Some(me), None);
        assert_eq!(hook_phase("plain").as_deref(), Some("awaiting"), "control: this payload reaches the awaiting arm");
        let (sessions, phases) = stage_bytes();

        let out = hook_for_profile_gated(Door::Daemon, claude, &payload("wrap"), false, Some(me), None);

        assert_eq!(out.data.as_ref().unwrap()["reason"], "live-sealed-wrap", "{}", out.message);
        assert_eq!(out.data.as_ref().unwrap()["action"], "none");
        assert_ne!(hook_phase("wrap").as_deref(), Some("awaiting"), "the wrap's phase is not forged");
        assert_eq!(stage_bytes(), (sessions, phases), "both roster files are byte-identical");
        let audit = wrap_audit_lines(&root);
        assert_eq!(audit.len(), 1, "one audit line: {audit:?}");
        assert!(audit[0].contains("\"door\":\"daemon\""), "the line names the door the hook arrived on: {audit:?}");
        assert!(audit[0].contains("`wrap`"), "and the wrap: {audit:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Every other event class, and one the profile does not map at all, is
    /// ignored the same way: no phase, no `contextCeiling`, no
    /// `harnessSessionId`, no window and no chain filled, no sub-agent node
    /// spawned or ended, and no end. The hook process stands under a window
    /// owner, so an unguarded hook would bind the wrap's empty window.
    #[cfg(unix)]
    #[test]
    fn a_forged_hook_naming_a_protected_wrap_stamps_binds_and_spawns_nothing() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let (_env, _root_env, root) = forged_hook_world("forged-turns");
        let me = std::process::id() as i32;
        let ancestry = crate::graph::window::pid_ancestry(me);
        assert!(ancestry.len() >= 3, "the test process has a window owner above it");
        let mut hook = std::process::Command::new("sleep").arg("30").spawn().unwrap();
        let hook_pid = hook.id() as i32;
        let claude = agent_profile(CLAUDE_PROFILE.name).unwrap();
        let payload = |id: &str, event: &str, extra: &str| {
            format!(
                r#"{{ "session_id": "{id}", "hook_event_name": "{event}", "cwd": "/w", "context_ceiling": 200000{extra} }}"#
            )
        };

        let control = hook_for_profile_gated(
            Door::Cli, claude, &payload("plain", "UserPromptSubmit", r#", "user_prompt": "go""#), false, Some(hook_pid), None,
        );
        let plain = stored("plain").unwrap_or_else(|| panic!("control: the hook registers a session: {}", control.message));
        assert!(plain.window_address.is_empty(), "control: a hook binds no window");
        assert_eq!(plain.context_ceiling, Some(200000), "control: and stamp a ceiling");
        assert_eq!(plain.harness_session_id.as_deref(), Some("plain"));
        let (sessions, phases) = stage_bytes();
        assert!(stored("wrap").unwrap().window_address.is_empty(), "the wrap holds no window");

        let events = [
            ("UserPromptSubmit", r#", "user_prompt": "go""#),
            ("Stop", ""),
            ("PreToolUse", r#", "tool_name": "Bash", "tool_use_id": "tu1""#),
            ("PreToolUse", r#", "tool_name": "Task", "tool_use_id": "tuT", "tool_input": { "description": "look" }"#),
            ("PostToolUse", r#", "tool_name": "Bash", "tool_use_id": "tu1""#),
            ("SubagentStart", r#", "parent_tool_use_id": "tuT", "agent_type": "Explore""#),
            ("SubagentStop", r#", "parent_tool_use_id": "tuT""#),
            ("Notification", r#", "notification_type": "idle_prompt""#),
            ("SessionEnd", ""),
            ("PreCompact", ""),
        ];
        for (n, (event, extra)) in events.iter().enumerate() {
            let out = hook_for_profile_gated(
                Door::Cli, claude, &payload("wrap", event, extra), false, Some(hook_pid), None,
            );
            assert_eq!(out.data.as_ref().unwrap()["reason"], "live-sealed-wrap", "{event}: {}", out.message);
            assert_eq!(stage_bytes(), (sessions.clone(), phases.clone()), "{event} left both roster files byte-identical");
            assert_eq!(wrap_audit_lines(&root).len(), n + 1, "{event} is audited");
        }
        let wrap = stored("wrap").unwrap();
        assert_eq!(wrap.context_ceiling, None);
        assert_eq!(wrap.harness_session_id, None);
        assert!(wrap.window_address.is_empty() && wrap.hook_ancestry.is_empty(), "no window and no chain");
        assert_ne!(wrap.state, "done", "the wrap is not ended");
        let _ = hook.kill();
        let _ = hook.wait();
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The notifications' approve/deny card is raised by a detached `aoide session
    /// permit` that the phase arm spawns, which no in-process test can see (under
    /// libtest `spawn_summons` re-enters nothing). So this runs the REAL hook
    /// binary against a fake shellbridge: a conductable record that is not
    /// protected gets its card (the control), and a protected wrap gets none.
    #[cfg(unix)]
    #[test]
    fn a_forged_awaiting_raises_no_summons_card_for_a_protected_wrap() {
        use std::io::Write as _;
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let (_env, _root_env, root) = forged_hook_world("forged-summons");
        let _runtime_env = EnvVars::save(&["XDG_RUNTIME_DIR", "AOIDE_NOTIFICATIONS_PERMIT"]);
        let runtime = unique_stage("forged-summons-run");
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::remove_var("AOIDE_NOTIFICATIONS_PERMIT");
        std::fs::create_dir_all(runtime.join("aoide")).unwrap();
        let bridge = UnixListener::bind(runtime.join("aoide").join("shellbridge.sock")).unwrap();
        bridge.set_nonblocking(true).unwrap();
        let me = std::process::id();
        do_session_start(
            "unsealed", Some("claude"), Some("/w"), None, None, Some(true), Some("/nonexistent/unsealed.sock"), None, Some(me),
        );
        let run_hook = |id: &str| {
            let payload = format!(
                r#"{{ "session_id": "{id}", "hook_event_name": "Notification", "notification_type": "permission_prompt", "message": "Claude needs your permission to use Bash", "cwd": "/w" }}"#
            );
            let mut child = std::process::Command::new(built_aoide_bin())
                .args(["session", "hook", "--agent", "claude"])
                .env_remove("AOIDE_SESSION_ID")
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .expect("the built aoide binary runs");
            child.stdin.take().unwrap().write_all(payload.as_bytes()).unwrap();
            assert!(child.wait().unwrap().success(), "a hook never fails its harness");
        };

        run_hook("unsealed");
        let mut card = accept_one(&bridge, "the unsealed conductable record gets its summons card");
        let line = String::from_utf8(read_delivery(&mut card, "the card is one line")).unwrap();
        assert!(line.contains("notificationspush") && line.contains("permit-unsealed"), "control: {line}");

        run_hook("wrap");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while std::time::Instant::now() < deadline {
            assert!(bridge.accept().is_err(), "a protected wrap raised a summons card");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert_ne!(hook_phase("wrap").as_deref(), Some("awaiting"), "and its phase is not forged");
        let audit = wrap_audit_lines(&root);
        assert!(
            audit.iter().any(|l| l.contains("\"door\":\"cli\"") && l.contains("a hook naming `wrap`")),
            "the refusal is audited on the door the hook arrived on: {audit:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&runtime);
    }

    /// What a wrap hosts is unaffected: its harness child reports under an id of
    /// its own, and every one of that child's hooks lands on the child. The
    /// phase arm runs for it, `awaiting` included, and the wrap's record is
    /// not touched.
    #[test]
    fn a_protected_wraps_harness_child_hooks_still_land_on_the_child() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let (_env, _root_env, root) = forged_hook_world("forged-child");
        let me = std::process::id() as i32;
        let claude = agent_profile(CLAUDE_PROFILE.name).unwrap();
        let payload = |event: &str, extra: &str| {
            format!(
                r#"{{ "session_id": "harness-uuid", "hook_event_name": "{event}", "cwd": "/w", "context_ceiling": 200000{extra} }}"#
            )
        };
        let wrap_before = serde_json::to_value(stored("wrap").unwrap()).unwrap();
        let since = now_iso_utc();

        for (event, extra) in [
            ("SessionStart", ""),
            ("UserPromptSubmit", r#", "user_prompt": "go""#),
            ("Notification", r#", "notification_type": "permission_prompt", "message": "Claude needs your permission to use Bash""#),
        ] {
            let out = hook_for_profile_gated(Door::Cli, claude, &payload(event, extra), false, Some(me), Some("wrap"));
            assert_eq!(out.data.as_ref().unwrap()["action"], "applied", "{event}: {}", out.message);
        }

        assert_eq!(hook_phase("harness-uuid").as_deref(), Some("awaiting"), "the child's phase arm ran");
        let child = stored("harness-uuid").expect("the child is registered");
        assert_eq!(child.parent_session_id.as_deref(), Some("wrap"));
        assert_eq!(child.context_ceiling, Some(200000));
        assert_eq!(child.harness_session_id.as_deref(), Some("harness-uuid"));
        assert_eq!(
            crate::graph::wait_ready("claude", "wrap", &since, std::time::Duration::from_millis(500)),
            crate::graph::Ready::Verified,
            "readiness opens on the child's SessionStart"
        );
        let wrap_after = serde_json::to_value(stored("wrap").unwrap()).unwrap();
        assert_eq!(wrap_after, wrap_before, "the wrap's own record is untouched");
        assert!(wrap_audit_lines(&root).is_empty(), "nothing the child sent is refused or audited");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The `sub:` namespace belongs to the sub-agent hooks: a harness's
    /// SessionStart under such an id registers nothing, while a Task tool call
    /// still spawns its `sub:` node.
    #[test]
    fn a_hook_start_under_a_sub_prefixed_id_registers_nothing_while_a_task_still_spawns_its_node() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["HYPRLAND_INSTANCE_SIGNATURE", "AOIDE_AUDIT_LOG"]);
        std::env::remove_var("HYPRLAND_INSTANCE_SIGNATURE");
        let (_root_env, root) = aoide_test_support::isolated_mail_root("hook-start-sub-id");
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("audit.log"));
        let me = std::process::id() as i32;
        let claude = agent_profile(CLAUDE_PROFILE.name).unwrap();
        let hook = |payload: &str| hook_for_profile_gated(Door::Cli, claude, payload, false, Some(me), None);

        let start = hook(r#"{ "session_id": "sub:x", "hook_event_name": "SessionStart", "cwd": "/w" }"#);

        assert_eq!(start.data.as_ref().unwrap()["innerStatus"], "Usage", "{}", start.message);
        assert!(stored("sub:x").is_none(), "no record is registered under a reserved id");

        hook(r#"{ "session_id": "owner", "hook_event_name": "SessionStart", "cwd": "/w" }"#);
        hook(
            r#"{ "session_id": "owner", "hook_event_name": "PreToolUse", "cwd": "/w", "tool_name": "Task",
                 "tool_use_id": "tuT", "tool_input": { "description": "look", "subagent_type": "Explore" } }"#,
        );
        let node = stored("sub:tuT").expect("a Task call still creates its sub-agent node");
        assert_eq!(node.kind.as_deref(), Some("subagent"));
        assert_eq!(node.parent_session_id.as_deref(), Some("owner"));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A forged SessionStart under the id of a live `sub:` node is refused
    /// before anything is written, `clear_stale_parent` included: with no wrap
    /// and no claim it would otherwise clear the node's `parentSessionId`.
    #[test]
    fn a_forged_hook_start_under_a_live_sub_node_leaves_its_parent_alone() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["HYPRLAND_INSTANCE_SIGNATURE", "AOIDE_AUDIT_LOG"]);
        std::env::remove_var("HYPRLAND_INSTANCE_SIGNATURE");
        let (_root_env, root) = aoide_test_support::isolated_mail_root("hook-start-live-sub");
        std::env::set_var("AOIDE_AUDIT_LOG", root.join("audit.log"));
        let me = std::process::id() as i32;
        let claude = agent_profile(CLAUDE_PROFILE.name).unwrap();
        let hook = |payload: &str| hook_for_profile_gated(Door::Cli, claude, payload, false, Some(me), None);
        hook(r#"{ "session_id": "owner", "hook_event_name": "SessionStart", "cwd": "/w" }"#);
        hook(
            r#"{ "session_id": "owner", "hook_event_name": "PreToolUse", "cwd": "/w", "tool_name": "Task",
                 "tool_use_id": "tuT", "tool_input": { "description": "look", "subagent_type": "Explore" } }"#,
        );
        let node = serde_json::to_value(stored("sub:tuT").expect("control: the Task node exists")).unwrap();
        assert_eq!(node["parentSessionId"], "owner", "control: it hangs under its owner");

        let out = hook(r#"{ "session_id": "sub:tuT", "hook_event_name": "SessionStart", "cwd": "/w" }"#);

        assert_eq!(out.data.as_ref().unwrap()["innerStatus"], "Usage", "{}", out.message);
        assert_eq!(serde_json::to_value(stored("sub:tuT")).unwrap(), node, "the node is untouched");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A protected live wrap holding a `sub:` id from before the prefix was
    /// reserved, and forged payloads that name it through a field other than
    /// `session_id` (so the hook door's own guard never sees it). They arrive
    /// under an ordinary session's id, and each must leave the wrap's record
    /// and its phase as they were.
    fn assert_forged_payloads_leave_a_sub_prefixed_wrap_alone(tag: &str, fragments: &[&str]) {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let (_env, _root_env, root) = forged_hook_world_for(tag, "sub:x");
        let me = std::process::id() as i32;
        let claude = agent_profile(CLAUDE_PROFILE.name).unwrap();
        let hook = |fragment: &str| {
            let payload = format!(r#"{{ "session_id": "plain", "cwd": "/w", {fragment} }}"#);
            hook_for_profile_gated(Door::Cli, claude, &payload, false, Some(me), None)
        };
        hook(r#""hook_event_name": "UserPromptSubmit", "user_prompt": "go""#);
        let wrap = || (serde_json::to_value(stored("sub:x")).unwrap(), hook_phase("sub:x"));
        let before = wrap();
        assert_eq!(before.0["sessionId"], "sub:x", "control: the wrap is on the roster");
        assert_eq!(before.1.as_deref(), Some("stopped"));

        for fragment in fragments {
            let out = hook(fragment);
            assert_eq!(out.data.as_ref().unwrap()["action"], "applied", "{fragment}: {}", out.message);
            assert_eq!(wrap(), before, "the wrap survives {fragment}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The Task call and both SubagentStart shapes create or enrich `sub:<id>`;
    /// on a wrap that holds the id they would re-kind it.
    #[test]
    fn a_forged_subagent_spawn_naming_a_protected_sub_prefixed_wrap_leaves_it_alone() {
        assert_forged_payloads_leave_a_sub_prefixed_wrap_alone(
            "forged-sub-spawn",
            &[
                r#""hook_event_name": "PreToolUse", "tool_name": "Task", "tool_use_id": "x""#,
                r#""hook_event_name": "SubagentStart", "parent_tool_use_id": "x", "agent_type": "Explore""#,
                r#""hook_event_name": "SubagentStart", "agent_id": "x", "agent_type": "Explore""#,
            ],
        );
    }

    /// A returning Task and both SubagentStop shapes remove `sub:<id>`.
    #[test]
    fn a_forged_subagent_end_naming_a_protected_sub_prefixed_wrap_leaves_it_alone() {
        assert_forged_payloads_leave_a_sub_prefixed_wrap_alone(
            "forged-sub-end",
            &[
                r#""hook_event_name": "PostToolUse", "tool_name": "Task", "tool_use_id": "x""#,
                r#""hook_event_name": "SubagentStop", "parent_tool_use_id": "x""#,
                r#""hook_event_name": "SubagentStop", "agent_id": "x""#,
            ],
        );
    }

    /// An async dispatch's PostToolUse renames `sub:<tool_use_id>`.
    #[test]
    fn a_forged_subagent_rekey_naming_a_protected_sub_prefixed_wrap_leaves_it_alone() {
        assert_forged_payloads_leave_a_sub_prefixed_wrap_alone(
            "forged-sub-rekey",
            &[
                r#""hook_event_name": "PostToolUse", "tool_name": "Task", "tool_use_id": "x",
                   "tool_response": { "isAsync": true, "agentId": "y" }"#,
            ],
        );
    }

    /// A tool run "inside" `sub:<id>` writes that owner's phase and activity.
    #[test]
    fn a_forged_owner_naming_a_protected_sub_prefixed_wrap_writes_no_phase_or_activity() {
        assert_forged_payloads_leave_a_sub_prefixed_wrap_alone(
            "forged-sub-owner",
            &[
                r#""hook_event_name": "PreToolUse", "tool_name": "Bash", "parent_tool_use_id": "x""#,
                r#""hook_event_name": "PostToolUse", "tool_name": "Bash", "parent_tool_use_id": "x""#,
            ],
        );
    }

    /// Spawn readiness reads the harness child's own record, never the wrap's,
    /// so under a protected wrap the child's SessionStart still opens it.
    #[test]
    fn a_protected_wraps_harness_child_still_opens_readiness() {
        let _guard = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["HYPRLAND_INSTANCE_SIGNATURE"]);
        std::env::remove_var("HYPRLAND_INSTANCE_SIGNATURE");
        let (_root_env, root) = aoide_test_support::isolated_mail_root("hook-start-protected-ready");
        let kp = aoide_storage::identity::mint_ephemeral().unwrap();
        protected_wrap_for_hook_start(&kp);
        let since = now_iso_utc();

        let me = std::process::id() as i32;
        let claude = agent_profile(CLAUDE_PROFILE.name).unwrap();
        let payload = r#"{ "session_id": "harness-uuid", "hook_event_name": "SessionStart", "cwd": "/w" }"#;
        hook_for_profile_gated(Door::Cli, claude, payload, false, Some(me), Some("wrap"));

        let ready = crate::graph::wait_ready("claude", "wrap", &since, std::time::Duration::from_millis(500));
        assert_eq!(ready, crate::graph::Ready::Verified);
        let _ = std::fs::remove_dir_all(&root);
    }
}
