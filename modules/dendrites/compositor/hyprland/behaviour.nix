# modules/dendrites/compositor/hyprland/behaviour.nix — host-invariant
# Hyprland behaviour.
#
# Dendrite shape (CONTRACTS.md §2):
#   - Selection is the switch: no enable flag; a host selects it beside the compositor.
#   - Reads no other module: it reads only its own `strillix.hyprland.*` and
#     writes only the stock home-manager option
#     `wayland.windowManager.hyprland.settings`.
#
# ── The split (why this file exists) ──────────────────────────────────────────
# Hyprland config divides cleanly in two, and the halves change for completely
# different reasons:
#
#   LOOK / SHAPE  → default.nix beside this file (the `hyprland` provider of
#     the `compositor` capability)
#     Anything derived from `strillix.theme`: border colours, gaps, rounding,
#     blur, the strillix-* layer rules, hyprglass, the kitty rounding
#     rules. Re-riced whenever the rice changes. That file also owns the
#     session plumbing (programs.hyprland, the systemd/Wayland env handoff,
#     hyprpolkitagent, xdg.portal).
#
#   BEHAVIOUR     → THIS FILE
#     What you want no matter what the desktop looks like: keybinds, input
#     devices, tiling layout, misc quality-of-life, and behavioural window
#     rules (float/workspace-assignment/idle — as opposed to the *appearance*
#     window rules, which are theme's business and stay in the look).
#     Swapping rices must never disturb any of it.
#
# The look reads `strillix.theme` and is a paint dendrite (CONTRACTS.md §2); this
# module reads no theme and paints nothing, so its own options stay a
# host-facing surface (`strillix.hyprland.*` — monitors, scrollingMonitor) — the
# same shape these binds had in dxflake before the port.
#
# ── Merging inside hyprland.lua ───────────────────────────────────────────────
# Several modules write `wayland.windowManager.hyprland.settings`, and the
# module system merges them by key, so no writer's order matters:
#   the compositor look — general gaps/borders, decoration, layer rules, glass
#   THIS FILE           — input, layout, misc, monitors, binds
#   screenshot dendrite — its own SUPER+S binds
# Two writers share `general` (the look's gaps and borders, this file's
# layout), and the lists (`bind`) concatenate.
#
# Enabling this without the compositor is harmless: home-manager only writes
# hyprland.lua when its own hyprland module is enabled, so the settings below
# are simply never rendered.

{
  config,
  lib,
  ...
}:
let
  cfg = config.strillix.hyprland;

  # One `hl.bind` call: the key combo, then the dispatcher as Lua, then
  # Hyprland's bind flags when there are any.
  bindFlags = flags: keys: dsp: {
    _args = [
      keys
      (lib.generators.mkLuaInline dsp)
    ]
    ++ lib.optional (flags != { }) flags;
  };
  bind = bindFlags { };
  bindRepeating = bindFlags { repeating = true; };
  bindMouse = bindFlags { mouse = true; };
