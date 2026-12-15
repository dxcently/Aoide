---
type: entity
created: 2026-07-25
updated: 2026-10-07
tags: [aoide, bridge, ipc, desktop]
source: "[[references/AOIDE-HANDOFF]]"
---

# shellbridge

The bridge between the daemon/agents and the live desktop. It speaks two
directions: atomic JSON state files out (read by Quickshell), and
unix-socket commands in (sent by agents or the CLI). It consumes the
Hyprland IPC socket directly. No MCP in QML, ever: all agent-to-shell
communication routes through shellbridge's sockets; Quickshell only reads
state files and issues socket commands.

A widget click in Quickshell issues a socket command to shellbridge, which
calls `hl.dsp.focus({ window = "address:…" })` to bring the target window
forward. Claude Code hook states (`Notification`/`Stop`/pre-post tool use)
post their state through shellbridge, making the connection-state widget in
the bar a live reflection of the agent's execution phase.

## Implementation

Two sockets, one routing table. `ShellBridge.qml` sends each `cmd` to one
socket through one table; a `cmd` with no entry is dropped and warned once.
Both sockets run the same loop (`aoide_protocol::shellbridge`): a `Socket`
names its verb table, the audit log its drops land in, and an optional `front`
hook.

```
ShellBridge.qml  (one table: cmd -> socket)
  |
  +-- core cmds ----> $XDG_RUNTIME_DIR/aoide/shellbridge.sock   served by aoided
  |                   sessionaction, projectaction, sessiontrace,
  |                   rechecksessions, refreshusage, notificationspush,
  |                   notificationsverdict, notificationsdismiss
  |
  +-- desktop cmds -> $XDG_RUNTIME_DIR/strillix/bridge.sock     served by
                      `strillix shellbridge --run`
                      focuswindow, focussession, focusworkspace, focusmonitor,
                      togglespecial, desktoprefresh, power, component,
                      ricemode, ricemenu, ricedraft, ricedeclare,
                      workspaceaction
```

**The core socket** is aoided's (`aoide-conduct`'s `shellbridge` module).
Its path is a hard contract, never computed independently:
`$XDG_RUNTIME_DIR/aoide/shellbridge.sock`, under the directory aoided owns.
Approvals and notifications are core's, so they reach this socket and work
with the desktop process down. Its drops, refusals and outcomes land in
`$AOIDE_ROOT/log`. aoided seeds two atomically-written stage files when they
are absent or corrupt (a populated roster survives a restart):
`state/stage/sessions.json` (the agent session
roster — `{ sessionId, agent, windowAddress, cwd, state, startedAt }`,
backing the [[Terminal-Commander]] session-jump) and `state/stage/hooks.json`
(live Claude Code hook phases — `{ sessionId, phase, updatedAt }`) — both
CONDUCTING state (`CONTRACTS.md §4`), under the conducting tree. The writes
are write-temp-then-rename, and the files keep their v0 shapes as sessions come
and go.

