# AGENTS.md — aoide-server

## Native Windows: seamed, not branched

The daemon's doors are native on both hosts and go through seams rather than
platform branches: the socket TYPE (`aoide_protocol::win_unix`), a bound socket's
POLICY (`daemon::tighten_socket` — `chmod 0600` on Unix, the parent directory's
owner-only policy on Windows, where a bound `AF_UNIX` socket is a reparse point no
policy read can describe), the peer identity in `accept_loop` (uid on Unix, this
token's user SID via `win_proc::current_user_sid` on Windows, `None` = refuse),
and the detached spawn `a2a`'s handler uses (`aoide_storage::fs::detach`, shared
with `conduct`).

Fixtures here have three host facts to respect, and each one has a seam:
`aoide_test_support::short_tmp` (a socket path must fit `sun_path` — 107 bytes on
Windows against a ~36-byte temp prefix; measured 108/110/114/119 before),
`aoide_test_support::owner_only_file` (a feed file created by `std::fs::write`
carries an inherited DACE the feed READER refuses, which surfaces as a deadline,
not as the policy fact), and `built_aoide_bin` (a built binary's name carries this
host's `EXE_SUFFIX`). A node's own name is the FOLDED `display::local_node_name`,
never `local_host_name` — production mints and verifies under the former, so a
fixture that signs under the raw name fails only on a case-differing host.

Two proven host facts are gated with reasons rather than worked around:
`boot_epoch` is `None` off Linux (three `run_boot_auto_resume_*` tests) and one
a2a spawn probe needs `/bin/sh` + `printf`'s byte-exact output.

## Invariants

- **A network door never approves a gated send, and never delivers one.**
  `message/send`'s Inject arm asks
  `aoide_protocol::Door::A2a.can_approve()`, which is false. Every
  Inject the door admits parks in `pending.json` for a human, whoever the caller
  is, so no network send is delivered. A spawn's opening turn is held with
  `hold_pending`, not typed, verdict `held-pending` (or `queue-full` at the
  queue's per-source cap). Admission decides who gets a queue entry (see the
  Inject admission bullet below); approval is what this rule withholds.
- **The MCP door is attested by its own process and never approves.**
  `mcp::serve_stdio` hands every `tools/call` to the injected dispatcher
  in-process, as `Door::Mcp`, and conduct's gate walks THIS process's `/proc`
  ancestry to a sealed session, exactly as `aoide send` does. Keep it so:
  forwarding an MCP call to the daemon, or reading the caller's identity from
  anything in the request, would change who is attested.
  A bool flag reads JSON `true` as ON. `false`, `"false"`, `"0"`, `0`, `""` and
  `null` read as absent, and any other value is a usage refusal naming the
  flag (`bool_flag_value`), so no caller's spelling turns a flag on by accident.
  `Door::Mcp.can_approve()` stays false, so `--yes`, `session pending
  approve` and `deny`, `session permit` and `mail ring` stay refused over it
  however well attested, and so does every command that would make a session's
  parent (`session start --parent` on an existing id, `graph link`,
  `session hook`, `conduct`): the parent rule reads that field, so
  rewriting it would be approving. The tier-3 network façade has no sealed
  ancestor, so every send from it parks. A network bridge run INSIDE a
  conducted terminal lends that terminal's rights to its remote callers; that
  is a documented limit of attesting the launcher, not a bug.

## Invariants

- **Inbound/serve only.** This crate is the SERVER half of every door.
  Outbound client behavior (A2A client, adapters) belongs in `aoide-client`,
  never here — even a "just this once" helper reverses the direction the
  split is built to keep.
- **Never reach for a crate-global registry.** `mcp::serve_stdio` and
  `a2a::serve` take `Registry`/dispatcher as PARAMETERS because the
  assembled registry only exists in an app crate (`cli`/`strillix`). Adding a
  `server → cli` (or `→ strillix`) dependency to shortcut this is exactly the
  inversion Phase 4c's DI seam exists to prevent.
- **Untrusted input stops here.** Every door-facing parse/validate boundary
  in this crate is the last line before dispatch; don't push validation
  downstream into `conduct`/`storage` handlers that assume a trusted caller.
- **An empty expected bearer means "no token configured", so a value that
  comes back empty is a resolve FAILURE, never the off path.**
  `resolve_inbound_bearer` returns `resolve_failure_sentinel()` for a broker
  secret that resolves empty or whitespace-only, and `launch_token` does the
  same for a configured `tokenFile` that is missing, unreadable or empty;
  only an unset secret name and an unset file path leave the door open. A new
  way to obtain the expected token takes the same rule.
- **A connection that closes before sending a single byte is idle, not a bad
  request.** `parse_http_request` marks that case `ParseError::idle` and
  `handle_connection` drops it with no response and no `a2a.bad-request` audit
  line: the client's ssh-tunnel reuse probe (`client/src/tunnel.rs`
  `probe_port`) connects and closes by design, and was writing about four junk
  audit lines a minute per box. Bytes followed by a close, or any malformed
  request, still get the 400 and the audit line. It is the same
  `handle_connection` for the mail adapter.
- **The MCP HTTP door is loopback only, token-gated, and channel-only**
  (`mcp_http.rs`). It binds 127.0.0.1 with no bind flag. A `/mcp` request is
  checked in this order: route and method, then `Origin` (403), then the bearer
  token (401 with `WWW-Authenticate: Bearer`, an empty `{}` body). The token is
  compared as a SHA-256 hash against every stored hash, with no early exit, so
  a token is never kept in the file. Only a token's hash is stored, and the
  file is read on every request. The JSON body is parsed only after the token
  check, but its bytes are read up to `MAX_BODY` before it, so an
  unauthenticated caller can make the door read 1 MiB. Its
  `tools/list`/`tools/call` are scoped to `kind == "channel"` (the scope is
  passed into `mcp::handle_scoped`), and a call outside the scope is an unknown
  tool, never dispatched. Each call runs inside `with_net_caller`, which
  `aoide-channels`' `caller()` reads first. A process that was itself launched
  under a sealed session does not lend that session's rights here: the caller
  is the token's agent or person, not the launcher. Its calls dispatch as
  `Door::Net`, whose `can_approve` is false (as for stdio). A call is in scope
  only when it is `kind == "channel"` AND opens to the net door, and the scope
  is checked on the command the call resolves to. Every command the door opens
  declares a `level`, which the gate checks against the token's computed level
  (protocol AGENTS.md). Levels bind token callers only. A local session at the
  CLI, the daemon or stdio door carries no token and keeps the reach its doors
  give it: the same residual as the same-user file until agents run as their
  own users. Channel text is data to whoever reads it, so an agent granted
  admin can be talked into admin acts. Each token holds two counters of calls
  in flight, each capped at `PER_CALLER`: one for a `channel.wait`, one for
  every other call. A ninth of either kind is a 503 (`State::enter` with a
  `Call`, released by `Slot`'s drop). The slot is taken right after the body is
  parsed and before dispatch, on both doors; a request that names no tool, or
  is not a `tools/call`, takes the other counter. A token's hash never arrives
  from a request. The audit line of a network call names the
  token's agent and person. Each process holds at most `MAX_CONN` connections,
  and a request's whole read has a 15 s budget (`READ_BUDGET`, enforced per read
  by `Deadline`), with a 30 s write timeout.
- **The channel page is a second route on the same listener, behind a session
  cookie** (`web.rs`). Any path other than `/mcp` goes to `web::route`, which
  checks in this order: the path (404 unless it is one of the page's seven
  routes), the method (405), the `Host` name (403 unless it is 127.0.0.1 or a
  name `--host` gave, a repeated `Host` line never matching), then the three
  files from a closed table of embedded bytes, then for `/api/*` the
  `Sec-Fetch-Site` header (403 unless exactly `same-origin`, a repeat included),
  then the route. Sign-in takes a person's token only; an agent's is a 403 with
  a refusal. The cookie is 32 random bytes. The session stores the token's id
  and hash, never its level or its text, and every request rebuilds the caller
  from the tokens file (`mcp_tokens::resolve_held`); a removed, re-minted or
  no longer person's token ends its sessions, and a lowered clearance applies
  to the next call. A tokens file that cannot be read answers 401 and keeps
  the session.
  Every page call dispatches as `Door::Net` through `call_scoped` and the same
  `in_scope` as `/mcp`, so the gate and the audit are the MCP door's. A cookie
  never opens `/mcp`, and a bearer never opens `/api/*`. No `Access-Control-*`
  header and no 204 is ever sent. A session ends after `SESSION_LIFE`, at
  sign-out, or with the process. Expiry is on the wall clock (`SystemTime`),
  so time asleep counts. A token holds at most `PER_TOKEN_SESSIONS`, and
  opening one more drops only that token's soonest-expiring session. A new file
  under `web/` needs its row in `FILES` and its MIME type. The residual: the
  cookie is scoped to the host 127.0.0.1, not the port, so another listener on
  127.0.0.1 that lures the person can receive it. Another local port can also
  set one (a longer `Path` wins), so a person holding their own token on this
  machine could let another browser profile's calls run as themselves. The
  session lifetime bounds both until a TLS front and a host-locked cookie close
  them.
- **Minting and levels are a person's act, and the guard fails closed**
  (`mcp_tokens.rs`). `mcp token add`, `remove` and `mcp person set` pass
  `refuse_unless_person`: an agent session is refused, and so is a caller when
  aoided does not answer (it cannot be asked for its seal key). A process of the same user that writes
  `mcp-tokens.json` directly is not stopped by the guard, the same residual as
  every same-user file until agents run as their own users. The mint's message
  is withheld from the audit log by its path (`is_token_mint` in the CLI's
  dispatch).
