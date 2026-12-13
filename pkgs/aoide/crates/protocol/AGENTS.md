# AGENTS.md — aoide-protocol

## Invariants

- **This crate stays beneath every other `aoide-*` crate.** Its one workspace
  dependency is `ground`, the neutral host crate; it must never gain a
  dependency on another `aoide-*` crate — that would create a cycle back into
  a door this crate is supposed to be beneath. If a type feels like it needs a
  domain-crate fact, the fact belongs in the caller, not here.
- **A resume argv is typed by its id space (`ResumeArgs`).** `ById` takes
  the harness's own session id; `ByLog` takes the journal path a ledger
  line's `logPath` names, because eidolon's `tui --session` takes a path and
  never an id. The enum is the seam: a `ById` function is never handed a
  path, and a `ByLog` function is never handed an id. Adding a third shape
  means naming its id space here and in `docs/architecture/AOIDED.md`'s L5
  section, in the same commit.
- **`inquire` lives in THIS crate's `Cargo.toml` only** (ONBOARD.md decision
  9, P-I1 — the second User-authorized break of the zero-new-deps
  discipline, after ed25519-dalek). No other crate in the workspace may add
  `inquire` as a direct dependency — every caller reaches `pick::choose`/
  `choose_many`/`confirm`/`hidden_input`/`text_input` instead, never
  `inquire::*` types
  directly (`cargo tree -i inquire` should always show exactly one direct
  dependent: `aoide-protocol`). Keep the feature set minimal: `crossterm`
  only (`default-features = false`) — the terminal backend `inquire`
  cannot render anything without; `macros`/`one-liners`/`fuzzy` stay off
  since nothing here needs a `prompt!` macro, compact one-line rendering,
  or fuzzy-filtered lists. `inquire` must NEVER enter `aoided`, the secrets
  broker daemon path, or any non-CLI-door code — prompting is a CLI-door
  concern, the same boundary `pick::interactive`'s own `Door::Cli` check
  already draws.