in
{

  # Monitor topology is the one host-SPECIFIC thing this otherwise
  # host-invariant dendrite emits: the module stays invariant, the host
  # supplies the value. Hyprland's own `hl.monitor` tables rather than a
  # structured submodule — the keys are Hyprland's, already documented
  # upstream, and a submodule would only re-spell them with more to keep in
  # sync. Empty list emits nothing, so a host that says nothing keeps
  # Hyprland's own autodetection.
  options.strillix.hyprland.monitors = lib.mkOption {
    type = lib.types.listOf (lib.types.attrsOf lib.types.anything);
    default = [ ];
    example = [
      {
        output = "HDMI-A-1";
        mode = "1920x1080@60";
        position = "0x0";
        scale = "1";
        transform = 3;
      }
    ];
    description = ''
      Hyprland `hl.monitor` tables, verbatim: one call per entry. A
      physically rotated panel needs an explicit `transform` (1 = clockwise,
      3 = counter-clockwise): EDID reports the panel's native landscape
      geometry, so nothing in software can infer how it was mounted.
    '';
  };

  # Hyprland's `general:layout` is GLOBAL — there is no monitor-level layout
  # rule. Per-monitor is expressed as "every workspace bound to that monitor
  # carries layout:<name>", which is what this option generates. Naming a
  # monitor here leaves `general:layout` (dwindle) untouched as the default
  # every other output keeps.
  options.strillix.hyprland.scrollingMonitor = lib.mkOption {
    type = lib.types.nullOr lib.types.str;
    default = null;
    example = "HDMI-A-1";
    description = ''
      Monitor whose workspaces use the scrolling layout (PaperWM-style
      columns, built into Hyprland core since 0.54 — no plugin). Null leaves
      every workspace on the global dwindle default.
    '';
  };

  config = {
    habit.home = {
      wayland.windowManager.hyprland.settings = {
        # ── Aoide behaviour — the hyprland lane ───────────────────────────────
        # Look/shape lives in the compositor lane; everything here survives a
        # re-rice untouched.

        # ── Input devices ─────────────────────────────────────────────────────
        # Ported from dxflake's hyprland dendrite (the user's reference rig) so
        # the two boxes feel identical under the hand. `compose:caps` puts the
        # compose key on caps-lock. accel_profile/force_no_accel disable pointer
        # acceleration outright — a deliberate flat-mouse preference, not a
        # default; tune or drop these two lines freely, nothing else reads them.
        config.input = {
          kb_layout = "us";
          kb_options = "compose:caps";
          follow_mouse = 1;
          sensitivity = 0.8;
          accel_profile = "flat";
          force_no_accel = true;

          touchpad = {
            natural_scroll = true;
            middle_button_emulation = true;
            clickfinger_behavior = true;
          };
        };

        # ── Monitors ──────────────────────────────────────────────────────────
        # Host-supplied (strillix.hyprland.monitors), one hl.monitor call per
        # entry; empty on a host that says nothing, leaving Hyprland's
        # autodetection alone.
        monitor = cfg.monitors;

        # ── Tiling layout ─────────────────────────────────────────────────────
        # `layout` is behaviour, so it lives here — while the sibling
        # general keys the look writes (gaps, border_size, col.*_border) are
        # theme-derived look. Settings merge by key, so both writers share
        # `general`; keep the split by KEY, not by section name.
        config.general.layout = "dwindle";

        # ── Per-monitor scrolling layout ──────────────────────────────────────
        # `general:layout` above stays the global default. Scrolling is scoped
        # to one monitor by binding each workspace to it with `layout` — a
        # WORKSPACE rule, because Hyprland has no monitor-level layout rule.
        # With this rule the workspace's tiled layout is scrolling while
        # `general:layout` still reads dwindle, so another output plugged in
        # later keeps dwindle untouched.
        # Ten workspaces matches the ten SUPER+<n> binds below.
        # `layout_opts.direction = "down"` grows the tape downward rather than
        # rightward — new windows land below instead of beside, which is what
        # suits a portrait panel. It is a WORKSPACE option, so the global
        # `scrolling:direction` (right) is untouched and a landscape monitor
        # keeps the default. Accepted values are left/right/down/up only; the
        # rule accepts any string here and the layout resolves it later, so an
        # invalid value falls back to right without an error.
        workspace_rule = lib.optionals (cfg.scrollingMonitor != null) (
          map (n: {
            workspace = toString n;
            monitor = cfg.scrollingMonitor;
            layout = "scrolling";
            layout_opts.direction = "down";
          }) (lib.range 1 10)
        );

        config.dwindle.preserve_split = true;

        config.master.new_status = "master";

        # ── Misc quality-of-life ──────────────────────────────────────────────
        # force_default_wallpaper = -1 kills Hyprland's built-in wallpaper: the
        # Aoide wallpaper is a quickshell layer surface (StrillixWallpaper.qml) and
        # is the sole painter, so Hyprland must not draw its own underneath.
        #
        # allow_session_lock_restore: a lock client that dies leaves the
        # session LOCKED (Hyprland paints its own lock-dead screen and takes
        # no input to the desktop); this only lets the next client re-take
        # the lock, which is how `strillix lock` recovers a crashed shell lock.
        config.misc = {
          force_default_wallpaper = -1;
          disable_hyprland_logo = true;
          allow_session_lock_restore = true;
        };

        config.ecosystem = {
          no_update_news = true;
          no_donation_nag = true;
        };

        # ── Behavioural window rules ──────────────────────────────────────────
        # The seam for rules that are about BEHAVIOUR — float this dialog, pin
        # that app to a workspace, inhibit idle while fullscreen. Deliberately
        # empty: the rules currently shipped (kitty rounding) are
        # APPEARANCE and correctly live in the compositor lane, and dxflake's
        # rules were workspace assignments for apps Aoide does not ship
        # (vesktop, steam, strawberry), so importing them would bind nothing.
        #
        # Add them here, not in the look — a re-rice must not move a window.
        # One attrset per rule, its match under `match`. Example:
        #   window_rule = [
        #     { match.class = "pavucontrol"; float = true; }
        #     { match.class = "thunderbird"; workspace = "2"; }
        #   ];

        # ── Keybinds ──────────────────────────────────────────────────────────
        bind = [
          # Launcher (Hyprland global shortcut → AoideLauncher.GlobalShortcut
          # toggle). The launcher registers `strillix:launcher` in-process (hyprland-
          # global-shortcuts-v1), so the keypress reaches the running surface
          # directly — no `aoide shell launcher` CLI command (that command is an
          # unimplemented stub) and no inbound socket. `hl.dsp.global` is
          # Hyprland's dispatcher for it, named `<appid>:<name>`.
          (bind "SUPER + SPACE" ''hl.dsp.global("strillix:launcher")'')

          # Wallpaper picker (Hyprland global shortcut → StrillixWallpaperPicker's
          # GlobalShortcut). Registers `strillix:wallpaper` in-process, same
          # global-shortcuts-v1 seam as the launcher. A press opens the launcher
          # body's own Desktop Pictures (`openPictures()`) when the rice's
          # launcher has one, else the plain wallpaper grid over $STRILLIX_ROOT/wallpapers/; a pick
          # shells `strillix wallpaper set <path>`, which hot-swaps the live wallpaper.
          # No CLI toggle command, no inbound socket.
          (bind "SUPER + W" ''hl.dsp.global("strillix:wallpaper")'')

          # `strillix:switcher` (the window switcher: a rice's widgets/switcher.qml,
          # else the plain StrillixSwitcher) is registered by shell.qml but not bound
          # here: the venue binds its combo.

          # Lock screen: `strillix lock`, the one lock entry (the staged rice's face
          # through the shell's LockHost, else hyprlock). The shellbridge
          # powermenu's PowerAction::Lock and the `lock` alias run the same
          # command. Bare name, as the rice binds below.
          (bind "SUPER + ESCAPE" ''hl.dsp.exec_cmd("strillix lock")'')

          # Panel dock (Hyprland global shortcut → the center-left panel's
          # GlobalShortcut toggle). SUPER+G opens/closes the center-left book-edge
          # dock that holds the widget sub-panels (conductor, terminals, meters,
          # power). It registers `strillix:dock` in-process (same global-shortcuts-v1
          # seam as the launcher/wallpaper) — no CLI command (the old `aoide shell
          # dock` was an unimplemented stub), no inbound socket. The dock also
          # peeks out on its own as an alert when an agent needs a response.
          (bind "SUPER + G" ''hl.dsp.global("strillix:dock")'')

          # Rice preview / adopt shortcuts. `rice` left core's registry at P-A5
          # of the binary-split workstream — it lives only in `strillix` now
          # (bare name resolves through PATH to the installed strillix, the
          # wrapper the strillix dendrite installs:
          # modules/dendrites/strillix/package.nix).
          (bind "SUPER + SHIFT + P" ''hl.dsp.exec_cmd("strillix rice preview")'')
          (bind "SUPER + SHIFT + A" ''hl.dsp.exec_cmd("strillix rice adopt")'')

          # ── Window management (ported from dxflake hyprland dendrite) ────────
          # Normalized to SUPER, matching the Aoide binds above. dxflake exec
          # binds for tools Aoide doesn't ship (rofi, thunar, cliphist,
          # vesktop/discord, gpu-screen-recorder) are dropped — the launcher and
          # the bar's power cell cover those seams. The hyprshot/satty binds
          # (SUPER+S / SUPER SHIFT+S) live in the screenshot dendrite, shipped
          # WITH the tools (modules/dendrites/screenshot.nix). dxflake's
          # media/brightness XF86 keys are also deliberately NOT bound (strict
          # window-management scope; the bar's volume cell owns audio by mouse) —
          # a known seam if hardware keys are wanted later.

          # Terminal (the kitty dendrite ships kitty)
          (bind "SUPER + RETURN" ''hl.dsp.exec_cmd("kitty")'')
        ]
        # ── Scrolling-layout controls ─────────────────────────────────────────
        # Emitted only when a monitor actually uses the scrolling layout —
        # these dispatchers are no-ops on a dwindle workspace. Binds themselves
        # are global (Hyprland has no per-monitor bind), so they simply do
        # nothing where scrolling is not in play. `+conf`/`-conf` cycle the
        # widths in `scrolling:explicit_column_widths` (0.333/0.5/0.667/1.0).
        # SUPER+J/K scroll the tape (next/previous column) and SUPER+period/comma
        # take the plain down/up focus move they displace; without a scrolling
        # monitor J/K stay the vim focus keys below.
        # SUPER+C is the clipboard, so `center` takes SUPER+slash.
        ++ lib.optionals (cfg.scrollingMonitor != null) [
          (bind "SUPER + J" ''hl.dsp.layout("move +col")'')
          (bind "SUPER + K" ''hl.dsp.layout("move -col")'')
          (bind "SUPER + period" ''hl.dsp.focus({ direction = "down" })'')
          (bind "SUPER + comma" ''hl.dsp.focus({ direction = "up" })'')
          (bind "SUPER + equal" ''hl.dsp.layout("colresize +conf")'')
          (bind "SUPER + minus" ''hl.dsp.layout("colresize -conf")'')
          (bind "SUPER + slash" ''hl.dsp.layout("center")'')
        ]
        ++ [
          # Window controls
          (bind "SUPER + Q" "hl.dsp.window.close()")
          # Clipboard history — opens the Grimoire launcher on the clipboard
          # chapter. The clipboard backend (StrillixClipboard.qml) is a non-visual
          # data provider that feeds cliphist entries into the launcher as
          # paginated chapters; no separate picker window.
          (bind "SUPER + C" ''hl.dsp.global("strillix:clipboard")'')
          (bind "SUPER + V" ''hl.dsp.window.float({ action = "toggle" })'')
          (bind "SUPER + F" "hl.dsp.window.fullscreen()")

          # Focus movement — arrows carry the full left/down/up/right set; H/J/K/L
          # complete the vim set (left/down/up/right). dxflake's SUPER+L was
          # blocked here by the Aoide lock bind, so the lock moved to SUPER+ESCAPE
          # above, freeing L — the full hjkl set is now live, matching arrows.
          # With a scrolling monitor J/K scroll the tape instead (see the
          # scrolling-layout controls above).
          (bind "SUPER + left" ''hl.dsp.focus({ direction = "left" })'')
          (bind "SUPER + down" ''hl.dsp.focus({ direction = "down" })'')
          (bind "SUPER + up" ''hl.dsp.focus({ direction = "up" })'')
          (bind "SUPER + right" ''hl.dsp.focus({ direction = "right" })'')
          (bind "SUPER + H" ''hl.dsp.focus({ direction = "left" })'')
        ]
        ++ lib.optionals (cfg.scrollingMonitor == null) [
          (bind "SUPER + J" ''hl.dsp.focus({ direction = "down" })'')
          (bind "SUPER + K" ''hl.dsp.focus({ direction = "up" })'')
        ]
        ++ [
          (bind "SUPER + L" ''hl.dsp.focus({ direction = "right" })'')

          # Move window (same directional scheme)
          (bind "SUPER + SHIFT + left" ''hl.dsp.window.move({ direction = "left" })'')
          (bind "SUPER + SHIFT + down" ''hl.dsp.window.move({ direction = "down" })'')
          (bind "SUPER + SHIFT + up" ''hl.dsp.window.move({ direction = "up" })'')
          (bind "SUPER + SHIFT + right" ''hl.dsp.window.move({ direction = "right" })'')
          (bind "SUPER + SHIFT + H" ''hl.dsp.window.move({ direction = "left" })'')
          (bind "SUPER + SHIFT + J" ''hl.dsp.window.move({ direction = "down" })'')
          (bind "SUPER + SHIFT + K" ''hl.dsp.window.move({ direction = "up" })'')
          (bind "SUPER + SHIFT + L" ''hl.dsp.window.move({ direction = "right" })'')

          # Resize — repeats while held (dxflake's step sizes)
          (bindRepeating "SUPER + ALT + left" "hl.dsp.window.resize({ x = -20, y = 0, relative = true })")
          (bindRepeating "SUPER + ALT + down" "hl.dsp.window.resize({ x = 0, y = 40, relative = true })")
          (bindRepeating "SUPER + ALT + up" "hl.dsp.window.resize({ x = 0, y = -40, relative = true })")
          (bindRepeating "SUPER + ALT + right" "hl.dsp.window.resize({ x = 20, y = 0, relative = true })")
          (bindRepeating "SUPER + ALT + H" "hl.dsp.window.resize({ x = -20, y = 0, relative = true })")
          (bindRepeating "SUPER + ALT + J" "hl.dsp.window.resize({ x = 0, y = 40, relative = true })")
          (bindRepeating "SUPER + ALT + K" "hl.dsp.window.resize({ x = 0, y = -40, relative = true })")
        ]

        # Workspaces 1–10 — pairs with the bar's musical workspace glyphs
        ++ lib.concatMap (n: [
          (bind "SUPER + ${toString (lib.mod n 10)}" "hl.dsp.focus({ workspace = ${toString n} })")
          (bind "SUPER + SHIFT + ${toString (lib.mod n 10)}" "hl.dsp.window.move({ workspace = ${toString n} })")
        ]) (lib.range 1 10)
        ++ [
          (bind "ALT + Tab" ''hl.dsp.focus({ workspace = "previous" })'')

          # Special workspaces — the bar's icon map carries magic and scratch
          (bind "SUPER + X" ''hl.dsp.workspace.toggle_special("magic")'')
          (bind "SUPER + Z" ''hl.dsp.workspace.toggle_special("scratch")'')
          (bind "SUPER + SHIFT + X" ''hl.dsp.window.move({ workspace = "special:magic" })'')
          (bind "SUPER + SHIFT + Z" ''hl.dsp.window.move({ workspace = "special:scratch" })'')

          # Mouse — SUPER+leftdrag move, SUPER+rightdrag resize
          (bindMouse "SUPER + mouse:272" "hl.dsp.window.drag()")
          (bindMouse "SUPER + mouse:273" "hl.dsp.window.resize()")
        ];
      };
    };
  };
}