**The desktop socket** is served by the `shellbridge` systemd user service via
`strillix shellbridge --run` (the `strillix` binary's sub-command;
`modules/dendrites/strillix/shellbridge.nix`'s `ExecStart`), not the core
`aoide` binary. It binds `$XDG_RUNTIME_DIR/strillix/bridge.sock` (the unit's
`RuntimeDirectory=strillix` creates the directory), serves the desktop verbs
only, and runs no core arm, no stage seeding. Its drops, refusals and outcomes
land in `$STRILLIX_ROOT/log`. It writes desktop state under the rice runtime
root's `stage/`: `terminals.json` (the terminal list) and the `desktop.json`
the workspace and monitor jumps resolve against.
Strillix writes core state only through core's door, `aoide <verb> --json`.

Each socket's accept loop takes newline-JSON
commands, reading the connector's kernel-truth uid/pid (`SO_PEERCRED`,
`aoide_protocol::peercred::peer_cred`) on every accept and refusing a cross-uid
connection outright — fail-closed like the secrets broker's admin gate; a
cross-uid floor, not a same-uid guarantee (identity lane P-ID3,
[[Session-Graph]]'s accounting). On the desktop socket, a `{cmd:"focuswindow", address}` line calls `focus_window`
(`hl.dsp.focus` on that address directly), and `{cmd:"focussession",
sessionId}` calls `focus_session` — resolving the session to its window
first, the SAME library function (`aoide-conduct::graph::window`) the
conductor TUI calls to jump on `Enter`. Neither goes through a CLI
subcommand; `graph focus` is deleted, and this socket verb is the only
shell-reachable path to a session jump left. This is the command the
[[Gadget-Dock]]'s terminal-manager
gadget and the [[Terminal-Commander]] roster call on a row click — QML
issues the socket command, never shells out. A `{cmd:"focusworkspace",
workspace}`, `{cmd:"focusmonitor", monitor}` or `{cmd:"togglespecial",
workspace}` line moves to a workspace or a monitor, or shows or hides a special
workspace, by the key or name `stage/desktop.json` gives it, and
`{cmd:"desktoprefresh"}` rebuilds that file at once. For a session the command
set stays narrow (jump only; prune remains an open thread, see below).

**The read-only trace query** (`{cmd:"sessiontrace", sessionId, lines, clip,
turn, subagent}`) is a core verb, served on aoided's socket, and one of the two
READs (the RICE menu's `ricemenu`, below, on the desktop socket, is
the other): it re-execs the existing CLI —
`aoide session trace <id> --tail N --clip line|detail --json [--turn <turn>]
[--subagent <call>]`,
`docs/architecture/EIDOLON-TRACE.md` — and replies with one JSON line of STEPS (one object per
emitted content block: thinking · say · tool · result · settled · user · other),
the window's TURNS and one turn's SPAN tree (the newest, or the one `turn`
names), or with the CLI's own taught refusal verbatim (`no-trace`,
`no-trace-capability`, `no-presence`, `no-turn`, `no-subagent`, `unknown-agent`,
`remote-target`, `not-found`, `ambiguous`, plus this door's
`no-answer`/`bad-request`; only the core socket answers a malformed line with
`bad-request`, the desktop socket drops it). It writes nothing, resolves nothing itself, and is
bounded by the door rather than by the caller: `lines` is defaulted to 12 and
clamped to 40 from above, and a nonsense `lines`, an unknown `clip` or a `turn` or
`subagent` that is not a plain id string (empty, flag-shaped, or holding whitespace) is
refused (never silently widened — a line naming this verb that fails its own gate is
still ANSWERED, because its caller is parked on a reply), and the re-exec'd
child is killed and reaped at a 10 s wall clock with its pipes read by
slot-counted reader threads, so a DESCENDANT holding a pipe open costs a slot
rather than the deadline and a partial read is discarded, never answered from.
The conductor card and its Details page are its only callers
([[Widget-Bridge-Contract]]'s trace section: ONE selected target, ONE request in
flight, stopped the moment nothing is looked at — a snapshot while viewed, never
a token stream). Refusals are audited; a successful poll is not.

