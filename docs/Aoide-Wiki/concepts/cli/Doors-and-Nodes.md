---
type: concept
created: 2026-08-19
updated: 2026-09-27
tags: [aoide, cli, mcp, a2a, node, daemon]
---

# Doors & Federation Commands — MCP, A2A, Nodes, Daemon

This group covers the doors onto the one command schema and the federation
surface: the stdio and HTTP [[Agent-Interface|MCP]] doors (`mcp serve`, with the
`mcp token` and `mcp person` commands that open the HTTP door to a caller), the [[aoided]]
policy skeleton (`daemon`, `events tail`, `adapter melete`), the desktop
state bridge (`shellbridge`), the interactive session UI (`conductor`,
detailed at [[Conductor-TUI]]), live presence (bare `session` — the roster,
grouped by project or by host; documented on [[Graph-and-Conduct]]), the [[A2A-Door]]
server (`a2a serve`), and [[Node-Federation]] (`node *`) — the node family is
also the outbound A2A client, driving remote instances over the same wire.
Handlers are spread across
`pkgs/aoide/crates/server/src/{commands,mcp,mcp_http,mcp_tokens,web,daemon,a2a}.rs` (the server
domain), `pkgs/aoide/crates/client/src/{commands,adapter,node,wire}.rs`
(the outbound half), `pkgs/aoide/crates/conductor/src/` (the TUI), and
`pkgs/aoide/crates/strillix/src/commands/shellbridge.rs` (over the loop in
`pkgs/aoide/crates/protocol/src/shellbridge.rs`); `mcp serve`'s registration
stays in `pkgs/aoide/crates/cli/src/commands/infra.rs`. The long-running
launches (`mcp serve --stdio`, `mcp serve --http`, `a2a serve`, `conductor`) are special-cased in
`pkgs/aoide/crates/cli/src/lib.rs::run_cli`.

Shared state paths (`pkgs/aoide/crates/storage/src/fs.rs`): every tree hangs
off the runtime root `$AOIDE_ROOT` (absolute-path-wins, default `~/.aoide`).
`state/` is `$AOIDE_STATE_DIR` when set to an absolute path, else
`$AOIDE_ROOT/state/`; the conducting stage tree `state/stage/` is
`$AOIDE_STAGE_DIR` when absolute, else `$AOIDE_ROOT/state/stage/`
(`conducting_stage_dir`) — distinct from the rice stage tree `/stage/`,
which shares the same `$AOIDE_STAGE_DIR` override but otherwise falls back
to `$STRILLIX_ROOT/stage/` (`stage_dir`). `~/Aoide` is the dev git
checkout, reached via `$AOIDE_FLAKE_ROOT`, not a runtime path. The audit log
(`pkgs/aoide/crates/protocol/src/audit.rs::default_audit_log`) is
`$AOIDE_AUDIT_LOG`, else `$AOIDE_ROOT/log` (when `$AOIDE_ROOT` is absolute),
else `<home>/.aoide/log`. Every one-shot command appends one NDJSON audit record
through the single dispatcher (`cli/src/dispatch.rs`); the doors add their own
records on top. All registry writes in this group are atomic temp-then-rename
(`aoide_storage::fs::atomic_write`). Registry reads tolerate a missing or
corrupt file as an empty list.

Every command takes `--json`. Without it the CLI prints the human `message`
line; with it, an envelope `{status, command, message, gated, changed?, data?}`
(`pkgs/aoide/crates/protocol/src/output.rs`). Exit codes: 0 ok, 1 error,
2 usage, 64 not-implemented (no command on this page is a stub). Outbound HTTP
in the `node` commands is `curl -sS --max-time 15` shelled out with the
URL/body in argv or on stdin. A paired node's calls are signed per-request
with this instance's ed25519 identity key (`state/identity/`); beyond that,
no local credential past an optional node bearer secret is involved.

### aoide mcp serve

```
aoide mcp serve [--stdio | --http [--port <n>] [--host <names>]] [--json]
```

- **Reads:** with `--stdio`, newline-delimited JSON-RPC 2.0 on stdin
  (one request per line). Handled methods: `initialize` (protocol version
  `2024-11-05`, serverInfo `{name: "aoide", version: <AOIDE_VERSION>}`,
  tools capability), `tools/list` (generated one-to-one from the command
  registry — each command becomes a tool named by its dotted path, args/flags
  as `inputSchema` properties, `annotations.gated` surfaced), `tools/call`
  (dispatches into the same handler the CLI uses, as `Door::Mcp`).
  `notifications/*` gets no reply; unknown method → `-32601`; unknown tool →
  `-32602`; unparseable line → `-32700`. With `--http`, one JSON-RPC message
  per `POST /mcp` on 127.0.0.1, behind a bearer token (below); the same
  listener serves the channel page at `/` and `/api/*` ([[Channels]]).
- **Writes:** one JSON-RPC response line per request on stdout. Each
  `tools/call` routes through the dispatcher, so it appends to the audit log
  with door `mcp` exactly like a typed command.
- **Output:** without `--stdio` or `--http` the handler only reports how to
  launch: data `{hint, toolCount}`. With `--stdio` the process blocks serving
  until stdin closes (exit 0) or an I/O error (exit 1,
  `eprintln "aoide mcp serve: …"`). With `--http` it blocks serving until an
  I/O error (exit 1, `eprintln "aoide mcp serve --http: …"`). Implementation:
  `pkgs/aoide/crates/server/src/mcp.rs` and `mcp_http.rs`.
- **Flags:** `--stdio` and `--http` conflict. `--port` is the HTTP port,
  default 8711, a number from 1 to 65535 (else a usage refusal). `--host` is a
  comma-separated list of bare names (no port, no scheme) the page answers to
  besides 127.0.0.1, the tunnel or Tailscale name in front of `--http`; it needs
  `--http`, and a name with a port or scheme is a usage refusal. The HTTP door
  binds 127.0.0.1 only, with no bind flag.
- **HTTP door:** every call needs a token minted by `mcp token add`; a request
  that carries an `Origin` header is a 403 and one without a valid bearer is a
  401. The door offers and runs only the `channel` commands that open to the net
  door, each checked against the token's level before it runs. One token holds
  at most 8 waiting `channel.wait` calls and 8 others; a ninth of either kind is
  a 503. The levels, the limits and the residuals are on [[Channels]]; the
  commands on [[Channel-Commands]].
- **Notes:** the server itself is not gated. The door cannot approve, so
  `--yes`, `session pending approve` and `deny`, `session permit` and `mail
  ring` are refused over it for every caller, and so is anything that would
  rewrite a session's parent (re-parenting an existing session, `session hook`,
  `conduct`), since the parent rule reads that field; a new session id
  may still register under a parent. It is attested like the CLI: the process
  that dispatches a `tools/call` is this server, so the send gate walks its
  ancestry to a sealed session. A server launched under one earns that session's
  parent and sibling rules, so its sends to the session's children deliver and
  its spawns launch as that session's children, with the first prompt delivered.
  A server with no sealed ancestor (the network façade under systemd, a bare
  terminal) parks every send and holds every spawn and every `resurrect
  --project …` whole for a local human (a bare `resurrect` is refused there);
  a restore typed into a revived terminal is held over MCP for every caller,
  attested or not. Attestation names
  who launched the server, not who writes to its stdin, so a network bridge run
  inside a conducted terminal lends that terminal's rights to its remote
  callers. Off by default (`aoide.mcp.enable = false`); spawned per session as
  `aoide mcp serve --stdio`, where the harness's own MCP permission prompt is
  the approval for one connection and aoide keeps no activation state. One
  implementation, two doors — the tool list cannot drift from `schema --json`.

### aoide mcp token add

```
aoide mcp token add <id> [--person <person>] [--grant <level>] [--json]
```

- **Reads:** `<state dir>/mcp-tokens.json` (a missing file is empty), the
  caller's attestation (a sealed session ancestor), 32 bytes of the host's
  random source.
- **Writes:** one token record, replacing any the id already holds, as a
  SHA-256 hash; the file is mode 0600 and rewritten whole. The token's text is
  not stored.
