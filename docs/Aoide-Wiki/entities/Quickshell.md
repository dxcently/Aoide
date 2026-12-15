---
type: entity
created: 2026-07-25
updated: 2026-10-12
tags: [aoide, shell, ui, qml, quickshell]
source: "[[references/AOIDE-HANDOFF]]"
---

# Quickshell

The shell and UI runtime for Aoide, written in QML. It renders the bar
(agent sessions, connection state), the notification popup + ledger, the
launcher, the desktop dock, and the wallpaper layer.

Quickshell reads `stage/theme.json` at runtime, so nearly the full rice —
colors, typography, geometry, shell widgets — hot-reloads during rehearsal
(preview) without a rebuild. GTK/Qt targets require app restarts and are
adopt-only for preview purposes.

Communication discipline: Quickshell reads state files from shellbridge and
issues commands via the unix socket. It never speaks an agent protocol or
MCP directly.

## Implementation

The QML skeleton is shipped in `pkgs/strillix-shell/qml/`. `shell.qml`
(a `ShellRoot`) instantiates four shared singletons — **`ThemeState`**
(watches `stage/theme.json` via a `FileView`, re-binding every surface's
colours in one pass on an atomic replace, the hot-reload), **`ShellBridge`**
(the unix-socket client, the sole outbound channel from QML —
`focusSession(address)` → shellbridge → hyprctl, no MCP/HTTP/shell-exec from
QML), **`StrillixIpc`** (the external-reload IPC target, below), and
**`StagingEngine`** (resolves which rice dresses a slot and where its QML
lives) — plus a plain `QtObject` holding cross-widget session state (the
floating-gadget model, the hover-trace link).

Two surfaces are lane-owned `Item`s wrapped in their own `PanelWindow`, one
per output (a `Variants` delegate over `Quickshell.screens`, so each re-homes
itself after an output blip): **`StrillixWallpaper`** (the background layer,
`WlrLayer.Background`) and the **bar** (`WlrLayer.Top`, exclusive height), whose content is a per-rice
widget loaded through `WidgetSlot` (`slot: "bar"`) rather than a lane
component — the rice owns its own footprint. The dock
([[Gadget-Dock]]) is a `SurfaceSlot` body (`rices/sonata/widgets/dock.qml`)
that owns its PanelWindow and layer; `shell.qml` registers its
`strillix:dock` toggle shortcut. Four more surfaces are **`SurfaceSlot`**-rooted overlays —
`powermenu`, `launcher`, `notifications` (the notification popup) and `switcher`
(the window switcher) — each resolving a rice widget through the same
baseline-fallback chain `WidgetSlot` uses (rice override → sonata, the
shipped baseline every rice falls back to → the anchor's lane-side
`fallback`, which only `switcher` gives: the plain `StrillixSwitcher`), but as a
non-visual `QtObject` sibling instead of
a sized `Item`, since each slot's root IS its own `PanelWindow` rather than
content parented into an existing layout. `RiceSurfaces` hosts one more
`SurfaceSlot` per surface-kind entry the active rice's `strillix.layout`
declares (empty for sonata today, so a no-op). `StrillixClipboard` and
`GrimoireLedger` are lane-owned utility singletons injected into the
launcher slot as extras; `StrillixWallpaperPicker` answers `strillix:wallpaper`
(`SUPER+W`), handing it to the launcher body's `openPictures()` when it has
one and opening its own plain wallpaper picker otherwise.

