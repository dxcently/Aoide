//! Aoide — the CLI trunk, the MCP façade, and the aoided daemon skeleton.
//!
//! One crate, two binaries (`aoide`, `aoided`), one schema. Everything the CLI
//! door and the MCP door can do is described once in [`schema`] and executed
//! once in [`dispatch`]; the three doors cannot drift (concepts/Agent-Interface).
//! A2A (`a2a.rs`, CONTRACTS.md §6) is the third door onto the same schema — its
//! AgentCard derives from it too, and `message/send` reuses these same
//! command handlers rather than dispatching every JSON-RPC method through
//! here.

pub mod a2a;
pub mod commands;
pub mod cli;
pub mod daemon;
pub mod dispatch;
pub mod graph;
pub mod guide;
pub mod mcp;
pub mod output;
pub mod registry;

pub use aoide_client as client;
pub use aoide_conduct as conduct;
pub use aoide_conductor as conductor;
pub use aoide_protocol as protocol;
pub use aoide_server as server;
pub use aoide_storage as storage;
pub use aoide_secrets as secrets;

use daemon::Door;

/// Run the `aoide` CLI trunk. Returns the process exit code.
///
/// `argv` excludes the program name. The parse/dispatch/render skeleton lives
/// in `aoide_protocol::door::run` (Phase 3 restructure,
/// docs/architecture/PACKAGE-LAYOUT.md) so a second binary (strillix, P-A4) can
/// drive the same loop against its own registry without duplicating it; this
/// crate supplies its own special-cased commands via the `special` hook —
/// `mcp serve --stdio`, `a2a serve`, and `secrets serve` start servers,
/// `secrets exec` resolves a secret and execs a command with it injected as an
/// env var (`Stdio::inherit` throughout — the value can never cross the
/// generic `Outcome` envelope, Workstream SECRETS P-V2), `secrets enroll` prints
/// a fresh TOTP secret's `otpauth://` URI + base32 form directly to stdout
/// for the same reason (Workstream SECRETS P-V3) — or, with `--show`
/// (Workstream SECRETS P-V4e), reprints the EXISTING enrollment's URI/base32
/// without generating a new one — `secrets watch` (Workstream SECRETS,
/// tracker #71) is special-cased the same way: a foreground, line-mode
/// broker-event narrator/prompt loop (`aoide_secrets::watch::run`) that
/// blocks until Ctrl-C, never through the generic `Outcome` envelope —
/// `--popup` (tracker #71 Part 2) swaps the tty prompt for a zenity
/// code-entry dialog, unlock-gated and parked-only, mutually exclusive with
/// `--json` — `events tail` (P-D3, `docs/architecture/AOIDED.md`) is the
/// SAME shape once more: a foreground, line-mode follow of aoided's own
/// events feed that blocks until Ctrl-C, `--class` filtering to matching
/// event classes — `pair watch` (P-P5, CONTRACTS.md §6) is the SAME
/// shape once more, over the pairing-ceremony's own three milestones on
/// that SAME events feed — `conductor` hands off
/// to the interactive terminal loop, `guide`/`schema` bypass the generic
/// `Outcome` envelope — everything else routes through the single dispatcher
/// (so the audit log + gate apply uniformly). `theme` was an earlier special
/// case; it moved to strillix with the rest of the graphical bundle at P-A5 —
/// core no longer parses `theme.*` at all. `secrets put` (Workstream
/// SECRETS P-V4c) is deliberately NOT special-cased here — its wire reply
/// carries no value, so it runs as an ordinary registered handler
/// (`aoide_secrets::commands::handle_secrets_put`) that reads stdin and
/// talks to the broker itself; see that crate's `commands` module doc for
/// why its shape differs from `exec`/`enroll`.
pub fn run_cli(argv: &[String]) -> i32 {
    protocol::door::run(argv, Door::Cli, "aoide", dispatch::registry(), &protocol::default_audit_log(), dispatch::dispatch, |inv, json| {
        if inv.path == ["mcp", "serve"] {
            if let Some(refusal) = host_refusal(inv) {
                return Some(protocol::door::emit(&refusal, json));
            }
        }
        // `mcp serve --stdio` is a long-running server, not a one-shot dispatch.
        // The registry + dispatcher are injected here (the DI seam
        // `aoide-server`'s module doc comment explains — `aoide-server` cannot
        // reach the crate-global, fully-assembled `dispatch::registry()` itself).
        if inv.path == ["mcp", "serve"] && inv.flag_present("http") {
            let port = match inv.flags.get("port") {
                None => aoide_server::mcp_http::DEFAULT_PORT,
                Some(v) => match v.parse::<u16>() {
                    Ok(p) if p > 0 => p,
                    _ => {
                        return Some(protocol::door::emit(
                            &output::Outcome::usage("mcp.serve", "`--port` takes a port number from 1 to 65535"),
                            json,
                        ))
                    }
                },
            };
            let hosts = inv.flags.get("host").and_then(|v| host_names(v)).unwrap_or_default();
            return Some(match aoide_server::mcp_http::serve(dispatch::registry(), dispatch::dispatch, port, hosts) {
                Ok(()) => output::exit::OK,
                Err(e) => {
                    eprintln!("aoide mcp serve --http: {e}");
                    output::exit::ERROR
                }
            });
        }
        if inv.path == ["mcp", "serve"] && inv.flag_present("stdio") {
            return Some(match mcp::serve_stdio(dispatch::registry(), dispatch::dispatch) {
                Ok(()) => output::exit::OK,
                Err(e) => {
                    eprintln!("aoide mcp serve: {e}");
                    output::exit::ERROR
                }
            });
        }

        // `a2a serve` is a long-running server, launched at the entry point
        // exactly like `mcp serve --stdio` and `conductor`: dispatch FIRST (so
        // the single audit log records the launch, and a non-Cli door — e.g. an
        // MCP `tools/call` for `a2a.serve` — gets the "run this from a terminal"
        // outcome via `handle_a2a_serve` instead of blocking that door), then
        // block in the accept loop.
        if inv.path == ["a2a", "serve"] {
            let launch = dispatch::dispatch(inv);
            if launch.status != output::Status::Ok {
                return Some(protocol::door::emit(&launch, json));
            }
            let (bind, port) = a2a::resolve_bind_port(inv);
            let spawn_agent = a2a::resolve_spawn_agent(inv);
            let spawn_cwd = a2a::resolve_spawn_cwd(inv);
            let node_name = a2a::resolve_node_name(inv);
            let token_file = a2a::resolve_token_file(inv);
            let expected_token = a2a::launch_token(&token_file);
            let bearer_secret = a2a::resolve_bearer_secret(inv);
            let secrets_socket = aoide_secrets::socket::socket_path();
            let audit_log = dispatch::audit_log_path(inv);
            let discovery_advertise = a2a::resolve_discovery_advertise(inv);
            // The registry is injected here too (same DI seam as `mcp serve
            // --stdio` above) — `a2a::serve` needs it to build the AgentCard.
            return Some(match a2a::serve(
                &bind,
                port,
                &audit_log,
                &spawn_agent,
                &spawn_cwd,
                &node_name,
                &expected_token,
                &bearer_secret,
                &secrets_socket,
                discovery_advertise,
                dispatch::registry(),
            ) {
                Ok(()) => output::exit::OK,
                Err(e) => {
                    eprintln!("aoide a2a serve: {e}");
                    output::exit::ERROR
                }
            });
        }

        // `mail serve` is the mail adapter (H1) — a long-running server
        // launched at the entry point exactly like `a2a serve` above: dispatch
        // FIRST (so the single audit log records the launch, and a non-Cli
        // door gets the "run this from a terminal" outcome via
        // `handle_mail_serve` instead of blocking that door), then block in
        // the adapter's own accept loop, which binds 127.0.0.1 and nothing
        // else.
        if inv.path == ["mail", "serve"] {
            let launch = dispatch::dispatch(inv);
            if launch.status != output::Status::Ok {
                return Some(protocol::door::emit(&launch, json));
            }
            let port = server::a2a::resolve_mail_adapter_port(inv);
            let audit_log = dispatch::audit_log_path(inv);
            return Some(match server::a2a::serve_mail(port, &audit_log, dispatch::registry()) {
                Ok(()) => output::exit::OK,
                Err(e) => {
                    eprintln!("aoide mail serve: {e}");
                    output::exit::ERROR
                }
            });
        }

        // `conductor` is an interactive loop, resolved at the entry point exactly
        // like `mcp serve --stdio` — mode resolution happens here; everything
        // below the door is frontend-agnostic. We dispatch FIRST (so the single
        // audit log records the launch — the very record the LOG panel then
        // tails), then hand control to the terminal loop. The loop installs a
        // panic hook + a Drop guard that restore the terminal (leave the
        // alternate screen, disable raw mode) on ANY exit path, so a panic can
        // never leave a wedged tty.
        if inv.path == ["conductor"] {
            let launch = dispatch::dispatch(inv);
            if launch.status != output::Status::Ok {
                return Some(protocol::door::emit(&launch, json));
            }
            return Some(match conductor::run(dispatch::dispatch) {
                Ok(()) => output::exit::OK,
                Err(e) => {
                    eprintln!("aoide conductor: {e}");
                    output::exit::ERROR
                }
            });
        }

        // `workspace root` prints ONE VALUE and nothing else — the first folder
        // of a bound workspace's project — because a launcher substitutes it
        // straight into an argv:
        // `kitty --directory "$(aoide workspace root 2>/dev/null || echo "$HOME")"`.
        // The generic envelope (`[ok] workspace.root: /path`) would land in that
        // substitution, so text mode bypasses the renderer entirely: the bare
        // path on stdout, and on a refusal NOTHING on stdout — the exit code and
        // the line on stderr are the whole report, which is what makes the
        // `||` fallback fire (the same reason `secrets exec`/`enroll` above are
        // special-cased). `--json` keeps the envelope, for every other door and
        // for a tool that wants the structure.
        if inv.path == ["workspace", "root"] && !json {
            let outcome = dispatch::dispatch(inv);
            let code = outcome.status.exit_code();
            if code == output::exit::OK {
                return Some(protocol::door::say(&outcome.message).unwrap_or(code));
            } else {
                eprintln!("{}", outcome.message);
            }
            return Some(code);
        }

        // `secrets serve` is a long-running broker, launched at the entry point
        // exactly like `a2a serve`/`conductor`/`mcp serve --stdio`: dispatch
        // FIRST (records the launch through the single audit log, and gives a
        // non-Cli door — e.g. an MCP `tools/call` for `secrets.serve` — the
        // "run this from a terminal" outcome via `handle_secrets_serve` instead
        // of blocking that door), then block in the broker's accept loop
        // (`aoide_secrets::broker::serve`).
        if inv.path == ["secrets", "serve"] {
            let launch = dispatch::dispatch(inv);
            if launch.status != output::Status::Ok {
                return Some(protocol::door::emit(&launch, json));
            }
            return Some(
                match secrets::broker::serve(&secrets::home::secrets_home(), &secrets::socket::socket_path()) {
                    Ok(()) => output::exit::OK,
                    Err(e) => {
                        eprintln!("aoide secrets serve: {e}");
                        output::exit::ERROR
                    }
                },
            );
        }

        // `secrets exec` is CLI-only, special-cased the same way: dispatch
        // FIRST (audits the launch attempt and gives every non-Cli door a
        // clean "run this from a terminal" outcome via `handle_secrets_exec`),
        // then hand off to `aoide_secrets::client::run_exec` — the resolved
        // value is injected as an env var and the wrapped command is exec'd
        // with `Stdio::inherit()` throughout, so its exit code (not any of
        // aoide's own exit-code vocabulary) is what this returns. The value
        // itself never touches this function, this crate, or any Outcome —
        // see `aoide_secrets::client`'s module doc.
        if inv.path == ["secrets", "exec"] {
            let launch = dispatch::dispatch(inv);
            if launch.status != output::Status::Ok {
                return Some(protocol::door::emit(&launch, json));
            }
            return Some(match secrets::client::run_exec(inv, &secrets::socket::socket_path()) {
                Ok(code) => code,
                Err(refusal) => {
                    protocol::door::emit(&refusal.into_outcome(inv.dotted()), json)
                }
            });
        }

        // `secrets enroll` (P-V3) is special-cased the SAME way as `secrets
        // exec`, for the same reason: the printed `otpauth://` URI + base32
        // secret must never ride the generic `Outcome` envelope (this
        // crate's `AGENTS.md`). Dispatch first (audits the launch attempt
        // and gives every non-Cli door the clean "run it from a terminal"
        // outcome via `handle_secrets_enroll`, touching no secrets-home file),
        // then hand off to `aoide_secrets::enroll::run` (generate/persist/
        // print) or, P-V4e, `aoide_secrets::enroll::show` (reprint the
        // EXISTING enrollment, no rotation) when `--show` is present —
        // `handle_secrets_enroll` already rejected `--force`+`--show`
        // together as a usage error, so `launch.status != Ok` covers that
        // case before either branch below runs. Both print the secret
        // directly to stdout; this stays the SAME `["secrets", "enroll"]`
        // arm rather than a second one for `--show`.
        if inv.path == ["secrets", "enroll"] {
            let launch = dispatch::dispatch(inv);
            if launch.status != output::Status::Ok {
                return Some(protocol::door::emit(&launch, json));
            }
            let result = if inv.flag_present("show") {
                secrets::enroll::show(&secrets::home::secrets_home())
            } else {
                secrets::enroll::run(&secrets::home::secrets_home(), inv.flag_present("force"))
            };
            return Some(match result {
                Ok(()) => output::exit::OK,
                Err(e) => {
                    eprintln!("aoide secrets enroll: {e}");
                    output::exit::ERROR
                }
            });
        }

        // `secrets watch` (Workstream SECRETS, tracker #71 Part 1) is a
        // foreground, line-mode watcher — special-cased the SAME way as
        // `secrets serve`/`exec`/`enroll`: dispatch FIRST (audits the launch
        // attempt, refuses a non-Cli door AND a `--popup`+`--json` combo via
        // `handle_secrets_watch`), then hand off to `aoide_secrets::
        // watch::run`, which blocks until Ctrl-C. `socket`/`events` are
        // resolved ONCE here and passed in (this crate's own "resolve once,
        // pass as a parameter" discipline, same as `secrets exec`/`enroll`
        // above) — `watch::run` never re-derives either. **P-G4 (task #77):**
        // `events` is `secrets::socket::events_path` applied to the SAME
        // resolved socket, not `dispatch::audit_log_path` — the deployed
        // broker's `ProtectHome=true` unit cannot write into the operator's
        // `~/Aoide/log`, so watch reads the broker-owned events feed instead
        // (`aoide_secrets::watch`'s own module doc has the live incident).
        // `--popup` (tracker #71 Part 2) swaps the tty prompt for a zenity
        // dialog; `inv.flag_present("popup")` is read here, not inside
        // `watch::run`, for the SAME reason `json` already is —
        // `Invocation` is this crate's own parsed door input, `watch::run`
        // only ever sees plain booleans.
        if inv.path == ["secrets", "watch"] {
            let launch = dispatch::dispatch(inv);
            if launch.status != output::Status::Ok {
                return Some(protocol::door::emit(&launch, json));
            }
            let socket = secrets::socket::socket_path();
            let events = secrets::socket::events_path(&socket);
            let popup = inv.flag_present("popup");
            return Some(secrets::watch::run(&socket, &events, json, popup));
        }

        // `session watch --json` (live) closes its stream with the outcome
        // envelope on ONE line, so every stdout line of the run parses as a
        // JSON object; the stream's own `end` object comes just before it.
        // Only the success path writes stdout: a refusal goes through the
        // door's emit.
        if inv.path == ["session", "watch"] && json && !inv.flag_present("snapshot") {
            let out = dispatch::dispatch(inv);
            if out.status != output::Status::Ok {
                return Some(protocol::door::emit(&out, json));
            }
            let line = serde_json::to_string(&out).unwrap_or_default();
            return Some(protocol::door::say(&line).unwrap_or(out.status.exit_code()));
        }

        // `events tail` (P-D3, `docs/architecture/AOIDED.md`'s "L1" section)
        // is a foreground, line-mode follow of aoided's OWN events feed —
        // special-cased the SAME way as `secrets watch` just above: dispatch
        // FIRST (audits the launch attempt, refuses a non-Cli door via
        // `aoide_server::commands::handle_events_tail`), then hand off to
        // `server::events::tail`, which blocks until Ctrl-C. `events_path`
        // is resolved ONCE here — `server::daemon::events_path` applied to
        // `server::daemon::socket_path()`, the SAME resolution `aoided`'s
        // own `run_loop` uses — so a CLI-side tail and the daemon it's
        // tailing always agree on where the feed lives without re-deriving
        // it a second time. `--class` is a comma-separated filter (empty/
        // absent = every class — a passive read, not the daemon socket's
        // `subscribe` op, which stays default-deny-per-class for its own
        // security reason; `handle_events_tail`'s doc has the full
        // reasoning).
        if inv.path == ["events", "tail"] {
            let launch = dispatch::dispatch(inv);
            if launch.status != output::Status::Ok {
                return Some(protocol::door::emit(&launch, json));
            }
            let events_path = server::daemon::events_path(&server::daemon::socket_path());
            let classes: Vec<String> = inv
                .flags
                .get("class")
                .map(|s| s.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect())
                .unwrap_or_default();
            return Some(server::events::tail(&events_path, &classes, json));
        }

        // `pair watch` (P-P5, CONTRACTS.md §6's "Pairing events feed"
        // subsection) is a foreground, line-mode follow of the SAME
        // aoided-owned events feed `events tail` just above reads —
        // special-cased the SAME way: dispatch FIRST (audits the launch
        // attempt, refuses a non-Cli door AND a `--popup`+`--json` combo via
        // `client::commands::handle_pair_watch`), then hand off to
        // `client::pair_watch::run`, which blocks until Ctrl-C.
        // `events_path` is resolved ONCE here — `server::daemon::events_path`
        // applied to `server::daemon::socket_path()`, the IDENTICAL
        // resolution `events tail` uses just above — the pairing events feed
        // and aoided's general events feed are the SAME file (`a2a serve`
        // appends directly onto it, CONTRACTS.md §6), so there is no second
        // resolution to keep in sync.
        if inv.path == ["pair", "watch"] {
            let launch = dispatch::dispatch(inv);
            if launch.status != output::Status::Ok {
                return Some(protocol::door::emit(&launch, json));
            }
            let events_path = server::daemon::events_path(&server::daemon::socket_path());
            let popup = inv.flag_present("popup");
            return Some(client::pair_watch::run(&events_path, json, popup));
        }

        // `guide` in text mode prints the full onboarding rather than a summary.
        if inv.path == ["guide"] && !json {
            return Some(protocol::door::say_raw(&guide::render(dispatch::registry())).unwrap_or(output::exit::OK));
        }

        // `schema --json` emits the raw contract document at top level (CONTRACTS
        // §3), NOT wrapped in the generic outcome envelope — it is the source of
        // truth the MCP tool list and external tooling parse directly.
        if inv.path == ["schema"] {
            // Still record the read through the single audit log for parity.
            let _ = daemon::audit(
                &daemon::default_audit_log(),
                Door::Cli,
                daemon::EventClass::Audit,
                "schema",
                "ok",
                "emitted schema",
            );
            let doc = dispatch::registry().schema("aoide");
            let body = serde_json::to_string_pretty(&doc).unwrap_or_else(|_| "{}".into());
            return Some(protocol::door::say(&body).unwrap_or(output::exit::OK));
        }

        None
    })
}