- **`mcp::serve_stdio`'s channel socket is the MCP subprocess's own,
  never `aoided`'s** (P-M5c-2, `docs/architecture/CLAUDE-CHANNEL-PROOF.md`):
  bound only when `AOIDE_SESSION_ID` is set and non-empty, for the lifetime
  of that one stdio session — no record, no command, no flag (house rule
  7). Any code that writes to stdout in this module MUST go through the
  shared `Arc<Mutex<_>>` (`write_line`) the request loop and the listener
  thread already both lock — a second unlocked writer reopens the
  torn-JSON-RPC-line interleave this seam exists to close. A
  `notifications/claude/channel` `meta` object's keys stay bare
  identifiers (`mailbox`, never `mail-box`); a hyphenated key is silently
  dropped by the harness on the other end. The listener serves one
  connection to EOF (or a dropped over-cap line) before accepting the
  next, so a caller is expected to connect, write one line, and close —
  the doorbell's own write is exactly connect + one line + close; a
  connection held open past its one line stalls every later caller.
- **The daemon door's own accept loop (`daemon::serve_daemon`/
  `accept_loop`) is thread-per-connection via the FALLIBLE
  `thread::Builder::spawn`, never the panicking `thread::spawn`** — a
  refused OS thread creation drops just the one connection instead of
  unwinding the whole accept loop, plus a short backoff on an accept
  error. This is `aoide_secrets::broker::serve`'s own accept-loop
  discipline, reused here BY CONVENTION (this crate cannot depend on
  `aoide-secrets`'s private `serve` fn) rather than `a2a::serve`'s plain
  `thread::spawn` — don't copy `a2a.rs`'s precedent onto a new socket-based
  door; copy `daemon.rs`'s instead.
- **`producers::SecretsMirror` never depends on `aoide-secrets`'s wire or
  record TYPES for PARSING, even though this crate already carries an
  `aoide-secrets` dependency it freely uses for the broker's socket/events
  PATH (`aoide_secrets::socket::socket_path`/`events_path` — plain,
  wire-type-free `PathBuf` resolvers; `daemon::run_loop` calls them
  directly, the "no cross-crate copying" convention
  (`pkgs/aoide/crates/AGENTS.md`) working as intended, not a boundary to
  route around).** `mirror_secrets_line` parses each feed line as a bare
  `serde_json::Value` and copies exactly the four named fields
  (`id`/`secret`/`consumer`/`timeoutSecs`) it recognizes — never the
  parsed object wholesale, and never through a shared typed struct. This
  is what makes "an unknown field never rides the mirror" a STRUCTURAL
  property instead of a discipline a future edit could quietly break by
  switching to a shared type; don't "simplify" this producer by importing
  `aoide_secrets::watch`'s own event type — the path functions are fine to
  reuse, the record SHAPE never is.
- **Every tick-driven producer (`producers::SecretsMirror::tick`,
  `producers::HandEditWatcher::sweep`, `events::poll_once`) stays a
  bounded, non-blocking, non-sleeping call — the loop/signal-handling
  wrapper around it lives ONE layer up** (`daemon::run_loop`'s tick,
  `events::tail`'s `SIGINT` loop). This is what lets every one of their
  tests call the bounded function directly with a deadline-poll or a plain
  synchronous assertion, never a fixed sleep or a real signal sent into
  the shared test binary — don't fold a `thread::sleep`/signal check into
  one of the bounded functions "to save a caller the loop."
- **`daemon::handle_conn`'s `dispatch` op (P-D4) adds no daemon-specific
  policy, and never will.** Every per-command door check that already runs
  over MCP/A2A (a CLI-only admin command's refusal, a gated command's
  `gated: true`, `mcp.serve`/`a2a.serve`'s non-Cli metadata replies) runs
  IDENTICALLY over this door, because the injected `dispatch` fn IS
  `cli::dispatch::dispatch` — the same function, the same registry, the
  same `inv.door` branches. Don't add a daemon-specific allowlist or
  permission table here "for symmetry with MCP's tool list" —
  `docs/architecture/AOIDED.md`'s "L2" section names a daemon-door
  allowlist a review-blocking violation; a new per-command policy need is
  proved by a failing test against the EXISTING handler's `inv.door`
  branch, never by a new table in this crate.
- **`daemon::run_loop` takes two locks before `bind_socket`, and a held lock
  is a refusal, never a takeover.** `acquire_daemon_lock` (`<socket>.lock`:
  one daemon per socket) runs first, then `acquire_state_lock`
  (`aoided.lock` in `state_dir()`: one daemon per root), directly before
  `bind_socket`. Both go through `take_daemon_lock`, a non-blocking
  `flock` via `aoide_storage::fs::try_lock_exclusive`. Each `File` lives for
  the whole `run_loop` (`let _socket_lock`, never `_`: dropping one early
  re-opens the hole). `bind_socket`'s unconditional stale-socket unlink is
  safe only behind both. `serve_daemon` takes neither lock because only tests
  call it. New startup work that prepares the socket's directory goes after
  the socket lock. `bin/aoided.rs` runs `migrate_root_once` before
  `run_loop`, so the state lock resolves under the migrated root; moving the
  migration after the locks would mean splitting `run_loop`, and was not done.
  The open hole is named once, in `docs/architecture/AOIDED.md` "Socket".
- **`daemon::run_loop` seeds the core's stage files before the watcher's
  baseline.** It calls `aoide_conduct::shellbridge::seed_core_stage` after the
  locks and before `HandEditWatcher::new`, so the seed is part of the baseline:
  no `state` line and no `hand-edit` line. Moving the seed after the baseline
  makes the first tick report it as a hand edit. The `started` feed line comes
  after the accept thread, so a client that waits for it finds the baseline and
  the listener up.
- **`daemon::accept_loop` refuses a CROSS-uid connection before it ever
  reaches `handle_conn` (LANE IDENTITY P-ID3, G8).** `cross_uid_gate` is a
  pure decision fn (`Option<PeerCred>` in, `Option<String>` refusal reason
  out) mirroring `aoide_secrets::broker::admin_gate`'s exact shape — reuse
  that mirroring for any FUTURE socket-based door in this crate rather than
  inventing a fourth wording. Reads `aoide_secrets::peercred::peer_cred`
  (already `pub`, already a dependency — do not reach into
  `aoide-conduct::graph::identity` for its OWN `pub(crate)`-only
  `peer_cred`, which is unreachable across the crate boundary anyway; do
  not vendor a THIRD `SO_PEERCRED` reader here). **This is a CROSS-uid
  floor only** — it does not, and is not meant to, stop a same-uid process
  from dispatching a request over this socket; every legitimate connector
  (the CLI's `daemon_dispatch` proxy, a hook, the conductor) already shares
  the daemon's own uid under OQ1-A.
- **`invocation_from_dispatch_request` stamps an absent `from` flag
  explicit-empty (LANE IDENTITY P-ID3, G8's attribution half) — never
  leaves it absent.** `send`'s own `resolve_sender` falls back to
  `AOIDE_SESSION_ID` off the CALLING process's env whenever `--from` is
  absent; a `dispatch`ed invocation runs its handler INSIDE this daemon
  process, so that fallback would read `aoided`'s own ambient env, not the
  connecting client's (which never crosses this socket at all). Stamping
  `--from ""` on an absent flag is `resolve_sender`'s own documented
  "explicit no attribution" form — it SKIPS the env fallback outright,
  the same mechanism `a2a::do_inject` uses for the identical leak (G9). Do
  not "fix" this by clearing `AOIDE_SESSION_ID` out of the daemon's own
  process env instead: this crate is thread-per-connection
  (`accept_loop`'s own doc above), and mutating global env from a
  connection-handling thread races every OTHER concurrent connection's own
  env reads — the flags-map stamp is per-request and touches no shared
  state. **This does NOT close the GATE** (`aoide_conduct::graph::
  send::real_attested_sender`, untouched by this phase, out of its scope
  fence) — it walks `std::process::id()`'s own `/proc` ancestry, which for
  a dispatched `send` is `aoided`'s own ancestry, not the connecting
  client's; in production (`init -> systemd -> aoided`) that never resolves
  a live sealed session, so a dispatched `send` with no `--yes`/autogate
  already fails closed to `pending` — not because this fix re-derives the
  real caller's identity, but because the daemon's own ancestry is
  architecturally incapable of impersonating one.
- **The `state` cue has one writer and one clock.** `HandEditWatcher` writes
  every `state` line itself, through the `FeedWriter` it was built with.
  Every observation (`sweep`, and each write through the seam) that moves a
  file raises an immediate line when the file's window is closed. Coalescing
  is per roster file: a move inside `STATE_WINDOW` sets the file's `owed`
  flag, and the first observation after the window closes writes it. A hand
  edit is owed in `Watched::owed_edit`: an observation sets it, and only
  `sweep` releases it, so the tick is the clock for `hand-edit` lines. A path
  outside the roster raises nothing. `serve_daemon` runs no tick, so an owed
  hand edit waits for a sweep that never comes; it is test-only.
- **The fold lands at the rename, under the lock.** `around_write` observes
  the file, runs the rename, then folds the file's new stat with its state
  cue, all under the watcher's one lock. A sweep takes that lock too, so no
  sweep sees a write between its rename and its fold. Never call anything
  that writes through storage while holding that lock: it is not re-entrant,
  so such a write deadlocks. The feed's append is protocol's and writes
  nothing through storage.

  A change `aoided` did not make keeps its `hand-edit` line, and so does a
  foreign write that one of `aoided`'s own writes then replaces. The watcher
  sees a change as a move in a file's length or mtime, so it misses a write that
  keeps both: a same-uid writer can set the mtime back. It sees only what
  happens while it is registered. A write made while `aoided` is down, or at
  start before the watcher registers, is part of its first baseline and raises
  no line: the start-up migration, and the seed of an absent or corrupt
  `sessions.json` or `hooks.json`, which keeps no copy of the file it replaces.
  One race remains: a foreign write that lands between the watcher's check and
  its fold, around the rename of `aoided`'s own write, is folded, with one
  `state` line and no `hand-edit` line.
- **`producers::HandEditWatcher` is one instance, built by
  `HandEditWatcher::registered`.** `daemon::run_loop` builds it once, after the
  seed, and holds its `Arc` for the loop; the registration lasts as long as
  that `Arc`. A second registered watcher over the same roster reports every
  foreign change twice, so production builds exactly one. A unit test that
  drives the methods directly uses `HandEditWatcher::new`, which registers
  nothing.
- **`daemon::seal_keypair` mints exactly ONE keypair per process, in a
  `OnceLock`, and it must NEVER be written to disk (LANE IDENTITY P-ID1,
  OQ1-A).** This is the daemon's own in-memory seal-signing key, deliberately
  a DIFFERENT keypair from `state/identity/`'s on-disk node-wire key — a
  same-uid attacker can read that on-disk file, so a seal signed with it
  would not be secret against the exact adversary this lane's thesis names.
  Don't "simplify" by reusing `identity::load_or_mint`'s key here, and
  don't add any code path that persists `seal_keypair`'s bytes anywhere —
  its whole secrecy claim is "this process is still alive, and `ptrace`
  against it is blocked" (Yama `ptrace_scope>=1`), which a disk copy would
  destroy outright.
- **`daemon::seal_freshly_registered_session` mints/stamps a seal ONLY for a
  successful `session start` dispatch whose record already carries a `pid`, and
  it seals a record ONCE.** A record that already carries a `seal`, or ever did
  (`everSealed`), is never sealed again — by this function or by the
  `seal_unsealed_live_sessions` tick. Both stamp the plaintext
  `sealedPidStarttime` and `sealedBootId` in the same call as the seal. The
  start door (`aoide_conduct::graph::session_start`) decides a start on a
  protected live wrap, after the daemon hop: a start that changes none of agent,
  cwd, window or parent is a no-op, and one that would change any of them is
  refused. The decision is the door's,
  not this crate's, and no key is read. Never refuse after mutating, and never
  add a path that re-mints over a record that has ever been sealed; the pid it
  mints over is the record's OWN `pid` field (kept immutable by
  `aoide_storage::session::pid_may_move`), not a peercred-verified connecting
  pid.
- **Request-line reads on the daemon socket go through
  `daemon::read_capped_line` (a hand-rolled `fill_buf`/`consume` loop),
  never `BufReader::read_line` (P-D4, closing a P-D2-flagged gap).**
  `read_line` only checks a size cap AFTER a `\n` (or EOF) finally
  arrives — a client that streams past the cap with no trailing newline
  could grow that connection's own buffer for as long as it kept sending.
  `read_capped_line` checks the accumulated length on EVERY buffer fill
  instead, so an over-cap, newline-less stream is disconnected the
  instant it crosses the cap. A future op or connection type reading more
  request lines off this same socket reuses `read_capped_line`, never a
  second hand-rolled read loop.
- **The tick's own reconcile/reap (P-D6) keep NO separate in-memory
  roster.** `reconcile_graph_projection` and `run_internal_reap` both
  re-read the stage files fresh on every call, the same as any other
  dispatch would — this is deliberate, not a missing optimization: since
  "no logic forks" already means a routed dispatch does a plain
  read-modify-write against disk with no daemon-side cache, the tick has
  nothing else to compare against either, and "fold in the newest
  out-of-band write" falls straight out of "the file on disk is the single
  source of truth at every instant." Don't introduce a persistent
  `HashMap<SessionId, SessionRecord>` cache here "for performance" — it
  would reintroduce exactly the two-writer divergence this design avoids.
- **The drain tick sweeps own letters and receipts before it drains (ruling
  131).** `run_internal_mail_drain` calls
  `aoide_conduct::graph::sweep_session_letters` and only then
  `aoide_conduct::mail_bridge::drain_all`, so a letter whose session has ended,
  and a receipt, is never dialled. The sweep runs first so the drain's pass
  sees the spool after the drops; `dialable_entries` skips letters and
  receipts in any case.
- **The door drains nothing for a letter or receipt it files.**
  `settle_deposit` spools and dials nothing, so a charter or transit entry
  toward the origin leaves on the daemon's tick (`drain_all`) or on a hop's own
  drain. The deposit path's only drain is the hop arm of `deposit_sealed`: a
  transit container it takes drains its next hop unless the container is held.
  The door's unit is bound to `aoided.service` (`modules/dendrites/aoided.nix`),
  which runs the tick, so a door started without `aoided` leaves those entries
  until a tick runs.
- **This crate's own `env_lock()` (`lib.rs`)'s first call in a test binary
  also floors `$AOIDE_STAGE_DIR` at a fresh private tempdir, unless a test
  already set one (P-D6 safety net).** `daemon::run_loop`'s tick now
  WRITES through `aoide_conduct::graph::restage_graph`/`aoide_conduct::reap::
  reap_and_announce`; a `run_loop` test spawns that tick loop on a
  background thread it deliberately never joins (so the test itself can
  return once its own assertion holds), so that thread keeps ticking for
  the rest of the test BINARY's life — without this floor it would
  eventually read `$AOIDE_STAGE_DIR` as unset (once whichever test set it
  restores its own prior value) and start reading/writing the REAL
  `~/Aoide/state/stage/*` on this box. Every test that wants its own
  isolated tempdir still calls `env_lock()` first (existing convention)
  and restores what it captured on exit, same as `aoide-conduct`'s sibling
  `$AOIDE_DAEMON_SOCKET` floor (see that crate's own `AGENTS.md`) — don't
  remove or weaken either without re-reading why it exists. **A second
  floor (P-D8, same reasoning, one env var over) does the identical thing
  for `$AOIDE_STATE_DIR`:** `daemon::run_loop`'s entry now also calls
  `run_boot_auto_resume` once, which reads/writes a marker under
  `aoide_storage::fs::state_dir()` — the SAME un-joined background thread
  makes that call too, so without this floor it would eventually touch the
  real `~/Aoide/state/auto-resume-boot-epoch` on this box.
- **An `a2a` test fixture never expects a send to dial a session.** Every
  network-door send parks, so such a fixture asserts the queue instead:
  `pending.json` and the audit line. Where a fixture does expect a dial (on the
  local conduct door), it waits through the shared rig, `aoide_test_support`'s
  `expect_delivery`/`accept_one`/`read_delivery`, never a hand-rolled blocking
  `accept`/`read_to_end` thread: those fixtures hold `env_lock`, so a dial that
  never arrives would park every test queued behind it. The rig's contract is in
  that crate's own `AGENTS.md`. Write its `what` as the fixture's own expectation
  ("…is DELIVERED, not held pending"). A fixture that expects SILENCE keeps
  asserting on a non-blocking `accept().is_err()`, which is already bounded and
  says the same thing.
- **`daemon::run_boot_auto_resume` fires exactly ONCE per `run_loop` call,
  strictly BEFORE the tick loop — never move it inside the loop (P-D8).**
  It is a boot-time trigger, not a tick-cadence one: the guard
  (`daemon::epoch_already_fired`, a pure predicate deliberately factored
  out so it is unit-testable without `/proc/stat`) exists specifically to
  make a `Restart=on-failure` restart within the same boot a no-op, which
  only holds if the call happens once at entry, not once per tick. Don't
  fold it into the tick loop "for consistency with reap" — that would
  re-fire it every `REAP_EVERY_TICKS` and defeat the whole guard.
- **`run_boot_auto_resume`'s per-project loop carries no liveness check of
  its own (P-C4, durable-sessions plan).** It used to skip a whole project
  when ANY non-`done` session anchored to it; that was wrong for a
  multi-session undying set, since one live terminal would suppress
  reviving the rest. The skip moved into `aoide_conduct::graph::
  session_resurrect`'s own bare-mode selection, per candidate — this loop
  now just calls it unconditionally for every `autoResume` project. Don't
  put a project-wide `has_live`-shaped check back here; if a project's
  entire undying set is already alive, `session_resurrect` itself resolves
  to the empty-set `Outcome::ok` no-op.

- **`pair_request`/`pair_reveal` (P-P2) are deliberately UNGATED by
  `read_ok`/bearer verification, and this is not an oversight to "fix."**
  The pairing ceremony's entire purpose is establishing a credential where
  none exists yet — gating either on an existing credential would be
  circular. What keeps this safe: a parked/revealed/approved request
  grants NOTHING by itself (no grants, no spawn/bearer gate, P-P3's lane
  untouched), every REQUIRED field is validated BEFORE anything is parked
  or resolved (`valid_pubkey_hex`/`valid_nonce_hex`/`valid_commit_hex`/
  `valid_node_name`/`valid_node_url`) — `selfVia` (task #131) is the one
  deliberate exception: OPTIONAL, and read with no validator at all
  (absent/wrong-type/empty all fold to `None`), since it is never
  load-bearing enough to refuse the whole request over; don't add one "for
  consistency" — a malformed claim is `approve_inbound`'s problem alone,
  much later, the same as a malformed `Node.via` anywhere else. The
  commitment check
  (`aoide_storage::pairing::reveal_inbound`) binds a reveal to its own
  earlier request with no signature needed yet (an active MITM cannot
  force a shared SAS by choosing its own values after seeing the real
  ones), and the SAS confirmation (`aoide_storage::pairing::derive_sas`) is
  the actual human-verified gate — it lives in the CLIENT's `aoide pair`
  prompt (BOTH times it fires — once on each end), not in this
  door. Don't add a bearer check to either handler "for consistency with
  `message/send`" — that would break the bootstrap the whole ceremony
  exists to solve. `pair_poll` (Design A, task #119, REPLACES the old
  `aoide/pairApprove` reverse callback) is DIFFERENT: it is
  self-authenticating (its own doc has the mechanism) rather than
  door-level-gated, and this is the correct posture for it too — see the
  next bullet.
- **`pair_poll` verifies its OWN signature inline against the parked
  entry's stored `pubkey_hex` — never through `verify_signed_request`
  (P-P4), and never writes a node record.** No verified `Node` record
  exists on the approver's side until the very id being polled is
  approved, so P-P4's header scheme (which requires one) cannot gate this
  method — `pair_poll` decodes `{id, timestampIso, nonceHex,
  signatureHex}` from its OWN params and calls
  `aoide_storage::wire_auth::verify_signature_hex` directly against
  `InboundPairingRequest.pubkey_hex`. It reads
  [`InboundPairingRequest::approved`] and returns it, never mutates it —
  `mark_inbound_approved` (called from `aoide-client::commands::approve_inbound`,
  not from any wire handler) is the ONLY thing that ever sets that flag,
  purely locally, no wire call. Every non-approved/unverified/unknown
  outcome returns the IDENTICAL `{"status":"pending"}` (the
  existing-oracle discipline, `pair_poll`'s own doc) — don't add a
  distinct error code for "unknown id" or "bad signature" here; that
  would let an outsider learn something a legitimate not-yet-approved
  poller couldn't.
  `aoide-client::commands::approve_outbound` is what checks a released
  pubkey against what THIS instance learned at request time
  (`mark_outbound_awaiting_confirm`'s own `Mismatch` handling, entirely
  client-side now) — don't reintroduce that check here; this handler has
  no basis to know what the REQUESTER already learned.
- **`emit_pairing_event` (P-P5) fires ONLY from an Ok arm, never from a
  mismatch or unknown-id arm, and its `payload` carries fields BY NAME
  ONLY.** Two call sites today (`pair_request`'s `pair-parked`,
  `pair_reveal`'s `pair-revealed`) — `pair_poll` (Design A, task #119)
  deliberately does NOT call this: a poll arriving and being answered
  isn't a state change on the approver's side worth surfacing (it already
  knows it approved; it did so itself, locally), and the requester's own
  side never transitions asynchronously anymore either, only synchronously
  inside `approve_outbound`'s own poll-then-mark call — there is no longer
  a `pair-awaiting-confirm` kind. Add a call site the same way if a future
  milestone genuinely needs one — never widen the payload builder to pass
  a parsed struct wholesale, and never add `sas`/`pubkey*`/`nonce*`/
  `commit*` to the by-name list; a watcher re-derives the SAS locally from
  `aoide_storage::pairing::list_inbound`/`list_outbound`; this feed line is
  a trigger only. `a2a serve` opens
  its own `FeedWriter` onto `aoided`'s events file rather than routing
  through the daemon process (they're separate processes) — don't thread
  a socket call through here to "unify" the two writers; the cap-truncate
  race that creates is already accepted (module doc, CONTRACTS.md §6).
- **The audience step (`params.to`, CONTRACTS.md §6 step 8) runs once per
  verified frame, inside `admit_verified`: after the signature, before the
  nonce.** `admit_verified` has two callers, `handle_connection` for a verified
  frame and `mail_unloadable_declaration` for the config-invalid arm, and no
  others. A `to` that is present must equal this door's own identity
  key, for every method: `own_identity_key` reads it with
  `identity::load_existing` (trimmed, lowercased, never minted), so a door
  with no key refuses every `to`. A MISSING `to` is admitted only for
  `UNTAGGED_METHODS` (the four old-client methods), audited `untagged`; any
  other signed method without `to` is refused `-32012` with the upgrade line.
  The allow-list is closed: a new signed method is refused until someone lists
  it there on purpose. Every `-32012` is written UNSIGNED, because the door
  was not the one the request was addressed to. A body that is not a JSON
  object, or has no string `method` (a batch array among them), is refused by
  `audience` before any nonce is recorded: `-32600` on the A2A door,
  `-32601` on the mail adapter, unsigned. Nothing in a batch reaches a method.
  Keep the check above the streaming/one-shot split, or the two paths can
  disagree about who may call.
- **`message_send`'s Spawn arm gates on `spawn_admitted`, which requires a
  resolved, paired, spawn-allowed node identified via its OWN PER-REQUEST
  SIGNATURE — never a bare token, and never the address rung (P-P3
  decision 6, narrowed again by P-P4, `docs/architecture/PAIRING.md`'s
  wire-authentication section, CONTRACTS.md §6).** `handle_connection`
  calls `verify_signed_request` exactly once per connection, strictly
  before either dispatch path, and threads its result down as
  `signed_caller: Option<SignedCaller>` through `route`/`stream_task`/
  `RequestCtx` into `message_send`. The identity it threads is the
  KEY-RESOLVED one (#63 P-ID5): `verify_signed_request` finds the record
  BY the stored pubkey that verifies the signature — never by the
  `X-Aoide-Node` header, which is attribution only (a claimed-vs-resolved
  mismatch audits as `attribution-drift` via `attribution_drift_detail`,
  and the resolved name wins everywhere downstream). The `key` rides out of
  the verifier with the `name` for the same reason: a consumer that re-found
  the record by name could pair this request's name with a key that never
  verified anything, so the ONE thing that may stamp, gate, or attribute by
  key reads both off the verifier's own outcome. Don't reintroduce a
  name-based lookup into the verifier, and keep the no-match refusal a
  single code path with a single message — unknown key, unverified node,
  keyless record, and bad signature must stay indistinguishable (no
  existence oracle over the registry); collision semantics (shared-pubkey
  records: exact-claimed-name tiebreak, else ambiguous refusal) are pinned
  in CONTRACTS.md §6. When `Some(name)`, `message_send`
  resolves EXCLUSIVELY against that name (`NodeRung::Signature`) — no
  fallback to `aoide_storage::node_store::resolve_node`'s addr/token
  ladder even on a registry-lookup miss, since a request
  `verify_signed_request` already proved came from a specific node must
  never be silently re-resolved as if it came from whoever's address or
  token happens to match instead. Only when the request carries no
  signature headers at all does `resolve_node` run its own two-rung
  ladder (a presented token against a node's own `token_file` first —
  `NodeRung::Token` — else the TCP origin against that node's `url` —
  `NodeRung::Addr`). `spawn_admitted` accepts ONLY a `NodeRung::Signature`
  resolution, deferring the node-side check to `may_spawn(&grant)`
  (`"spawn"` in the caller's grant for the mesh the request names) only in that
  case. Neither the address rung nor the token rung reaches `do_spawn`. Both
  unsigned rungs still resolve a node identity for every OTHER purpose
  (Inject's `from` attribution). Both are excluded from Spawn specifically,
  since neither one is cryptographically bound to the one request presenting it:
  a bare source-address match carries no possession proof at all, and a bare
  shared-secret token is replayable and identical across every request the true
  node or an impersonator ever sends. `spawn_refusal` gives a SHAPE-SPECIFIC
  message for the code `-32006` still returns uniformly: a genuinely paired
  node resolved via the Token rung is told its aoide is too old to sign
  requests (upgrade the caller, don't re-pair); a Signature-resolved node
  whose grant in the request's mesh lacks `spawn` is told the exact
  `node allow … spawn on --mesh <m>` fix; every
  other shape gets the original "pair first, then allow" message, now
  naming the signature requirement too. The door-wide bearer that gates
  every OTHER arm (read commands and the Inject uniform-response guard) is not
  consulted here at all. **The bearer
  gates unsigned callers only**: the read arms (`tasks/get`,
  `aoide/graphSummary`, `tasks/resubscribe`) go through `read_admitted`, so a
  signed caller whose grant holds `read` reads on a bearer-gated door and a
  signed caller without it is refused like an unsigned one. A new read arm
  uses `read_admitted`, never a bare `token_authorized`; a write arm (spawn,
  inject, `message/stream`) never does. Signing
  itself never touches this crate — `aoide_storage::wire_auth` holds the
  canonical-string/verify logic, `aoide-client` holds the signer; this
  crate is verify-only, consistent with "inbound/serve only" above. No
  test in this file drives `do_spawn`'s real OS-level process spawn (an
  established precedent) — the gate
  itself is proven via the pure `may_spawn`/`spawn_admitted`/
  `spawn_refusal` predicates, `verify_signed_request`'s own dedicated test
  section, and `message_send`'s REFUSAL branches only. **P-P5b's own
  `node_spawn_signed_and_allowed_is_admitted_up_to_the_do_spawn_boundary`
  holds the SAME line**: it drives a REAL ed25519 signature (via
  `aoide_client::wire::build_message_send_body`, the dev-dependency edge)
  through the REAL `verify_signed_request` → `spawn_admitted`, proving
  admission all the way to (never through) the `do_spawn` call — the
  refusal-side sibling (`node_spawn_revoked_is_refused_...`) IS safe to
  drive through the real `message_send` because a refusal never reaches
  `do_spawn`. Don't "complete" the admitted-side test by calling
  `message_send`/`do_spawn` themselves — that would be exactly the real
  process spawn this precedent exists to avoid inside a `cargo test`
  binary (`std::env::current_exe()` there is the TEST binary, not a real
  `aoide`).
- **A spawn's wrapper argv comes from `aoide_conduct::graph::build_conduct_args`,
  never a second copy in this crate (P-RSA S10, CONTRACTS.md §6).** The door
  passes `headless = true` ALWAYS (it has no terminal to hand a child; stdio is
  nulled and the child is `setsid`'d) and `--task <slug>` exactly when the
  request named one under `metadata["aoide/task"]`
  (`aoide_protocol::wire::TASK_KEY`, read on the same two spots `aoide/spawn`
  is — `requested_task`). `spawn_argv`/`spawn_task_slug` are `do_spawn`'s own
  two pure halves, split out for the same reason `spawn_child_command` was
  (a `cargo test` binary's `current_exe()` is the harness): the argv is asserted
  with `Command::get_args()` and the env with `get_envs()`, never by driving a
  real spawn. Three invariants to hold while editing:
  (a) **the slug check and the live-slug check stay FIRST in `do_spawn`** —
  before `spawn_session_id` mints an id and before `current_exe()` resolves — so
  both refusals cost one RPC and no process.
  `do_spawn_refuses_an_illegal_and_a_live_held_slug_through_its_own_boundary`
  drives `do_spawn` ITSELF to hold that: it is safe only because both checks
  return before any spawn, and it will fail loudly (the test binary trying to
  conduct itself) if either is moved below `cmd.spawn()`. Do not "simplify" it
  into a pure-function test.
  (b) **the live-slug check is SHARED, not rewritten**:
  `aoide_conduct::graph::live_run_for` + `live_run_refusal` are the wrapper's own
  admission step and its own sentence (M2 of the S10 review — the door composed
  `conduct` directly and so bypassed them, letting a peer squat the operator's
  task name). Never add a second copy of the message here.
  (c) **the slug refusal is `-32602` and spawn-side only** — the same discipline
  S3's malformed `aoide/from` claim holds; an Inject request carrying the key is
  answered exactly as before, because it builds no value from it. A live-held
  slug is `-32602` too (state this node holds, not a capability the caller
  lacks), NOT one of the capability codes `-32004`/`-32006`.
  The predicate is `aoide_storage::node_store::valid_node_name`
  (there is no separate task-slug validator to call: the slug IS the mailbox
  name), and the echoed value goes through
  `aoide_conduct::graph::clean_line` first — a caller's illegal slug may carry
  control or `Cf` bytes and this string reaches an RPC body (L6). Do NOT add
  `--timeout`/`--report-to`/`--instructions-path`/`--parent`
  here without a source for each — a default deadline would kill long remote
  runs, the report stays on the child's node as the `no_mailbox` rail (never a
  letter, Q5), and `parentSessionId` is a LOCAL field (§4).
- **The `metadata["aoide/from"]` parent claim is honoured on the Signature
  rung ONLY, and the value is built from the RESOLVED record, never from wire
  bytes (P-RSA S3, CONTRACTS.md §4/§6).** `parse_message_send_params`' fourth
  field reads `message.metadata[aoide_protocol::wire::FROM_SESSION_KEY]` and
  nothing else — never the top-level `params.metadata` fallback `aoide/spawn`
  also accepts, because this is a claim about WHO is calling and the client's
  outbound builder writes it in that one place; an empty or non-string value is
  "no claim", not a third state. `claimable_caller` is the rung table and
  `claimed_remote_parent` is the whole decision, pure over exactly two inputs:
  the VERIFIED caller (`SignedCaller` — resolved `name` + the stored `key`
  that verified, straight out of `verify_signed_request`) and the claim
  string. `claimable_caller` passes that caller on for the
  `NodeRung::Signature` resolution and yields `None` for every other rung;
  never fold a second question into it (the ignore-audit stays where it was,
  ahead of the uniform-response guard). Four invariants live across the two and
  none may be relaxed: (1) a weaker rung — no resolution, `NodeRung::Token`,
  `NodeRung::Addr` — IGNORES the claim and yields nothing, because a spawn
  already requires the Signature rung and a claim from an unauthenticated
  caller has nobody to attribute it to; the ignore is audited once
  (`a2a.message/send`/`status:"ignored-unsigned-from"`) and must NOT become a
  refusal — a distinct error there would be a new oracle where today there is
  silence. (2) A signed caller's malformed claim is an error the CALLER
  applies: `valid_claimed_session_id` is the SAME predicate the client refuses
  its own claim with (never a second spelling), and the `-32602` is applied on
  the SPAWN side only — the value rode inside the body the caller signed, so a
  bad one is a client bug worth surfacing, but the Inject arm never reads the
  claim, so a malformed one there proceeds exactly as an absent one does.
  `claimed_remote_parent` itself stays a pure `Result` so both halves are
  unit-testable without a spawn.
  (3) `node`/`key` come off the `SignedCaller` — the key that actually
  verified this request — with the claim supplying `sessionId` alone; a name
  read off `X-Aoide-Node` or the body would be exactly the forgery the key
  check exists to stop, so never thread a wire string into this value.
  (4) `spawn_session_id` mints `a2a-<pid>-<secs>-<n>` — the monotonic counter
  is load-bearing: pid+second alone collides for two spawns inside one second,
  and two children sharing one id share one `sessions.json` record, so the
  last `stamp_spawn_provenance` would decide whose run it is. The
  stamp is `do_spawn`'s `remote_parent` argument → `stamp_spawn_provenance`,
  which spends the ONE registration retry loop on both its stamps
  (`stamp_origin`, then `stamp_remote_parent`) — never a second poll, never a
  second thread — and the child gets NO env var for it (`spawn_child_command`
  clears `AOIDE_SESSION_ID`/`AOIDE_SESSION_ORIGIN` and adds nothing back),
  the same reason `node:*` origin stopped riding env at P-ID0. This door never
  writes `parentSessionId`: every reader of that field treats it as a LOCAL id,
  so a foreign value there would dangle or grant local autogate
  (CONTRACTS.md §4).
  `verify_signed_request`'s canonical string now reads `&req.method` (the
  request's own OBSERVED method), not a hardcoded `"POST"` literal (P-P5b,
  closing a P-P4 review finding) — a genuine behavior no-op today (every
  signed request is a POST), but the "binds method" claim above is now
  structurally true, not merely coincidentally true.
- **Inject admission is decided by identity, never by address (the #50
  uniform-response guard, `message_send`).** With no door-wide token configured,
  every Inject reaches `pending.json`. Once one is configured, a `contextId`
  send from a caller that presented neither that token nor a node identity gets
  the uniform synthetic `submitted` Task (`submitted_task`), and nothing queues.
  A node identity is ONLY a `verified` node's own bearer (`NodeRung::Token`,
  matched against its `tokenFile`) or a verified per-request signature whose
  grant in the signed mesh holds `message` (`NodeRung::Signature`). An
  unverified node's bearer, a signature without `message` in its mesh and an
  address match (`NodeRung::Addr`) prove no identity and admit nothing once a
  door-wide token is configured: they are used for attribution only. No
  `aoide/from` claim changes whether an Inject parks. Tests:
  `an_address_match_alone_gets_the_uniform_answer_behind_a_door_token` is the
  address case,
  `an_unverified_node_bearer_gets_the_uniform_answer_behind_a_door_token` and
  `uniform_response_guard_never_fires_for_a_per_node_token` the bearer cases,
  `a_verified_signed_node_clears_the_uniform_guard_behind_a_door_token` and
  `a_signed_node_without_message_in_the_signed_mesh_gets_the_uniform_answer`
  the signature cases, and
  `uniform_response_hides_existence_and_never_queues_when_unauthenticated` the
  nothing-queues case.
- **A full source answers by proof (`message_send`'s Inject arm).** Conduct's
  `record_pending` refuses a send past `PENDING_CAP_PER_SOURCE` for its `from`,
  the source `inject_source` derived (`reason` `PENDING_FULL`), audits it, and
  touches nothing queued. `do_inject`
  maps that refusal to `QUEUE_FULL_CODE` (`-32000`), which only a caller that
  proved a node identity sees; any other caller gets the uniform answer, so the
  queue's state is no oracle. A file-full refusal (`PENDING_FILE_FULL`) takes
  the same path as a full source. An oversize prompt (`PENDING_TOO_LARGE`) is
  `-32602` (`INVALID_PARAMS_CODE`) for every caller: its size is the caller's
  own text, so it reveals nothing about the queue. Tests:
  `an_oversize_inject_answers_its_own_code_and_queues_nothing`,
  `a_full_source_refuses_a_proven_node_and_leaves_another_source_alone`,
  `a_full_source_answers_a_caller_that_is_not_proven_uniformly` and
  `an_opening_turn_from_a_full_source_is_queue_full_and_queues_nothing`.
- **A shell target takes no steer from a network door, and every A2A send to
  one parks (N1, house rule 4).** Nothing at this door types into a session, so
  it carries no shell check of its own. Conduct's ping-back and doorbell refuse
  a shell target through `aoide_conduct::graph::auto_type_refusal`'s `Shell`
  arm, because a submitted line in a shell RUNS. Pinned by
  `a_shell_wrapped_target_takes_no_auto_delivered_inject`, whose two arms (a
  plain target and the same record with the P-C5 capture) both stay held.
- **`do_inject`'s `from` is the source this door derives, and it names a node
  only for a caller that proved one (P-P3 decision 7).** `inject_source` is the
  one place the Inject arm chooses it: `node:<name>` for the signature rung and
  for the bearer of a `verified` node, `addr:<address>` for every other caller
  (the address rung, an unverified node's bearer, a door-token holder, a caller
  that resolved to nothing), with `loopback` and `unknown` one bucket each and
  an IPv4 peer on a dual-stack socket canonicalised to its IPv4 form. An address
  match names a node's URL, not the caller behind it, so it must never borrow
  the node's name: it would show an approver a node that did not send the entry
  and let an address-only caller fill that node's bucket. The source rides the
  `pending.json` entry and keys the cap; nothing at this door delivers a
  payload, so nothing here prefixes one. Pinned by
  `an_injects_source_is_the_node_only_for_a_proven_rung`,
  `an_address_matched_inject_is_recorded_under_its_address_not_the_nodes_name`,
  `an_address_only_caller_fills_its_own_bucket_and_never_the_nodes`,
  `a_full_node_bucket_does_not_turn_an_address_only_caller_away` and
  `a_door_token_holder_at_a_nodes_address_is_recorded_by_address`. Admission is
  separate: `node_proved` decides who reaches the queue behind a door token.
- **`do_inject` stamps a non-empty `from` flag on every inject (LANE IDENTITY
  P-ID3, G9) — never leaves the flag absent.** `session_send`'s
  `resolve_sender` falls back to `AOIDE_SESSION_ID` off the CALLING process's
  env whenever `--from` is absent, and `do_inject` calls `session_send`
  DIRECTLY, in-process — the "calling process" for a remote A2A inject is
  `aoide a2a serve` itself, a long-lived process whose own ambient env has
  nothing to do with whichever remote node just sent the message. The source is
  always `node:` or `addr:`, so the fallback has nothing to fall back from, and
  conduct's `pending_origin` reads only the flag on `Door::A2a` in any case.
  Don't make the flag conditional: a bare `if let Some(f) = from {
  flags.insert(...) }` is exactly what let the daemon's own ambient
  `AOIDE_SESSION_ID` leak into an unattributed inject's pending record before
  this fix
  (`an_unproven_inject_never_falls_back_to_this_processs_own_ambient_session_id`
  is the regression pin). This closes only the ATTRIBUTION leak, not the GATE.
  The gate never reads the ancestry for this door: a non-approving door parks
  its send before any identity is resolved (`Door::can_approve`,
  `graph/send.rs`).
- **Nonce sets (P-P4) are per key, process-local, and bounded.** `NONCE_SETS`
  maps each verifying PUBKEY to its own `BTreeMap<nonce, expiry>`, capped at
  `AOIDE_NONCE_CAP` (default 512) unexpired entries per key (`nonce_cap`,
  `parse_nonce_cap`). It lives in THIS crate (`a2a.rs`), not
  `aoide-storage::wire_auth`: it is the one piece of P-P4 state with no durable
  file behind it, so it belongs beside its only consumer (`admit_verified`).
  Invariants:
  - `verify_signed_request` records nothing. `admit_verified` consumes the nonce
    after the audience step, so a frame refused for its clock, its signature,
    its `to` or its shape leaves every set as it was. Don't move the
    `consume_nonce` call earlier "to fail faster": a forged nonce, or one signed
    for another door, must never take a set entry.
  - `consume_nonce` has one caller, `admit_verified`. Don't open-code a
    `nonce_check` at a new call site. The refusal wording and the `-32013`
    mapping live in `consume_nonce`, and the status mapping lives in
    `refusal_status`.
  - A set is keyed on the VERIFYING PUBKEY, never a node name (#63 P-ID5):
    `X-Aoide-Node` is outside the canonical string, so a name-keyed set would
    let a captured request replay under a shared-key twin's name. Both halves
    are trimmed and lowercased, the form `canonical_string` signs, so a nonce's
    letter case is not part of its identity.
  - Only THIS key's expired entries are dropped, and only when that key is
    checked. Never evict an unexpired entry to make room: a full set answers
    `-32013` busy (HTTP 503, unsigned) and records nothing. That is the per-key
    guarantee that one signer's flood never makes another signer's nonce
    replayable.
  - The replay check comes before the cap, so a replay at the cap is `-32009`,
    never `-32013`.
  - Each listener process keeps its own sets. A deposit one listener files is a
    `duplicate` at the other and is filed once, as the guard test for that case
    pins. The sets are not shared, so msgid dedup is what bounds a replay across
    them: don't share the sets between listeners without re-proving that guard.
- **The start check.** `serve` and `serve_mail` capture `started_epoch` once,
  before they bind, and pass it to `handle_connection`, which passes it to
  `verify_signed_request`. A frame stamped at or before it plus
  `SKEW_AHEAD_SECS` (5s) is `-32008`, judged with the clock window in
  `time_refusal` before any signature work. Don't drop it on the theory that the
  skew window already covers the restart gap: the sets are cleared by every
  restart, and the start check is what closes that gap, while the door's clock
  does not step back across a restart. After a backward step, an earlier frame
  passes the start check and is accepted again until its stamp plus 120s. The
  in-process doors
  (`raise_mail_adapter`, `raise_a2a_door`) pass `0`. Helpers that spawn the real
  binary (`raise_door` in cli, the two-mesh launcher) wait until the clock is
  past their start plus 5s before they sign anything.
- `handle_connection` calls `verify_signed_request` exactly ONCE per connection,
  strictly before both the streaming and the plain-JSON-RPC dispatch branches —
  don't duplicate that call inside `route`/`stream_task`/`handle_jsonrpc`;
  they only ever receive the already-computed `signed_caller`.
- **`a2a::self_url(bind, port)` is the ONE formula the AgentCard's `url`
  field and `route`'s own `aoide/graphSummary` handling call — never a
  second inline `format!("http://{bind}:{port}/")` (P-P6).** Before this
  phase the two independently carried the same literal that merely
  happened to agree (the exact shape the `HTTP_METHOD` precedent already
  warns against, `client/AGENTS.md`). A future change to how the door
  URL is derived (a public-hostname override, a reverse-proxy prefix, …)
  touches this one function and every caller inherits it. The discovery
  advertisement is deliberately NOT a caller — it carries no door URL at
  all (task #120: rendezvous, not authentication;
  `aoide_storage::advertise`'s module doc), and must never regrow one.
- **`discovery::spawn_advertiser` is called from EXACTLY one place —
  `a2a::serve`, before the accept loop starts (P-P6 + task #120).** It is
  never called from `handle_connection`, a per-request path, or anywhere
  else — one thread per `a2a serve` process, for that process's whole
  lifetime, mirroring how `--bind`/`--port` are resolved once at launch
  and held unchanged. Whether a tick SENDS is `resolve_discovery_
  advertise`'s launch-time force OR'd with the runtime switch
  (`aoide_storage::advertise::enabled`), read INSIDE the thread each tick
  — keep the read per-tick, so `aoide node advertise on|off` lands
  without a restart, and don't gate a SECOND call site on the same
  env/flag "for redundancy": a duplicate advertiser thread would just
  double the send rate and complicate the "both off means silence"
  proof.
- **The door signs only what it verified, and only a JSON-RPC POST to `/`
  (relay-proof).** `answer_headers` is the one place an answer is signed, and
  `handle_connection` calls it from one site: the final write, gated on
  `verified.is_some()`. The `config-invalid` arm (`PreDispatch::Unloadable`)
  is never signed: `mail_unloadable_declaration` checks the request only
  against the raw charter in force, and the charter this node governs is read
  through the config whose failure produces that arm. Its frames take the same
  clock, charter-signature and `admit_verified` steps as the verified path, and
  only then get the config-invalid answer. Don't widen the gate to
  a refusal, a replay (`-32009`), the `config-invalid` arm, an unsigned or
  unparsed request, any GET (the card included), a busy 503, or an SSE event.
  Each of those is a write site a replayed or unsigned request can reach, and
  a signature there is a signing oracle for the door's identity key. Every
  write site in `a2a.rs` carries a one-line comment saying whether it is
  signed and why; a new write site needs the same comment.
- **The mail adapter's method table is `mail_rpc`, and nothing may add a
  second entry to it (H1).** `aoide mail serve` is a second LISTENER with its
  own process: `route_mail` → `handle_mail_jsonrpc` → `mail_rpc`, which is the
  same function `handle_jsonrpc` falls through to first. Adding a method here
  means adding it to `mail_rpc`, which adds it to the DOOR too — if a method
  must not be on the adapter, it must not be in that function, and if it must
  be on the adapter it must already be on the door. Never give `route_mail` a
  second table, a fall-through to `route`, or a `stream_task` branch; never
  thread `spawn_agent`/`spawn_cwd`/`node_name`/a bearer into
  `RequestCtx::mail_adapter` (no method it can reach reads them, which is what
  keeps the conduct path unreachable from that process rather than merely
  refused). `Listener` is checked in exactly ONE place — `handle_connection`'s
  dispatch selection — so the shared transport hardening and the single
  signed-request verification path are inherited, never re-implemented.
- **The adapter's admission is the door's admission (P-CHARTER × H1).** Both
  listeners reach the SAME `verify_signed_request` (the charter rung
  included) and the SAME `mail_deposit`/`mail_poll`/`node_binding`, which read
  the caller's grant with `grant_in_mesh` in the mesh the request SIGNED.
  There is therefore nothing adapter-shaped about admission to maintain: a
  charter-listed key is admitted and a revoked one refused through either
  listener because both are the same calls. The nonce sets are not shared: each
  listener process keeps its own (see Nonce sets above). Do NOT add an adapter
  branch to
  any of it — a `ctx.sealed_only` check belongs to SEALING (whether bytes may
  be filed or handed over in the clear) and to nothing else, and a new
  admission rung must be added to `grant_in_mesh`'s one lookup, where the door
  gets it too.
- **The mail adapter has no bind address, and must never grow one (User
  ruling, H1).** `MAIL_ADAPTER_BIND` is `127.0.0.1` as a constant, not a
  default: there is no `--bind`, no env var, and no `aoide.mail.adapter.bind…`
  option to resolve. Contrast `aoide.a2a.bindAddress`, which exists because a
  user may deliberately choose to expose the door on their own LAN — the
  adapter's whole reason to exist is that it is the loopback thing BEHIND a
  TLS-terminating front, so a routable bind on it is not a configuration, it
  is the removal of the boundary. The card it serves is always
  `stripped_card`, unconditionally: the mail profile has no door-wide token to
  condition on, and a full card publishes the relay's skills inventory.
- **The adapter's audit detail names the listener; the door's stays `HTTP
  {status}` (H1).** `Listener::audit_detail` is the one place that
  differentiates them (`HTTP {status} from {origin} via mail-adapter`), for
  the reason the tag exists at all: a front dials this box from loopback, so
  the origin can never tell tunnel traffic from door traffic on its own.
  Don't widen the door's detail "for symmetry" — its bytes are pinned by
  existing tests and by operators' greps.
- **The `spawnAgent` seam: `spawn_agent_harness` is the one judgement.** Its
  rule and refusals are `CONTRACTS.md`'s spawnAgent paragraph. Locally: the walk
  is `aoide_conduct::graph::wrapped_harness`, never a copy; `do_spawn`'s
  prologue reads it, and so does `spawn_argv`'s `--agent` label, which takes the
  PROVEN harness's name, never the configured first token (`env claude` is
  `claude`, not `env`).
- **`do_spawn` never acks `submitted` on `cmd.spawn()`'s success alone
  (task #103).** `cmd.spawn()` only proves the WRAPPER `aoide conduct`
  process launched — it says nothing about whether that process's OWN
  attempt to exec the configured agent succeeded, since a missing
  `spawnAgent` binary fails inside a separate, detached process this door
  has no synchronous view into (`aoide-conduct::graph::conduct::
  session_conduct`'s "spawn FIRST" ordering already registers no session
  for that failure — the gap was entirely on THIS side, acking success
  before that outcome was knowable). `poll_bounded_exit` gives the wrapper
  `SPAWN_LIVENESS_ATTEMPTS × SPAWN_LIVENESS_INTERVAL` (40×10ms = 400ms) to
  prove it's still alive via `Child::try_wait()` before the ack goes out; a
  wrapper that exits inside that window gets `spawn_died_immediately_
  message`'s taught refusal (naming the configured program, never the full
  command line or any env) as a proper JSON-RPC error instead of a
  `submitted` Task naming a session that will never appear in
  `sessions.json`. This is a bounded WAIT, not a watcher — no new tick
  producer, no new roster state, and every legitimate spawn (an agent
  meant to run for minutes) simply pays 400ms of fixed RPC latency it never
  notices. That is a stated CONSTRAINT on `spawnAgent`, not an accident:
  the configured agent is assumed to be long-lived, and one that
  legitimately runs to completion in under 400ms would be misreported as
  died-immediately — configure such a command as a job, not a spawnAgent. `poll_bounded_exit`/`spawn_died_immediately_message` are pure
  over an injected poll closure specifically so they're unit-testable
  without a real spawn — `do_spawn` itself is still never driven by a test
  in this file (an established precedent).
- **`session_ref_lookup`'s `has_socket` is DERIVED at read time — the
  stored socket path must exist ON DISK, never merely be a non-empty
  string — while `SessionRef`/`decide_send_action` stay pure and disk-free
  (the identical bug shape `e2758f7` fixed on the `graph` door,
  `aoide-conduct`'s `graph::doc::is_conductable_now`).** `shellbridge.
  service` owns `$XDG_RUNTIME_DIR/aoide` with `RuntimeDirectoryPreserve=no`,
  so a rebuild deletes a live session's control socket without ever
  touching `sessions.json` — a stored `conductable: true` plus a non-empty
  `socket` string can long outlive the file it names. The disk check lives
  ONLY in `session_ref_lookup`, the one place `decide_send_action`'s
  injected `session_lookup` closure is instantiated against the stage file;
  `decide_send_action` itself still takes no I/O and still gates on
  `sref.conductable && sref.has_socket` unchanged. This matters more here
  than on `graph`: a stale `Inject` would tell a remote node its message is
  queued for a session nothing can reach, instead of the
  existing `-32004` "session not conductable" refusal. Don't move this
  check into `decide_send_action` or `SessionRef` "for locality" — both
  types' own doc comments state the point of staying stage-file-free and
  unit-testable with a bare closure, no socket or tempdir required.
- **`tasks/get` carries the session's watch frame, and the read that admits
  it is `output_read_admitted` (P-RSA S6, CONTRACTS.md §6).** The request
  signal is `params.metadata["aoide/frame"]` — `params` only, never
  `message.metadata`, the `message/send` fallback `aoide/spawn` also accepts,
  because this is a request about a session rather than a message — and the
  answer is the SAME status read plus the frame as one `data` artifact, so a
  request without the key stays byte-identical. The gate is three clauses at
  once: `read_ok` (the door's read gate every read arm carries —
  `read_admitted`: the bearer OR a signed caller holding `read`), a caller resolved through the SIGNATURE rung, and that
  record `verified` with `read` among its grants in the request's mesh
  (`output_read_admitted`, `may_spawn`'s twin one capability over). Resolution goes through
  `caller_grant`/`grant_in_mesh`, which take the rung from the PROOF rather than a second
  lookup: no `SignedCaller` (unsigned, bearer, address) is `None` whatever the
  registry holds. The remote-parent key match is deliberately NOT required to
  READ — reading is wider than writing; only the ping-back history below still
  needs the key. The refusal is this arm's OWN code, `-32011` — minted like
  Spawn's `-32006` and `mailDeposit`'s
  `-32010`, and never `-32007`, which stays `verify_signed_request`'s
  incomplete-headers/signature-mismatch family decided BEFORE this arm runs —
  with ONE text for every refusal and the same text whether the named session
  exists or not, so the gate is no existence oracle beyond the status read it
  shares the method with. The gate runs FIRST, so a refusal never depends on
  whether the id exists; a session with no frame to read (unknown id, a `sub:`
  card, a record keeping no conduct-owned PTY) answers `session watch`'s own
  taught refusal under `-32001`, after the gate. A frame read audits under its
  own label, `a2a.tasks/get.frame`; the frame leaves through `Frame::for_wire`
  (this box's paths and the suggested command struck) inside the tail (1..=200),
  letter-body (40 lines) and 256 KiB frame caps. Tests:
  `output_read_admitted_is_a_signed_verified_node_with_read` is the gate's
  whole table and `resolved_caller_needs_a_proof_and_finds_its_own_record` the
  rung rule;
  `an_unsigned_frame_read_is_refused_and_is_no_existence_oracle` pins the one
  text and the `-32011` code, `a_signed_node_without_read_is_refused` the
  revocation shape, and `a_signed_reader_reads_any_sessions_frame` the ruling
  that reading needs no `remoteParent`.
- **`tasks/get` also serves the ping-back history, and THAT read keeps the key
  match (P-RSA S8, CONTRACTS.md §6).** `params.metadata["aoide/linesAfter"]`
  — read by `lines_after`, `params` only and tolerant of a non-numeric value
  (it reads as `0`: a wrong cursor costs duplicates, never a parent its
  child's history) — answers with the same status read plus the ring after
  that cursor as ONE `data` message under `Task.history` (found by
  `messageId: "pingback"`, its part's `data` the whole
  `RingRead{events, gap, last}`). The gate is `output_read_admitted` AND
  `history_admitted`, which is the output gate plus the child's own stamped
  `remoteParent.key` equal to the key the caller's signature verified against:
  the key, never the stored `node` label, never a wildcard, and an empty
  stored key matches nobody. This is the ONE output read the 2026-09-25 ruling
  does NOT widen — a `read`-holding node may watch any frame, but what a child
  published for its parent belongs to that parent. The refusal reuses
  `OUTPUT_READ_REFUSED_CODE` (`-32011`; §4.4 of the lane brief names no code of
  its own for this arm) with its OWN text, because "you are not this child's
  parent" is not the same reason as "you hold no `read`", and the gate still
  runs before the status read so neither is an existence oracle. **A request
  carrying BOTH output keys is judged by the stricter one**: asking for the
  history is asking for the history, so a foreign key is refused for the whole
  request rather than handed a frame around a silently missing ring — while
  the same caller's frame-only request is still admitted. The label is
  `a2a.tasks/get.history` (it wins the tie). Tests:
  `history_is_admitted_only_for_the_key_this_door_stamped` is the table,
  `a_signed_parent_reads_its_childs_ping_back_history` the admitted read and
  its cursor, `a_foreign_key_is_refused_for_history_while_its_frame_is_admitted`
  the refusal, the both-keys rule and the no-existence-oracle pin,
  `an_unsigned_history_read_is_refused` the unsigned shape, and
  `lines_after_reads_only_params_metadata_and_tolerates_any_value` the reader.
- **A sealed deposit's reply word is `accepted`, and an applied charter's detail
  rides in `data` (P-CHARTER).** MAIL.md §Wire's outcome vocabulary is closed to
  `accepted`/`duplicate`/`refused`, and a sender's classifier reads any other
  string as a REFUSAL — so a door answering a word it was never taught parks a
  charter that had already landed, its own spool saying it was refused forever.
  `deposit_sealed`'s charter arm therefore answers
  `{"status": "accepted", "msgid": …, "charter": {"mesh", "version", "rekeyed"}}`:
  the word the sender knows, the detail in `data`. `aoide-client`'s
  `a_landed_charter_retires_the_senders_entry` reads this exact shape, and this
  crate's `a_landed_charter_is_answered_accepted_with_its_detail_in_data` is the
  half that fails if the word changes.
- **A container addressed elsewhere is a HOP, and the door must not ack it.**
  `deposit_sealed`'s `Hopped` arm files the container as a `transit`
  entry, spools it toward the node the four steps picked (the storage seam
  `seal::file_transit_hop`), best-effort drains that hop unless the route said
  it is held, and answers `{"status":"accepted","transit":{"next","mesh","held"}}`.
  Three things are forbidden there, and
  `a_container_addressed_elsewhere_is_hopped_and_never_acked` holds all three:
  nothing is filed as correspondence (`read_base` stays empty), no reader is rung
  (the spool toward `next` holds one sealed container and no receipt), and no
  receipt is owed back to the depositing hop (its spool stays empty). The audit
  stamp and the hop's own signature use the caller's DECLARED name for the
  request's mesh (`declared_caller_name` → `routing::declared_name`), never the
  record's `nodes.json` nickname — a charter line's name IS the policy name.
- **`aoide/mailDeposit` (P-M2) is the SECOND capability-gated A2A arm,
  after Spawn, and the first not gated on `spawn` — `deposit_admitted`
  mirrors `spawn_admitted` one capability over, but signature-only from
  the start, with no Addr/Token fallback rung to migrate off of the way
  Spawn once had.** `may_message` is `"message"` in the caller's grant for
  THE MESH THE REQUEST NAMES (`grant_in_mesh`), checked only against `ctx.signed_caller`'s KEY-resolved
  node (`resolved: Option<&Node>`, `None` whenever the request carried no
  verified signature at all). `deposit_refusal` returns `-32010` for
  ALL THREE of its shapes, and the P-CHARTER one PREEMPTS the other two (paired-but-not-`message`-allowed, told the exact `node
  allow … message on` fix; everything else, told to pair then allow; and the FIRST of the three —
   the mesh being charter-shaped with an undecidable operator key — told that,
   told the reason word, pointed at `aoide mesh charter show`, with the
   `trusted_operator` DETAIL (which names both operator keys) going to this
   host's audit line and never to an ungated caller) —
  **`-32010` is deliberate and must never regress to `-32006` (Spawn's own
  code) or `-32007` (already `verify_signed_request`'s own incomplete-
  headers/signature-mismatch refusal code, CONTRACTS.md §6) — a new
  capability-gated arm mints its own code, it never reuses one two
  refusal families already own.** `mail_deposit` self-audits
  UNCONDITIONALLY, under its own `a2a.aoide/mailDeposit` label, at TWO
  points — the admission refusal, and again after `aoide_storage::mail::
  deposit`'s own outcome — mirroring `pair_request`'s "audit every call"
  shape, deliberately NOT `message_send`'s narrower "only the notable
  branches" one: a deposit never passes through `cli/src/dispatch.rs`'s
  own per-command audit, so this is the ONLY place a flood becomes
  visible, and volume must show whether every one of those deposits
  landed accepted, refused, or malformed. **Every `outbox` call
  (`settle_deposit`'s spool, `retire_by_ack`) runs AFTER
  `mail::deposit` has already returned and released its own lock — never
  nested inside it.** `mail`'s and `outbox`'s stage locks wrap the
  identical `fs::try_stage_lock`, a plain blocking `flock`, not
  re-entrant; nesting them across a lock boundary would deadlock a
  process against a lock it already holds, not merely contend for it. A
  filed **letter** owes nothing: its `accepted` answer is its receipt (ruling
  131), so nothing is minted, spooled or dialled here, and a duplicate answers
  `duplicate` and owes nothing either. **Neither arm
  of `mail_deposit` ever calls `ring`** (P-M5a-2c: the resident daemon is
  the policy and audit boundary for every ring, and this door is not the
  daemon). A remotely-deposited letter arms its readers exactly like a
  locally-filed one, but is rung only by the next daemon-side trigger for
  that name — a reader's Stop hook, a local filing, `mail ring` by hand —
  until a later slice (P-M5b-2) gives this door its own forward path to
  the daemon; don't reach for `aoide_conduct::graph::ring` here to close
  that gap early. A filed **receipt from an older node** instead calls
  `aoide_storage::outbox::retire_by_ack`, which retires only the own `letter` it
  names (its `to.node` must be the receipt's verified signer, in the same mesh).
  A forged or stale receipt finds no such letter and retires nothing. Don't add
  a second verification step here: `mail::deposit` has already proven the
  signer, and the lookup proves the rest (see that function's own doc). A
  **duplicate** receipt goes through the same call.
- **`aoide/mailPoll` (P-M3) is the SAME admission question asked one node
  narrower, and the hand-over side of mail rather than the deposit side.**
  `poll_admitted` = `may_message` PLUS `params.node == the resolved
  caller's own name` — MAIL.md §Wire's "the caller's verified identity must
  BE `node`". A refusal reuses `-32010` (never a new code, never
  `-32006`/`-32007`) in three shapes. **The `down` clause is the door's own
  and lives BESIDE this predicate, never inside it**: both mail methods read
  the declaration set once per request (`mail_declarations`), refuse an
  unloadable one with `config-invalid` as a RESULT, and refuse a caller their
  mesh declares `down` with that word (`down_caller_refusal`, audited) —
  `down` is a statement about the NODE, so it must not be expressible through
  the caller's grant. `aoide node allow <node> message off` remains the
  per-request quarantine that lands on the `message` half. **An unloadable set
  is answered BEFORE caller resolution, to every caller**: a
  request whose signature verifies against the key its own `X-Aoide-Node` holds
  on the charter in force reads the refused `config-invalid` result instead of
  `-32007`, with fixed text on the wire (the load error is audited only), and
  that answer CONSUMES the nonce — so the same bytes can never be replayed into
  the method once the config returns. Everything else keeps `-32007`, and the
  method is never dispatched with an unresolved caller
  (`mail_unloadable_declaration`'s own doc has the shape).
  **`mail_poll` writes only what the caller names.** Its whole body
  is
  `aoide_storage::outbox::poll_payloads` (the ONE place the offer rule lives:
  held always, `now` only when its own attempts have been failing) plus a
  self-audit under `a2a.aoide/mailPoll` carrying the handed-over count. The
  hand-over writes only a sealed upgrade or a park, never a try or an outcome
  for a container it hands over. The named writes are three:
  `outbox::retire_acknowledged`
  for each `filed` msgid (the hub's own transit custody, or a held letter whose
  hop is the poller), `outbox::return_refused` for each `refused` pair, at most
  `REFUSED_LIST_CAP` and one per msgid (a held own letter, marked returned); a
  return that fails is audited as `mail.poll.return-failed` and skipped,
  and `outbox::defer_named` for each `deferred` msgid: a `tries` stamp and a
  `deferred:` outcome on ITS OWN entries, never a
  returned own letter; the stamp holds them out of the window and nothing
  else. Each list is cut at its cap (`REFUSED_LIST_CAP`, `DEFERRED_LIST_CAP`),
  and a list past its cap writes one `mail.poll.over-cap` line that names the
  list and the count it ignored. No
  bookmark and no "already handed over" flag may be added here: the
  re-poll idempotence comes from handing the SAME set over again, and the entry
  retires only on its confirmation: a valid receipt from an older node naming
  an own letter, a held own letter the poll of the hop it was spooled toward
  files, `mail outbox rm`,
  or an own letter's session ending (ruling 131), exactly as a pushed deposit's
  would.
  The answer is bounded by
  `aoide_storage::outbox::POLL_BATCH_CAP`; that bound is what keeps a big
  spool draining (the poller's `filed` names retire the batch it took) and what
  keeps the answer under the client's `MAX_RESPONSE_BYTES`. **The door has
  two triggers, and neither may grow a second receive path:** the explicit
  `aoide mail poll [<node>]` (which dials, then calls
  `aoide_client::mail_wire::poll_node` — the same function the drain calls)
  and a drain pass that actually reached this node. The audit-name whitelist
  in the connection handler gains this name beside `aoide/mailDeposit`'s,
  so no poll ever logs as bare `a2a.rpc`
  (`a2a::tests::every_poll_self_audits_under_its_own_label_with_the_count`).
- **The outcome side of a deposit lives in one place.**
  `aoide_client::mail_wire::settle_deposit`, reached from `mail_deposit`
  through `aoide_conduct::mail_bridge::settle_deposit`, decides what a filed
  receipt or a duplicate does, because the poll's own hand-over loop in
  `aoide-client` must receive envelopes through the identical code. Never
  re-add a second copy of that dispatch in `a2a.rs`.

## Extension points

- **A new serve-side command** (`daemon`, `a2a serve`, `events tail`) adds a
  `cmd!`/`register` entry in `commands.rs`,
  wired into the owning app crate's `commands::all()` — core-only today
  (`daemon`/`a2a serve`/`events tail` are core identity, per root
  `AGENTS.md`).
- **A new door type** (beyond CLI/MCP/A2A) gets its own `serve_*` function
  here, taking `Registry`/dispatcher the same injected way.
- **A new daemon tick producer** (P-D3's `SecretsMirror`/`HandEditWatcher`
  are the first two) is a plain struct in `producers.rs` with its own
  bounded `tick`/`sweep` method, constructed once in `daemon::run_loop`
  before its tick loop and called once per iteration — never a producer
  that spawns its OWN thread or sleeps internally (previous invariant).
- **A new capability-gated A2A method (beyond Spawn/Message)** follows
  `spawn_admitted`/`deposit_admitted`'s shape: a `may_<verb>`
  predicate (a capability in the caller's grant for the request's mesh) consulted only
  against a `NodeRung::Signature` resolution, a dedicated `<verb>_refusal`
  returning ONE NEW reserved code (never `-32006`/`-32007`/`-32010`,
  already spoken for), and — if the method has no per-dispatch audit path
  of its own the way a bare `message/send` command does — a self-audit at
  the door, unconditional, covering every outcome, not just refusals. The
  matching client-side gate (`aoide-client`'s `AGENTS.md`, the
  shallow-local/deep-remote split) stays LOCAL-shallow: this crate's
  predicate is the only place the capability itself is actually checked.

## Docs update required in the same commit

- This `README.md` when a new module or serve-side command is added.
- `CONTRACTS.md §6` when an A2A wire shape changes.
- `CONTRACTS.md §3`'s "MCP door" subsection when the `initialize` shape or
  the channel notification shape changes.
- `CONTRACTS.md §3`'s "Daemon wire" subsection when the daemon socket's own
  wire shape changes (`ping`/`subscribe`/`dispatch`).
- `pkgs/aoide/crates/AGENTS.md` for cross-crate invariants — not restated
  here.

