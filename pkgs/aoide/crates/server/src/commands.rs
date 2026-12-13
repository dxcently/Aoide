//! The server domain's CLI commands: `a2a serve`'s door-hint handler and
//! `daemon` (the aoided skeleton).
//!
//! Moved from the root package's `src/commands/a2a.rs` + the server half of
//! `src/commands/infra.rs` (Phase 9 restructure,
//! docs/architecture/PACKAGE-LAYOUT.md): a domain's CLI commands live with the
//! domain. The root package's `commands::all()` calls [`register_infra`]
//! directly after its own root-coupled `mcp serve` registration and
//! [`register_a2a_serve`] directly before
//! `aoide_client::commands::register_nodes`, so `schema --json` order never
//! shifts.
//!
//! `shellbridge` belongs with the graphical binary (`strillix`), not core
//! (docs/architecture/PACKAGE-LAYOUT.md), so its registration lives there and
//! not in `commands::all()`, which does not name it.
//!
//! `a2a serve` itself is a long-running blocking server, so the root
//! package's `run_cli` special-cases its launch exactly like
//! `mcp serve --stdio`/`conductor`; the `serve` handler below only covers the
//! non-Cli-door / metadata path. (`mcp serve`'s handler stays in the ROOT
//! package — it reads the assembled registry's tool count, the one coupling
//! the DI seam cannot sever.)

use aoide_protocol::caller::Level;
use aoide_protocol::output::Outcome;
use aoide_protocol::registry::{arg, cmd, flag, Registry};
use aoide_protocol::{Door, Invocation};
use serde_json::json;

/// `events tail`'s launch-record handler (P-D3, `docs/architecture/
/// AOIDED.md`'s "L1" section, "Terminal reachability" paragraph) — the
/// SAME shape `handle_a2a_serve`/`aoide_secrets::commands::
/// handle_secrets_watch` already hold for a foreground/blocking command:
/// this only gates the door and reports where the actual tail loop lives;
/// the blocking loop itself (`crate::events::tail`) runs from `cli`'s
/// `special` hook, dispatched to AFTER this handler records the launch
/// attempt through the single audit log. CLI-only — a follow-style command
/// that blocks a connection until Ctrl-C makes no sense over MCP/A2A,
/// exactly the reasoning `secrets watch` already established for the same
/// shape of command.
fn handle_events_tail(_inv: &Invocation) -> Outcome {
    Outcome::ok("events.tail", "following aoided's own events feed").with_data(json!({
        "eventsPath": crate::daemon::events_path(&crate::daemon::socket_path()).to_string_lossy(),
    }))
}

/// `a2a serve`'s handler. On the Cli door this is only ever reached via
/// `run_cli`'s special-case (dispatch first, to record the launch, THEN
/// block in the accept loop); on any other door (e.g. an MCP `tools/call`
/// for `a2a.serve`) it never blocks that door, it just reports how to
/// actually raise the server.
fn handle_a2a_serve(inv: &Invocation) -> Outcome {
    let (bind, port) = crate::a2a::resolve_bind_port(inv);
    Outcome::ok(
        "a2a.serve",
        format!("raising the A2A server on http://{bind}:{port}/"),
    )
    .with_data(json!({ "interactive": true, "bind": bind, "port": port }))
}

/// `mail serve`'s handler (H1) — `handle_a2a_serve`'s exact shape, one
/// listener over. On the Cli door this is only ever reached via `run_cli`'s
/// special-case (dispatch first, to record the launch, THEN block in the accept
/// loop); on any other door it never blocks that door, it just reports how to
/// raise the adapter.
fn handle_mail_serve(inv: &Invocation) -> Outcome {
    let port = crate::a2a::resolve_mail_adapter_port(inv);
    Outcome::ok(
        "mail.serve",
        format!("raising the mail adapter on http://127.0.0.1:{port}/ (loopback only)"),
    )
    .with_data(json!({ "interactive": true, "port": port }))
}

fn handle_daemon(inv: &Invocation) -> Outcome {
    let log = aoide_protocol::audit_log_path(inv);
    let status = crate::daemon::run(log);
    Outcome::ok("daemon", "aoided skeleton self-check complete").with_data(status)
}