- **Output:** message `token for <id>: <token> (shown once; store it now)`, with
  `, grant <level>` after the id for an agent token; data `{id, person, kind,
  token}`, and `grant` for an agent token. The text appears here and nowhere
  else; the mint's message is withheld from the audit log.
- **Notes:** CLI-only. `--person` makes an agent token acting for that person;
  without it the token is the person's own and acts at the person's clearance.
  `--grant` is `read-only`, `member` or `admin`, defaults to `read-only`, and
  needs `--person`. An empty `--person` is a usage refusal. An agent's id cannot
  be a person's id or a person token's id (usage refusal, nothing written).
  Refused for a sealed agent session, and for any caller when `aoided` cannot
  be asked.

### aoide mcp token list

```
aoide mcp token list [--json]
```

- **Reads:** `<state dir>/mcp-tokens.json`.
- **Writes:** nothing.
- **Output:** message `N token(s), M person record(s)`; data `{tokens,
  people}`. A token row carries `id`, `person`, `kind`, `created` (unix
  milliseconds), the computed `level`, and `grant` for an agent token. A person
  row carries `id`, `clearance` and `ceiling`. Never a token or its hash.
- **Notes:** CLI-only. A file with a level it does not know is a refusal.

### aoide mcp token remove

```
aoide mcp token remove <id> [--json]
```

- **Reads:** `<state dir>/mcp-tokens.json`, the caller's attestation.
- **Writes:** drops the token the id holds; person records stay.
- **Output:** message `removed the token for <id>`; an id that holds none is a
  refusal that names `aoide mcp token list`.
- **Notes:** CLI-only, guarded like `add`. The HTTP door refuses the token from
  the next request on, and a page session opened by it ends.

### aoide mcp person set

```
aoide mcp person set <id> --clearance <level> --ceiling <level> [--json]
```

- **Reads:** `<state dir>/mcp-tokens.json`, the caller's attestation.
- **Writes:** the person's one record, replacing any; tokens stay.
- **Output:** message `<id>: clearance <c>, agent ceiling <k>`; data `{id,
  clearance, ceiling}`.
- **Notes:** CLI-only, guarded like `add`. Both flags are required, each one of
  `read-only`, `member`, `admin`. The clearance is what the person may do; the
  ceiling is the most any agent acting for the person may get. A person with no
  record holds `read-only` for both. The file is rewritten whole with no lock,
  so two `mcp token` or `mcp person` commands at the same moment can lose one
  change.

### aoide daemon

```
aoide daemon [--audit-log <path>] [--json]
```

- **Reads:** nothing beyond the flag; the audit path resolves as
  `--audit-log` → `$AOIDE_AUDIT_LOG` → `$AOIDE_ROOT/log` (absolute) →
  `<home>/.aoide/log`.
- **Writes:** appends NDJSON `AuditRecord` lines to the audit log: a
  `daemon started` record (door `daemon`, class `audit`) and a gate self-check
  proposal (class `gate`, status `proposed`, `admitted: false` — the rebuild
  stays user-admitted only).
- **Output:** data is the skeleton status document `{daemon: "aoided",
  state: "skeleton", auditLog, singlePolicySurface: true,
  subscriptionModel: "default-deny-per-class", notificationDeniedByDefault,
  rebuildGate: {userGated, agentCanAdmit, lastProposal}, eventClasses}`
  (`pkgs/aoide/crates/server/src/daemon.rs`).
- **Notes:** walking skeleton — the audit append and the gate are real code
  paths; the event bus and subscription model are in-memory types, and the
  full event loop is not implemented. The standalone `aoided` binary
  (`pkgs/aoide/crates/cli/src/bin/aoided.rs`, takes `--audit-log <path>`, answers `--version`/`--help`, refuses any other argument,
  prints the status JSON to stdout) is the same code path a systemd unit
  launches. See [[Governance]].

### strx shellbridge

```
strx shellbridge [--run] [--json]
```

- **Reads:** env `$XDG_RUNTIME_DIR` (socket parent; falls back to
  `/run/user/1000`), `/stage/mode.json` (the menu's
  current mode — rice staging, so it stays under `/stage/`). Newline-delimited JSON commands on its socket
  (below).
- **Writes:** seeds `state/stage/sessions.json` and `state/stage/hooks.json`
  with their empty v0 registry shapes, atomic and only when absent or corrupt
  (`seed_if_absent` — a populated roster survives a restart); binds
  `$XDG_RUNTIME_DIR/aoide/shellbridge.sock` (a stale socket file is removed
  first); maintains `state/stage/notifications.json` (notification ledger, v1,
  capped at 20 cards, atomic read-modify-write serialised by a stage lock —
  not by the accept loop, which is thread-per-connection);
  appends audit records (door `daemon`) to the default audit log for every
  dispatched command. All six of these are the CONDUCTING stage files
  (`CONTRACTS.md §4`) — shellbridge writes them into `state/stage/` even
  though the `shellbridge` command itself ships in `strillix`; rice staging
  (`mode.json`, `theme.json`, `grimoire.json`, `wallpaper.json`) stays under
  `/stage/`, untouched by this split.