**The RICE menu** is four verbs over the runtime rices and the rice's
saved rice drafts, served by the desktop socket (strillix's `src/bridge/rice.rs`), all re-execs of
the sibling `strillix` (`rice` lives there) and
none holding a rice rule of its own — the CLI owns the name regexes, the
minting and every refusal, and conduct never depends on the rice crate. Any
click on the bar's RICE cell opens the one menu; nothing switches until a row
is chosen.

`{cmd:"ricemenu"}` is the desktop socket's READ. It runs `strx rice list --json`
and passes its `data` through (`mode`, `rice`, `draft`, `stagingRice`,
`declared`, `rices`, `nextRebuild`; a row's `pending` is its dress differing
from the build's copy or the build shipping none, `nixChanged` is `rice.nix`
among those, and `nextRebuild` is the host file's declared rice when it is not
`declared`), then names the drafts' rice through the mode marker —
`stagingRice` first while declarative is locked (the rice an unlock lands on),
`rice` first in every other mode — and runs `strx rice draft list <rice>
--json` with the budget left of one 4 s wall clock, below the QML client's own
5 s. The answer is one line, the list's data plus `draftsRice` and
`drafts:[{name, savedAt, current}]`; with no rice to name it is `drafts:[]` and
only one child ran. A child that fails or answers nothing readable is a
refusal, `{ok:false, reason:"cli-failed"|"no-answer", message}`, never an
empty answer, and a failed `rice list` starts no second child. Refusals are
audited as `ricemenu-refused`; a successful read is not.

`{cmd:"ricemode", action:"stage"|"declarative", name?}` is the switch, and
fire-and-forget: `stage` needs a `name` that is one argv token and runs `rice
mode stage <name>`; `declarative` refuses a `name` and runs a bare `rice mode
declarative`, whose declared twin the CLI resolves. The outcome is a
`notify-send` toast carrying the CLI's own message, on success and on failure;
the audit line is `ricemode action <action>: <ok|failed>`, never a rice.

`{cmd:"ricedraft", action:"enter"|"new"|"save"|"drop", name?}` is the
gesture, and fire-and-forget like `ricemode`: the outcome is a `notify-send`
toast carrying the CLI's own message, never a reply. `enter` and `drop` need a
`name` that is one argv token and nothing more; `new` and `save` refuse a
`name` outright, and an `enter` or `drop` with none usable is refused the same
way, so a mistaken caller is
dropped instead of misread as success. Whether the name is a valid draft name
is the CLI's call, and so is what happens to it: `rice mode draft <name>`
ENTERS or CREATES, forking the current stage into a valid name that does not
exist yet. So `enter` is enter-or-create, and the bridge cannot tell the two
apart: a stale menu row, or a draft dropped elsewhere since the last
`ricemenu`, comes back as a fresh copy of the stage rather than a refusal.
`enter` runs `rice mode draft <name>`; `new` runs `rice draft save` with no
name, which mints the lowest free `draft-<n>` of the staged rice, then enters
the `data.name` it answered with; `save` runs `rice draft save` and never
changes the mode; `drop` runs `rice draft drop <name>`, deleting a saved draft
of the staged rice, and never changes the mode either. A `drop` of a draft
that does not exist, or of the draft in force, is the CLI's refusal, toasted
as its own message.

Entering a draft is refused while declarative is locked, so `enter` and `new`
from there first run a BARE `rice mode stage` — which restores the remembered
`stagingRice` (house rule 10), never the declared rice. `save` and `drop` have
no such step: they are REFUSED while declarative is locked, with the toast
`declarative mode is locked — unlock first, then save the draft` (or `…then
delete the draft`), because the lock re-pins the stage to the declared rice
and `rice draft save`/`drop` act on the rice the stage names, while `ricemenu`
lists `stagingRice`. A save there would land under, and a drop would delete
from, a rice the menu never shows; unlocking first would change the mode as a
side effect of a save or a delete. The refusal runs nothing, and is `failed`, not `partial`. Steps stop at the first
failure. A failure after an earlier step succeeded is `partial`: nothing rolls
back (the unlock stands, a minted draft stays saved), and the toast says so,
prefixed `partial: `. The audit line is one per action, event `ricedraft`,
`ricedraft-partial` or `ricedraft-failed`, detail `ricedraft action <enter|
new|save|drop>: <ok|partial|failed>` — never a draft or rice name, which only the
toast carries. A malformed line is dropped with the plain `unparseable` audit
and no reply.

`{cmd:"ricedeclare", name}` is the Declare row, and it is ANSWERED, on its own
connection and thread like `ricemenu`, because the surface shows the outcome in
a balloon rather than a toast. `name` must be one argv token; a line without
one is dropped with no reply. The bridge runs `strx rice declare <name> --host
--json`, which rewrites the one `habit.rice.declared` line in the host config
(`strillix.hostConfig`) and never commits or rebuilds, so the change takes effect
on the next rebuild. Every rule about which rice may be declared is the CLI's:
a rice the build does not carry, a staged draft, or a host file without exactly
one such line is its refusal. The answer is `{ok:true, message, name, host,
changed, stagedDiffers}` (`changed` false when the host already declared it,
`stagedDiffers` true when the staged copy holds edits the rebuild will not
carry) or `{ok:false, reason, message}`, the message carrying the refusal's
what and why. `name` must be a rice name (lowercase letters, digits, hyphens),
and the audit line names it: `ricedeclare action <rice>: <ok changed|ok
unchanged|failed>`. The bridge's own timeout answers `reason: "no-reply"`,
which never means refused: the declare may still land. The `ricemenu` answer carries the machine's `host` name for the row's
alert to speak, and `hostConfig`, the file the declare rewrites (resolved as
`STRILLIX_HOST_CONFIG` when it is absolute, else `<checkout>/hosts/<host>/default.nix`; null when
neither resolves), for a late balloon to name.

**`hyprctl` must be on the service PATH, or the verbs that shell out to it fail.**
The socket handler shells out to `hyprctl` for `focus_window` (`focuswindow`,
and `focussession` once the session's window is known), for the
focused-workspace read of a `workspaceaction` with no `workspace`, for
`component`, and for `power`'s `lock` and `logout`. The `strillix` a rice verb
runs inherits the same PATH: what it changes on the compositor live it changes
through `hyprctl`, best-effort, so without it the rest of the change still
lands. The workspace, monitor and special-workspace jumps and the
window→session event listener talk to Hyprland's request socket and need no
PATH. A systemd user unit's default PATH is
minimal (coreutils/findutils/grep/sed/systemd) and excludes the compositor,
so a unit-level `path = [ pkgs.hyprland ]` on the `shellbridge` service
(`modules/dendrites/strillix/shellbridge.nix`) puts `hyprctl` on PATH explicitly. It is a *unit* option, a sibling of
`serviceConfig`, not a `serviceConfig` key — nesting it there emits an inert
raw `path=` line and PATH stays broken. Without it, every window jump that
reaches `focus_window` fails with
`hyprctl unavailable: No such file or directory` (audited as
`focus-failed`, not logged to the journal): `focus_session`/`focus_window`
called from `aoide conductor`, run by hand in an interactive terminal,
inherit that shell's richer PATH and keep working while the systemd unit's
minimal PATH breaks silently. Without it, `component` fails as
`component-failed`, `power`'s `lock` and `logout` as `power-failed`, and a
`workspaceaction` with no `workspace` answers `no-compositor`.

Reads and jumps go through the sockets; the write door for session state
remains the CLI. The `aoide session` command family upserts those same
stage files atomically (each mutation re-stages `graph.json`, so the read
path lights up immediately). `session start --id <id> [--agent --cwd
--window --parent]` upserts a running `sessions.json` record, idempotent —
a re-start updates the provided fields and never clobbers `startedAt`;
`--parent` is cycle-checked like `graph link`. `session phase --id --phase`
upserts the one-per-session `hooks.json` record. `session end --id` marks
the session (and its hook phase) `done`, an ok no-op on an unknown id.
`session hook` is a stdin door for agent harnesses: it reads one
Claude-Code hook JSON (`session_id`, `cwd`, `hook_event_name`) and maps
SessionStart→start, UserPromptSubmit/PreToolUse→phase running, Stop→phase
waiting, SessionEnd→end, never exiting non-zero so it is safe to wire into
interactive-session hooks. `start`/`phase`/`end`/`hook` all carry
`internal: true` in the schema — hook plumbing, hidden from `aoide guide`'s
human listing though fully runnable exactly as documented here.
`startedAt` is stamped ISO-8601 UTC (hand-rolled,
round-tripping the conductor reader — no chrono in the offline lock).

The conducting stage also carries two more files: `state/stage/projects.json` (the
project registry, v0 `{schemaVersion, projects: [{name, path}]}`) and
`state/stage/graph.json` (the resolved DAG, v0 `{schemaVersion, nodes, edges:
[{from, to, kind}]}`, restaged atomically by `restage_graph` on every
mutation — no separate emit step). A `sessions.json` record may additionally carry the optional
`parentSessionId` (additive, still v0), the spawned-by edge, plus the
identity fields `origin` and `seal`/`sealedIssuedAt` ([[Session-Graph]]'s
identity section). `aoide graph
link` and `aoide session start --parent` both write that field;
shellbridge stamping it at spawn time over the socket is still an open
thread. The graph stage rewriters round-trip unknown fields, so they never
clobber what shellbridge (or any other writer) adds to a record.

The env-var seam is a documented contract ("Stage-dir resolution",
`CONTRACTS.md §4`): the conducting tree resolves through
`conducting_stage_dir()`, honouring `$AOIDE_STAGE_DIR` when set to an
absolute path (empty or relative values are ignored so runtime paths never
resolve against an arbitrary cwd), else falling back to
`$AOIDE_ROOT/state/stage`; the rice tree resolves the same way through the
separate `stage_dir()`, falling back to `$STRILLIX_ROOT/stage` instead —
the same override relocates both trees at once, a relocated tree with no
override does not. `$AOIDE_ROOT` itself defaults to `~/.aoide`
(absolute-path-wins, empty or relative ignored), so on the default layout
both trees hang off `~/.aoide/`. Neither shellbridge unit sets `$AOIDE_STAGE_DIR`
(command-defrag lane S2): `$AOIDE_USER` alone is enough for both trees'
no-override defaults to resolve correctly. A
serialized test pins the precedence; the companion `AOIDE_AUDIT_LOG` seam
follows the same contract. The env-var test mutex in `shellbridge.rs` is
module-local — fine while only this module's tests touch env vars, a
conflict risk if others grow them (open thread).

The [[Gadget-Dock]]'s terminal-manager gadget renders its per-row prune `[x]`
disabled precisely because no prune command exists on the socket yet — QML never
invents IPC. Growing the command set (prune next) is an open thread, as is
stamping `parentSessionId` at spawn time.

**Authoritative window capture.** Alongside the socket accept loop, `strillix
shellbridge --run` spawns a background thread that reads Hyprland's`socket2` event stream (`$XDG_RUNTIME_DIR/hypr/
$HYPRLAND_INSTANCE_SIGNATURE/.socket2.sock`). On each window lifecycle
event it reads the client list (`j/clients` on the request socket) and asks
core where each tracked session runs, and core keeps `sessions.json`
authoritative: an `openwindow` (re-checked on
`movewindow`/`movewindowv2`/`windowtitle`) places any tracked session
still missing its `windowAddress` by walking that session's recorded `pid`
up the `/proc` ppid chain and matching an ancestor against those windows; the
sweep records the placement through `aoide session window attach`, which
stamps the client's canonical `0x…` address. A pid-less hosted session (the
hook-only shape) is placed the same way through its stored `hookAncestry`: the
nearest chain pid that owns a client is the owner, and the session binds while any live process of its own chain, a tab shell included, stands beneath that owner. A chain whose processes have all exited binds nothing until the next per-turn hook from a live harness replaces it, and no pid is ever written. A `closewindow` clears that address off whatever session held
it. The lazy hook-time backfill alone leaves the address frequently empty
at click time, so capturing it at window-creation time keeps the
[[Terminal-Commander]] jump reliable. The listener reuses the same
pid-ancestry ↔ clients helpers as launch-time discovery (kept as a
fallback), runs concurrently with the accept loop without blocking it, and
degrades to a logged no-op with no `HYPRLAND_INSTANCE_SIGNATURE`
(headless/non-Hypr aoide is unaffected).

A terminal killed uncatchably (SIGKILL, SUPER+Q) cannot run its own `session
end`. The **liveness reaper** (`aoide session reap`, on a systemd user
timer every ~12s after an initial 15s delay) sweeps the roster in `sessions.json`
and marks such a session dead when its window is gone (per Hyprland's
`j/clients` request) OR its pid's `/proc` entry is gone — never both required, never
a false reap of a live, signal-less session. See [[Session-Graph]] ("Liveness
reaping") for the predicate.

## Related

- [[Desktop-Architecture]]
- [[Quickshell]]
- [[aoided]]
- [[Hyprland]]
- [[aoide-cli]]
- [[Codebase]]
- [[Terminal-Commander]]
- [[Session-Graph]]
- [[Gadget-Dock]]
- [[Widget-Bridge-Contract]]