The repo root carries no `qml/` directory — widget source lives in
`pkgs/strillix-shell/qml/` and each active rice's `widgets/`, and the strillix lane's
`home.activation.strillixDeployQml` rsyncs the built config tree
(`rsync -a --delete --chmod=u+w`) into `$STRILLIX_ROOT/run/qml/` (default
`~/.strillix/run/qml/` — the rice runtime root, outside the git checkout), which
Quickshell reads as its entry point (`quickshell -p
$STRILLIX_ROOT/run/qml/shell.qml`). The deployed tree is self-healing: it is a
deploy target, never a source, and every activation's rsync reasserts the
store's build over it, so a hand edit under `$STRILLIX_ROOT/run/qml/` is lost at
the next switch. A rice is edited in the runtime rices
(`$STRILLIX_ROOT/rices/<rice>`), and a STAGED rice is restored from
there: after the switch the strillix lane's `strillix-rice-reload` unit runs `strillix
reload`, which syncs its widget bodies back into `run/qml/rices/<rice>/`.
`hyprland.lua` is owned by
home-manager's `wayland.windowManager.hyprland`: the compositor lanes write
settings that merge by key, and the shell starts as a systemd user service
(see the session service below), not from the config file.

### IPC hot-reload — closing the dynamic-load gap

`ThemeState`'s `FileView` watch (above) covers exactly one tier:
`stage/theme.json`. Quickshell's own built-in file watcher — the thing that
would otherwise auto-reload on any QML edit — only tracks files reached
through a static `import` statement; every rice/lane widget loads
dynamically via `Qt.createComponent(url)` (`WidgetSlot`/`SurfaceSlot`, see
[[Widget-Maker]]), which that watcher never sees. Lane-owned QML unreachable
by static import sits in the same blind spot — `shell.qml`, `ShellBridge.qml`,
`StagingEngine.qml`, `WidgetSlot.qml`, `SurfaceSlot.qml`. In practice this
meant editing an existing widget body (or any of those lane files) never
rendered until a full `systemctl --user restart strillix-quickshell.service` —
found via live debugging.

`StrillixIpc.qml` closes it: a `Quickshell.Io.IpcHandler` singleton
(`target: "shell"`, one exposed `function reload(): void { Quickshell.reload(false) }`),
instantiated in `shell.qml` alongside `theme`/`bridge`/`stagingEngine`/`shared`
— no properties of its own, wired purely for the side effect. `quickshell ipc
call shell reload` invokes it from outside the process; `strx reload`
(`crates/strillix-rice/src/commands/reload.rs`, `crates/strillix-rice/src/ipc.rs`) shells out to
exactly that call, no-oping to a reported (never fatal) `not-running` status
when `strillix-quickshell.service` isn't up.

`Quickshell.reload(hard: bool)` (`rootwrapper.cpp`'s `reloadGraph()`) is not a
selective "reload what changed" call — it always tears down and rebuilds the
entire scene fresh from `shell.qml`, re-executing every dynamic load along the
way, closer to an in-process restart than a targeted patch. `hard` only
decides whether `PersistentProperties`-marked state survives the rebuild;
this codebase declares none, so `hard:true` and `hard:false` are currently
observably identical — `StrillixIpc.qml` passes `false` to match Quickshell's own
built-in auto-reload-on-static-file-change path (`onWatchedFilesChanged()`
also calls `reload(false)`), not because soft matters yet. One consequence
worth carrying forward: a reload resets *all* non-persistent QML state (tray
open/closed, calendar selection, any in-memory session data) exactly like a
restart does — it's just faster, and skips cycling the systemd unit and
re-registering windows with the compositor.

`strx rice stage` (`crates/strillix-rice/src/commands/rice.rs`) auto-triggers this
after `sync_rice_widgets` reports actually-changed widget files — the
palette/notes tier is already covered by `ThemeState`'s own watch, so a
re-stage with no widget-body changes never reloads. Whether this also closes
the *separate* gap of a brand-new widget file needing a restart to be
discovered at all is unconfirmed — untested against a live instance as of
landing.

### Notification card — three-tier reading order

dunst owns notification delivery — the D-Bus bus name, history, stacking, and
pause levels — but draws nothing (`skip_display` on every rule,
`modules/dendrites/dunst.nix`). Quickshell owns the surface: the `notifications`
popup slot and the dock's `notifications-center` ledger, both drawn from
`stage/notifications.json`. The per-card body
(`rices/sonata/widgets/notifications.qml`, the shipped baseline every rice
falls back to) reads the `Notification` payload into three differentiated
tiers, top to bottom: the **program title** (a box-drawing frame), the
notification's own **title** (bold serif), and the **context** (dimmer,
indented behind a signature hairline). The program title resolves
`desktopEntry` (`.desktop` suffix stripped) → `appName` → `"notice"`, capped
at 28 characters. When a notification's body is empty and its summary is a
`Title: message` join — multi-word head, 6–59 characters, first `": "` — the
summary splits into title and context. The join shape is what
terminal-forwarded OSC-9 notifications produce (kimi emits `ESC ] 9 ;
title: body`; kitty's OSC 9 handler forwards the whole string as the title
with `app_name` set to `kitty`, the forwarder — the real program is not in
the payload). The card never renders a notification's implicit `default`
action (`identifier == "default"`), which spec senders like kitty attach to
every forwarded OSC-9/99 notification as the click-anywhere activation — it
showed up live as an empty outlined button. Real action buttons render as
before, with the laurel standout fill on the first real one. The ledger
line's right-hand ink is a live arrival clock (HH:MM, gold, refreshed every
30s while the card lives), and the urgency word appears only in the bottom
frame label.

## The registry — nine declared, five with a live body

The strillix lane declares nine `owner = "quickshell"` surfaces
(declared across `modules/dendrites/strillix/{bar,launcher,lock,notifications,runtime}.nix`,
`modules/dendrites/greeter.nix` and the wallpaper provider: bar, notifications,
launcher, osd, lockscreen, greeter, wallpaper, agentWidgets, sessionGraph). Five have a
live QML body today: **bar** (rice `bar.qml` via `WidgetSlot`),
**notifications** (dunst as daemon, the `notifications`/`notifications-center` popup and
ledger as the drawn surface), **launcher** (rice
`launcher.qml` via `SurfaceSlot`, below), **wallpaper** (`StrillixWallpaper.qml`),
and **agentWidgets** (the [[Gadget-Dock]], `rices/sonata/widgets/dock.qml`: a left-edge
panel holding four core self-framed gadgets — Conductor, Terminals, Meters,
Power — plus an opt-in claude.ai Usage stele; its fore-edge peeks past the
screen edge at rest, further when a session is `awaiting` and
unacknowledged, and slides fully in on a 6 px hot-edge hover or on `SUPER+G`,
an in-process Hyprland global shortcut `shell.qml` registers
(`strillix:dock`), not a CLI command).

The rest are registry-only or painted only by a rice that ships the face:

- **`osd`** — a stand-down declaration against [[Stylix]]
  (`strillix.surfaces.<name>.owner = "quickshell"` tells Stylix not to theme its
  own equivalent target) with no lane or rice QML implementing the surface.
- **`lockscreen`**, **`greeter`** — painted only by a rice that ships the face
  (`widgets/lockscreen.qml`, `widgets/greeter.qml`). The lock is the shell's
  `LockHost.qml` (one session lock and one PAM conversation, the face inside,
  a plain password field under it), entered by `strx lock`; a rice without a
  face locks with hyprlock. The greeter is the declared rice's face in greetd
  + cage + Quickshell (`GreeterHost.qml`, greetd's IPC for the login); a
  declared rice without one logs in through ly. `pkgs/strillix-shell/qml/slots.md`
  holds both contracts.
- **`sessionGraph`** — declared but has no QML body: the standalone DAG
  overlay this surface once named is no longer part of the QML tree.
  bare `aoide graph`/`--json` and the `aoide conductor` TUI are the DAG's
  renderers today ([[Session-Graph]]).

## Launcher

`rices/sonata/widgets/launcher.qml` is a working, keyboard-driven
app launcher (the rofi replacement), loaded through the `launcher`
`SurfaceSlot`. It is a summoned `PanelWindow` on `WlrLayer.Overlay`
(namespace `strillix-launcher`) that takes an exclusive keyboard grab only
while shown and is an inert zero-cost layer at rest. It enumerates apps
from Quickshell's built-in `DesktopEntries`, filters on a prefix-ranked
case-insensitive substring as you type, navigates with Up/Down + Ctrl+J/K,
launches on Enter/click, dismisses on Escape / scrim-click. It is a
Pantheon pane (`GadgetFrame`, cream Aero glass, `♪` prompt, lowercase
`launcher.summon` callout), colours strictly from `theme`.

Two design decisions worth carrying forward:

- **Trigger is a Hyprland `GlobalShortcut` (`strillix:launcher`), registered
  in-process** — the compositor binds `SUPER+SPACE` to it with
  `hl.dsp.global("strillix:launcher")`. `ShellBridge` is outbound-only, so an
  in-process global shortcut is the cleanest inbound trigger — no new `aoided`
  command, no inbound socket.
- **Launch is `DesktopEntry.execute()`** — the same Quickshell-native side-effect
  idiom the shell already uses (`StrillixWallpaperPicker.qml` →
  `execDetached`). Routing app-launch through `aoided` per house rule #6 has
  no such command today; flagged, not silently baked. See
  [[DEV]].

The compositor lane also adds `strillix-launcher` to the blur / `ignore_alpha` /
hyprglass namespaces so the pane frosts like the bar and dock. Both the keybind
and the blur rules are baked into `hyprland.lua`, so the launcher needs a gated
`switch` to land live (the QML rsyncs into `$STRILLIX_ROOT/run/qml/` the same way).

## Session service & resilience

The shell surface is started by the **`strillix-quickshell`** systemd *user*
service, defined in `modules/dendrites/quickshell/system.nix`. The service is
the session-assembly seam: it orders after `graphical-session.target` (so
Quickshell inherits a valid Wayland env), logs to journald (`journalctl
--user -u strillix-quickshell`), and respawns on any exit, a clean one included. Three layers keep one
bad load from bringing the desktop down for good:

- `ConditionPathExists = <shellQmlEntry>` — if the QML entry hasn't landed, the
  unit *declines to start* rather than crash-looping. **But this checks
  existence, not validity.**
- `Restart = "always"` / `RestartSec = 3` — a crash or a clean exit respawns
  the whole shell instead of leaving the desktop bare until next login.
  `systemctl --user stop` is never fought.
- `StartLimitIntervalSec = 60` / `StartLimitBurst = 5` — the
  backstop for the gap the `ConditionPathExists` guard can't cover: a
  `shell.qml` that *exists but won't load* (a QML parse error, or an `ExecStart`
  aimed elsewhere by a stray drop-in) exits 255 every respawn, so without a
  limit `Restart=always` thrashes forever. After 5 starts inside 60s
  systemd parks the unit `failed`. Five tries still absorbs a transient failure
  (e.g. Wayland not ready yet).

The unit also records how it ended. `-v` copies quickshell's INFO lines, the
level of its lifecycle lines (`Exiting due to IPC request.`), into the journal;
its own `log.qslog` under `$XDG_RUNTIME_DIR/quickshell/` holds them too but
does not survive a reboot. `ExecStopPost` writes one journal line on every
ending, a stop job included: `strillix-quickshell ended: result=<$SERVICE_RESULT>
code=<$EXIT_CODE> status=<$EXIT_STATUS>`. Quickshell installs no SIGTERM
handler and systemd counts TERM as a clean stop, so `code=exited status=0` is
quickshell leaving on its own, and `code=killed status=TERM` is either a stop
job or a `kill` from outside: systemd's own `Stopping`/`Stopped` lines beside it
mean a stop job, and their absence means an outside signal.

None of the three catch the placeholder-screen lockup: after a transient
output blip, Qt's wayland QPA backend can fall onto an internal placeholder
screen and never reattach even once the real output returns. The process
stays `active` — no crash, no exit — so systemd has nothing to restart on,
and the desktop (bar/dock/wallpaper/notifications) sits bare until something
restarts the unit. `Quickshell.screens` is populated below QML by
`QGuiApplication`'s wayland platform plugin, so no in-process
`Quickshell.reload()`/`onScreensChanged` handler can reach or reset that
wedged QPA state — only a full process re-exec does, which is what the
watchdog below provides. That is the one case a restart is for: a surface
bound to `Quickshell.screens` or to the focused monitor re-homes by itself
when the screen list comes back, and only an unbound singleton stays lost.

**`strillix-quickshell-healthcheck.timer`**
(`modules/dendrites/strillix/runtime.nix`, gated on `strillix.enable`) is
the live watchdog: a oneshot `systemd.user.service` running `strx quickshell
healthcheck` (`pkgs/aoide/crates/strillix-rice/src/health.rs`, [[Meta-and-Upkeep]])
20s after the session comes up and every 15s thereafter.
**`home.activation.strillixVerifyRice`** runs the same check again, 5s after
every rebuild's `strillixRestartRice` bounce, so a `switch` reports which of
the two happened — painted, or dropped straight back into the lockup its
own restart was meant to clear — instead of finishing green over a bare
desktop.

The check asks two independent signals, in order, and they answer different
questions. `hyprctl layers -j` is compared against what the active rice
DECLARED should be painted — `strillix.layout.surfaces`, published by the
lane's build as `run/qml/rices/surfaces.json` (CONTRACTS.md §5): each
declared `strillix-<slot>` namespace must be mapped on every enabled output
when it is `perMonitor`, and at least once otherwise. A declared surface
that is missing is the user-visible failure, true right now, and it decides
health on its own. The journal (`There are no outputs - creating placeholder
screen`, Qt's own line, read since the unit's own `ActiveEnterTimestamp` so
a recovered occurrence can never re-trigger after a restart moves that
timestamp forward) names a mechanism, and only one, so it decides whether
the watchdog may act rather than whether anything is wrong. A shortfall with
that line is the placeholder lockup and is restarted; a shortfall without it
is reported as `blank` and left alone, since a restart is only known to undo
the placeholder screen. Asking the journal first would let an unrecognized
mechanism report a bare desktop as healthy, which is how a pre-QML deadlock
in the `QApplication` constructor — emitting no QPA line at all — once sat
unreported for 22 minutes on two hosts.

The expectation is declared, never hardcoded, because the same watchdog
runs on a host where waybar owns the bar: expecting `strillix-bar` there would
restart a healthy desktop every fifteen minutes forever. A host whose rice
declares nothing, or whose lane has not yet published the file, falls back
to the bare total — zero `strillix-*` surfaces anywhere is the blank desktop —
which is what the check was before surfaces went per-output. A total cannot
see a partial loss: the per-screen wallpaper (a `Variants` delegate over
`Quickshell.screens`) re-homes itself after an output blip while a singleton
window bound to the dead output does not, and one surviving surface kept the
count nonzero for hours on osaka. The bar is now a `Variants` delegate too,
and the dock follows the focused monitor.

A failed or unparsable `hyprctl` call reads as unconfirmed, never as a
shortfall; that guard is load-bearing, since the surface check is asked
first. `perMonitor` counts DISTINCT outputs, not surfaces, so two copies on
one head never satisfy a two-head expectation. Hyprland's synthesized
`FALLBACK` output is excluded on both sides, and with zero real outputs the
check stands down entirely: there is nothing to paint on, a restart would
only reproduce the placeholder state, and the delegates re-home on their
own when a head returns.

Recovery runs on a retry ladder: minimum gaps of 0s, 15s, 60s, 300s indexed
by how many restarts already sit in the last hour, settling on a 900s floor
it repeats indefinitely — a floor, never a stop, so a genuinely flapping
output is never abandoned. An hour of quiet
resets the ladder to its bottom rung. A notification fires once, only when
the ladder reaches its floor, reporting the output connection as suspect.
The journal carries the authoritative record of what happened: dunst is
configured `skip_display` and only forwards to the notifications ledger, which the
stuck shell itself draws, so the notification cannot render while the
failure it describes is still live. `StrillixIpc.qml` logs every
`Quickshell.screens` change (`onScreensChanged`) to the journal as a further
breadcrumb — the screen list collapsing at the moment of the lockup, not a
fix; no QML-side fix is possible for the reason above.

**The wallpaper engine *is* this shell.** The wallpaper is a
`wlr-layer-shell` `Background` surface (`StrillixWallpaper.qml` inside `shell.qml`),
the sole live painter (Stylix's `hyprpaper` is force-disabled via the
`strillix.surfaces.wallpaper` owner registry; no `swww`/`swaybg`/`mpvpaper`
elsewhere). So a shell crash takes the wallpaper *and* the bar/dock/gadgets with
it in one stroke — they are one process, not four. The wallpaper's own
source-of-truth is the live-watched `stage/wallpaper.json` (written by `strx rice
stage` when the rice's wallpaper derives or, for a direct hot-swap, `strx wallpaper set
<path-or-name>`; it carries the rice it was staged for, so a wallpaper for another
rice is ignored, and its `"pick": true` marks the user's own choice, which the
shell refuses to draw the rice's live board over, and its `"tile": true` repeats
a picked still at 1:1 instead of cropping it), falling back to the baked `STRILLIX_WALLPAPER` env store path so the
background survives reboots/rebuilds even though `stage/` is ephemeral. Swap is a
hard cut — no crossfade.

**Operating rule — never override `ExecStart` to a worktree.** For live QML
iteration run a *separate* foreground instance (`qs -p <worktree>/shell.qml`);
do **not** hijack the service's `ExecStart` with a systemd drop-in. A drop-in
that pins `ExecStart` to a worktree path defeats `ConditionPathExists` (which
watches only the baked path) once the worktree path is gone, crash-looping
the shell — no bar, no dock, no wallpaper. See
[[DEV]].

## Related

- [[Desktop-Architecture]]
- [[Session-Graph]]
- [[Gadget-Dock]]
- [[shellbridge]]
- [[Self-Ricing]]
- [[theme]]
- [[Codebase]]
- [[Hyprland]]
- [[Widget-Bridge-Contract]]
- [[Meta-and-Upkeep]]
