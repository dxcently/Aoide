# AGENTS.md — strillix

## Invariants

- **Never `a2a serve`, never `conductor`.** Those are core `aoide` identity
  (root `AGENTS.md`) — adding either here reopens the exact boundary P-A4
  drew. If a paint feature seems to need the graph or A2A, that's a signal
  it belongs in core, not a reason to add the dependency here.
- **Strillix's golden is independent of core's.** `registry.rs`'s snapshot is its
  own list, not a subset check against `cli`'s own — the two evolve
  separately.
- **`commands::preview`'s root is a SIBLING of the live socket dir, never a
  descendant.** Its default (`$XDG_RUNTIME_DIR/strillix-preview`) and every
  `--root` a caller supplies must never resolve under
  `$XDG_RUNTIME_DIR/aoide/` — that is the live daemon's own socket dir
  (`aoided.sock`, `session-*.sock`), and the live reaper's socket globs
  look there; a preview root nested inside it would be swept as a dead
  session or mistaken for a live one. The same posture holds for the
  spawned canvas's own env: `AOIDE_DAEMON_SOCKET` is set to a path that
  deliberately never exists, and `AOIDE_ROOT`/`STRILLIX_ROOT`/`AOIDE_STATE_DIR` are repointed at the isolated
  root, and `AOIDE_STAGE_DIR` is stripped, on the CHILD only —
  never the invoking `strillix` process's own env. Don't relax either to "just
  reuse the live root for a quick test" — that is the exact live-state
  corruption this command exists to make impossible.