/// `daemon`, registered directly after the root package's own `mcp serve`
/// entry (the historical pre-`graph` order).
pub fn register_infra(r: &mut Registry) {
    r.insert(cmd!(
        path: ["daemon"],
        summary: "Run the aoided daemon skeleton (policy, lint, gate, single audit log).",
        args: [],
        flags: [flag!("audit-log", "string", "Override the audit log path (default aoide.auditLog).")],
        gated: false,
        implemented: true,
        handler: handle_daemon,
        brief: "Run aoided: policy, lint, gate and the single audit log.",
        kind: "none", verb: "serve",
    ));
}

/// `events tail`, appended newest (P-D3) — see [`handle_events_tail`]'s doc
/// for the door-policy reasoning. `--class` is a comma-separated filter
/// (the same convention `secrets add --consumers` already uses for a
/// multi-value flag over this registry's flat `BTreeMap<String,String>`
/// flag model — there is no repeatable-flag primitive to reach for
/// instead); omitted or empty means every class.
pub fn register_events(r: &mut Registry) {
    r.insert(cmd!(
        path: ["events", "tail"],
        summary: "Foreground, line-mode follow of aoided's own events feed (the secrets-mirror's name-only lines, the #69 hand-edit watcher, and any future producer). Blocks until Ctrl-C. CLI-only — a follow-style command makes no sense over MCP/A2A.",
        args: [],
        flags: [flag!("class", "string", "Only print events whose `class` matches (comma-separated; default: every class).")],
        gated: false,
        implemented: true,
        handler: handle_events_tail,
        examples: ["events tail", "events tail --class secret", "events tail --class secret,audit --json"],
        brief: "Follow aoided's own events feed.",
        doors: &[Door::Cli],
        kind: "event", verb: "watch",
    ));
}

/// `a2a serve`, registered directly before `aoide-client`'s four `agent`
/// commands (the historical `a2a` group order).
pub fn register_a2a_serve(r: &mut Registry) {
    r.insert(cmd!(
        path: ["a2a", "serve"],
        summary: "Run the A2A (Agent2Agent) server: expose aoide-orchestrated sessions as a discoverable A2A agent (AgentCard + message/send + tasks/get). Localhost, user-only, off by default.",
        args: [],
        flags: [
            flag!("port", "int", "Override the A2A HTTP port (default aoide.a2a.port)."),
            flag!("bind", "string", "Override the A2A HTTP bind address (default aoide.a2a.bindAddress)."),
            flag!("spawn-agent", "string", "Override the command message/send's spawn path conducts (default aoide.a2a.spawnAgent; empty = spawning disabled)."),
            flag!("node-name", "string", "Override this instance's aoide/graphSummary instance name (default: the OS hostname)."),
            flag!("token-file", "string", "Path to a file holding the shared secret an inbound message/send must present (Authorization: Bearer <token>) (default aoide.a2a.tokenFile; empty = no token required, loopback keeps today's automatic trust)."),
            flag!("bearer-secret", "string", "Name of a secret, resolved fresh on every request through the local secrets broker, this door expects as its inbound Authorization: Bearer token (default AOIDE_A2A_BEARER_SECRET; empty = not configured). Takes precedence over --token-file when set; a broker resolve failure fails closed."),
            flag!("discovery-advertise", "bool", "Force this instance's own discovery advertisement (name + ssh hop user@host, nothing more) on for this process's lifetime — UDP broadcast on the fixed LAN port, ~30s jittered cadence, for aoide node discover/invite to hear (default aoide.a2a.discoveryAdvertise / AOIDE_DISCOVERY_ADVERTISE; off by default — the runtime switch is aoide node advertise on|off; discovery grants nothing, docs/architecture/PAIRING.md)."),
        ],
        gated: false,
        implemented: true,
        handler: handle_a2a_serve,
        brief: "Serve conducted sessions over A2A (Agent2Agent).",
        launches: true,
        kind: "none", verb: "serve",
    ));
}

/// `mail serve`, registered directly after `a2a serve` — its sibling listener
/// (H1): the loopback mail adapter a TLS-terminating front points at, whose
/// whole method set is the three mail methods and the stripped card.
pub fn register_mail_serve(r: &mut Registry) {
    r.insert(cmd!(
        path: ["mail", "serve"],
        summary: "Run the mail-only adapter (H1): the loopback listener a TLS-terminating front points at, serving aoide/mailDeposit, aoide/mailPoll, aoide/binding and the stripped AgentCard, and no other method. Binds 127.0.0.1 only, off by default.",
        args: [],
        flags: [flag!("port", "int", "Override the mail adapter's loopback port (default 8712 / AOIDE_MAIL_ADAPTER_PORT).")],
        gated: false,
        implemented: true,
        handler: handle_mail_serve,
        kind: "none", verb: "serve",
    ));
}

