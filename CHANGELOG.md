# Changelog

## Unreleased

### The wiki knows the channel server

- Two pages: `concepts/orchestration/Channels.md` (channels, members, people and agents, the three levels, the doors, the limits, the page) and `concepts/cli/Channel-Commands.md` (every `aoide channel` command). `Doors-and-Nodes.md` adds `mcp serve --http`, `mcp token add/list/remove` and `mcp person set`; the CLI hub, Lexicon, Overview, Codebase, Package-Layout and the index link them.
- A sweep fixed statements the repository contradicts in 24 pages: the bridge is two sockets, tier 3 is the loopback HTTP door serving only the channel commands, SCHEMA calls the repo two products, Package-Layout lists the 16 crates by package name, the hooks path is under `$AOIDE_ROOT/state/`, and retired QML names and stale counts are gone.

### The tty1 login starts Hyprland through start-hyprland

- The bash dendrite's login profile runs `exec start-hyprland` on tty1 instead of `exec Hyprland`. The session wrapper that ly and greetd run sources `~/.profile` before the session's own command, so a tty1 login ran that bare `Hyprland`: Hyprland 0.56 showed a red notice at each start that it was started without `start-hyprland`, and it ran without that launcher's watchdog.
- Under `start-hyprland`, a Hyprland that crashes after it has started comes back in safe mode, locked again if the screen was locked, with a dialog that offers to load the config. Before, a crash ended the session. A Hyprland that fails while starting still ends the session.
- The profile still runs ahead of the display manager's own session, so which session a login starts does not change.

### A check keeps the rices and the shell off the compositor

- A new flake check, `compositor-reads` (`lib/checks.nix`, Check 16), scans every rice's QML and JS outside its `design/`, and the shell's `pkgs/strillix-shell/qml/`. It fails a line that names Quickshell's `Hyprland` singleton (a property, an event, an alias, a qualified name), `HyprlandToplevel` or `ToplevelManager` (the windows Quickshell lists without the singleton), or `hyprctl`; full-line comments, imports, `HyprlandFocusGrab` and `GlobalShortcut` pass.
- Two reads are named exceptions in `tests/compositor-reads/scan.pl`: barcarolle's bar peek takes a window's capture handle from the singleton, and barcarolle's launcher lists the key binds with `hyprctl binds -j`. An exception allows one line, and an exception whose line is gone fails the check as well, so none outlives its read.
- The widget contract's rule 1 (`Widget-Bridge-Contract.md`) states the rule: the desktop is `desktop.json`, a click on it goes through the bridge, and no widget reads the singleton, its events or the windows Quickshell lists without it.

### Barcarolle's widgets read the desktop model

- Barcarolle's bar, dock, notifications, launcher, Shut Down dialog and lock face read `$STRILLIX_ROOT/stage/desktop.json`, through one helper (`widgets/Desktop.qml`), instead of Quickshell's Hyprland module: the bar's workspace buttons, drawers and peek, the focused monitor each surface opens on, a summons balloon's workspace and the lock's keyboard layout. Their clicks go through the desktop bridge: a workspace button and the dock's workspace headers through `focusworkspace`, a special drawer through `togglespecial`, and `+` through `focusmonitor` and `focusworkspace`; opening the peek asks for `desktoprefresh`.
- A named workspace's drawer focuses its workspace and lights while that workspace shows. It toggled a special workspace of the same name instead, which Hyprland created empty, and it never lit.
- The peek still captures each window through Quickshell's Hyprland module, the one holder of a window's capture handle, and finds the window there by its `desktop.json` address. Besides that, barcarolle uses only the module's focus grab and global shortcuts.
- The lock face's keyboard badge shows the main keyboard's layout once `desktop.json` has loaded; before that, or without the file, it shows the first layout in `XKB_DEFAULT_LAYOUT`. It showed that first layout until Hyprland's first `activelayout` event, then the layout of whichever keyboard had switched.

### Cadenza's bar and dock read the desktop model

- Cadenza's bar takes its jacks' live workspaces and its window title from `$STRILLIX_ROOT/stage/desktop.json` instead of Quickshell's Hyprland module, and its dock follows the monitor that file names as focused; a jack's click focuses its workspace through the desktop bridge's `focusworkspace`.
- The bar draws ties, project labels, lamps and the working pulse's session-to-jack join from core's `graph.json` `workspaces`/`ties`/`activeAt` only. It no longer derives them from windows and `hooks.json`: Strillix's window sweep already tells core the workspace of each session that has a window, and core's `activeAt` is already the latest hook stamp, so the derivation repeated core. A session core has not placed on a workspace lights no jack.

### Sonata's bar and dock read the desktop model

- Sonata's bar takes its workspace notes and window title from `$STRILLIX_ROOT/stage/desktop.json` instead of Quickshell's Hyprland module, and its dock follows the monitor that file names as focused; a note's click focuses its workspace through the desktop bridge's `focusworkspace`. Quickshell gave a special or named workspace the id -1, the bar's own "nothing hovered" value, so the first such note wore the hover ring at rest. The desktop model gives it no id, so it rests in workspace 1's hue, and a named one, or a special one other than magic and scratch, shows `♩` where it showed nothing.
- The magic and scratch marks, on the bar's notes and on the terminals widget's workspace tag, go only to special workspaces: a regular workspace whose name contains `magic` or `scratch` no longer wears one.