/// The names `mcp serve --host` takes: bare host names, comma-separated and
/// lowercased. `None` when a name is empty or carries a `:` (a port) or a `/`
/// (a scheme or a path).
fn host_names(value: &str) -> Option<Vec<String>> {
    let names: Vec<String> = value.split(',').map(|h| h.trim().to_ascii_lowercase()).collect();
    let bare = names.iter().all(|h| !h.is_empty() && !h.contains([':', '/']));
    bare.then_some(names)
}

/// The usage refusal for a `--host` that is not a bare name, or that comes
/// without `--http`, which is the only form that serves the page.
fn host_refusal(inv: &aoide_protocol::Invocation) -> Option<output::Outcome> {
    let value = inv.flags.get("host")?;
    let example = output::Fix::Run("aoide mcp serve --http --host tunnel.example".to_string());
    if !inv.flag_present("http") {
        return Some(output::Outcome::refuse(
            "mcp.serve",
            output::Kind::Usage,
            "`--host` needs `--http`",
            "the names are for the page, and only --http serves the page",
            example,
        ));
    }
    host_names(value).is_none().then(|| {
        output::Outcome::refuse(
            "mcp.serve",
            output::Kind::Usage,
            "`--host` takes a bare host name",
            "the port and scheme are not part of it",
            example,
        )
    })
}

#[cfg(test)]
mod host_tests {
    use super::*;

    #[test]
    fn host_names_are_bare_names_only() {
        assert_eq!(host_names("Tunnel.Example, ts.net"), Some(vec!["tunnel.example".to_string(), "ts.net".to_string()]));
        for bad in ["name:8443", "https://name", "name/", "", "a,,b"] {
            assert!(host_names(bad).is_none(), "{bad} is refused");
        }
    }

    #[test]
    fn host_is_refused_without_http_and_when_not_bare() {
        let inv = |flags: &[(&str, &str)]| aoide_protocol::Invocation {
            path: vec!["mcp".into(), "serve".into()],
            args: vec![],
            flags: flags.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            door: aoide_protocol::Door::Cli,
        };
        let refused = host_refusal(&inv(&[("host", "name")])).expect("no --http");
        assert_eq!(refused.message, "`--host` needs `--http`");
        let refused = host_refusal(&inv(&[("http", "true"), ("host", "name:8443")])).expect("a port");
        assert_eq!(refused.message, "`--host` takes a bare host name");
        assert!(host_refusal(&inv(&[("http", "true"), ("host", "tunnel.example")])).is_none());
        assert!(host_refusal(&inv(&[("http", "true")])).is_none());
    }
}