- **`commands::preview`'s `--theme <spec>` has exactly FOUR forms, all
  routed through the SAME `strillix_rice::theme::resolve::resolve` +
  `to_json_string` engine call `strx theme resolve` itself uses (never a
  hand-rolled shortcut for any one form):** `live` (the resolved LIVE stage
  twin, `strillix_rice::paths::stage_dir().join("theme.json")` — read only,
  never written); a bare rice name (that rice's own
  `rices/<name>/theme.json` — independent of the preview's own
  `--rice`); a path to a theme file; or a path to a base16 scheme (JSON
  `{"base00": …, …}` or the flat `key: value` line shape — detected by
  `base00` present and `palette` absent, synthesized into a palette by
  `theme_from_base16` per CONTRACTS.md §1's base16 column reversed). A
  resolve failure is an error that leaves the previous staged file intact —
  never a partial write. Default (no `--theme`) is the preview's own
  `--rice`.
- **`preview.json` never carries a bare `theme` key.** The P2 canvas
  treats it as a legacy alias of `themeSource` and deletes it on every
  save of its own; the builder and `preview set` do the same on every
  write (migrating away any legacy key an older doc still carries), so the
  two never ping-pong the key back and forth. `themeSource` is the one
  name for the spec as given.
- **`preview.json`'s `strillix` key is the launching binary's own
  `std::env::current_exe()`, written once at root build only.** `preview
  set` never touches it. The P2 canvas spawns every rail action against
  `controlDoc.strillix`, falling back to a bare `strillix` on PATH only for a doc
  written before this field existed — a deployed `strillix` on PATH may predate
  `preview set` entirely, which is exactly why a canvas launched by an
  older or different binary must not trust PATH for its own rail.
- **`commands::preview`'s root seeds four OTHER lane-read stage files a
  rice's own widgets/theme never touch, so nothing starts with a parse
  warning on a missing file:** `/stage/mode.json`
  (`ThemeState.qml`'s convention) is REWRITTEN on every build and on
  `preview set --rice` — it always names the CURRENT rice, never stale;
  `/stage/wallpaper.json`, `/stage/grimoire.json` (`GrimoireLedger`'s
  `launches` is an OBJECT keyed by app id, never an array — matches the
  live file's own shape), and `state/usage.json` are written ONCE, only
  when absent, and a rebuild must never clobber one a canvas or a test has
  since mutated (`seed_if_absent`'s own contract).
- **`commands::preview declare` copies checkout-ward, never the reverse.**
  It is the canvas's own `rice declare` counterpart (same "stage vs.
  commit" split, `Self-Ricing.md`): the previewed widget body and/or
  resolved palette become `rices/<rice>/` truth, byte-diffed so a
  repeat with nothing new is a true no-op, and it NEVER runs `git`, touches
  the live stage, `~/.aoide`, or `run/qml` — commit and rebuild stay the
  user's own gate (house rule 2). A `widget` field outside `run/qml/rices/`
  (a lane symlink) is refused with a usage error, never silently declared
  — and the `starts_with("rices/")` check alone is a STRING match, not a
  boundary: a `..` component is rejected outright, and the canonicalized
  source is additionally required to land inside a real rices
  `widgets/` dir, since a `..`-laden field can otherwise satisfy the
  prefix check while resolving straight out to a lane file. `--slot` is
  validated against the
  same shape as a rice name (`valid_rice_name`) before it is ever joined
  into a path — an unvalidated slot is exactly the same class of escape.
- **`rice declare --host` is CLI-door-only and lives in `strillix-rice`.** The
  flag's `doors: &[Door::Cli]` is the registration's own (it changes what the
  next rebuild performs, so the daemon socket does not reach it; the
  shellbridge re-execs the CLI); `the_host_flag_is_cli_only` pins it. The
  handler only routes `--host` to `strillix_rice::host_declare::declare_on_host`
  and keeps the copy mode byte-identical; no host-file logic belongs here.
- **`commands::all()`'s order is byte-stable**, same discipline as `cli`'s —
  append, never reorder (see `pkgs/aoide/crates/AGENTS.md`).
- **Every `run/qml/` entry under EVERY preview root is a COPY of a
  checkout file, never a symlink into it** (`commands::preview`'s
  `stage_qml_copies`/`stage_rice_copies`; `remove_stale` replaces a link
  left by an older root). The checkout is edited in the checkout; the
  root's copies are refreshed by the canvas from `preview.json`'s `stage`
  map before every reload and by a `--no-launch` rebuild — one entry per
  watched file that HAS a copy: a rices widget mapped under
  `rices/<s>/<rest>`, a shell qml file mapped flat to its own
  `run/qml/<f>`; a watched file with no copy (a nested path under the
  shell's qml dir, a foreign path) gets none, since the canvas rewrites
  each `dst` from its `src`. Nothing in
  `commands::preview_tools` writes under `run/qml/`, and no code path may
  reintroduce a link there: a live incident during this crate's own P6
  phase wrote through such a link and truncated `pkgs/strillix-shell/
  qml/WidgetPreview.qml` (no git copy — recovered only because
  a reviewer's `Read` transcript held the file byte-for-byte);
  `a_write_through_run_qml_never_reaches_the_checkout` is the regression
  test. The shell's `icons/` tree is copied the same way (`stage_qml_copies`),
  so the canvas toolbar's `Qt.resolvedUrl("icons/...")` never leaves the
  root. `resolve_widget_abs` resolves a `widget` field to the CHECKOUT
  file, never through the root, and `preview declare`'s containment check
  runs on that path. Every test that needs a `qs`-shaped canvas builds its
  OWN scratch root out of plain files under a temp dir and drops a fake
  `qs` shell script on `PATH` (guarded by `aoide_test_support::
  env_lock()`) — never any of `p2-root`/`smoke-root`/`review-root` or the
  real `$XDG_RUNTIME_DIR/strillix-preview`.
- **`resolve_root` is the one `--root` gate** for all six preview
  commands: a `..` component and anything at or under the live daemon's
  dir are usage errors (`check_root`); no command takes a root any other
  way. The live dir comes from `live_daemon_dir` (`$XDG_RUNTIME_DIR/aoide`,
  falling back exactly as `aoide_storage::attest::daemon_socket_path()`
  does when the variable is unset) -- deliberately NOT that function
  itself, which also honors `$AOIDE_DAEMON_SOCKET`; the canvas's own child
  env repoints that at `<root>/no-daemon.sock` (`child_env`), so trusting
  it here would make a preview root look like the live dir from inside its
  own canvas and refuse every rail action. The candidate is compared both
  as spelled and with its deepest existing ancestor canonicalized, so a
  `--root` that is a symlink into the live dir is refused too.
- **`commands::preview_tools` shells `qs` at exactly one seam
  (`qs_ipc_call`) and joins the runtime tree against the static QML parse
  at exactly one seam (`join_level`)** — `preview shot`'s widget/element
  enrichment, `preview tree`'s own dump, and `preview notes`'s read-time
  `element` -> `source` resolution all call through these, never a second
  forked copy of either (this crate's own "no cross-crate copying" holds
  within a crate too). The element path grammar (`Type[i]` per level,
  `#objectName` suffix informational, `i` counting among same-type
  children at that level) matches P7's own pick-mode grammar byte for
  byte — a change to either needs the matching edit in the QML side's own
  doc in the same commit. **It is CANVAS-AUTHORITATIVE, not re-derived**:
  every runtime node already carries its own `path` string verbatim
  (`RuntimeNode::path`/`JoinedNode::path`), and `resolve_element_path` does
  a plain recursive string-equality search against it — load-bearing
  because a `Repeater`'s generated items land as SIBLINGS of the
  `Repeater` in `children`, which a Rust-side Type[i]-counting walk is not
  guaranteed to replicate correctly. Never reintroduce an index-counting
  resolver here; the canvas's own numbering is the only source of truth.
- **`join_level`'s match kinds have a fixed precedence — `"file"`, then
  `objectName`, then `positional` (same-level sibling, then a sibling
  `Repeater`'s own `delegate`-bound child), then `wrapper`, else `"none"`
  — and `"file"` is checked unconditionally before and independently of
  the other three.** A `Repeater`'s stamped-out delegate instances land in
  the RUNTIME tree as the `Repeater`'s own SIBLINGS, never its children,
  while the delegate is parsed as a REAL static child of the `Repeater`
  (`StaticNode::binding == Some("delegate")`, `line_opens_bound_node`) —
  so a runtime sibling with no same-level static match gets one more
  positional attempt against every sibling `Repeater`'s own delegate
  child before falling to `wrapper`/`none`; ALL instances resolve to that
  SAME static child (never marked `used`, since it was never a member of
  the level's own `statics` list to begin with) and share its `id`/line.
  Do not let this reach past `Repeater` to other binding kinds
  (`contentItem`/`background`/`sourceComponent`) — those are ordinary
  single-value properties, not repeated instantiations, so the runtime
  tree already nests them as real children and plain positional matching
  already reaches them once the parser opens them as real nodes at all.
  `"file"` covers TWO source shapes through one
  `ComponentMap`, never special-cased apart: a `watch`-listed file keyed
  by basename, and an inline `component Name: Type { ... }` declaration
  (captured by `parse_static_qml`'s second return value, registered by
  `build_component_map`) keyed by `Name` — GLOBAL scope across the whole
  map, not per declaring file, because QML component names are already
  expected to be unique project-wide; a name collision is last-file-
  parsed-wins, not an error. A new component-map source added later joins
  this same map under this same match kind rather than growing a second
  kind. `"wrapper"` exists for a runtime node with no static match whose
  type has ZERO static siblings at that level in the FULL sibling list
  (used or not) — a framework-synthesized container (`Flickable`/
  `ListView`'s implicit `contentItem`, a `Loader`'s loaded item) — and
  hands its OWN children the SAME static sibling list it failed to match,
  carrying `source` down from `parent_source` (the nearest ancestor that
  DID resolve) rather than from itself; a runtime node whose type DOES
  have a static sibling at that level (even one already claimed) is a
  genuine mismatch and must stay `"none"`, never fall through to
  `wrapper` — that distinction is the one thing not to reorder or
  loosen when touching this function.
- **`preview shot`'s `<out>.json` sidecar is OURS for every `--what` kind.**
  For screen/canvas kinds, `aoide_screen::capture::shot` writes its OWN
  sidecar at a DIFFERENT path (`<out>` with the extension swapped, not
  `append_suffix`'d) — read it, fold it into ours under a `"capture"`
  key, and delete it, or it is an orphan file nobody points at. Never
  claim the two sidecars collide at the same path; they don't, which is
  exactly why leaving the other one unfolded/undeleted goes unnoticed.
  The canvas's own `<out>.meta.json` (widget/element kinds only) is
  `{widgetRect, scale}` — only `scale` is merged in, then the file is
  deleted; a missing or unparsable meta file is a silent no-op, never a
  failure of an otherwise-successful shot. `elementRect` in our sidecar
  never comes from the canvas — see the next point.
- **The canvas's own element-kind ipc call is permanently broken by
  design (always a transparent/failed capture) and must never be
  invoked.** `--what element` calls the canvas with `"widget"` ALWAYS,
  then crops the resulting PNG here in Rust (the `image` crate) to the
  element's live rect from the same tree join `preview tree` uses,
  scaled and clamped to the image bounds; `elementRect` in the sidecar is
  this crop's own pixel rect. Reintroducing the ipc `"element"` call is a
  regression, not a simplification.
- **The canvas answers `shot` with exactly one of two files, never a
  success/failure code on the ipc call itself**: `<out>` (the image) AND
  `<out>.meta.json` on success, or `<out>.error` (plain text) and NO image
  on failure — `poll_for_shot` polls for either within 5s (100ms) and
  surfaces `.error`'s own text as the command's error message. And every
  one of `<out>.json` (ours)/`<out>.meta.json`/`<out>.error` is `--out`'s
  FULL value with the suffix LITERALLY APPENDED (`append_suffix`) — NEVER
  `PathBuf::with_extension`, which replaces the part after the last dot
  and would turn `foo.png` into `foo.meta.json` (dropping `.png`) instead
  of the real `foo.png.meta.json`. This was a real bug caught only by
  reading the canvas's actual on-disk output, not by reasoning about the
  contract — when in doubt about a P7 file-naming convention, check the
  files it actually wrote before trusting a Rust API's own naming
  intuition.
- **May be nix-dependent — the one binary allowed to.** `rice::widgets`'s
  `nix-instantiate` over the SHIPPED generator is the only shell-out left
  reachable from here (`commands::onboard` reads a shipped JSON instead); that
  dependency must never migrate toward
  `aoide-cli` or any core crate (root `AGENTS.md`, "core is
  nix-independent").
- **`onboard`'s option derivation is DERIVED, never a hand-list.** Every
  `aoide.*` option `aoide.nix` documents comes from `flake.nix`'s
  `aoideOptions` output (`lib/options.nix`, `lib.evalModules` +
  `lib.optionAttrSetToDocList`) — a new dendrite option needs no edit
  here or in `lib/options.nix`, it just appears on the next `strx onboard`
  run. The env-knob appendix (`ENV_KNOBS` in `commands/onboard.rs`) is the
  ONE allowed hand-list, because env vars aren't module options and so
  can't be derived the same way — keep it small.
- **`shellbridge` is strillix's process; its socket loop is conduct's.** The command
  (`src/commands/shellbridge.rs`) and the desktop verbs (`src/bridge/`) live here.
  The loop (`aoide-protocol`'s `shellbridge` module, the framework every bridge
  socket runs) serves this crate's own socket through `run_on(path, &SOCKET)`, with
  `SOCKET` = the desktop verbs and no core arm. Core verbs are aoided's on its own
  socket; this crate does not serve them.
  `notifications` is registration only; its files stay in `aoide-conduct`. Don't
  move the loop here, and don't duplicate it.
- **`commands::dialog_qml::spawn_quickshell` arms `PR_SET_PDEATHSIG` on the
  quickshell child BEFORE it execs — this is what actually closes an ask
  dialog when `strx secrets ask`/`strx pair ask`/`strx pair show` itself is killed, not this
  process's own cleanup code (originally a `commands::secrets` review fix;
  moved here at the P-PV3 extraction, unchanged — the ownership chain,
  since it crosses this crate and `aoide-secrets`/`aoide-client`, is
  documented in every crate's `AGENTS.md`, this bullet is this crate's
  half).** `aoide_secrets::watch`'s/`aoide_client::pair_watch`'s own
  near-expiry/resolved-elsewhere kill path (`run_entry_dialog`'s
  `child.kill()`) sends `SIGKILL` to the `strillix` PROCESS it spawned — `SIGKILL`
  is UNTRAPPABLE, so `spawn_and_wait_for_marker`'s own best-effort
  `child.kill()` on the quickshell grandchild NEVER RUNS in that case (the
  `strillix` process is dead before its own code gets a chance to). Without
  `PR_SET_PDEATHSIG`, that grandchild — quickshell, with a live window open —
  would simply be reparented to a subreaper (or pid 1) and keep running
  forever: the exact "orphaned window left open" failure mode `aoide-
  secrets`' own `AGENTS.md` names as the reason `run_zenity_entry`/
  `run_provider_entry` hold the child's EXACT pid at all. `PR_SET_PDEATHSIG`
  makes the KERNEL deliver `SIGKILL` to the quickshell process itself the
  instant its parent (`strillix`) dies for ANY reason — no cooperation from
  either process's own code required at the moment of death. Armed inside
  `Command::pre_exec` (runs in the forked child, strictly between `fork()`
  and `execve()` — only async-signal-safe calls belong in that closure:
  `prctl`/`getppid`/`_exit`, nothing that allocates or locks) with the
  standard TOCTOU close: `getppid()` re-checked against the parent pid
  captured BEFORE `fork()`, exiting immediately if they differ (the parent
  already died in the fork/prctl window, so a signal armed now would never
  fire, and executing into quickshell anyway would silently orphan it the
  same way). Don't drop this from a future `spawn_quickshell` rewrite "since
  `spawn_and_wait_for_marker` already kills the child" — that cleanup only
  runs when the FUNCTION returns normally, never when the whole process is
  killed out from under it. Live-verified (original `commands::secrets`
  commit): opened a dialog, `kill -9`'d the `strillix` pid, confirmed via
  `pgrep quickshell` that the dialog's own quickshell process was gone
  within the same second — no polling, no timeout, the kernel delivered it
  synchronously with the parent's death.
- **`commands::dialog_qml::EXIT_INFRA_FAILURE` (exit `3`) is RESERVED for
  "the dialog infrastructure itself broke" and must NEVER collide with `0`
  (approved) or `1` (dismissed/cancelled) — live-incident fix originally in
  `commands::secrets`, moved to the shared module at the P-PV3 extraction,
  that constant's own doc has the full incident.** Every internal-failure
  path in `commands::secrets`/`commands::pair` (a `quickshell` spawn error,
  `AskResult::Failed` — `spawn_and_wait_for_marker`'s own case for a
  marker-less exit) routes through each command's own `"failed"` outcome
  tag, which `lib.rs`'s `special` hook (one arm per command, `["secrets",
  "ask"]`/`["pair", "ask"]`) is the ONE place that maps onto this exit code
  PLUS an `eprintln!` naming what happened. Both commands re-export the
  constant at their own path (`commands::secrets::EXIT_INFRA_FAILURE`/
  `commands::pair::EXIT_INFRA_FAILURE`) purely so `lib.rs`'s two `special`
  arms don't have to reach into `dialog_qml` directly — don't add a new
  internal-failure case that falls through to the generic `_` arm (now
  USAGE-only, `lib.rs`'s own comment) or reuses `output::exit::ERROR` —
  either would silently reintroduce the exact incident this exists to
  close: `aoide-secrets`' own `watch::run_entry_dialog` / `aoide-client`'s
  own `pair_watch::run_entry_dialog` (the OTHER side of this contract, no
  shared Rust type — this crate must never depend on `aoide-secrets`/
  `aoide-client` or vice versa, root `AGENTS.md`'s core/paint boundary, so
  every side duplicates the literal `3` in its own doc comments) reads
  exit `1` as a bare user cancel, never as a failure worth retrying.
- **`commands::dialog_qml` is the ONE place either surface renders — the
  six-box ENTRY component and the plain-code SHOW component alike — a
  caller adds wording/flags, never a second QML template of either shape
  (P-PV3: the extraction `commands::pair`'s own `pair ask` forced the
  entry side; `pair confirm`'s own design revert, same phase, forced the
  ORIGINAL confirm side, which R2 (the mutual-code redesign's popup phase)
  repurposed into the show side once the outbound leg's own gate moved
  onto the entry surface instead).** A future caller needing either shape
  reuses this module the same way `commands::pair` does; don't copy
  `commands::secrets`' pre-extraction shape again "since it's just one
  file," and don't reach for the ENTRY surface to build a display-only
  dialog "since it's already there" — a typed-entry component asks the
  operator to prove something; a display component has nothing left for
  them to prove (`commands::pair`'s own module doc has the full
  reasoning both ways: the entry surface is for a code from a genuinely
  different screen, the show surface is for a code this instance already
  committed to and is merely relaying).

- **`commands::icon`'s SVG assembly is a PORT, not a reinterpretation, of
  upstream Iconify's `@iconify/utils`** (I1, `design/p-icon-brief.md` §B) —
  the alias-chain fold (`getIconData`/`mergeIconData`/
  `mergeIconTransformations`) and `iconToSVG`/`iconToHTML`'s box/transform
  string math, cited by fetched-source line number in the module doc. A
  future change to the emitted `<g transform="…">`/`viewBox` shape must
  re-derive from the actual upstream TypeScript (`raw.githubusercontent.com/
  iconify/iconify/main/packages/utils/src/`), never from a paraphrase —
  this crate's own module doc already flags one place the brief's prose and
  the fetched `svg/build.ts` disagree (pre- vs post-swap `viewBox` dims on
  an odd rotation; neither pinned collection exercises it, so only the
  hand-authored fixture in `commands::icon::tests` proves which one this
  code does). **Zero new Rust dependencies**: every IconifyJSON/catalog/
  selection document is a bare `serde_json::Value` — this crate has no
  direct `serde` dependency (only `serde_json`), so a typed struct needing
  `#[derive(Serialize/Deserialize)]` does not belong here without adding
  one. `icon resolve` follows `preview declare`'s byte-diff no-op
  discipline (`write_if_changed` compares bytes before writing) AND prunes:
  an asset the CURRENT selection doesn't name is deleted, not just left
  behind — the same "removable without a trace" house rule `commands::
  preview`'s own root-isolation invariant above cites.

- **`crate::xdg` is the workspace's only freedesktop key-file parser.**
  `.desktop` files, icon-theme `index.theme` files and `gtk-3.0/settings.ini`
  are one grammar, read by `xdg::keyfile`; a second reader of any of the three
  anywhere in the workspace is a defect, so widen `xdg` instead. Every `xdg`
  function takes an `Env`, never the process environment. Icon-theme lists
  (`Directories`, `ScaledDirectories`, `Inherits`) are comma-separated
  (`KeyFile::comma_list`); desktop-entry lists are `;`-separated.
- **`apps.json` never carries `Exec`, `Path` or `TryExec`.** The document
  names an app by id and `strx launch <id>` (planned, L5b) decides what runs, so nothing
  under the stage tree can name a command. `commands::apps`' test greps the
  serialized document for all three.
- **`TryExec` is checked only when it is absolute.** The planned `aoide-apps` unit's
  `PATH` is its `path` list, not the session's, so looking up a relative
  `TryExec` there would drop kitty, nvim and every other app that carries one
  from the launcher, and `strx apps list` in a terminal would disagree with
  the unit on identical inputs.
- **`xdg::icon_theme`'s size rule is Qt's distance model, measured, not the
  spec's nominal size and not "prefer larger".** Preferring the smallest
  nominal size at or above the request for every subdir kind matched Qt on 84
  of 89 osaka apps and picked a 64/96/128 px file where Qt took the 32 px
  `Threshold` one; the model in the module doc (a `Fixed` size below the
  request ranks last, every other kind ranks by its range distance) matches
  88, and the oracle for it is a Quickshell run against the same data dirs.
  Ties between subdirs keep the first: later-wins fits cache-less probe
  themes (560 of 560) but every real theme ships `icon-theme.cache`, which Qt
  follows, and later-wins mispicks 3 of the 89 real apps.
  Reordering the key or folding the kinds together reopens that regression.
- **`strx clipboard` hands cliphist an id and nothing else.** `delete`
  writes `<id>\t` to `cliphist delete`'s stdin after checking `cliphist list`
  holds it; the history's text is read for its ids only and never reaches a
  message or `data`. Its tests run a builtins-only `cliphist` stand-in on a
  `PATH` holding nothing else, under a scratch `HOME`/`XDG_CACHE_HOME`, so the
  real binary and the real history are unreachable from them; keep it so.
  The thumbnail path is `StrillixClipboard.qml`'s `previewDir`, mirrored, not
  shared: change both together.
- **`strx lock` never reports a lock it did not get, and its tests never
  reach a real locker.** The shell counts only after `ipc call lock secure`
  answers `true`; anything short of that falls through to hyprlock, and a
  hyprlock that exits inside the settle window is a refusal unless one more
  `secure` says the shell holds the lock after all. The shell is never asked
  to lock without `/etc/pam.d/strillix-lock`: a lock nothing can open is the
  one outcome worse than no lock. A stale
  `LockedHint` is cleared only after hyprlock holds the screen: a failed
  hyprlock leaves it standing, because the restarted shell re-locks on it.
  The face is
  decided by the staged rice's OWN manifest entry: never the baseline rice,
  so a rice without a face is a hyprlock rice. The command is run by the
  compositor or a terminal, never as the child of a NoNewPrivileges unit
  (unix_chkpwd). Its tests put builtins-only `quickshell`, `hyprlock`,
  `busctl` and `loginctl` stand-ins on a `PATH` holding nothing else, under a
  scratch `AOIDE_STAGE_DIR`; keep it so — a test that reached the real
  binaries would lock the operator's screen.
- **`apps publish --run` re-resolves every path on every tick and holds no
  watch.** A nix profile swap re-points a chain of symlinks, so an inotify
  watch on a store path never fires again; `fingerprint` re-resolves each
  data dir, `.desktop` file, `settings.ini` and icon-theme input afresh each
  tick instead. It stamps what the `Resolver` reads (`Resolver::inputs`): the
  theme chain's `index.theme` files, the subdirs they list and the loose-icon
  dirs, by directory mtime, so an icon landing after its `.desktop` is seen.
  A new thing `Resolver` reads belongs in `inputs`. `--run` is CLI-only,
  because over another door it would hold the call open forever.

- **Strillix's trees move only through `strx migrate`, and `strillixMigrateRoots`
  is the activation that runs it.** No start-up hook moves anything: any other
  verb leaves `$AOIDE_ROOT` as it found it. `strillixMigrateRoots` runs before
  `writeBoundary`, so the move precedes the QML deploy and every seed. Never add
  a nix or Rust path that writes Strillix's state under `$AOIDE_ROOT`: the run
  trees and Strillix's `state/` trees live under `$STRILLIX_ROOT`.

- **The RICE menu's verbs hold no rice rule, and the planner is the one place
  a mode changes the plan.** `ricedraft` is `RiceDraftAction::from_wire` (the
  ONE gate: `enter` and `drop` need a `safe_session_id`-shaped `name`, `new`
  and `save` REFUSE one — an ignored field is a caller's mistake read as success — and a
  line that fails it is dropped with no reply) → `rice_draft_plan(mode,
  action)` (pure; the unlock step and the Declarative-`save`/`drop` refusals
  live there and nowhere else) → `dispatch_rice_draft` (the sequencer; `new`'s entering
  step takes the `data.name` the save step answered). Never validate the
  draft-name regex here — `strillix-rice` is strillix-only and conduct must not depend
  on it — and never pre-check that a draft exists: `rice mode draft` creates
  one, so an `enter` is enter-or-create and a pre-check would only race it;
  a `drop` of a missing draft or of the draft in force is the CLI's refusal. The
  unlock is a BARE `rice mode stage` (house rule 10), never a declared rice. `drafts_rice` and
  the plan agree on ONE rice per mode: declarative lists `stagingRice` because
  an unlock lands there, and refuses `save` and `drop` because the stage there
  is the declared rice — change one and the other moves with it. `ricemenu` is a
  READ: it answers on its own connection with both children under the one
  `RICE_MENU_TIMEOUT` budget (below the client's 5 s reply timeout), the
  `rice list` data passes through verbatim with `host` and `hostConfig` beside
  it (`hostConfig` from `strillix_rice::paths::host_config`, the resolver `rice declare` uses; this crate calls it rather than respelling it), a child that did not answer is a
  refusal and never an empty list, and a failed `rice list` starts no second
  child. `ricemode` takes `stage` + one argv-token `name` or a bare
  `declarative` (the CLI resolves the declared twin — never an env rice here).
  `ricedeclare` takes one rice-shaped `name` (`rice_name`) and nothing else:
  which rice a host may declare, and the host file it rewrites, are the CLI's
  (`strx rice declare --host`), never checked here. No audit line of the other
  three verbs carries a draft or a rice name; `ricedeclare`'s names the rice
  it declared (`rice_declare_audit`: `ok changed`, `ok unchanged`, `failed`),
  which is why its parse holds the name to the rice shape.

- `workspaceaction` (the bar's bind click, W-P5) is a
  THIRD whitelist that does NOT join that sequencer, and its shape is why:
  its plan is ONE argv (`WorkspaceBinding::plan` — the CLI's own `workspace
  set <ws> <project> [--new]` / `workspace clear <ws>`), and its reply is
  keyed by a workspace id with an optional project beside it, which the
  `ActionSubject` identity pair (one key, one string value) does not fit; a
  one-step plan can have no partial state either. It shares the parts that
  ARE common instead: `run_core_step` (the one mutation-side spawn) and
  `outcome_triple` (the one `--json` envelope read), so CLI answers are read
  in one place and replies are shaped in one place across all three actions, the two core ones included.
  `WorkspaceBinding::from_wire` is the ONE authority for that wire's shape
  and `parse_command`'s only gate call site — SHAPE only, never state: the
  CLI stays the authority on whether a project exists, and a `clear`
  carrying a binding field is refused by name rather than ignored, so a
  mis-shaped click can never read as a successful unbind. Its one resolved
  field is the workspace: an omitted one is the FOCUSED one, read with
  `crate::hypr::focused_workspace` in `dispatch_workspace_action` (never a
  second compositor read), so the forwarded argv always carries an integer —
  `workspace clear` takes an id and has no focused default of its own. A
  host with no adapter is ANSWERED (`reason: "no-compositor"`, message =
  `crate::hypr::NO_COMPOSITOR`, the adapter's own sentence, one authority
  for the text), never dropped: a well-formed click is parked on a reply, so
  even a malformed line that NAMES this verb is ANSWERED with a `bad-request`
  refusal — the rule the core socket's `sessiontrace` holds, one rule for every parked
  caller — while a malformed line that names some OTHER verb is dropped with
  none. The wire takes a
  NEGATIVE workspace id (`as_i64`), matching `SessionRecord.workspace` and
  the CLI's own `workspace_id`.
- **`src/hypr/` is the only compositor reader the desktop has, and core reads none.**
  Core (`aoide-conduct`) reads no window, runs no `hyprctl`, and stamps no owner
  pid. The desktop reports what it sees through the core door, one verb per
  call (`hypr/door.rs`): `session window attach` (the sweep), `session window
  closed` and `session codex sync`. Outside its tests, no module under
  `src/hypr/` calls a conduct graph writer in-process or writes
  `sessions.json`. Compositor reads live in `hypr/`; a new window fact core stores comes in as a gated core verb, called through `door::call`.
  `door::call` sends nothing while aoided's socket does not answer, so a down aoided
  costs no exec and no audit line. A retitle or a move owes core nothing but the
  sweep; an appearance (`openwindow`) owes the codex sync.
- **The terminal list is the desktop's own, and core is not told.** `hypr/terminals.rs`
  writes every shown window of a terminal class (its `TERMINAL_CLASSES`) to
  `$STRILLIX_ROOT/stage/terminals.json` (CONTRACTS.md §4) when the list changes and on
  each reconnect, whether or not aoided runs. The list names no session and reads
  nothing of core's. A row
  field added or changed is a CONTRACTS.md change in the same commit.
- **The desktop model is the desktop's own too.** `hypr/desktop.rs` writes the monitors,
  workspaces and windows the compositor shows to `$STRILLIX_ROOT/stage/desktop.json`
  (CONTRACTS.md §4) from a thread and an event-socket connection of its own: once each
  burst of events ends (10 ms quiet, 50 ms at most) and on each 5 s tick when the model
  changed, and on each reconnect. A failed connect to the event socket leaves the empty
  desktop in the file. The bridge's `desktoprefresh` rebuilds it at once
  (`refresh_desktop`): the thread and the bridge share the model behind one `Mutex`, and
  the thread holds it for one note or one rebuild, never while it waits for an event. It
  reads the compositor through `client.rs` and nothing of core's.
  Urgency comes only from events, so `desktop.rs` keeps the urgent windows itself, each
  mark as long as Hyprland keeps its hint: through an unmap, until the window takes
  focus or is gone. A mark is tied to its window's `stableId`, never to the address
  alone: an address is a pointer a new window can take over once the old one is
  destroyed. `terminals.json` and `desktop.json` are the only files `src/hypr/`
  writes. A field added or changed is a CONTRACTS.md change in the same commit.
- **`window list` keeps every client in hyprctl's order, with no class filter, and no compositor is a refusal, never `[]`.** `window_from_client` drops only a client with no address. A missing compositor (no signature, or a request socket that does not answer) is a `no-compositor` refusal. The reads go through `hypr/`: `window list` through `hyprctl_clients`, and `window watch` through `hypr/watch.rs`'s `follow_window_events`, which connects with `aoide_protocol::local_socket::connect_bounded`. `window.rs` holds `list` with its `Window` struct, field rules and cwd read, and `watch`'s line writer and outcome mapping; none of it uses an `aoide_conduct` type.
- **`window list`'s message names no window title.** dispatch writes `outcome.message` to the audit log on every call and never the data, so the text lines carry address, class and workspace only. A title stays in the `--json` data.
- **`window watch`'s stdout carries only event lines.** An event line is `connected`, `appeared`, `changed` or `closed` (the last three with a `0x`-prefixed `address`), or `lost`. The outcome never reaches stdout: the door sends it to stderr, as for any verb. `lost` is written once for each connection that ends, and never for a connect that failed. With `--json` every stdout line is one object with a `type` and no `status`. Each line is flushed as it is written.
- **`window watch` ends on a refusal or on a signal.** Its refusals are `no-compositor` (no socket path, or a connect that failed) and a failed write: `stdout-closed` for a broken pipe, `stdout-failed` for any other kind. `data.detail` is the OS error for a failed connect and for a failed write; the no-socket refusal has none. It ends at its next write once nothing reads its lines. It ignores SIGPIPE only while it follows, so a reader that leaves is that write error and not a signal; the default is back before the door prints. A reader that leaves therefore ends the watch with `stdout-closed` on stderr and exit 1, not the quiet 141 a printing verb gives: the end is audited, and the door prints every refusal. With stderr on that same closed pipe, the print ends the process by SIGPIPE after the audit line is written. A signal (Ctrl-C, SIGTERM) writes no audit line, as for any verb, since dispatch audits when the verb returns. The backoff is the only deliberate wait, between a `lost` and the next connect; each connect waits at most 2 s, and a reader that stops reading without closing its end holds the watch at its next write. `connected` is the first stdout line. Only the end is audited: there is no start line.

## Extension points

- **A new paint command** adds a `cmd!`/`register` entry in the owning domain
  crate (`rice` or `screen`; `notifications` is conduct's), wired into strillix's
  `commands::all()`.
- **A new desktop verb** is one `Verb` entry in `bridge::VERBS`, its arm in
  `bridge::parse_command`, and its serve function beside the domain module it
  drives. The same commit gives it its entry in `ShellBridge.qml`'s `routes` (and
  in the protocol comment when the verb answers), adds it to the desktop set in
  `tests/quickshell-seam/run.sh`, and adds it to the socket-command list in
  `docs/Aoide-Wiki/concepts/cli/Doors-and-Nodes.md`.
- **A new special-cased command** extends the `special` closure passed to
  `aoide_protocol::door::run` in `run_strillix`.
- **A new reader of desktop entries** (the planned `strx launch`) calls
  `xdg::entry::{find, ids, scan}` and applies the `Exec` field codes and
  argument quoting to `Entry::exec`, the key-file-unescaped value; that
  tokenising stays with the reader that executes.

## Docs update required in the same commit

- This `README.md` when a seam or a dependency changes.
- The golden snapshot in `registry.rs` when the command-path set changes.
- `docs/architecture/PACKAGE-LAYOUT.md`/`CONTRACTS.md §3` when the
  core/strillix split itself shifts.
- `docs/Aoide-Wiki/concepts/cli/Clipboard-Commands.md` and
  `StrillixClipboard.qml`'s header when a `strx clipboard` output shape,
  `data.reason` code or the thumbnail path changes.
- `pkgs/strillix-shell/qml/LockHost.qml`'s header and `slots.md` when `strillix
  lock`'s IPC (`lock`/`secure`) or `lock hint` changes.
- `CONTRACTS.md` §4 (`/stage/apps.json`) and
  `docs/Aoide-Wiki/concepts/cli/Apps-Commands.md` when the `apps.json`
  document, the listing filter or the icon rules change.
- `commands::dialog_qml`'s own module doc, plus every caller's doc
  (`commands::secrets`, `commands::pair`, `aoide-secrets`' `watch.rs`,
  `aoide-client`'s `pair_watch.rs`) when the shared output contract
  (marker line shapes, exit codes) changes — it is duplicated prose across
  a boundary no shared Rust type can enforce (root `AGENTS.md`'s core/paint
  split), so a drift here is silent until a dialog answers wrong.
- `commands::preview_tools`'s own module doc, plus the QML canvas's own
  doc (P7, `pkgs/strillix-shell/qml/WidgetPreview.qml`), when the
  `qs ipc call` argv shape, the element path grammar, or the
  `IpcHandler { target: "preview" }` function signatures change — same
  no-shared-type boundary as the dialog contract above, Rust on one side
  and QML on the other.
- **`component` answers a value, not a void.** `shell.qml`'s
  `IpcHandler { target: "component" }` `act` returns `true` when the verb
  ran and `false` otherwise, and `commands/component.rs` judges the words
  of the answer. A void `act` would look the same whether the item ran
  the verb or not. Change the verb set (`componentVerbs`) in the same
  commit as the bridge's charset (`src/bridge/component.rs`).
- `ShellBridge.qml`'s protocol comment and `docs/Aoide-Wiki/concepts/cli/Doors-and-Nodes.md`'s
  socket-command list, when a desktop verb's wire, reply or audit line changes.