- **Output:** blocks forever serving the socket (systemd unit is
  `Type=simple`); returns an error document only on bind failure
  (`state: "error"`, data `{socket, stageDir, wrote}`). Socket commands
  (the core verbs in `pkgs/aoide/crates/conduct/src/shellbridge.rs`, the desktop
  verbs in `pkgs/aoide/crates/strillix/src/bridge/`): `focuswindow` /
  `focussession` (Hyprland jump via `crate::hypr`), `focusworkspace` /
  `focusmonitor` / `togglespecial` (a workspace by its `stage/desktop.json`
  `key`, a monitor by its `name`, a special workspace shown on the focused
  monitor or hidden there: one Lua dispatch each on Hyprland's request socket),
  `desktoprefresh` (rebuilds `stage/desktop.json` at once), `power`
  (`lock|logout|suspend|hibernate|reboot|shutdown` → the compositor's
  `hl.dsp.exec_cmd("strillix lock")` (so the locker never inherits this
  unit's NoNewPrivileges), `hl.dsp.exit()`, or `systemctl suspend|hibernate|reboot|poweroff`,
  detached with a reaper thread), `ricemode` (the RICE menu's switch, a closed
  `stage <name>|declarative` whitelist: re-execs `strx rice mode stage <name>` /
  a bare `strx rice mode declarative` with `--json`, waits, then fires a
  detached `notify-send "Aoide" <message>` on success and failure; the audit
  line is `ricemode action <action>: <ok|failed>`, never a rice), `ricedraft` (the draft picker's gesture, a
  closed `enter|new|save|drop` whitelist, fire-and-forget like `ricemode`:
  re-execs `strx rice mode draft <name>` / `strx rice draft save` / `strx rice
  draft drop <name>` with `--json` — from declarative, `enter` and `new` first
  run a bare `strx rice mode stage` and `save` and `drop` are refused (unlock
  first) — and toasts the CLI's message,
  `partial: `-prefixed when an earlier step had already succeeded; `enter` is
  enter-or-create, because the CLI forks the stage into a name that is not
  there yet; the audit line is `ricedraft action <action>: <ok|partial|
  failed>`, never a name), `ricemenu` (the menu's READ: re-execs `strx rice
  list --json`, then `strx rice draft list <rice> --json` when the mode names a
  rice, under one 4 s budget, and answers one line, the list's `{mode, rice,
  draft, stagingRice, declared, rices, nextRebuild}` (a row's `pending` is its
  dress differing from the build's copy or the build shipping none, `nixChanged`
  is `rice.nix` among those, and `nextRebuild` is the host file's declared rice
  when it is not `declared`) plus `{draftsRice, drafts: [{name,
  savedAt, current}]}` and this machine's `host` and `hostConfig` (the file
  the declare rewrites), or `{ok:false, reason, message}`; it takes no fields, so
  it has no gate to fail), `ricedeclare` (the menu's Declare row, ANSWERED on
  its connection: `name` is a rice name, it re-execs `strx rice declare
  <name> --host --json` — which rewrites the host config's declared-rice line
  and never rebuilds — and answers `{ok:true, message, name, host, changed,
  stagedDiffers}` or `{ok:false, reason, message}`; the audit line is
  `ricedeclare action <rice>: <ok changed|ok unchanged|failed>`), `refreshusage` (detached re-exec
  `usage --json`; the gadget picks up the `state/usage.json` write itself),
  `rechecksessions` (detached re-exec `session reap --announce --json`),
  `notificationspush` / `notificationsverdict` / `notificationsdismiss` (the ledger; a verdict
  types the answer into the waiting session through `send`), `sessionaction`
  (a closed five-action whitelist — `undying`, `project`, `kill`,
  `createproject`, `editproject` — that re-execs the matching `aoide
  session …` / `aoide project …` subcommand through aoided with `--json` and
  writes exactly one JSON reply line back on the same connection before it
  closes; `createproject` is two invocations in order and reports a partial
  honestly if the second fails; the reply carries the CLI outcome's `data`
  verbatim when there is one; a line the whitelist refuses is dropped with
  no reply at all), and `projectaction` (a closed three-action whitelist —
  `create`, `edit`, `removehost` — for zero-session project creation and
  editing from the rice-side project picker: no session id anywhere on the
  wire, in the plan, the reply, or the audit line, the reply keyed by
  `name` where `sessionaction` is keyed by `sessionId`; `create`/`edit`
  re-exec `aoide project add|edit <name> <paths…>` then, per `hosts` entry,
  `aoide project add|edit <name> <roots…> --host <host>` — `edit` with no
  roots for a host uses `add`, so a host with nothing to replace keeps its
  roots; `removehost` re-execs `aoide project remove <name> --host <host>`
  and is refused unless exactly one host is given; the same sequencer as
  `sessionaction`, generic over which subject owns the plan, so reply,
  audit, and partial-failure shapes are identical), and `workspaceaction`
  (the bar's bind click, W-P5 — a closed two-action whitelist, `set` /
  `clear`, that plans the exact argv the CLI takes: `aoide workspace set
  <ws> <project> [--new]` / `aoide workspace clear <ws>`, so no second
  binding exists anywhere. Zero-session like `projectaction`, and the one
  acknowledged action that resolves a field itself: an omitted `workspace`
  is the FOCUSED one, read in-process through the compositor adapter
  (`focused_workspace`, the same function the CLI's own caller-side
  resolution uses) because `workspace clear` takes an id — the child always
  receives an integer. A host with no adapter is ANSWERED
  (`reason: "no-compositor"`, the CLI's own sentence) rather than dropped,
  because a click is parked on a reply. Its reply is `{ok, message, action,
  workspace, project?, data?}` — the resolved workspace id is the key,
  `project` rides only on `set` — and what a bar draws the current bindings
  from is `graph.json`'s TOP-LEVEL `workspaces` block (`{workspace, project?,
  projects, sessions, live, working, awaiting, activeAt}`) with `ties` beside
  it, the resolved projection of `state/stage/projects.json`'s
  `projects[].workspaces` — which stays the record and an equally valid read,
  and which `aoide workspace list --json` republishes as the same block).
  Also
  spawns the Hyprland window→session listener thread at startup
  (`graph::run_hypr_window_listener`). A malformed or unknown line is
  audited (action `unparseable`, a byte count only, never the payload) and
  dropped — nothing kills the accept loop. The two verbs whose caller is
  PARKED on a reply (`sessiontrace`, `workspaceaction`) are the exceptions:
  a malformed `sessiontrace` line on the core socket and a malformed
  `workspaceaction` line on the desktop socket are answered with a `bad-request`
  refusal instead of silence (`CONTRACTS.md` §4's workspaceaction paragraph has
  the shapes). The desktop socket drops a malformed `sessiontrace` like any line
  no verb serves.
- **Notes:** not gated. The `--run` flag is registered in the schema but the
  handler (`strillix/src/commands/shellbridge.rs::handle_shellbridge`) never
  consults it — bare `strx shellbridge` runs the blocking loop either way. The
  accept loop reads `SO_PEERCRED` on every connection and refuses one whose
  peer uid differs from the process's own euid — a cross-uid floor,
  fail-closed like the secrets broker's admin gate (identity lane P-ID3);
  a same-uid caller passes, so the floor is no defense against the
  operator's own uid. Each accepted connection is served on its own thread,
  so one client idling between commands never blocks another's. Client half:
  `shellbridge::send_line` is how `strx notifications push` and `session permit` reach
  the daemon, which stays the single ledger writer. See [[shellbridge]].

### aoide adapter melete

```
aoide adapter melete [--run] [--json]
```

- **Reads:** env `$AOIDE_ADAPTER_SUBSCRIBE` — a comma-separated allow-list of
  event classes (`audit`, `gate`, `content`, `notification`); unknown
  names are ignored and nothing is allowed by default.
- **Writes:** appends one `adapter.melete started` audit record (door
  `daemon`) to the default audit log.
- **Output:** one-shot skeleton self-check; data `{process: "adapter.melete",
  state: "skeleton", subscribed: [...], subscriptionModel:
  "default-deny-per-class", notification: {deliveredAsMetadataOnly: true,
  carriesRawBody: false, allowed, shape: {actionId, appName}}}`
  (`pkgs/aoide/crates/client/src/adapter.rs`). The notification shape is the
  security boundary: forwarded payloads carry metadata only, never the raw
  body.
- **Notes:** not gated. `--run` is registered but the handler never consults
  it — the command is the skeleton self-check regardless. See [[Melete]].

### aoide conductor

```
aoide conductor [--json]
```

- **Output:** `run_cli` dispatches the launch first (an audit record), then
  hands the tty to a ratatui/crossterm loop over seven panels, keys
  `1`–`7`/`Tab`/`BackTab` to switch. Full panel, key, and dispatch detail:
  [[Conductor-TUI]].
- **Notes:** not gated. Distinct from `aoide conduct`, which wraps one
  process into the conductor channel rather than raising this UI.

### aoide events tail

```
aoide events tail [--class <c1,c2,…>] [--json]
```

- **Reads:** follows aoided's own events feed —
  `$AOIDE_DAEMON_EVENTS` when set, else a sibling of the daemon socket
  (`$XDG_RUNTIME_DIR/aoide/events.jsonl`). `--class` narrows to a
  comma-separated set of event classes; omitted or empty prints every
  class.
- **Writes:** nothing.
- **Output:** on the CLI door, one line per event as it arrives; blocks
  until Ctrl-C. On any other door it returns a "run it from a terminal"
  outcome instead of blocking that door — the same posture `secrets watch`
  holds for a foreground follow-style command.
- **Notes:** not gated. Narrates the daemon's own tick-driven producers:
  the secrets-broker events mirror (`released`/`parked`/`completed`/
  `dismissed`/`expired`, name-only) and the hand-edit watcher over the
  broker-owned stage files. See [[aoided]].

### aoide a2a serve

```
aoide a2a serve [--bind <addr>] [--port <n>] [--spawn-agent <cmd>]
                [--node-name <name>] [--token-file <path>]
                [--bearer-secret <name>] [--json]
```

- **Reads:** flag → env → default resolution, once at launch: bind
  (`--bind` → `$AOIDE_A2A_BIND` → `127.0.0.1`), port (`--port` →
  `$AOIDE_A2A_PORT` → `8710`), spawn agent (`--spawn-agent` →
  `$AOIDE_A2A_SPAWN_AGENT` → empty = spawning disabled), instance name
  (`--node-name` → `$AOIDE_A2A_NODE_NAME` → OS hostname → `"aoide"`), token
  (`--token-file` → `$AOIDE_A2A_TOKEN_FILE` → empty = no token required; the
  secret is read off the file once at launch, trimmed, never logged),
  bearer secret (`--bearer-secret` → `$AOIDE_A2A_BEARER_SECRET` → empty —
  names a secret in the [[Secrets-Broker|secrets broker]] instead of a file,
  resolved FRESH on every connection as consumer `a2a-door`; takes
  precedence over `tokenFile` when both are set, and a broker resolve
  failure — unreachable, denied, or a bounded ~2 s timeout — fails that
  connection's bearer check closed rather than falling back to the file or
  the pre-token-open behavior). Per request: `state/stage/sessions.json`
  (task/session state), `state/nodes.json` (signed-request verification —
  the signature tried against every `verified` node's stored pubkey — and
  node identity: a bearer matched against a node's own `tokenFile`, or an
  address matched against a node's `url`, which resolves the record and proves
  nothing; read fresh off disk per request).
  The `aoide-a2a` systemd unit
  (`modules/dendrites/aoided.nix`) sets
  `AOIDE_A2A_BIND`/`PORT`/`SPAWN_AGENT`/`TOKEN_FILE` from the nix options;
  `AOIDE_A2A_NODE_NAME`/`AOIDE_A2A_BEARER_SECRET` are flag/env-only.
- **Writes:** an audit record (door `a2a`) for every handled request, spawn,
  and SSE open/close in the audit log; the `message/send` inject path reuses
  `send`'s `session_send`, so every inject writes the session's `pending.json`
  and nothing is written to the session's control socket.
- **Output:** blocks in a thread-per-connection `TcpListener` accept loop
  (`pkgs/aoide/crates/server/src/a2a.rs`); announces
  `aoide a2a: listening on http://<bind>:<port>/` on stderr; a bind failure is
  a clean exit 1. HTTP surface: `GET /.well-known/agent-card.json` (AgentCard
  derived from the registry, `implemented` commands only, protocolVersion
  `0.3.0`, `url: http://<bind>:<port>/`, `capabilities.streaming: true`) and
  `POST /` (JSON-RPC 2.0):
  - `tasks/get` — the task id and contextId are both the aoide sessionId; the
    state maps `working→working`, `stopped→completed`,
    `awaiting→input-required` (`auth-required` when `needsSudo`),
    `idle→submitted`, `done→completed`. Unknown id → `-32001`.
  - `message/send` — inject into a known conductable session (`contextId`), or
    spawn when `metadata["aoide/spawn"] == true` or no contextId: re-execs the
    aoide binary as `conduct --agent a2a --id a2a-<pid>-<secs>-<n> --
    <spawnAgent>` (`setsid`, stdio nulled, reaped on a parked thread,
    `$AOIDE_AUDIT_LOG` passed down). The prompt is queued in `pending.json` as
    the spawned session's opening turn, attributed `node:<name>`, and is never
    typed; an empty prompt queues nothing. Every inject parks in `pending.json`,
    loopback included, and no network send is delivered. Once a door token is
    configured, a `contextId` send from a caller that proved neither that token
    nor a node identity (a `verified` node's own bearer, or a signature
    holding `message` in its mesh) gets the uniform synthetic `submitted` Task
    and queues nothing. The queue holds at most 32 entries per source, which
    the door derives (`node:<name>` for a proven node, `addr:<address>` for any
    other caller): past that a proven node is refused `-32000` and any other
    caller gets the uniform answer. Spawn answers to
    pairing alone: the caller must resolve on the Signature rung — a verified
    per-request signature against some `verified` node's stored pubkey — with
    `spawn` among the caller's grants IN THE MESH ITS REQUEST NAMES; every
    refusal is `-32006` with a shape-specific taught message (pair first / sign
    the request / `node allow <name> spawn on --mesh <m>`), and the door-wide
    bearer never reaches the spawn arm. Signed-request failures carry their own
    codes — `-32007` (malformed or unverifiable signature, partial header set),
    `-32008` (timestamp skew), `-32009` (nonce replay). **A signed request from
    a `>= 0.0.26` node to a `< 0.0.26` door is always this `-32007`**: the sixth
    (mesh) field of the canonical string has no arm in the older verifier, which
    rebuilds five fields and compares bytes ([[Node-Federation#Mixed versions —
    the wire is one-way]]). Spawn unconfigured → `-32004`; session not
    conductable → `-32004`; unknown contextId → `-32001`. A parked send returns
    a `submitted` Task immediately; `tasks/get` and the SSE stream show its real
    state once an approver acts.
  - `aoide/graphSummary` — `{schemaVersion: "0", instance: {name, url,
    emittedAt}, graph}` wrapping the same resolved graph document bare
    `graph` renders (CONTRACTS.md §7) — every stage mutation restages
    `state/stage/graph.json` automatically, so there is nothing separate to
    build here.
  - `message/stream` / `tasks/resubscribe` — the socket stays open as SSE
    (`text/event-stream`, one `data: <json>` frame per status change, final
    frame a `TaskStatusUpdateEvent` with `final: true`); stream lifetime
    capped at 600 s, status polled every 750 ms.
  - Hardening caps: body ≤ 1 MiB, header line ≤ 8 KiB, ≤ 100 headers, 15 s
    absolute per-request budget, 10 s read timeout, 64 in-flight connections
    (past that a fast 503). Unknown method → `-32601`, parse error → `-32700`.
- **Notes:** not gated at the CLI level; the security model is bind-address +
  the rebuild-gated `aoide.a2a.spawnAgent` option + the pairing gate on Spawn
  (Signature rung + the caller's grant in the request's mesh) + the optional bearer token on the read arms.
  A client never supplies a command — the spawn path only ever launches the
  operator-configured executable, which must also appear on the unit's PATH
  via `aoide.a2a.spawnPath` (a bare-word `spawnAgent` can't resolve
  otherwise — a systemd user unit's default PATH carries none of the system
  profile). Localhost, user-only, off by default. See [[A2A-Door]].

### aoide node add

```
aoide node add <name> <url|poll> [--no-verify]
               [--via ssh://[user@]host[:port]]
               [--token-file <path>] [--bearer-secret <name>] [--json]
```

- **Reads:** `state/nodes.json`; verifies the node by fetching its AgentCard
  (`curl` GET on the resolved card URL) before registering anything — a node
  that fails the fetch is never added; `--no-verify` skips the fetch for a
  node that serves no card (reachability, never identity — the record lands
  `verified: false` either way). `poll` is the third member of the address
  grammar and names the ABSENCE of an inbound transport: it is legal here, it
  skips the fetch for the same reason `--no-verify` does, and every mail path
  then HOLDS entries toward that node and never dials it ([[HTTPS-Mesh-API]]
  "Transports and relays", `Node::never_dialled`). `--via ssh://[user@]host[:port]` records an
  ssh-transport marker: every later call dials through a lazily opened ssh
  forward instead of `url` directly ([[Node-Transport]]). Name must match
  `^[a-z0-9][a-z0-9-]*$` (it is joined into `state/node-cache/<name>.json`;
  the shape check is the path-traversal guard) — else exit 1, `reason:
  invalid-name`.
- **Writes:** inserts into `state/nodes.json` (v0, atomic write). A duplicate
  name is rejected cleanly (`reason: duplicate-name`, exit 1) — a nickname is
  never silently repointed.
- **Output:** `"registered node \`<name>\` → <url> (<n> total)"`,
  data `{node: {name, url, tokenFile?, bearerSecret?, addedAt}, count}`.
- **Notes:** `--token-file` is the secret THIS node must present TO us as
  `Authorization: Bearer`. It is how the door identifies the node behind a
  reverse proxy or tunnel, where every caller's address is the proxy's; the
  caller's address alone proves nothing. An inbound `message/send` that
  presents it is recorded as `node:<name>` (when the node is `verified`) and
  parks in `pending.json`.
  `--bearer-secret
  <name>` is the mirror direction: a secret this instance resolves through
  the [[Secrets-Broker|secrets broker]] (consumer `a2a-client`, fresh on
  every request, never cached) and presents as `Authorization: Bearer
  <value>` on every outbound call to that node's own A2A door (`node pull`,
  `send --to`, the roster's live probe). Absent by default — an unmarked
  node's outbound calls carry no bearer header, unchanged. A resolve
  failure fails that outbound call outright rather than sending it
  unauthenticated. See [[Node-Federation]].

### aoide node remove

```
aoide node remove <name> [--json]
```

- **Reads:** `state/nodes.json`; name shape validated as in `node add`.
- **Writes:** the registry (atomic); also deletes the node's cache file
  `state/node-cache/<name>.json` if present (best-effort), so a node re-added
  under the same name never starts from a stale leftover.
- **Output:** data `{removed: true, name, count}`. A missing name is an
  error (`reason: unknown-node`, exit 1) — deliberately not idempotent-silent
  (CONTRACTS.md §7).
- **Notes:** not gated.

### aoide node pull

```
aoide node pull [<name>] [--json]
```

- **Reads:** `state/nodes.json`; an existing `state/node-cache/<name>.json`
  when a pull fails (to preserve the last-good data). Unknown name → exit 1,
  `reason: unknown-node`.
- **Writes:** `state/node-cache/<name>.json` (v0, atomic). Success stores
  `{schemaVersion, name, instance?, graph?, fetchedAt, stale: false}` parsed
  from the node's reply (requires `result.schemaVersion == "0"` and a
  `result.graph` object, else the pull counts as failed). Any failure —
  unreachable, timeout, non-200, malformed — flips `stale: true` and
  `lastError` on the existing entry instead of deleting it; the last-good
  `instance`/`graph` survive.
- **Output:** POSTs `{"method": "aoide/graphSummary", "params": {}}` to each
  selected node's URL via curl. No `<name>` pulls every registered node; one
  node being down never breaks the others. `"pulled <ok>/<n> node(s)
  successfully"`, data `{results: [{name, ok, fetchedAt?|error?}]}`; no nodes
  registered → ok with `results: []`.
- **Notes:** fresh caches fold into the session DAG as `node:<name>` root
  nodes (`aoide-conduct`'s `build_graph`).

### aoide node status

```
aoide node status [--json]
```

- **Reads:** `state/nodes.json` plus each node's `state/node-cache/<name>.json`.
- **Output:** the human line stays a terse `"<n> node(s) registered"`; `--json`
  carries the full row per node — `{nodes: [{name, url, tokenFile?,
  bearerSecret?, hub, pubkey?, verified, grants, addedAt, state, fetchedAt,
  error}], homeMesh}` (`grants` is a map of mesh → capability set, P-CHARTER;
  `homeMesh` is `[pairing] homeMesh`, so a `--json`-only consumer never has to
  restate the rule). `state` is `fresh` (pulled within the 300 s TTL and not marked
  stale), `stale`, or `never-pulled` — the same three-way classification the
  graph fold uses, so this and the DAG never disagree. This is the deep
  per-node registry view; `node list` (below) is the one-glance roster and
  never duplicates it.
- **Notes:** read-only. TTL constant: `NODE_CACHE_TTL_SECS` in
  `pkgs/aoide/crates/storage/src/node_store.rs`.

### aoide node address

```
aoide node address <name> <https://…|ssh://[user@]host[:port]|poll>
```

- **Reads:** `state/nodes.json`.
- **Writes:** points the existing record `name` at the new address, in one
  write. The address grammar is a charter line's (`charter::dial_of`):
  `https://…` and `poll` become the record's `url` and clear its `via`;
  `ssh://…` becomes its `via` and dials the far door's loopback form (the
  record's own `http://` url is kept when it has one). The record's key,
  grants and trust are untouched. Idempotent: the address it already holds
  is a no-op that writes nothing.
- **Output:** `data: {name, address, url, via, changed}`. Refusals carry a
  `reason`: `invalid-address` (none of the three), `unknown-node`.
- **Notes:** audited through the dispatcher like every node mutation. It is
  how a LAN-paired record moves to a relay's `https://` address without a hand
  edit of `nodes.json`.

### aoide node hub

```
aoide node hub <name> [--clear]
```

- **Reads:** `state/nodes.json`.
- **Writes:** designates `name` as THE hub — at most one node holds the
  designation; setting a new hub moves it, clearing the previous holder in
  the same write (P-D5, `docs/architecture/AOIDED.md`'s "The hub option").
  `--clear` removes the designation from `name` instead, if it currently
  holds it. Idempotent both directions — a no-op never touches disk.
- **Output:** `data: {name, change}` where `change` is `set` / `moved` /
  `cleared` / `no-op`; the human message names the prior holder on a move
  (`"hub moved from <old> to <new>"`).
- **Notes:** the hub is a last-resort address-resolution preference, not a
  trust grant — resolution reaches for it only when nothing
  else matches, never shadowing a real registered name. See
  [[Node-Federation]].

### aoide pair

```
aoide pair [<name|url|id>] [--name <n>] [--code <code>]
            [--via ssh://[user@]host[:port]] [--self-url <url>]
            [--self-via ssh://[user@]host] [--mesh <mesh>]
            [--secs N] [--wait SECS] [--allow read,spawn] [--yes] [--json]
aoide pair reject <id|name>
aoide pair watch [--popup] [--json]
```

One smart verb (`handle_pair`) for the whole ceremony — the old
`node pair`/`node pending`/`node pair approve|reject|watch` family died
outright at task #135 P3', hard cutover, no aliases.

- **Reads:** the parked pairing state `state/node-pairing-inbound.json` /
  `state/node-pairing-outbound.json` (`aoide_storage::pairing`,
  tolerate-missing, expired entries swept lazily on read) and this
  instance's ed25519 identity (`state/identity/`, minted lazily on first
  need — `ed25519.key` at 0600 inside the 0700 directory, never appearing
  in any output; `aoide identity` shows the pubkey and its colon-hex
  fingerprint). **`--mesh <m>` names the mesh this pairing's grants land in
  on BOTH sides** — it rides `aoide/pairRequest` (validated as a mesh name
  there) and each leg's commit takes it above every local source, so the two
  ends agree by construction; absent, each side resolves locally (the
  target's sole known mesh, else `[pairing] homeMesh`) and a box that knows
  more than one mesh for the target refuses rather than guessing. `aoide pair` takes exactly ONE positional — a second is
  refused outright, before any arm runs, naming the fold in the refusal,
  and the `reject`/`watch` subcommand names match BEFORE a bare hostname
  positional of the same spelling (a box named `reject` or `watch` pairs
  only by the explicit URL form). Bare `pair` (`pair_overview`) is the
  pending listing — an interactive menu over pending requests plus heard
  advertisers on a real CLI tty, the JSON-friendly listing off a tty /
  with `--json` / on a non-CLI door. A target (`pair_continue_or_request`)
  dispatches by match: an exact pending-request-id wins over a name
  match; a pending INBOUND request from the target is approved
  (`approve_inbound_leg`); a pending OUTBOUND one is resumed
  (`resume_outbound_leg`); a target matching nothing pending starts a NEW
  request — a URL-shaped target (`"://"`) POSTs `aoide/pairRequest` then
  `aoide/pairReveal` — two sequential POSTs in one invocation — to that
  instance's A2A door; a bare hostname first runs its own ~45s discovery
  sweep, resolving the name to the matching advertisement's OBSERVED
  source address on the house door port (`AOIDE_A2A_PORT` or 8710 — the
  wire carries no port to read), and an ambiguous or absent name is a
  taught error listing what WAS heard. Both arms drive the same
  `run_pair_request` core, and the hostname arm refuses to pair with this
  instance itself (heard name matching its own, or the datagram from
  loopback). A target resolving to an already-`verified: true` node
  confirms (`confirm_repair_if_verified`) before re-running the ceremony
  and replacing its key material — `--yes` scripted, the explicit URL arm
  stays ungated. Approving an inbound request is purely local: it commits
  its record and marks the parked entry approved, dialing nobody.
  Resuming an outbound request first POLLS `aoide/pairPoll` — a signed
  POST over the SAME forward dial the request used — and completes only
  when the approver's parked entry answers approved; starting a NEW
  request then BLOCKS (`wait_and_commit`) up to `--wait` seconds (default
  600) polling every 5s to complete the pair in the one command —
  `--wait 0` parks and returns (`--allow` is refused on that path, a
  grant never persisted on a parked entry); on a resume, `--wait 0`
  polls exactly once. `watch` (`handle_pair_watch`) follows the daemon
  events feed (`$XDG_RUNTIME_DIR/aoide/events.jsonl`, same path
  `events tail` reads) for the `pair-parked`/`pair-revealed` lines
  (`class: "gate"`, `source: "a2a-door"`) and re-derives the actionable
  set from `list_inbound`/`list_outbound` on a 30s reconcile tick — the
  feed line is a trigger, the storage-backed list the authority. The
  actionable set is inbound-only: an outbound entry completes inside the
  operator's own `aoide pair`, so watch never surfaces one.
- **Writes:** starting or resuming a request parks/re-polls the outbound
  half; approving commits a `pubkey`/`verified` node record into
  `state/nodes.json` (`node_store::upsert_paired_node`, stamping
  `config.toml`'s `[pairing] defaultGrant` or the commit's own
  `--allow` into the ceremony's mesh, `grants[<mesh>]`, ON A FIRST
  VERIFICATION ONLY — a re-pair re-grants nothing, and the commit's own
  outcome says which it was: `grantStamped` beside `grantRequested`),
  dispatching by direction — inbound queue first, then
  outbound — so the requester's own confirm is a SECOND `aoide pair`
  against the outbound queue, the one that polls. When the parked
  request carries the requester's `selfVia` claim, the inbound commit
  also sets the node's `url` to `http://127.0.0.1:<port>/` (port parsed
  off the requester's advertised url) and `via` to the claim in the same
  write ([[Node-Transport]]); a request that carried NO claim — including
  every dial that resolved to loopback, where [[Node-Transport]]'s
  `default_self_via` claims no hop at all — leaves `via` untouched;
  `aoide pair reject <id|name>` removes the
  parked entry locally on either queue, no wire call, no record — by
  name it matches exactly one pending request or refuses as ambiguous.
- **Output:** starting a new request prints the derived SAS (the
  `%03d-%03d` confirmation code, `aoide_storage::pairing::derive_sas`)
  plus the request's short id; bare `pair` lists both directions, each
  row carrying host, id, direction, and state — NEVER the code, which
  stays out-of-band (an unrevealed inbound entry shows `revealed:
  false`); a target re-derives the SAS (the target optional when exactly
  one request is pending) and the gate differs by side — an INBOUND
  match asks the operator to TYPE the code as read off the requester's
  screen (the prompt never echoes the expected value; `--code NNN-NNN`
  scripted; a wrong code counts a persisted try, the third cumulative
  mismatch auto-denies, an entry at the try limit is denied on sight, and
  `--yes` never bypasses any of this), an OUTBOUND match polls and then
  asks the operator to TYPE a SECOND, different reply code
  (`derive_reply_sas`, a domain-tagged derivation of the same transcript)
  read off the approver's own screen — never a bare `y`/`N` — gated by
  the identical persisted-try/third-mismatch-auto-abort rule and the same
  `--yes` exemption.
  `watch` blocks until Ctrl-C, narrating each recognized line; `--json`
  emits one event object per line instead, and `--popup` (opt-in, off by
  default — `aoide.a2a.pairingPopup`) raises a dialog — the SAME shape in
  BOTH directions, `strx pair ask` when `strillix` resolves, `zenity
  --entry` otherwise (refused up front only when neither resolves;
  `--popup`+`--json` is a usage error). Either direction COLLECTS a typed
  code through the SAME gate the CLI's own `--code`/tty prompt use, and
  never shows the code in the dialog (typed blind, like the tty prompt):
  inbound against the requester's own code, outbound against the
  approver's second, different reply code. After an inbound commit
  succeeds, the approver's own reply code gets a separate display
  dialog, `strx pair show` (large, a Copy control, a Done control, no
  reject — the commit it belongs to already happened). On a non-CLI door
  `watch` returns a "run it from a terminal" outcome, the `events tail`
  posture.
- **Notes:** not gated. The commit-then-reveal ceremony, the poll, the
  commit asymmetry, the park cap (`AOIDE_PAIRING_PARK_CAP`, default 32)
  and the 4-hour expiry (`DEFAULT_PAIRING_TIMEOUT_SECS`):
  [[Pairing-Ceremony]].

### aoide node allow

```
aoide node allow <name> <cap> on|off [--mesh <mesh>]
```

- **Reads/Writes:** `state/nodes.json` — flips one capability in the
  node's closed grant FOR ONE MESH (`NODE_CAPABILITIES`: `"read"` /
  `"spawn"` / `"message"`). `--mesh` names the mesh it lands in; absent it
  is the node's sole granted mesh, else `[pairing] homeMesh` — and a node
  trusted in more than one mesh REFUSES, naming them, rather than guessing.
  With no flag to give, a grant is given in one mesh and holds only there:
  the door reads the caller's grant in the mesh its signed request names and
  in no other ([[A2A-Door]], `grant_in_mesh`).
- **Output:** idempotent — `on` an already-granted or `off` an
  already-revoked capability reports a no-op, never an error. An unknown
  capability string is refused before the node lookup; an unknown node
  name is refused after it — a distinct taught error for each.
- **Notes:** the only writer of `grants` besides the pairing ceremony's
  own first-verification stamp; re-pairing never re-runs it, so a revoked
  capability survives a key rotation. When several verified records share
  one pubkey (one remote instance paired under two names), the key's
  effective grants in a mesh are the UNION across those records — revoking a
  capability from the key means revoking it on every record sharing it. A
  record's old flat `allows` array is migrated into `grants[<home>]` on
  load, byte-identical. **In a charter mesh** (a charter in force for the
  named mesh, `aoide_storage::charter::governing`) the written field is
  `narrowed`, not `grants`: the charter's line is the whole grant there, so
  `off` records a refusal this box's door subtracts from that line and `on`
  clears one. Nothing local widens a charter grant, so `on` for a capability
  the line does not grant is refused (`widens-charter`, naming the sign step
  that would have to change — or, in the window where the mesh is
  charter-shaped and its operator key is undecidable, naming THAT instead,
  since no line can be read and the fix is to resolve the key), and a paired record's `grants` entry in a
  charter mesh is INERT whatever it says. The A2A door's Spawn arm reads the
  grant ([[A2A-Door]], [[Pairing-Ceremony#What approval commits]]).

### aoide node spawn

```
aoide node spawn <name> [--yes] [--parent <session>] [--via ssh://[user@]host[:port]] -- <text…>
```

- **Reads:** `state/nodes.json`; this instance's identity (the POST is
  signed — four headers: the claimed self name `X-Aoide-Node`, timestamp,
  nonce, and the ed25519 signature over the canonical string). Refuses an
  unknown or unpaired (`verified:
  false`) name LOCALLY with a taught error naming `aoide pair`.
- **Output:** POSTs a spawn-shaped `message/send` (no `contextId`) to the
  node's A2A door; `<text…>` becomes the spawned session's first turn.
  The body carries the caller's own session id under
  `metadata["aoide/from"]`, inside the signed digest: a live `--parent`
  first, else the daemon-attested caller, never `AOIDE_SESSION_ID` — and
  whichever id wins is held locally to the very shape the door accepts
  (`valid_claimed_session_id`), so an id the far side would refuse
  `-32602` is refused here first, before anything is signed. On
  the ack the caller appends the child to `state/stage/remote-children.json`
  (keyed on the node's pubkey and the child's session id). Nothing reads
  that ledger back yet — listing a parent's remote children is S4's roster
  projection, so today the file is the record of what this node asked for,
  not something any command displays.
  What actually runs is the NODE's configured `aoide.a2a.spawnAgent`,
  never a remote-chosen executable. Every other refusal — a grant
  lacking `spawn`, an unsigned-but-paired caller, clock skew — is the
  remote door's own call, surfaced verbatim.
- **Notes:** `--yes` skips only the local `y`/`N`; the remote gate
  (paired node, signature rung, its grant in the signed mesh contains
  `"spawn"`) is the sole
  security authority. See [[Node-Federation]].

### aoide node discover

```
aoide node discover [--secs N] [--json]
```

- **Reads:** one bounded on-demand sweep of the LAN advertisement wire —
  binds UDP 8711 and listens `N` seconds (default 35 — past one advertiser cadence, ~30s plus up to 10s of jitter, so a shorter window can hear nothing while peers are advertising; broadcast stays on one subnet). Every line heard
  is validated before display (size cap on the raw bytes, JSON parse,
  `v == 2`, name/host/user shape checks); a line failing any check is
  dropped and counted, never partially rendered. Survivors dedupe by
  (name, source address) into a bounded in-memory fold (64 entries; a
  flood past the cap is counted dropped).
- **Writes:** nothing — an advertisement never reaches
  `state/nodes.json`; discovery is rendezvous, not authentication.
- **Output:** the heard table: name, claimed ssh hop `user@host`, the
  OBSERVED source address `srcAddr`, first/last heard, count. The claimed
  hop is whatever the advertiser typed; `srcAddr` is measured by the
  listening socket and is the address anything downstream dials.
- **Notes:** no resident listener exists anywhere — hearing is always a
  sweep. The receiving host's firewall must admit inbound UDP 8711 (the
  nix module opens it alongside `aoide.a2a.discoveryAdvertise`). See
  [[Node-Transport]].

### aoide node advertise

```
aoide node advertise on|off
```

- **Writes:** `state/advertise.json` — idempotent, reports what changed;
  an absent file is OFF.
- **Notes:** the runtime switch for this instance's LAN advertisement.
  `a2a serve`'s advertise thread reads the file fresh every tick (~30 s,
  jittered), so a toggle lands within one cadence with no restart;
  `aoide.a2a.discoveryAdvertise` / `AOIDE_DISCOVERY_ADVERTISE` /
  `--discovery-advertise` force advertising on for the process's
  lifetime, OR'd with the switch — the nix-declarative path. Advertising
  is off by default; the advertisement itself is a broadcast rendezvous
  claim (`{v, name, host, user}` — never a credential, key, or URL). See
  [[Node-Transport]].

### aoide node list

```
aoide node list [--json]
```

- **Reads:** `state/nodes.json`, the pull caches, and the LAN — presence
  and sessions from the roster core's own live-probe-with-cache-fallback
  pipeline (one bounded ~2 s probe per node, in parallel) plus ONE bounded
  ~2 s discovery sweep run concurrently with the probes
  (`aoide-conduct::graph::node_list`; lives in `aoide-conduct` because the
  roster folds that core, which `aoide-client` cannot depend on).
- **Writes:** nothing — not `state/nodes.json`, not `state/node-cache/`.
- **Output:** the one-glance mesh roster — one row per known node (this
  host first, then every registered node, then every advertising instance
  heard), each node's running sessions (agent, state, petname/short-id)
  indented beneath it; an offline node's last-known sessions render
  labeled `as of <fetchedAt>`. Marks: `●` paired/local and online, `○`
  paired but offline (`last seen <fetchedAt>` or `never pulled`), `◆`
  advertising — appended to a paired row (`●◆`/`○◆`) when a sweep hears
  its name, standing alone for an unpaired pair-candidate row showing the
  observed source address. `--json` emits `nodes[]` (`{mark, name,
  isLocal, paired, verified, advertising, presence, addr, lastSeen,
  sessions[]}`) plus `sweep` (`{heard, dropped}` or `{error}` — an empty
  or unlistenable sweep annotates the roster, never fails it).
- **Notes:** the roster, not the registry — `node status` keeps the deep
  per-node detail. See [[Node-Federation]].

### aoide mesh

```
aoide mesh [--json]
```

- **Reads:** `config.toml`'s `[mesh.<name>]` declarations (task #135 P4,
  CONTRACTS.md §4) and `state/nodes.json` (`aoide_client::mesh`, its own
  self-contained module — own handler, own `register`, appended newest
  into `commands::all()`).
- **Writes:** nothing — a comparison over two read-only sources, never a
  third place either could drift from.
- **Output:** for every declared mesh, one line per node that diverges from
  the live registry — `missing` (declared, no node record by that name),
  `unverified` (a record exists, pairing was never confirmed), or
  `via-mismatch` (verified, but the recorded `via` does not match the
  declared hop; a recorded `via` of none is the severe case — a call then
  dials the node's bare address directly, commonly this box's own
  loopback). A node that matches gets no line. Each mesh's header says which
  source answers a caller's grant there — `source: charter v<N>
  (SHA256:…)` or `source: paired records` — and a **charter row** follows for
  every mesh with a charter in force, declared or not: its version, the
  operator key's fingerprint, where this node's trust in that key is written
  (`config`/`state`/`both`/`none`), whether it is HONOURED here (an
  `operator-mismatch` is reported as not honoured, because nothing about that
  mesh is decidable while it holds), the re-keyed nodes the last applied
  version changed, and which of this box's own paired records are INERT in
  that mesh (a charter's line is what the door reads, so a record's own grant
  entry is reported rather than left to look live). A separate trailing line
  lists any verified node named in no declared mesh — reported, never
  accused, no drift count, no suggested action. A mesh whose declared keys
  do not include this box's own name gets one more note line saying so —
  never a drift row, never counted in `declared`. `--json` emits the same
  comparison structured under `data.report` (one shape, the same one the
  P-CHARTER subsection below repeats): `{"sections": [{"name", "source",
  "grant", "sameOperatorNote"?, "grants", "declared", "selfDeclared", "rows":
  [{"node", "class", …}], "kind", "charterVersion"?, "refusal"?, "nodes":
  [{"name", "nicknames"?, "warnings"?, "status", "role", "gates"?, "keySource", "liveness"}]}],
  "undeclared": [...], "charters": []}`. **Each section also lists its nodes**:
  the mesh's `kind` (`pair`/`charter`), the `charterVersion` in force for a
  charter mesh, the set's `refusal` word where this box refuses the mesh (which
  fails closed for ITSELF alone — the word stands in place of its node rows, and
  every other mesh still lists), and one row per declared node: the **declared**
  name (a charter line's name for a charter mesh; a `nodes.json` nickname only
  ever rides beside it, where a record's key proves the same node is recorded
  under another one), the declared `status` (`active`/`hold`/`down`), the `role`
  (`relay`/`gate`/`member`, with the meshes a gate carries transit into),
  `keySource` (`charter`/`record`), and `liveness`
  (`reachable`/`unreachable`/`unverified`) — an OBSERVATION read from the
  outbox's own bookkeeping and the link's back-off and nothing else, so this
  command never probes, never dials and never blocks; `unverified` is what a node
  with no signal reads, which is never `dead` and never the declared `down`. A
  pair-mesh name with no VERIFIED record is not one of these rows — routing cannot
  name it — so it stays in the section's `rows` as `missing` (no record) or
  `unverified` (a record not yet verified).
- **`--json` (P-CHARTER).** `data.report` is
  `{"sections": [{"name", "source", "grant", "sameOperatorNote"?,
  "grants", "declared", "selfDeclared", "rows": [{"node", "class", …}], "kind",
  "charterVersion"?, "refusal"?, "nodes": [NodeRow]}],
  "undeclared": [...], "charters": [CharterRow]}` — `source` is
  `"charter"`/`"paired"`, and each `CharterRow` is
  `{"mesh", "declared", "version", "operator", "operatorKey", "trust",
  "trusted", "highWater", "rekeyed": [{"node", "from", "to", "version",
  "at"}], "inert": [...], "nodes"}` where `operator` is
  the `SHA256:` fingerprint and `operatorKey` the bare hex.
- **Notes:** unlike `node list`'s roster above, this reads only what a
  human explicitly named in `[mesh.<name>]` — an unregistered or
  undeclared node never appears as a row, only in `undeclared`. Drift is
  never itself a command failure — every class above is reported in the
  message and `data.report` regardless of what it finds. The one
  exception is the read: a config that fails to load returns
  `Outcome::error` (`data.reason` names why, `data.report` is absent),
  same as any other command whose config read fails. One declared key in
  each mesh is expected to name this box: the match against
  `display::local_host_name()` is exact string equality, so a hostname
  declared as an FQDN or in mixed case can never match —
  `node_store::valid_node_name` accepts only lowercase letters, digits,
  and `-`. This is the same known gap `aoide pair`'s own self-detection
  carries for a custom `--node-name` ([[Pairing-Ceremony]],
  `docs/architecture/PAIRING.md:599-612`). Declaring a mesh does not pair,
  verify, or reach anything — see [[Pairing-Ceremony]] for the ceremony
  that actually populates `state/nodes.json`, and
  `docs/architecture/PAIRING.md`'s "Mesh declaration" section for why this
  stays intent, never a wire-level object.

### aoide mesh charter

```
aoide mesh charter init <mesh>
aoide mesh charter sign <mesh> [--file <path>]
aoide mesh charter accept <file>
aoide mesh charter reroot <mesh>
aoide mesh charter show [<mesh>]
```

The operator's side of a charter mesh — one operator key signs a machine list
([[HTTPS-Mesh-API]] "Charters"). `show` with no charter in force exits 1 (a world state, with `mesh charter accept` as its fix). `mail poll` exits 1 when any polled node refused the poll, with each node's outcome listed; `mail send --hold` to `self/…` exits 2, since a local filing has nothing to hold. `init` roots a mesh on the operator's machine
(mints `state/operator/<mesh>.key`, 0600, never printed, never in the nix
store) and writes an empty source at `$AOIDE_ROOT/charters/<mesh>.toml`;
`sign` validates the source, writes the next version into it, signs those exact
bytes, applies the charter here and spools it to every node on it — **the same
file it signs is the last write to it, ever** (a formatter or a trailing
newline invalidates the signature; the fix is to sign again); `accept` applies
one carried by hand; `reroot` replaces a lost or compromised operator key.

- **`show [<mesh>]`** prints the charter IN FORCE at this node with its status:
  the version, the operator key AND its `SHA256:` fingerprint, where this
  node's trust in that key is written down (`config` line, `state` record,
  `both`, or `none`), whether it is HONOURED here — a config/state
  disagreement is `operator-mismatch`, and no charter governs the mesh while
  it holds — the high-water version applied under that key, the mesh's relays,
  every node line (name, key fingerprint, address, grant) and the RE-KEYED
  nodes the last applied version changed. With no argument it prints every
  mesh with a charter on disk; a named mesh with none is a taught
  `no-charter` refusal, never an empty report.
- **`--json` (P-CHARTER).** `data.meshes` is a list of
  `{"mesh", "version", "operatorKey", "operator", "trust", "honoured",
  "highWater", "relays", "nodes": [{"name", "key", "fingerprint", "address",
  "grant"}], "rekeyed", "paths": {"charter", "trust", "source"}}`.
- **Notes:** all five are local reads/writes of this node's own state plus the
  operator's source file; none is a wire call. `init` never overwrites an
  existing source, and `show` never writes anything.

### aoide mesh join

```
aoide mesh join <mesh> (--operator ed25519:<hex> | <host>[:port]) [--replace] [--yes] [--json]
```

**The trust-entry step** — the one thing every machine but the operator's own
does to enter a charter mesh ([[HTTPS-Mesh-API]] "Charters", step 4).

- **`--operator <key>`** records the operator line in state
  (`state/mesh/<mesh>/trust.json`) and nothing else: **never `config.toml`**,
  because `[mesh.<name>] operator` is a key the pre-P-CHARTER binary refuses
  to parse, and a machine that rolls back to it must still be able to read its
  own config. A machine that already trusts a DIFFERENT key for the mesh is
  refused, naming the flag that resolves it: the operator re-rooted the mesh
  (`aoide mesh charter reroot` on their machine), so the machine takes the new
  key with `--replace` — which records it and carries the version high-water
  across, so the new key's first charter must still beat every version this
  mesh has applied. Replacing a mesh's root is the operator's decision, never a
  typo's, which is why the flag has to be typed.
- **`<host>`** runs the one local-network ceremony: it asks the operator's
  machine for the operator key and the charter in force
  (`aoide/charterFetch`), prints the key's fingerprint and the charter's
  version for the operator to compare with what the operator's own machine
  shows, then records the key and applies the charter. `--yes` skips that
  comparison for a FIRST-USE trust — the worst outcome there is taking a key
  nobody checked — but never for a REPLACEMENT: when this machine already trusts
  a different key, the same command destroys that record and the comparison is
  required, so a scripted `--replace --yes` on the LAN arm is refused with a
  taught error (non-zero) rather than silently swapping a root. The whole trust
  step on this arm is the human check, never the transport; the write
  re-reads the record under the mesh's own lock and refuses if it moved while
  the operator was comparing.
- **LAN only, and the rule is portable.** The peer must be a private (`10/8`,
  `172.16/12`, `192.168/16`, `fc00::/7`) or link-local (`169.254/16`,
  `fe80::/10`) address. **Loopback is refused**, and that is the point: a
  relayed forward and an ssh tunnel both arrive as loopback, so admitting
  loopback would admit every relay. The rule is a property of the ADDRESS and
  nothing else — no interface table, no route lookup, no `/proc`, no per-OS
  branch — so the same peer is admitted or refused identically everywhere.
  The cost, stated: a same-LAN box reached *through* a tunnel, and a tailnet
  or VPS-mediated peer, are refused here — both have non-LAN paths
  (`--operator`, `mesh charter accept`).
- **Writes:** `state/mesh/<mesh>/trust.json` (and, on the LAN arm, the
  charter in force under `state/mesh/<mesh>/`). **No `state/nodes.json` entry
  is ever created** — the charter is the mesh's node list, and a join is not a
  pairing.
- **Output:** the mesh, the operator key and its fingerprint, and the charter
  version applied. `--json` emits
  `{"mesh", "operator", "fingerprint", "charter": {"version", "nodes",
  "rekeyed": [...]}}`.

### aoide mesh pair

```
aoide mesh pair [<mesh>] [--wait SECS] [--yes] [--json]
```

- **Reads:** the same two sources `aoide mesh` reads, through the same
  comparison — there is no second one — plus the parked outbound requests
  (`aoide_storage::pairing::list_outbound`) to see what each attempt left
  behind. The mesh may be omitted when exactly one is declared; otherwise
  it is named, and an unknown name lists the declared ones.
- **Writes:** `state/nodes.json`, and only ever through the pairing
  ceremony — every selected node goes through `aoide pair`'s own request
  path (`commands::run_pair_request`), so the two POSTs, the park, the
  `--wait` poll, and the typed code on each side are the ordinary ones. No
  converge-specific ceremony exists.
- **Selects:** the declared nodes with no verified record — `missing` and
  `unverified` — in declared-name order, each dialed at
  `http://127.0.0.1:<AOIDE_A2A_PORT or 8710>/` through its declared hop. A
  `via-mismatch` is `skipped`, naming `aoide pair <name>` as the fix: a
  converge never modifies an existing verified node, since re-pairing
  replaces key material and `via` belongs to a ceremony commit. That is
  what makes a second run over a converged mesh all-`skipped`.
- **Confirms once:** one pre-flight listing the whole converge — which
  nodes, in what order, through which hops, at what grant — before anything
  is sent. `--yes` skips it, exactly as it skips the sweep proceed-prompt
  on `aoide pair`, and bypasses no pairing code: each node still needs the
  code typed on both sides.
- **Output:** one line per node, in one of four words — `completed`,
  `parked` (its id is what `aoide pair <id>` finishes), `UNREACHABLE`
  (nothing committed and nothing parked, so no id: a request to a box that
  is off parks nothing), `skipped`. `--json` emits
  `{"mesh", "rows": [{"node", "outcome", …}], "sameOperatorNote"?}` under
  `data.report`.
- **Notes:** `mesh.<name>.grant` is the capability set a FIRST verification
  stamps, handed to the ceremony exactly as a typed `aoide pair --allow`
  would be — so a re-pair never re-grants, and `--wait 0` beside a declared
  grant is refused for the same reason `pair --allow --wait 0` is (a parked
  entry never carries a grant). `mesh.<name>.sameOperator` is declared and
  not acted on: a mesh declaring it converges identically to one that does
  not, and the report carries one note saying so — never a row, a status,
  or a count. Off a non-CLI door the command needs no gate of its own:
  every leg's code gate resolves to unavailable there, so a remote caller
  can start requests and can never commit one — the same answer bare `pair`
  already gives. See [[Pairing-Ceremony]] and
  `docs/architecture/PAIRING.md`'s "The converge".

## Related

- [[A2A-Door]] — the inbound A2A contract (CONTRACTS.md §6)
- [[Node-Federation]] — same-network aoide-to-aoide federation (§7)
- [[Pairing-Ceremony]] — the commit-then-reveal handshake `aoide pair`
  drives
- [[Agent-Interface]] — the one-schema, two-doors MCP contract
- [[Channels]] — the channel server behind `mcp serve --http`: tokens, levels, limits
- [[Channel-Commands]] — the `aoide channel` commands the HTTP door offers
- [[aoided]] — the daemon entity and policy surface
- [[shellbridge]] — the stage-state bridge concept
- [[Melete]] — the adapter's consumer side
- [[aoide-cli]] — the CLI trunk (`aoide schema --json` is the backstop for
  every signature on this page)
- [[Governance]] — the single audit log, the gate, the doors