### The shell no longer ships the dock gadgets

- The shell (`pkgs/strillix-shell`) no longer ships `ConductorGadget.qml`, `TerminalsGadget.qml`, `MetersGadget.qml`, `PowerVitalsGadget.qml` or `UsageGadget.qml`. No rice in the tree instantiated them: sonata's `conductor`, `terminals`, `meters`, `power` and `usage` widgets are their ports.

### The window switcher and sonata's terminals read the desktop model

- The plain window switcher (`StrillixSwitcher.qml`, the `switcher` slot's body in every rice that ships none of its own) lists the windows of `$STRILLIX_ROOT/stage/desktop.json` instead of reading Hyprland through Quickshell: every window except those on a special workspace, the focused workspace's first, each group in focus order. Opening it asks the bridge to rebuild the desktop model (`desktoprefresh`). A window on a named workspace is now listed too: the switcher left out every window whose workspace id was negative, as a named workspace's is.
- Sonata's terminals widget takes a terminal's special-workspace mark from the desktop model: the key of the workspace the row's window sits on, found by the window's address. Under Hyprland 0.57 neither the session roster nor Strillix's terminal list has a number for a window on a special workspace, and the widget's lookup by number met the id -1 that Quickshell gives every workspace that is not numbered, so a row could show another workspace's mark.

### Widgets move the desktop through the bridge

- The desktop bridge (`strillix shellbridge --run`) serves four more fire-and-forget verbs, so a widget moves the desktop with no compositor connection of its own: `focusworkspace` switches to a workspace by its `stage/desktop.json` key, and a `special:` key opens that special workspace; `focusmonitor` moves focus to a monitor by name; `togglespecial` shows a special workspace on the focused monitor, or hides it when it shows there; and `desktoprefresh` rebuilds `stage/desktop.json` at once. ShellBridge.qml routes each and has a helper for each (`focusWorkspace`, `focusMonitor`, `toggleSpecial`, `refreshDesktop`). The jumps are audited in `$STRILLIX_ROOT/log` as the window and session jumps are.
- Each of the three new jumps is one Lua dispatch on Hyprland's request socket, with no `hyprctl` process, and so is the workspace a session jump falls back to while the session's window is not known. That fallback now takes only a numbered workspace.

### Strillix publishes the desktop

- `strillix shellbridge --run` keeps `$STRILLIX_ROOT/stage/desktop.json` (CONTRACTS.md §4): the monitors, workspaces and windows the compositor shows, which of them has focus, which workspaces hold an urgent window, and the keyboard layout. A thread of its own follows the compositor's event socket and rebuilds the file from five requests once a burst of events has been quiet for 10 ms, 50 ms after its first event at the latest, and every 5 s; the file is written when it changed and on each reconnect, and a failed connect leaves the empty desktop in it. An urgent mark lasts as long as Hyprland's own hint: through an unmap, until the window takes focus or is gone. A widget can read the desktop there with no compositor connection of its own; no rice reads it yet.

### Strillix's compositor calls reach Hyprland 0.57

- Hyprland 0.57 runs `hyprctl dispatch <text>` as the Lua call `hl.dispatch(<text>)`, so every dispatch Strillix still spelled the hyprlang way was answered with an error and did nothing: the power menu's Lock and Logout, a widget's `component` call through the bridge, the session and window jumps and their workspace fallback, `strx preview`'s window placement and `screen point restore`'s cursor warp. Each now dispatches an `hl.dsp` call (`exec_cmd`, `exit`, `focus`, `window.float`/`resize`/`move`/`center`, `cursor.move`), and `screen point restore` reports the error text Hyprland gives.
- `strx preview` centres the canvas by its address when it cannot read the focused monitor; it used to centre the focused window, which is the terminal that launched it.

### Live stages reach Hyprland 0.57

- Hyprland 0.57 has no `keyword` request, and `hyprctl --batch` exits 0 whatever its requests answer, so on 0.57 a live stage (`rice stage`, `rice mode stage` and `declarative`, `rice back`, `strx reload`) put the host's bake back and then set nothing — no rice's gaps, border colours, rounding, blur or glass reached the compositor — while its envelope said `applied`. A stage now sets the rice's options through one `hyprctl eval` of `hl.config` after the reload, with hyprglass's two enable keys behind the guard the bake uses (`if hl.plugin.hyprglass then … end`), and a call counts as applied only when hyprctl exits 0 and the compositor answers `ok`. A loaded hyprglass that refuses its own keys now reports the stage as `best-effort: hyprctl reported an error`, where the old glass batch had its own line; the borders, gaps and blur still apply, since they are set first.
- `strx theme emit hyprctl` prints one `hyprctl eval` line that sets both border colours through `hl.config`, in place of the two `hyprctl keyword` lines Hyprland 0.57 does not know.

### A hung lock conversation starts again

- Quickshell runs the lock's PAM conversation in a fork of the shell with no exec, and that child can hang after an answer. The lock's VM test caught it once, after a refused password: the lock waited for a result that never came, with the floor's field disabled and a face's answers going nowhere, so nothing on the lock screen could open the session. A conversation that says nothing for 15 s after an answer is now killed and started again, and the face is told to try again. A second such cut with no result in between hands the lock to hyprlock, as a conversation that cannot start again already does, so a backend that always stays silent longer than that, such as an unreachable directory server or a fail delay over 15 s, ends up on hyprlock rather than cut forever. Any PAM message stops the clock; a hang before the first prompt, or after a later message, is not caught.

### The compositor writes hyprland.lua

- Hyprland 0.57 reads only `hyprland.lua`, and the compositor lanes wrote `hyprland.conf`, so a session started on Hyprland's stock config: none of the lanes' binds, look, layer rules or monitors applied, `hyprland-session.target` never started, and with it neither did Quickshell. The look (`compositor`), the behaviour (`hyprland`) and the `screenshot` binds now write home-manager's `wayland.windowManager.hyprland.settings` with `configType = "lua"`; the writers merge by key instead of concatenating in a set order, and the one raw-Lua block left is hyprglass's own config.
- `strillix.hyprland.monitors` takes Hyprland's `hl.monitor` tables instead of `monitor =` strings, one call per entry: `"HDMI-A-1,1920x1080@60,0x0,1,transform,3"` becomes `{ output = "HDMI-A-1"; mode = "1920x1080@60"; position = "0x0"; scale = "1"; transform = 3; }`. A host that still sets a string fails evaluation until it converts.
- hyprglass is configured through its Lua API, `hl.plugin.hyprglass.config` and `.layer`, on the same three namespaces plus any declared widget that asks for blur; its two enable keys still follow `geometry.blurEnabled`. hyprglass 1.2 replaces Hyprland's blur wherever it glasses, on those layers and on translucent windows, instead of drawing over it, so Hyprland's blur, at a rice's blur size and passes, shows on those surfaces only when the plugin is not loaded. The lane's fixed `light` glass opacity is gone: hyprglass 1.2 applies it only to a window it resolves as light, and here none is (its default theme is dark, and nothing in this tree tags a window `hyprglass_theme_light`); the glass namespaces never take it, since their `glass` preset sets its own opacity.
- Stylix's Hyprland target writes the two window border colours as well; the look's colours win (the rice's `window.border` and `window.borderInactive`, or their palette fallbacks).
- A host that ran Hyprland 0.57 before this update holds the stock `~/.config/hypr/hyprland.lua` Hyprland wrote when it found none. Home-manager moves it aside to `hyprland.lua.backup` at the switch (habit sets `backupFileExtension`), and the backup can be deleted. If an older `hyprland.lua.backup` already holds that name, home-manager refuses the switch unless its `overwriteBackup` option is on, so delete the older backup first. On a host whose home-manager sets no backup extension, delete `hyprland.lua` itself before switching.
- Home Manager and Stylix track current master. Home Manager declares 27.05, the release nixpkgs carries, so its version warning is gone; Stylix still declares 26.11, so a host warns that Stylix differs from both NixOS and Home Manager until Stylix moves.

### barcarolle's scratchpad drawers list only their own windows

- Each scratchpad drawer in barcarolle's bar lists only the windows on its own special workspace. Hyprland 0.57 sends a workspace id over IPC only for a numbered workspace, and Quickshell 9b0f339 gives every other workspace the id -1, so the bar, which matched a window to its workspace by id, listed every scratchpad window in every drawer. It matches the workspace object now, which Quickshell resolves by name.

### A rice carries no Hyprland file

- Hyprland 0.57 reads its config as Lua, so the rice's hyprlang seam is gone: the `strillix` renderer dendrite and its `rice.hyprland` options (`conf`, `settings`, `host`, `hostConf`), the `source` line it added to `hyprland.conf`, the `~/.local/state/strillix/rice.conf` link a stage repointed at a staged rice's file, and the staging engine's empty stand-in for a rice with none. A rice's binds, layout and animations are the host's (`dendrites/compositor/hyprland`); its gaps, rounding, borders, blur and colours stay the theme's. Every shipped rice's `hyprland.conf` held comments only.
- CONTRACTS.md §5 is v3: a rice carries no `hyprland.conf`, and neither a shipped rice's body nor the one `strx rice compose` writes has a `home` half. `checks.rice-shape` refuses a rice that still carries a `hyprland.conf`, and a rice module that writes any `wayland.windowManager.hyprland` key; its theme-key lint of `hyprland.conf` goes, and the old-name scan reads no `.conf` file. `rices/update-playbook.md` has the migration.
- At the switch, `strx rice refresh` deletes a built-in rice's machine `hyprland.conf` where the machine has not changed it since refresh last recorded it; any other copy stays, read by nothing. The dress that `strx rice list` and `strx rice declare --host` compare against the shipped copy no longer counts the file. Nothing reads or writes `~/.local/state/strillix/rice.conf`, `$STRILLIX_ROOT/declared/rice.conf` or `$STRILLIX_ROOT/stage/empty-hyprland.conf` any more; delete them by hand.
- `strillix.enable` keeps its owner with no catalogue line: `mkFact` takes the file the catalogue names, or `modules/dendrites/<name>/` where it names none.
- A venue whose rices carry a `hyprland.conf` or a `home` half, as dxflake's do, deletes them in the same update that brings this in. A host that set `rice.hyprland.host` or `hostConf` moves those lines into its own compositor config. A host that selects the `strillix` dendrite (`habit.dendrites.strillix.enable`), as dxflake's chiyo, osaka and yomi do, drops that line in the same update: the name is gone, so the selection fails to evaluate, and the desktop still arrives through the rice's component providers.

### A rice's layer namespaces, shortcuts and variables are named strillix

- The layer-shell surfaces are `strillix-<slot>`: `strillix-bar`, `strillix-dock`, `strillix-launcher`, `strillix-powermenu`, `strillix-wallpaper` and the rest, and a declared widget with no `namespace` gets `strillix-<slot>`. The compositor's blur and glass rules, `surfaces.json` and the healthcheck match the new names.
- Global shortcuts register under the appid `strillix`: `strillix:launcher`, `strillix:clipboard`, `strillix:powermenu`, `strillix:dock`, `strillix:calendar`, `strillix:switcher` and `strillix:wallpaper`. A bind calls `global, strillix:<name>`, and a rice's declared `shortcut` is `strillix:<name>`.
- The shell reads the baked wallpaper from `STRILLIX_WALLPAPER`, and barcarolle's rig variables are `STRILLIX_RIG_PEEK` and `STRILLIX_RIG_BATTERY`; nothing sets them, so a hand-set export takes the new names too. The shell's `StrillixClipboard`, `StrillixWallpaper` and `StrillixWallpaperPicker` types follow; no rice creates them, and the launcher's `clipboard` extra is the same object.
- CONTRACTS.md §5 is v2. `checks.rice-shape` refuses a rice whose `.qml`, `.js`, `.nix`, `.json` or `.conf` files, outside any `design/` folder, spell one of these namespaces, shortcuts or variables the old way, where a surface sets a namespace, a layer rule matches one or hyprglass lists one. An old type name is left to QML, which refuses it when the widget loads. `rices/update-playbook.md` has the migration.
- Nothing answers to the old names. After the switch, a machine copy of a rice still spelled `aoide` loses its keys and its glass, and a widget of it that reads the baked wallpaper gets none: no bind calls its shortcuts, no rule matches its surfaces, and `AOIDE_WALLPAPER` is unset; a rig variable set by its new name does not reach it either. The healthcheck may call that desktop `blank`, and does not restart the shell for it. The switch's `rice refresh` updates a built-in rice's files where the machine has not changed them since refresh last wrote them; any other file of it, and every file of a rice that is not built in, takes the new names by hand, then `strx rice mode stage <rice>` stages it again.
- A venue that binds the shortcuts or lists the namespaces itself, as dxflake's keybinds and glass do, changes them in the same update that brings this in.

### Strillix's log prefixes, internal names and messages are named strillix

- Strillix's log lines begin `[strillix/<part>]`: the shell's `greeter`, `lockhost`, `ricegadgets`, `ricesurfaces`, `shell`, `stagingengine`, `surfaceslot`, `theme`, `widgetpreview` and `widgetslot`, the healthcheck's `quickshell-health`, and `strillix shellbridge --run`'s `shellbridge`. The shell's IPC handler logs `[strillix-ipc]`. A journal search for `[aoide/…]` finds core's lines alone, core's own bridge among them as `[aoide/shellbridge]`.
- The icon data override is `STRILLIX_ICON_DATA`; a host that set `AOIDE_ICON_DATA` sets the new name. skwd-wall's step-aside image is `STRILLIX_SKWD_WALL_STANDIN`. Until the next login, a `strx wallpaper` command run from a session older than the switch finds no image, so against a provider without a `clear` verb it cannot step aside, and says so.
- Strillix's notices and messages name it: the healthcheck's desktop notice comes from the app `strillix`, the rice bridge's toasts are titled `Strillix`, the screen and theme commands' usage lines read `usage: strillix …`, and a rice composition's eval errors begin `strillix widget` and `strillix composition`. The paint-facts assertion names the facts it guards: `strillix.enable`, `strillix.quickshell.enable` and `strillix.stylix.enable`.
- Internal names follow: the shell's `StrillixSwitcher` and `StrillixIpc` types, the pairing and secrets dialogs' result lines and temp files, the temp files of rice refresh and host declare, and test names. The widget preview's window is titled `strillix-widget-preview` and its default root is `$XDG_RUNTIME_DIR/strillix-preview`.

### Strillix's units, activation steps and store paths are named strillix

- Strillix's user units are `strillix-quickshell`, with its `strillix-quickshell-healthcheck` service and timer, `strillix-rice-reload`, `strillix-clipboard`, `strillix-nm-applet` and `strillix-obsidian-register`. The switch stops the old shell units and starts the new ones; the clipboard watcher and the tray applet take their new names at the next login, and the Obsidian registration the next time shellbridge starts. A drop-in written for an `aoide-*` unit no longer applies.
- The shell's lock authenticates through the PAM service `strillix-lock`. A host that tunes the lock, for a fingerprint reader or a key, tunes `security.pam.services.strillix-lock`.
- The home activation's steps are `strillixMigrateRoots`, `strillixSeedStage`, `strillixSeedRices`, `strillixDeployQml`, `strillixRestartRice`, `strillixVerifyRice`, `strillixSeedSkwdWallConfig` and `strillixResyncSkwdWall`. An activation entry ordered against one of them names the new step.
- The store paths Strillix builds are named `strillix-*`: the deployed QML tree and its manifest, registry, surfaces and components files, the merged rice book, the greeter's tree, theme, manifest and script, the seeded stage and stage theme, the declared dress, skwd-wall's config and stand-in, stylix's solid wallpaper, and the script dunst hands notifications to. The greeter's log lines begin `strillix-greeter:`, and its cache is `strillix-greeter-cache`.
- Clipboard previews live in `$XDG_CACHE_HOME/strillix-clipboard/previews`. The old `~/.cache/aoide-clipboard` is no longer read and can be deleted. The watcher's sandbox no longer lists the previews directory, which it never writes.
- hyprlock's ten dress variables are `$strillix_lock_*`. A host that writes its own `hyprlock.conf` names the new variables; until it does, its lock draws its own defaults. The switch writes the declared dress again under the new names, and `strillix-rice-reload`, which runs at the switch and at each login, writes the staged one again in staging or draft.

### Strillix's trees leave core's root

- `strx migrate` moves `run/qml`, `run/elements`, `state/skwd-wall`, `state/captures` and `state/pointer-pos.json` from `$AOIDE_ROOT` into `$STRILLIX_ROOT`, merged into a tree the strillix root already holds, and deletes the `$AOIDE_ROOT/song` marker file. The home activation runs it on every switch. An entry the strillix root holds with other bytes stays where it is, is named, and makes the verb exit nonzero; `strx migrate --check` lists what a run would move.
- Everything that reads or writes those trees follows them: the shell unit's config path, `strx reload`, `strx lock`, `strx component`, the staged rice's sync into the live QML tree, `strx quickshell healthcheck`, `strx element seed`, the screen commands and skwd-wall's library. The healthcheck unit no longer carries `AOIDE_ROOT`, and the post-switch health check (`aoideVerifyRice`) follows a configured `strillix.root`.
- The older one-shot moves are gone, with `STRILLIX_MIGRATE` and the start-up check: the rice tree out of `$AOIDE_ROOT/song` and `~/Aoide/song/stage`, `~/.local/state/lyra`, and the renames inside the rice tree (`livery.json`, `cover`, `covers`, `songbook`, `takes` and the stored `song` keys). `strillix` no longer refuses to write while that old state waits; a host that never ran those moves keeps its old files where they are.
- skwd-wall's recorded pick names a path in its old library: on a host that uses skwd-wall, pick the wallpaper again once after the switch.

### Strillix's rice engine names itself

- The warnings of the rice runtime's one-shot move (`strx migrate`, or a start with `STRILLIX_MIGRATE=1`) that began `aoide: ` now begin `strillix: `.
- strillix-rice's Cargo description, README and crate docs call it Strillix's ricing/design engine, and the wiki's Self-Ricing and Stylix pages name Strillix where they named Aoide.

### kitty runs a plain shell

- kitty runs the user's shell itself, no longer under `aoide conduct`: the `aoide-shell` wrapper and its `AOIDE_NO_CONDUCT` escape hatch are gone. A terminal kitty opens is in Strillix's terminal list, and core keeps no session for it. An agent started there is tracked by its hooks and answers approvals, but `aoide send` refuses it: it has no control socket to type into. A session Aoide opens (`aoide spawn`, `aoide conduct`) is conductable as before.
- A kitty window no agent runs in is a bare terminal row in sonata's, cadenza's and barcarolle's terminal views, with kitty's own working directory and no live command: the wrap was what reported the shell's working directory and running command. A window an agent runs in shows that agent's session, as before.

### cadenza's project-tab rails focus on a click

- A click on an agent or a terminal in the rails of cadenza's project tabs focuses its window. The board's click handler was named `focus`, the name of Qt's final `Item.focus` property, so Qt 6.11 dropped the handler and the click did nothing.

### Strillix keeps the terminal list

- The desktop's window listener writes every terminal window the compositor shows to `$STRILLIX_ROOT/stage/terminals.json` when the list changes and on each reconnect to the compositor, whether or not aoided runs. A terminal is a shown window of a terminal class: kitty, foot, alacritty, wezterm, ghostty and the rest. The file names no session: a reader finds the sessions in a terminal in `sessions.json`, by `windowAddress`.
- The listener no longer sends the list to core with `aoide session window roster`, so core makes no `win:*` record for a new terminal. The `win:*` records already there go as their windows close.
- sonata's TERMINALS, cadenza's board and barcarolle's agents dock read the list, so a terminal no session runs in keeps its row, and a click on that row focuses its window. The row has no petname, session ID or session menu. sonata and cadenza head it `shell` and barcarolle `shell · <window title>`; cadenza files it under the project its cwd falls in. A terminal a session runs in shows that session, as before.
- barcarolle's dock footer counts sessions only, so a terminal no session runs in no longer counts there.

### The RICE menu marks the staged rice only while it is on screen

- barcarolle's, cadenza's and sonata's RICE menus mark a rice as staged now only while the stage shows it, not just while `stage/mode.json` names it. When the reload that brings a staged rice back after a login or a switch failed, the declared rice was on screen but the menu still marked the staged rice, and a click on a marked row only closes the menu, so the staged rice's own row could not even try the stage again. Now no rice is marked then, and a click on the staged rice's row tries the stage again; a stage that fails still fails. Nothing on screen says the reload failed.
- cadenza's RICE menu header names the rice on screen, as cadenza's design has it, not the rice `stage/mode.json` names.

### barcarolle loads app and tray icons on the main thread

- barcarolle's bar and launcher load app and tray icons on the GUI thread, not on Qt's image reader thread. All five Quickshell crash reports on record, from two machines, happened inside one of Quickshell's image providers on that thread: three `std::bad_alloc` in the theme icon provider on a laptop after sleep or unlock, and two segfaults on a desktop, one in the same provider and one in the tray's pixmap provider. The crash was not reproduced, so this removes what the crashes share rather than a proven cause.
- Everything the bar draws through its `Icon` component now loads synchronously, the tray's small SVG glyphs included, and the launcher spends a little GUI-thread time on each app icon it hasn't drawn yet. Images that never come from an image provider (wallpapers, pictures, album art, the launcher's thumbnails) still load in the background.

### The battery cell shows its percentage and opens a flyout

- barcarolle's battery cell is a small smoked-glass battery with a glossy fill coloured by charge: green from 50%, yellow from 20% and red below, from the theme's base0B, base0A and base08; the white fill that turned urgent orange below 15% is gone. The rounded percentage sits inside it, dark over the fill and white past it, and the charging bolt sits beside the nub, so it never covers the number. The cell is 38px wide.
- A click on the battery cell opens the battery flyout: the same battery three times larger, then the percentage and the state and time in the power gadget's words (`On battery · 1h23m left`, `Charging · full in 1h23m`, `Fully charged`). The cell shows the hover box and stays lit while its flyout is open, like the other tray cells.
- Under an hour the time reads `45m left` or `full in 45m`, with no `0h`, and under a minute no time shows; barcarolle's power gadget reads the same.
- On a laptop, a notification balloon's tail points at the Action Center flag again, and a summons balloon's at the agents button: both pointed at the battery cell, because the tail offsets assume a bar with no battery. The bar publishes the battery cell's width, and the balloon adds it.

### ground: the neutral host crate

- A new crate, `ground`, holds the host seams that name neither Aoide nor Strillix: the local socket and peer credentials, OS randomness, the stored-command shell, the Windows process table, socket and owner-only policy, the git probes, time formatting, the host name, the runtime root and the SHA-256 and hex helpers. `aoide-protocol` and `aoide-storage` re-export every one at its old path, so no caller changes.
- The pre-image git helpers in `aoide-storage::git` (`hash_object_write`, `hash_object`, `cat_file_blob`, `anchor`) are gone: nothing called them.
- On native Windows the temporary name a `UnixStream::pair` rendezvous binds begins `afunix-`, not `aoide-`.
- The `boundary` check has a third side: a neutral crate may name neither product and may depend on no crate of either side.
- `ground` also holds `aoide-storage`'s write and lock family: the atomic and private writes, the private create and append, the owner-only directory, the migration copy, the registry seed, the lock files, the process probe and acts and their Windows half (`ground::fs`), and the stage reader `load_stage` (`ground::stage`). Each member that creates a directory takes that step as an argument. `aoide-storage` keeps every old name and signature and passes its `state/` guard, so the old paths still work and stay guarded. The six warnings `migrate_dir`, `migrate_file` and `seed_if_absent` print no longer begin `aoide: `.

### Strillix serves no MCP

- `strx mcp serve` is gone, and Strillix serves no MCP.
- MCP is Aoide's door: `aoide mcp serve --stdio`.
- An agent drives Strillix through `strx` in a shell.
- `strx schema --json` shows no `doors` on the commands that used to open MCP.

### nix-independence sees every path crate

- `nix-independence` walks every path crate in core's closure, not only the `aoide-*` lines of `[dependencies]` and `[build-dependencies]`: it reads `[target.<cfg>.dependencies]` tables too, forbids the `crates/strillix-rice`, `crates/screen` and `crates/strillix` directories under any package name, and fails the build, naming the line, on a dependency form it cannot read.

### Core passes clippy

- `cargo clippy --workspace --all-targets --all-features` reports no warning for any core crate, and the `aoide-clippy` flake check holds it there with `-D warnings`; `strillix`, `strillix-rice` and `aoide-screen` are left out by name.

### Core stops moving old stage files

- Core no longer moves conducting stage files from `$STRILLIX_ROOT/stage` (default `~/.strillix/stage`); a host that never ran an aoide from after 2026-08-27 keeps those files there, unread.

### Aoide is Eidolon's front end

- `aoide guide` and the front pages (root AGENTS.md, README.md, the wiki Overview, INSTALL.md) say Aoide is mainly Eidolon's front end, that other harnesses connect to it, drive it and talk through it, and that Strillix is the OS rather than something built on Aoide.

### Window list and watch

- `strx window list` gives the compositor's windows in its own order, with no class filter: address, class and workspace, and with `--json` also title, pid, mapped and cwd. With no compositor it is a refusal (`no-compositor`), never an empty list.
- `strx window watch` follows the compositor's window events: a line for each window that appears, changes or closes, with `connected` and `lost` around each connection to the event socket. It ends with a `no-compositor` refusal once its event socket cannot be connected. It ends at its next write once nothing reads its lines (`stdout-closed`), and any other write error ends it with `stdout-failed`. A refusal goes to stderr in both forms: as text, with its why and fix lines; with `--json`, as the envelope with `data.refusal` (`kind`, `what`, `why`, `fix`) and the reason in `data.reason`. `data.detail` is the OS error for a failed connect and for a failed write; the no-socket refusal and `window list`'s have none. A reader that leaves ends the watch with `stdout-closed` on stderr and exit 1. With `--json` stdout carries only event objects.

### Staging an edited rice, or one not built in, works again

- `strillix rice stage`, `strillix rice back` and `strillix reload` stage a built-in rice whose machine copy differs from the shipped one, and a rice that is not built in when this system has the packages it needs. Otherwise the stage is refused and asks for a rebuild. `rice back` goes through the same gate. Before, the runtime named the shipped generator's argument `rices` where the generator takes `ricesRoot`; nix refused the call, so the stage was refused, and a login or a switch left the bar on the widgets the last activation deployed.
- The `generator-runtime` flake check stages an edited copy of barcarolle with the built `strillix` and the real `nix-instantiate`.

### Thin flakes: `lib.mkFlake`

- A flake builds its machines with `aoide.lib.mkFlake { root = ./.; }`: its own `hosts/`, `modules/default.nix` and `rices/` are read by convention and come back as `nixosConfigurations` and `inventory`, so a consumer's flake needs no host loop of its own.
- `lib/strillix.nix` takes `{ inputs, lib }` and returns `mkFlake`, `ricesRoot`, `nucleusModule`, `homeNucleus` and `standaloneNucleus`. `mkHost`, `hostNames` and the file's `system` and `username` arguments are gone: a caller that imports the file by path passes `system` to `mkFlake`, and `username` through `mkFlake`'s `specialArgs`.
- A host that `mkFlake` builds from a tree other than Strillix's own sets `strillix.hostConfig` itself. It has no default there, and reading it unset fails by name.
- A catalogue line, or the target of an inline provider set, may be `{ byClass = X; }`. X is a NixOS module and a Home Manager module written together, `{ nixos = …; homeManager = …; }`, with at least one of the two and no other key. `mkFlake` renders the marker in the registry before habit reads it, and a flake without habit imports `X.nixos` or `X.homeManager` directly.

### Home half reads the host's own rices book

- The home half reads the rices directory its system half reads: the host's own book when it has one, and Strillix's otherwise. Before, the home half always read Strillix's book, so a host's own rices reached its system half and not its home.

### barcarolle's calendar opens above the clock

- The calendar sat near the top edge of every screen and ran off its right edge, because the clock stored its cell's corner in the bar window's coordinates, not the screen's, and the bar sits at the bottom. Opened from the clock, it now sits above it, its right edge on the clock's right edge and its bottom flush on the bar.

### Battery in the notification area

- barcarolle's notification area shows a battery cell on a laptop, between the Action Center flag and the network icon: the charge as a glyph, urgent orange below 15%, with a bolt while charging. A machine with no battery gets no cell, and the other icons do not move. The cell is not a button: no hover box, and a click does nothing.

### Start menu power rows act directly

- barcarolle's Start menu power rows (Log off, Restart, Shut down) send their power action at once, like Sleep and Hibernate; the separate Shut Down dialog is no longer opened from the Start menu, and the `Shut down…` ellipsis is gone.

### Login screen shows the desktop picture

- The greeter's login screen falls back to the rice's desktop picture (`strillix.theme.wallpaper`) when the face ships no logon picture. barcarolle's `barcarolle-logon.jpg`, with its painted person tile, is removed; the login screen shows `barcarolle-desktop.jpg`.
- `tests/consumer` checks that barcarolle's login-screen tree names the desktop picture and holds no logon picture.

### Bar popups do not blur their transparent regions

- The compositor sets `ignore_alpha 0.05` on the `aoide-bar` layer beside its `blur_popups` rule, so a popup's transparent area no longer renders as a dark blurred block.

### The bridge socket loop lives in aoide-protocol

- The shellbridge socket loop (the accept, the cross-uid floor, the line routing and the drop) moves from `aoide-conduct` to `aoide-protocol::shellbridge`, and peer credentials move to `aoide-protocol::peercred` (one copy, shared with `aoide-secrets`). Core's commands stay in conduct as the core socket's `front` hook. Wire behaviour, reply bytes and audit records are unchanged.

### Desktop socket drops a misrouted sessiontrace

- The desktop socket (`strillix shellbridge --run`) no longer answers a malformed `sessiontrace` line: it is audited `unparseable` and dropped like any line no verb serves. Only aoided's socket answers one, with the `bad-request` refusal.

### Greeter output

- `strillix.greeter.output` picks the monitor the Quickshell login screen shows on (e.g. `"DP-1"`); the other monitors are turned off while it runs. If that monitor is missing or disabled, nothing is turned off and the login screen spans every connected monitor. Unset, the login screen keeps its old choice, the last-connected monitor.

### Split: Aoide is the engine, Strillix is the OS

- Paint options leave `aoide.*` under the same names: `aoide.strillix.{enable,root,home}`,
  `aoide.hostConfig`, `aoide.rice`, `aoide.rices.{builtIn,greeter}`, `aoide.theme.*`,
  `aoide.layout.*`, `aoide.surfaces`, `aoide.components.*`, `aoide.wallpaper.provider`,
  `aoide.quickshell.*` and `aoide.stylix.enable` become `strillix.*`. A hard rename with no alias: a host that sets an old name fails
  eval with an unknown option until it is renamed. `aoide.enable` no longer
  turns Strillix on; `strillix.enable` does, and Strillix runs with `aoide.enable` off.
  A NixOS host whose user also imports `homeModules.nucleus` fails eval naming
  `strillix.runtime.nixos`; `homeModules.nucleus` is for standalone homes, and
  `tests/standalone-home` checks that refusal.
- Two sockets. `aoided` serves `$XDG_RUNTIME_DIR/aoide/shellbridge.sock` for core's
  verbs. `strillix shellbridge --run` serves `$XDG_RUNTIME_DIR/strillix/bridge.sock`
  for the desktop's verbs. `ShellBridge.qml` routes each cmd to one socket.
- The rice event class is gone from the audit log. Rice operations are logged in
  `$STRILLIX_ROOT/log`, not `$AOIDE_ROOT/log`: a tool that reads only the core log
  no longer sees them.
- `aoide rice ...` is an unknown command. The rice commands are `strx rice ...`,
  and advice strings name `strillix rice ...`.
- dxflake's host lines that set the old names break until dxflake renames them in
  its own lane, so dxflake pins a commit from before this change until then.

### Rename: strillix, and the rice runtime leaves `$AOIDE_ROOT`

- The paint binary is `strillix`. `strx` is a symlink to it in the same package.
- Songs are rices (`rices/`), livery is theme, arrangement is layout, cover is
  wallpaper, takes are history, herald is notifications. `aoide herald push`
  is `aoide notifications push`.
- The rice runtime moves from `$AOIDE_ROOT/song/` to `$STRILLIX_ROOT` (default
  `~/.strillix`). `~/.local/state/lyra` becomes `~/.local/state/strillix`.
- habit options are `habit.rice.declared` and `habit.rice.available`, a hard
  rename with no alias. `strx rice declare --host` rewrites the host line.
- Migration: a rebuild moves the old rice state (the activation's
  `aoideMigrateRoots`). By hand, run `strx migrate --check`, then `strx migrate`.
  Until the state settles, `strillix` refuses every verb except `migrate`,
  help and version. Rice state held by both roots, or across homes, is
  refused: nothing moves, and the verb exits nonzero.
  The move also rewrites the names and paths the state files store: `song`
  becomes `rice`, `stagingSong` becomes `stagingRice`, a history entry's `take`,
  `livery` and `cover` become `entry`, `theme` and `wallpaper`, and each path
  that moved is rewritten to where its file now sits. `declared/songbook/`
  becomes `declared/rices/`, and `rices-aside/` is left as it was. A `covers`
  link an older generation placed over the real library, or no `covers` at
  all, is replaced by the `covers.backup` folder it kept, so the wallpapers
  move with the rest. If that repair fails, both stay where they were and the
  next run retries it.

### A host's theme value outranks only that value

- A host's plain write to one `strillix.theme` value now outranks only that
  value. Before, `strillix.theme` was one submodule option, so a host write to
  any single value (`strillix.theme.geometry.terminalOpacity`, say) dropped the
  performed rice's whole theme back to the option defaults.
- A whole-tier write such as `strillix.theme.palette = lib.mkForce { … }` now
  sets only the values it names. `strillix onboard`'s generated `aoide.nix`
  lists the tiers' values but no longer the seven tier entries
  (`strillix.theme`, `.palette`, `.bar`, `.notif`, `.window`, `.geometry`,
  `.fonts`).
- `base16` and `fonts.monospace` stay whole units (a host value replaces the
  rice's whole scheme or face), and `override` stays the host's own tier
  (CONTRACTS.md §5).

### `rice list` reports pending edits and the next rebuild

- `strillix rice list --json` gains a top-level `nextRebuild`: the rice the
  host file's one `habit.rice.declared` line names, when it differs from
  `declared` (null otherwise). Each rice row gains `pending`, true when the
  machine copy's theme, `rice.nix`, `hyprland.conf` or widgets differ from the
  shipped copy or the build ships none, and `nixChanged`, true when `rice.nix`
  is among those. Both are null where the templates dir or a read cannot say.
- The barcarolle, cadenza and sonata rice menus draw them: a readable rice
  whose `pending` is true reads `<rice> · pending`, a dimmed `rice.nix
  changed` row sits under a rice whose `nixChanged` is true, and a dimmed
  `next rebuild: <rice>` row under the declarative row. A bridge that sends
  none of the fields leaves the menus as they were.
