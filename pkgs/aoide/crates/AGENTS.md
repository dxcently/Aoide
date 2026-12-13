# AGENTS.md — invariants across every crate in `pkgs/aoide/crates/`

Cross-crate rules only. A crate's own `AGENTS.md` holds what's local to it;
this file holds what would otherwise be repeated in every one of them. Points
up to the root `AGENTS.md` for the core-vs-strillix/Strillix boundary and the
house rules that govern the whole repo.

## Registry order is load-bearing

`schema --json` derives from the single `Registry` each app crate assembles
(`cli/src/commands/mod.rs::all()`, `strillix/src/commands/mod.rs::all()`) —
see `aoide-protocol::registry`'s module doc. The MCP tool list and the A2A
`AgentCard` derive from `cli`'s registry alone: MCP and A2A are Aoide's doors,
and Strillix serves neither. The assembly order reproduces the
historical table byte-for-byte; **never reorder an existing `register()`
call**, only append. A command's home is its domain crate's own `commands`
module — nothing outside a domain's `register(&mut Registry)` function
enumerates that domain's commands.

## Golden discipline

Both app crates pin their exact command-path set in a golden snapshot test
(`cli/src/registry.rs::command_paths_match_the_golden_snapshot`,
`strillix/src/registry.rs`, same name). Adding, removing, or renaming a command
updates the matching golden list in the SAME commit as the `register()`
change — a red golden test is never "expected," it's the signal a
`commands::all()` edit forgot its snapshot. These golden lists are the SOLE
authority for each binary's command set — no count or tally lives anywhere
else. An external subcommand (task #138 — `aoide foo` falling through to
`aoide-foo` on `PATH`) never enters it: it cannot become a `Command`
(`aoide-protocol::registry::Command` is entirely `&'static`), so it never
reaches `Registry::insert` and the golden never sees it.

The MCP-open set has a second golden per app crate,
`mcp_open_paths_match_the_golden_snapshot`. Every `doors:` line that opens a
command to MCP updates that list in the same commit; a command is closed to
MCP until its own `doors` says otherwise. The net-open set and the level each
open command needs have their own golden, `net_open_levels_match_the_golden_snapshot`.