- **The tty backend and the non-tty `*_reading` core are two independent
  contracts — a change to one is never assumed to cover the other.**
  `choose_reading`/`choose_many_reading`/`confirm_reading` are the
  BufRead-injectable seam this module's own tests drive (piped/redirected
  CLI stdio, and every non-CLI door) — their behavior is a contract every
  existing caller (and `secrets put`'s piped e2e test) depends on
  byte-for-byte; don't change their prompt text, retry count, or
  default-selection rule as a side effect of a tty-side `inquire` change.
  `tty_capable()` (not `stdio_is_terminal()` alone) is what routes between
  the two — `TERM=dumb` reports as a real tty but, on Linux, `inquire`'s
  `crossterm` backend does not consult `TERM` before emitting ANSI cursor
  sequences (verified this phase, `tty_capable`'s own doc comment has the
  source citation and the empirical `script`(1) transcript), so
  `tty_capable()` is the ONE place that steers `TERM=dumb` onto the ANSI-free
  fallback instead. Don't call `stdio_is_terminal()` directly from a new
  `choose`/`choose_many`/`confirm`-shaped function "since it's simpler" —
  that would silently reopen the `TERM=dumb` garbage this function exists
  to close.
- **Wire/schema shape is a published contract.** `registry`, `output::Outcome`,
  `wire`'s A2A/MCP payload shapes, and `state::canonical_state` are read by
  `schema --json` consumers outside this repo. A shape change is
  schema-visible; treat it like an API break, not a refactor.
- **`output::Outcome`/`Status` are round-trippable, not serialize-only —
  keep every field's `#[serde(skip_serializing_if = ...)]` paired with
  `#[serde(default)]` (P-D6).** The daemon door's client half parses a
  real `Outcome` back out of a wire reply (`aoide-client`'s
  `daemon_dispatch`); a field omitted on serialize (an empty `changed`, an
  absent `data`) has to reconstruct on deserialize without `serde` erroring
  "missing field." A future field on `Outcome`/`Status` that skips
  serializing when absent/default needs the same pairing, or a daemon
  reply that omitted it stops parsing.
- **`Door` is decided by name, never by a wildcard.** Every exhaustive `match`
  on `Door` lists each variant (`can_approve` is the one today), and no `_` arm
  is added to one: a new door has to be decided there rather than inherit an
  answer. `Door::Pair` is closed: `can_approve` is false and no command declares
  it, and the registry walks in `aoide-cli` and `strillix` assert that no
  command opens it. `Door::Net` is closed to approval the same way.
- **`level` IS a gate; `approves`, `launches`, `kind` and `verb` are marks.**
  When a `NetCaller` is set (`caller::net_caller`), `Command::check` refuses a
  caller whose `NetCaller::level()` is below the command's `level`, before the
  handler runs (the door parses the call's arguments into an invocation first).
  A command's `level` defaults to admin, and a
  net caller's level is the lowest of its grant, its person's ceiling and its
  person's clearance for an agent, and its person's clearance alone for a
  person (`Level::floor` is read-only, the default of a level held).
  A call through `Door::Net` with no caller is refused as a fault. The reason
  and fix text never print the caller's three layers.
- **`approves`, `launches`, `kind` and `verb` are marks, not gates.**
  `Command::check` does not read them; `kind` and `verb` are checked against
  `KINDS` and `VERBS` by `registry_walk::every_command_has_a_kind`, not by it.
  The approve gate is `can_approve()`, reached directly or through
  `refuse_unapproving_door`, and the golden tests in `cli/src/registry.rs` pin
  the marked paths.
- **`Command::check` is the one place argument rules and doors are enforced**,
  run by `door::parse` (so before any `special` hook) and by `Command::invoke`
  (which every `dispatch()` uses). It refuses a door the command does not
  declare (`doors`) and a flag present through a door its `doors` exclude,
  before any argument rule. New `Flag`/`Command` fields are additive:
  skipped from `schema --json` at their default, so an undeclared command
  serializes byte-identical. A stub is never checked (it answers 64). The
  taught-error shape (`Outcome::refuse`, `Fix`, `io_cause`) is defined in
  `pkgs/aoide/crates/AGENTS.md`; `suggest` holds the only edit-distance
  matcher. Core names no desktop head: a strillix verb typed at `aoide` is an
  unknown command there.
- **Listings, color and width live in `help` and `style` and nowhere else.**
  A formatter says what text IS (`style.name(..)`, `style.why(..)`), never an
  escape code; no other module writes `\x1b`, reads `COLUMNS` or asks whether
  a stream is a tty. Color is the ANSI 16 base colors, so the terminal theme
  decides shades. `door::run` is the only place that resolves `--color`, picks
  the stream's `Style` and prints; `parse`/`parse_with` build message text
  with the `Term` they are handed and `Outcome::render` (plain) stays the
  form every other door uses, so an MCP, A2A or aoided-socket outcome can
  never carry an escape. A new listing calls `help::table`/`Row` instead of
  padding by hand, and takes its order from the layout (`help::inventory` for
  prose), so the overview, a group, the did-you-mean lists and `guide` can
  never disagree. `Registry::arrange` panics on a head nobody registers or one
  listed twice; a head left out of the layout is a failing test in the app
  crate (`registry_walk::every_head_is_sectioned`), not a silent "Other".
- **Untrusted text has one table: `untrusted::would_spell`.** A crate that
  prints, stores or echoes bytes a peer sent cleans them through `untrusted`
  (`clean_line`, or `strip_unsafe` under a clip of its own) and never writes a
  second filter. `is_unsafe` is the subset those strip. The approver's escape
  is the table's: `visible`, `visible_held`, `visible_json` and
  `visible_json_line` spell what `would_spell` names. An approver's JSON is
  shown through `visible_json` (`visible_json_line` on one line), a plain
  string through `visible` or `visible_held`, never a copy of their rule.
  A character a terminal renders as nothing or reads as an instruction is
  added to `is_unsafe`, once, and every caller and every spelling gets it.
- **`door::run`'s `special` hook is the only sanctioned one-shot escape.**
  A binary that needs to bypass the generic `Outcome` envelope (raw stdout,
  a long-running server) adds a case to its own `special` closure — never a
  second run loop.
- **The external-command probe (task #138) stays in `door::run`, immediately
  before `parse`, and nowhere else.** Its CLI-only reach is structural — `run`
  is called from exactly the two CLI entry points — not enforced by a
  `Door` check; NEVER add one, and never migrate the probe into
  `dispatch()`'s `None =>` arm (a per-app-crate module this crate cannot see,
  but the invariant holds regardless): `dispatch()` is the one door-agnostic
  point every non-CLI door reaches directly, so probing there would silently
  grant `PATH` execution to MCP, A2A, and the aoided socket. The reservation
  (a first-SEGMENT check against every registered head + every `ALIASES`
  head) must keep reading RAW argv, before flags are split into a
  `BTreeMap` — an external command's argv must reach it byte-for-byte.
  `crates/cli/src/dispatch.rs`'s `an_unregistered_path_on_a_non_cli_door_is_
  still_unknown_command` test (mirrored in `strillix`) is the tripwire
  that catches a future violation of this.
- **`bin`'s platform rule has one home: `command_suffixes`**, read by the
  pure `candidate_names`/`strip_spawnable_suffix`/`strip_command_prefix` —
  pure so a Linux `cargo test` proves the Windows rule, and unix's list is
  the single empty suffix, so every probe keeps reducing to today's
  `dir.join(name)`. A `PATHEXT` extension is spawnable only WITH a runner:
  `.exe`/`.com` (the Windows loader) and `.bat`/`.cmd` (std's Windows spawn
  runs those as `cmd.exe /c <script>` — rustc 1.97.1
  `sys/process/windows.rs`'s `is_batch_file`). Adding a script type std has
  no runner for would report a name executable that `Command` cannot start.
- **`bin`'s duplicate rule is one rule, shared** — the first `PATH`
  directory wins, then the earliest `PATHEXT` suffix inside it — and every
  surface exposes the LOGICAL name, suffix (and, on Windows, case) folded
  away; `on_path` keeps its weaker `is_file` predicate on the same
  candidates. The sibling tier is the one deliberate exception: it asks for
  `EXE_SUFFIX` (`aoide.exe`) with the bare name behind it, never
  `PATHEXT`, so an `aoide.cmd` beside the build cannot shadow it (and is not a
  sibling at all when it is the only file there); and an
  `AOIDE_CORE_BIN` override (or `resolve_bin`'s caller variable) still reaches
  `resolve` trimmed and comes back untouched. Core resolves exactly one
  sibling, `aoide`; no protocol item names any other binary. Windows tests compare the two surfaces'
  paths by `std::fs::canonicalize` identity, never by string equality —
  `resolve_executable_on_path` returns the spelling it ASKED for while
  `read_dir` reports the spelling on disk, so one file can be two
  case-differing strings.
- **`audit::append_audit` is the one writer of the shared audit log, and it
  escapes every string field.** `untrusted::escape_for_log` spells DEL, C1,
  `Cf` and the invisible set as `\u{hex}` before serde_json would write them
  raw; C0 stays serde's own escape. A literal backslash is doubled when the
  next output character is a backslash, `u` or a spelled character, so typed
  text never reads as a spelled character. Callers pass raw text, and each
  value is escaped exactly once: `escape_for_log` is not idempotent. A second
  writer of the same log calls `escape_for_log_value` first, as
  `aoide-secrets`' `append_own_log` does.
- **`feed`'s identity question has ONE authority, and it is crate-visible
  for that reason.** `path_identity` returns one opaque, comparable
  `PathIdentity` (`(dev, ino)` on Unix, the native 128-bit id on Windows) and
  propagates its errors — an unknown identity is never "the same file".
  `Follower::poll` and `agents`'s eidolon reader (whose cached cursor belongs
  to one journal and must not survive a replacement at the same path) both
  ask it there; don't inline a second `(dev, ino)` read, and don't compare
  len/mtime and call it identity.
- **`feed::Follower::poll` MUST identify the PATH on every call, never only
  the open fd.** A producer restart under a `RuntimeDirectory=`-shaped tmpfs
  unlinks the file the fd still refers to; Linux keeps that deleted inode
  readable with its length FROZEN at deletion, so a length-only comparison
  can never see a same-or-larger replacement land at the same path — the
  `(dev, ino)` comparison against `std::fs::metadata(&self.path)` is what
  makes a delete-and-recreate (or a rename-away-and-recreate) transparent
  to a live tail instead of silently going deaf forever. Don't collapse
  this back to a bare `self.file.metadata()?.len()` check "for simplicity."
  Windows has neither half of that pair: `feed_windows::path_identity`
  opens the path and compares the native 128-bit file id
  (`FILE_ID_INFO`) against the open handle's, with
  `GetFileInformationByHandle` only on `ERROR_INVALID_PARAMETER` — and a
  failure to identify is propagated, never read as "same file".
- **`feed::FeedWriter::append`'s Windows arm verifies before it writes, and
  never repairs.** A fresh file is created with its protected owner-only
  DACL attached in `SECURITY_ATTRIBUTES`, then read back through the same
  owner/DACL verification an existing file gets, and refused (before the
  first payload byte) if this filesystem did not honor the descriptor; an
  existing file is validated on its own handle — a broadened, inherited,
  null, non-`SE_DACL_PROTECTED` or foreign-owned DACL, a deny/audit ACE,
  any nonzero ACE flags, or a mask short of `GENERIC_READ|GENERIC_WRITE` all
  refuse. Only a validated handle is truncated or appended to, the truncate
  is `SetFilePointerEx(0)` + `SetEndOfFile`, and the append is the
  documented EOF `WriteFile` (`OVERLAPPED.Offset`/`OffsetHigh`
  `0xFFFFFFFF`) — never `write_all`, which passes a null `OVERLAPPED` and
  writes at the file pointer. Never add a post-create tightening step: the
  window between create and tighten is the race this shape exists to
  remove.
- **`feed::FeedWriter::append` truncates past `cap`, never rotates.** A
  feed is ephemeral cues, not an audit trail (that stays
  `aoide_protocol::audit`, unbounded, on a different path); rotation would
  need a second file and a retention policy neither this module nor any
  current caller wants. `Follower::poll`'s own `len() < pos` reopen-at-0
  branch is what makes a truncate-in-place transparent to a live tail —
  don't add rotation without re-deriving whether that branch still covers
  it.
- **The capped-log functions own no lock and no policy.** `append_line`
  creates owner-only, cuts only a torn tail (bytes after the last `\n`), and
  fsyncs; `read_lines` reads bytes and drops a final segment with no newline,
  so a torn multi-byte character never makes a whole log unreadable; the caller
  parses each record and skips the ones that do not parse. A caller that needs
  mutual exclusion or a full-log policy supplies it itself.
- **Both halves stay pure I/O with no policy about WHAT a line means.**
  `feed` doesn't parse, validate, or interpret payload shape — it only
  frames one JSON value per line. A record shape (like `aoide-secrets`'
  `{"event": ..., "secret", "consumer", ...}` or `aoided`'s own
  `{"v":0,"class":...}`) is the CALLER's contract, decided beside that
  caller's own producer/consumer code, never encoded here.
- **`dialog` is a pure extraction (P-P5) apart from `escape_markup` — every
  extracted item stays mechanically identical to its old `aoide-secrets` self, and
  `aoide-secrets` shims every old spelling back rather than duplicating
  it.** `escape_markup` is the one item that is not an extraction: it never
  lived in `aoide-secrets`, has no old path and no shim, and is the one
  escaper every `notify-send` caller (`aoide-client`, `aoide-conduct`) uses
  — don't fork a second copy in a caller. `DialogResult` is the one rename (`ZenityResult` before the move —
  this substrate now backs more than one dialog binary and more than one
  ceremony); every other name is unchanged. A shim's visibility must match
  what the item had at its OLD path exactly — `pub use` for what was
  already `pub` (`locked_state`, and `DialogResult` under its old
  `ZenityResult` name), a bare `use` for what was crate-private — never
  widen an item's visibility just because moving it needs an import
  statement to exist. Don't add a SECOND string constant for a dismiss
  label a new dialog ceremony wants ("Reject request", P-P5's own pairing
  confirm dialog) — `DISMISS_LABEL` is `aoide-secrets`' own zenity and
  provider dialogs' label specifically; a new ceremony with its own wording defines
  its own constant beside its own caller, the same way `feed`'s record
  shape stays the caller's contract, never this module's. **`run_entry_dialog`
  takes its dismiss label as a PARAMETER, not a constant it reads
  internally** — the whole reason two ceremonies can share one loop with
  two different labels; don't collapse it back to reading `DISMISS_LABEL`
  directly, that would make every OTHER caller's own label
  unreachable again. **The dialog provider is named by `AOIDE_DIALOG_CMD`
  alone, read only through `dialog_provider`.** A provider is a value the
  unit that runs a popup sets; no crate in this workspace names a desktop
  binary to spawn, and the exit code every dialog child speaks is
  `DIALOG_INFRA_FAILURE_EXIT` (3), shared by zenity and every provider.
- **The shellbridge loop is generic and has one floor.** `shellbridge::serve`
  refuses every connection whose peer is not this process's own user
  (`cross_uid_gate`, fail-closed on an unidentified peer) before it reads a
  line, and `handle_conn` offers each non-empty line to the socket's `front`
  hook, then to its verb table, then drops it. The loop names no core command.
  Only aoided's socket sets `front` (its core arms, `conduct::shellbridge::
  core_front`); a desktop socket sets `front: None` and serves only its table.
  A `front` that claims a line answers it on the connection itself and returns
  `Flow::Answered` to end the connection, or `Flow::Next` to read on.

## Extension points

- **A new door-shared type or macro** (something every domain crate would
  otherwise reimplement) lands in the matching module here.
- **A new harness's chat adapter** is one file, `src/chat/<name>.rs`, with a
  `project(session, line) -> Vec<ChatLine>` and its `read(path, from) ->
  Option<Chunk>`: the complete lines after the byte offset `from` (the
  `resume` an earlier read returned), or `resume: None` for a source with no
  byte offsets (the printer dedupes those by line id). A read never returns
  an unterminated last line. The contract test
  (`tests/chat_contract.rs`) fails when `CONTRACTS.md` is missing. The nix
  check skips it by name (`pkgs/aoide/default.nix` `checkFlags`), since the
  nix source holds no root `CONTRACTS.md`; the checkout gate runs it. Every transcript read opens through
  `agents::open_transcript`: no-follow, and the owner checked on the open
  descriptor, so a link swapped in after admission is refused. Its profile names it once in the `chat` field
  (`ChatSupport::Adapter`), or names the reason it has none
  (`ChatSupport::Unsupported`). A profile with a trace reader must have an
  adapter (`tests/chat_profiles.rs`).
- **`TranscriptSpec::records` is the one turn log `session trace` reads;
  ping-back never does.** `trace` is eidolon's own trace, and only ping-back
  and the presence fold read it. A translated transcript goes on `records`
  alone, so no ping-back can ever source from it. The translator
  (`agents/claude_trace.rs`) keeps these rules, each pinned by a test there:
  an unnamed shape (no uuid, no `message.id`, content that is not a list,
  a `<synthetic>` stand-in) is no line, and so is a sidechain record of a
  session's own transcript (`skip_sidechain`); a meta record that opens no
  turn is no line; a turn opens at a record with
  `turnPosition`, and an opener while one is open first emits `Cancelled` at
  the last timed line; a settle is the last record of a message whose stop
  reason is set and is neither `tool_use` nor `pause_turn`, and a message's
  usage is its last record's, since earlier records can carry partial usage;
  an external opener is named by its `origin.from`, else its `origin.kind`,
  else its `turnOrigin`; a tool result carries its call id, content and error
  flag, and its id is the record's uuid, or `uuid.<block index>` when the
  record holds several results; a tool call's input is a JSON string; the
  model's provider half is empty, since the transcript never says which API
  served it; the window is the transcript's last 8 MiB. The format is
  Claude Code's own, read from the CLI 2.1.308 and 2.1.309 fixtures in
  `tests/fixtures/`, so a CLI change shows first in the translator's tests.
- **A sub-agent's own file reads through `subagent_records`, and its
  hand-back ends the turn.** Every record of that file is a sidechain, so
  `translate` takes `skip_sidechain`: false for it, true for a session's own
  transcript (`claude_trace_tail` and `claude_subagent_trace_tail` pass it).
  A `SubagentHandback` call (`HAND_BACK_TOOL`) ends the sub-agent's turn: its
  result, read after the call, settles the open turn right after its own
  line. The settle's id is `settled-<result id>`, its `ts_ms` is that line's,
  its stop reason is the call's message's as its last record writes it
  (`null` included), and its usage is the four sums. A result whose call is
  not read earlier in the window settles nothing. The rule holds in both
  modes, since a session's own transcript never calls that tool. Why: 349 of
  the 354 sub-agent files with no `end_turn` closer end on a hand-back, all
  written by CLI 2.1.293 or later. Limit: a file whose every stop reason is
  null carries each request's opening usage, so its output count reads low.
- **`find_subagent_transcript` takes a call id, never a path.** The id joins
  into `agent-<id>.jsonl`, so only ASCII letters, digits, `_` and `-` pass;
  any other id is `None`, and `x/../../y` cannot name a file outside the
  subagents directory.
- **A new agent harness** (beyond `claude`/`kimi`/`pi`/`eidolon`) is a new
  `agents::agent_profile` table entry, not a scatter of `if harness == ...`
  conditionals elsewhere. A harness need not fill every field to qualify —
  `eidolon` has no hook file and no live event stream, so most of its entry
  is a taught `None`/empty value with the reason named in its own doc
  comment, not a scatter of guesses. **`native_send`'s absence discipline
  follows the same rule**: a harness whose only input surface is a pty
  composer (`claude`/`kimi`/`pi`, today) leaves it `None` with a one-line
  comment saying so — it is never set to a guessed argv, and a later
  reader of the field checks `p.native_send.is_some()` rather than naming
  any harness by string (`if agent == "eidolon"` is exactly the scatter
  this table exists to avoid).
- **A new binary needing sibling-binary resolution** adds a tier to
  `bin.rs`'s resolver; it never hardcodes a bare `PATH` name.
- **A new feed producer/consumer** (`aoided`'s own event bus,
  `docs/architecture/AOIDED.md`'s "L1 — the event bus" section, is the
  first one beside `aoide-secrets`) constructs its own `feed::FeedWriter`/
  `feed::Follower` with its own path/cap/create_mode — never a new
  primitive beside these two; the module's job stops at "one JSON object
  per line, capped, tailable," and a caller's own record shape and cap
  choice never leak back into it.
- **A host seam another crate also needs goes in `ground`, never in this
  crate and never copied** (`pkgs/aoide/crates/AGENTS.md`: no cross-crate
  copying). The rule, and its cut in both directions, is in
  `crates/ground/AGENTS.md`.
- **A new bridge socket is a `Socket` of verbs in its own binary.** It names
  its `log`, lists its `Verb`s and leaves `front: None`. A socket that needs a
  hook before its table is the core socket's pattern (`front: Some(...)`), and
  its hook lives beside the commands it runs, never in this crate.
- **A Windows arm keeps the Unix contract or refuses by name.** A missing
  capability is never an `Ok(())`, a `true`, or an empty collection — the
  `0o640` feed refusal and `feed_windows`'s validate-before-write are the
  shapes; a site that cannot keep its guarantee names what is missing, and
  a `cfg(windows)` body that answers a privacy question must read the DACL
  (or refuse), never skip the read.

## Docs update required in the same commit

- This `README.md` when a public module or seam is added or removed.
- `CONTRACTS.md` when a wire/schema shape changes.
- `pkgs/aoide/crates/AGENTS.md` is the layer above for registry-order and
  golden-discipline invariants that apply to CONSUMERS of this crate's
  `Registry` — this file only covers what changes here.