/// `mcp token add|list|remove` and `mcp person set`: Cli door only. The MCP door is
/// never given them, so an agent cannot reach them over the wire.
pub fn register_mcp_tokens(r: &mut Registry) {
    r.insert(cmd!(
        path: ["mcp", "token", "add"],
        summary: "Mint an MCP token for ID and print it once. --person makes an agent token acting for that person; without it the token is the person's own.",
        args: [arg!("id", "string", true, "The agent id, or the person's id for a person token.")],
        flags: [
            flag!("person", "string", "The person an agent token acts for.", value: "person"),
            flag!("grant", "string", "The most an agent token may do: read-only, member or admin. Needs --person.", value: "level", values: Level::NAMES),
        ],
        gated: false,
        implemented: true,
        handler: crate::mcp_tokens::handle_add,
        examples: ["mcp token add claude-7 --person ana --grant member", "mcp token add ana"],
        doors: &[Door::Cli],
        kind: "token", verb: "act",
    ));
    r.insert(cmd!(
        path: ["mcp", "token", "list"],
        summary: "List the MCP tokens: who each acts for and when it was minted. Never shows a token or its hash.",
        args: [],
        flags: [],
        gated: false,
        implemented: true,
        handler: crate::mcp_tokens::handle_list,
        examples: ["mcp token list"],
        doors: &[Door::Cli],
        kind: "token", verb: "list",
    ));
    r.insert(cmd!(
        path: ["mcp", "token", "remove"],
        summary: "Remove the MCP token ID holds. The HTTP door refuses it from the next request on.",
        args: [arg!("id", "string", true, "The agent or person whose token to remove.")],
        flags: [],
        gated: false,
        implemented: true,
        handler: crate::mcp_tokens::handle_remove,
        examples: ["mcp token remove claude-7"],
        doors: &[Door::Cli],
        kind: "token", verb: "act",
    ));
    r.insert(cmd!(
        path: ["mcp", "person", "set"],
        summary: "Set what ID may do (--clearance) and the most ID's agents may get (--ceiling): read-only, member or admin.",
        args: [arg!("id", "string", true, "The person's id.")],
        flags: [
            flag!("clearance", "string", "What the person may do: read-only, member or admin.", value: "level", values: Level::NAMES, required: true),
            flag!("ceiling", "string", "The most the person's agents may get: read-only, member or admin.", value: "level", values: Level::NAMES, required: true),
        ],
        gated: false,
        implemented: true,
        handler: crate::mcp_tokens::handle_person_set,
        examples: ["mcp person set ana --clearance admin --ceiling member"],
        doors: &[Door::Cli],
        kind: "token", verb: "act",
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use aoide_protocol::output::Status;
    use std::collections::BTreeMap;

    fn inv(door: Door, flags: &[(&str, &str)]) -> Invocation {
        Invocation {
            path: vec!["events".into(), "tail".into()],
            args: vec![],
            flags: flags.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<BTreeMap<_, _>>(),
            door,
        }
    }

    fn tail_over(door: Door) -> Status {
        let mut r = Registry::new();
        register_events(&mut r);
        let inv = inv(door, &[]);
        r.get(&inv.path).expect("registered").invoke("aoide", &inv).status
    }

    #[test]
    fn events_tail_is_cli_only() {
        assert_eq!(tail_over(Door::Cli), Status::Ok);
        assert_eq!(tail_over(Door::Mcp), Status::Usage);
        assert_eq!(tail_over(Door::A2a), Status::Usage);
    }

    #[test]
    fn events_tail_ok_reports_the_resolved_events_path() {
        let out = handle_events_tail(&inv(Door::Cli, &[]));
        assert!(out.data.as_ref().and_then(|d| d.get("eventsPath")).is_some(), "{out:?}");
    }

    #[test]
    fn events_tail_registers_at_the_expected_path() {
        let mut r = Registry::new();
        register_events(&mut r);
        let cmd = r.get(&["events".to_string(), "tail".to_string()]).expect("events tail must be registered");
        assert_eq!(cmd.dotted(), "events.tail");
        assert!(cmd.flags.iter().any(|f| f.name == "class"), "{:?}", cmd.flags);
    }
}