Every command also declares its `kind` and `verb` in its own `cmd!`, and two
goldens in `cli/src/registry.rs` pin them: `kinds_match_the_golden_snapshot`
(one `path kind verb` line per command) and
`kind_coverage_matches_the_golden_snapshot`
(each kind's four verbs as `ok`, `missing` or `n/a: <reason>`). A command that
adds or retags a kind moves the first in the same commit. A command that fills
a verb cell moves the second, and an `n/a` cell it fills loses its
`NOT_APPLICABLE` entry in that same commit. A new kind is one name in
`KINDS` (aoide-protocol) and its first command.

The approve and launch marks have two more goldens in the core binary,
`approves_paths_match_the_golden_snapshot` and
`launches_paths_match_the_golden_snapshot`, beside the MCP-open one. Each lists
exactly the entries that carry its mark. `protocol/tests/approve_checks.rs`
lists each file under a crate's `src/` that names `can_approve` or
`refuse_unapproving_door`, with its count. The walk skips files named
`tests.rs`, skips each line whose first non-blank characters are `//`, stops at
the first line that starts, after blanks, with `mod tests {` or
`pub(crate) mod tests {`, and does not read a crate's `tests/`, build scripts,
examples or benches. That list is exact, not a ratchet: a new or removed approve
check moves it in the same commit. The command whose handler reaches a new check
gets `approves`, and its path joins the approves golden in that commit too. A
removed check's command loses `approves`, and its path leaves the golden in that
commit too, unless another limb of the rule still holds for it. The counts are
per file, so a removed check and an added one in the same listed file keep the
count and the scan passes; review checks that. The scan cannot see which command
a check serves, or a new caller of an existing check, so review checks those.

## No cross-crate copying

Every crate born from the Phase 2–9 restructure carries a shim-discipline
note in its `lib.rs`: a moved symbol is re-exported at its old path via
`pub use`, never duplicated. The same discipline applies going forward —
reach into another crate's public API (`aoide_conduct::graph::normalize_addr`
is `screen`'s example), never copy its logic in. If a symbol a consumer
needs is `pub(crate)`, widen it; don't fork it.

## Per-crate tests only

`cargo test -p <crate>`, never `cargo test --workspace` on this machine —
`aoide-conduct`/`aoide-server` bind real sockets and a workspace-wide run
deadlocks locally. Each domain crate that touches process-global env
(`AOIDE_STAGE_DIR`, `AOIDE_AUDIT_LOG`, …) carries its own `env_lock()`
(delegating to `aoide-test-support::env_lock()` where it's a dev-dependency)
so its tests serialize against each other without needing to coordinate
across crates in the same process.

A test that runs a PATH-resolved program (`curl`, `sh`, `age`, a `Command::new`
with a bare name) holds `env_lock()` for its whole body, and so does any test
that reads `PATH` through production code. `PATH` is process-wide: a sibling
test that installs a shim, or blanks `PATH` to prove a tool is absent, would
otherwise make this one run the wrong program. A new `PATH` shim restores
`PATH` from a drop guard, so a panic cannot leave the shim for the next test.

A test that replaces a real binary with a shell shim on `PATH` gives that
shim the real one's stdin manners. `post_json` writes the request body
(`--data-binary @-`) or the bearer header (`-H @-`) into curl's stdin and
`render_qr` writes the URI into `qrencode`'s, so every shim standing in for
them opens with `cat > /dev/null`. One that exits without reading leaves the
caller writing into a closed pipe as soon as a loaded machine deschedules it
between spawn and write, and the EPIPE surfaces as an ordinary transport
failure — green on an idle desktop, red on a busy builder.

The same "the fixture must not wait forever" discipline covers the socket
fixtures: a test that binds a listener and waits for a delivery reads it
through `aoide-test-support`'s bounded rig (`expect_delivery`/`accept_one`/
`read_delivery`), never a hand-rolled `accept`/`read_to_end` — a payload the
code under test withholds then FAILS that one test inside `DELIVERY_BUDGET`
instead of parking it, and with it every test queued behind the crate's
`env_lock`. The rig's own contract lives in that crate's `AGENTS.md`.

## Clippy `-D warnings` gates every core crate

`cargo clippy --workspace --all-targets --all-features -- -D warnings` runs as
the flake check `aoide-clippy` (`checks.clippy` in `pkgs/aoide/flake.nix`,
listed in the root `checks`), and a core crate that earns a warning turns it
red. The Strillix-side crates (`strillix`, `strillix-rice`, `aoide-screen`) are
excluded by name. A clippy lint is allowed only on the item it fires on, never
for a whole module or crate.

## Declared validation, and the taught error

A command's argument rules are DECLARED on its registry entry and checked once,
by `Command::check` (`aoide-protocol::registry`), which `door::parse` and every
`dispatch()` (CLI, MCP, A2A, the aoided socket) run before the handler:
`Arg::{required, values, required_after}`, `Flag::{required, default, values, conflicts, value}`,
`Command::one_of`, `Command::brief`. A value that is empty or only whitespace counts as missing for
`required` and `one_of`, exactly like an absent one. A handler never re-checks what is
declared, and never writes its own `missing --x` / `requires --x` /
`usage: aoide …` line: `protocol/tests/no_hand_enforcement.rs` scans every
crate's production source for those spellings and fails when a file holds more
than its `ALLOWED` count. The list only ratchets down — a slice that migrates a
command deletes its hand check and lowers that file's number.
`aoide-test-support::registry_walk` runs the same assertions over both
binaries' registries (`every_example_parses`, `required_is_enforced`,
`defaults_applied`, `brief_fits`, `suggestion_or_list`), so a command is held
to its declarations the day it is registered.

**Taught error** — the one shape every refusal takes, defined here once:

```text
[error] secrets.exec: secret `db-prod` is not registered     what  — the thing refused, named
  why: the broker holds no policy by that name               why   — the cause, in words
  fix: aoide secrets add db-prod                             fix   — what to do next
```

- Built with `Outcome::refuse(cmd, Kind, what, why, Fix)`. `Kind::Usage`
  exits 2, `Kind::Refused` and `Kind::Failed` exit 1; `Fix` is `Run` (a
  command), `Set` (a setting), `Wait` (a duration) or `None(reason)` — a
  refusal with nothing to do says so instead of omitting the line.
- `--json` carries the same three under `data.refusal` plus the raw OS/serde
  text under `data.detail`; the text render never prints `detail`.
- An I/O or parse failure becomes `why` through `io_cause(op, path, &err)` /
  `serde_cause(path, &err)`; `os error N` and serde internals live in
  `detail` only.
- The exit rule: 2 when the invocation can never be valid (missing, unknown or
  ill-typed argument, flag or value; a command typed at the wrong binary),
  1 when a valid invocation was refused by the world (not found, unreachable,
  locked, not paired), 64 for a stub.
- A typed name that is not valid (command, flag, enum value, and — in the
  handlers that own them — node, secret, session, mesh) carries the closest
  match via `aoide_protocol::suggest::closest`, else the list of valid names.
  There is one matcher; never write a second edit distance.
- `Outcome::usage`/`Outcome::error` remain for callers not yet migrated; new
  refusals use `refuse`.

## Doors: declared, checked once

A command's doors are DECLARED on its registry entry (`doors`, default
`[Cli, Daemon]`), and a flag's on the flag (`doors`, default: every door its
command opens). `Command::check` (`aoide-protocol::registry`) is the one gate:
`dispatch()`, MCP `tools/call` and A2A all pass through it before a handler
runs, and a refusal is the registry's (`Kind::Usage`, "is not open to the
{door} door"), never the handler's. A handler reads `inv.door` only to answer
an open door differently (`local_daemon`'s `Door::Daemon => None`), never to
refuse one. MCP's `tools/list` and A2A's card list exactly what their door
opens, so a command is closed to both until its entry says otherwise, and
each app crate's `mcp_open_paths_match_the_golden_snapshot` pins that set.

A call through the net door (`Door::Net`) is one that arrived over the HTTP
door with a token. Every command the net door opens also declares a `level`,
the lowest level its caller must hold (`read-only`, `member`, `admin`; absent
means admin). `Command::check` refuses a net caller below that level before the
handler runs, whatever door the call came by; the door parses the call's
arguments into an invocation first.

A command that opens `Door::Net` must not read `inv.door` through a wildcard or
a `!= Door::Mcp` arm. Conduct's send, mail and session code treats every
non-Mcp door as local. So before any conduct command opens `Door::Net`, every
arm there that reads `!= Door::Mcp` or `== Door::Mcp` must name `Door::Net`
beside `Door::Mcp`. Today no conduct command opens `Door::Net`.

## Listing layout

Each app crate declares how its binary lists its commands once, as a `Layout`
const beside `all()` (`cli/src/commands/mod.rs`, `strillix/src/commands/mod.rs`):
a tagline, then topic sections of heads, each multi-command head with a
one-line blurb (or a bare command whose `brief` says it). It is what the
overview, a group page, the unknown-command lists, did-you-mean ties,
`guide`'s table and the schema's `sections` all read. Never order or section a
listing anywhere else. Stubs are left out of it on purpose and list
themselves last; `registry_walk::{every_head_is_sectioned,
listings_fit_and_hang}` hold both binaries to it.

## Extension points, cross-crate

- **A new domain crate**: add it to `pkgs/aoide/Cargo.toml`'s `[workspace]
  members`, give it a `commands` module with `register(&mut Registry)`, wire
  that into the owning app crate's `commands::all()` (core → `cli`, paint →
  `strillix`), and add its golden README/AGENTS pair here.
- **A new neutral crate** (a host seam both products need, `ground`'s kind):
  it takes no `aoide-` prefix, is listed in `tests/boundary/scan.pl`'s
  `side_of`, names neither product, and depends on no workspace crate. It
  has no `commands` module and no golden here. It is added to the `members`
  list and to `[workspace.dependencies]` like any crate.
- **A new command on an existing crate**: add a `cmd!`/`arg!`/`flag!` entry
  (`aoide-protocol::registry`) inside that crate's own `commands` module;
  the two app crates never need an edit for a command that isn't moving
  binaries. Declare what it requires (`flag!(…, required: true)`,
  `one_of: &[&["id", "to"]]`) rather than checking in the handler. Declare its
  `kind:` and `verb:` on the same `cmd!`; `every_command_has_a_kind` refuses a
  blank or misspelt value. A command
  that is the first of a NEW head also adds that head to its binary's `Layout`
  (a section, and a blurb when the head has several commands) in the same
  commit; a `brief` keeps its list line from being cut mid-sentence.

## What needs a docs update in the same commit

- This crate's own `README.md`/`AGENTS.md` when its seams, deps, or
  invariants change.
- The owning app crate's golden snapshot when the command-path set changes.
- `docs/architecture/PACKAGE-LAYOUT.md` when a crate's charter changes —
  the per-crate READMEs distill it, never contradict it.
