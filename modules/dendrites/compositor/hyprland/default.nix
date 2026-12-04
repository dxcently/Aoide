# modules/dendrites/compositor/hyprland/default.nix — the Hyprland LOOK.
#
# The `hyprland` provider of the `compositor` capability (CONTRACTS.md §2 v1):
# modules/dendrites/compositor/default.nix is the provider registry that names
# this file, and behaviour.nix beside it owns the other half of Hyprland's
# config.
#
# Wires Hyprland as the NixOS Wayland compositor and bakes the compositor-side
# theme (gaps, radius, borders, blur) into hyprland.lua at build time, so it
# takes effect on session start; the theme engine (crates/strillix-rice) can
# re-dispatch it live via hyprctl during a rehearsal (preview) pass.
#
# Scope: LOOK + session plumbing only. Everything host-invariant — keybinds,
# input devices, tiling layout, misc, behavioural window rules — lives in
# behaviour.nix beside this file so a re-rice cannot disturb it. The window
# rules that remain HERE (kitty rounding) are appearance, hence
# theme's business; see that file's header for the full split.
#
# Selecting the `hyprland` provider is the switch: this file is imported only
# then, so its body is unconditional. The greeter is its own lane
# (modules/dendrites/greeter.nix).
#
# IPC socket: exposes the Hyprland IPC socket path for shellbridge to consume.
# shellbridge uses it to track windows and dispatch focus commands
# (hl.dsp.focus through hyprctl dispatch) backing the Terminal-Commander session-jump
# flow (concepts/Desktop-Architecture).
#
# Reading discipline (CONTRACTS.md §1): a paint dendrite reads the dress, the
# structure, the surfaces and identity — nothing else (root AGENTS.md house
# rule 5). Here that is `strillix.theme` (palette + component tiers) and
# `strillix.layout` (declared widget/surface types).
#   - Component-tier fallback applied locally.
#   - NEVER reads rice/ runtime paths (structurally: checks.rice-runtime-untracked).
{
  config,
  lib,
  pkgs,
  ...
}:
let
  # Read-side venue recolour (CONTRACTS.md §1, override tier): resolve rewrites
  # colours equal to an overridden anchor's authored value, in one pass, with
  # no option-system recursion — the option itself stays inert either way.
  t = (import ../../../../lib/theme.nix { inherit lib; }).resolve config.strillix.theme;
  arr = config.strillix.layout;

  # ── Component-tier fallback helpers ────────────────────────────────────────
  # No hex lives here by design (CONTRACTS.md §1/§5): this file is host- and
  # rice-agnostic, so border colour is ALWAYS a note read, never a literal.
  # This IS the substitution seam — window.border/window.borderInactive (or
  # their palette.accent/palette.bg fallback) are set per-rice in that rice's
  # rice.nix (e.g. rices/sonata/rice.nix), which maps its own base16
  # roles onto the component tier. A rice owns that assignment; this file only
  # reads it, so changing a rendered border colour is always a rice-side edit.
  windowBorder = if t.window.border != null then t.window.border else t.palette.accent;
  windowBorderInactive =
    if t.window.borderInactive != null then t.window.borderInactive else t.palette.bg;

  # ── Derived geometry values ───────────────────────────────────────────────
  # v0 geometry tier (additive-optional, CONTRACTS.md §1): a rice MAY set
  # strillix.theme.geometry.*; every field is nullOr and falls back to the
  # opinionated defaults below when unset (component-tier fallback pattern,
  # same as windowBorder/windowBorderInactive above). barcarolle and cadenza
  # set geometry; the fallbacks apply to a rice that sets none.
  geo = t.geometry;
  gapOuter = if geo.gapsOut != null then geo.gapsOut else 8;
  gapInner = if geo.gapsIn != null then geo.gapsIn else 6;
  borderWidth = if geo.borderSize != null then geo.borderSize else 2;
  # Edged windows (the User, with the bw border key): square corners — the
  # dxflake read. The Pantheon wireframe language wants hard outlines too.
  rounding = if geo.rounding != null then geo.rounding else 0; # window corner radius (px)
  blurEnabled = if geo.blurEnabled != null then geo.blurEnabled else true;
  blurPasses = if geo.blurPasses != null then geo.blurPasses else 3;
  blurSize = if geo.blurSize != null then geo.blurSize else 8;

  # ── Declared widget-type registry → compositor layer rules (v1) ──────────
  # strillix.layout.widgets (nucleus/options.nix, Phase 1) is the registry a
  # rice uses to declare a brand-new surface-kind widget TYPE. It is empty
  # for every rice until Phase 3/4/6 land (Sonata, the only committed rice
  # today, declares nothing) — mapAttrsToList over {} yields [ ], so the
  # widget terms below add nothing in practice right now: a structural
  # no-op, not an accident of which rice happens to be active.
  #
  # Each entry's namespace is its declared `namespace` field, or else
  # "strillix-<slot>" from the attribute key (the option doc's contract — a
  # plain nix default can't see its own key, so the consumer derives it).
  # The rule idiom matches the strillix-dock/launcher/powermenu/calendar
  # rules below exactly: glass (blur + ignore_alpha + hyprglass) when
  # blurred, blur off (pinned, same as strillix-calendar) when not — never an
  # unmatched namespace left to a future blanket rule's mercy.
  #
  # NOTE on `layer` (overlay/top): checked against the built Hyprland
  # source (src/desktop/rule/layerRule/LayerRule.cpp) —
  # Desktop::Rule::CLayerRule::matches switches solely on
  # RULE_PROP_NAMESPACE; there is no per-layer match criterion a layer rule
  # can target. `layer` therefore has no effect on THIS file's generation;
  # it's the QML runtime's WlrLayershell.layer choice (Phase 4), not
  # this file's business.
  # Filter to kind == "surface" first: a `dock` entry has no layer surface
  # of its own (it mounts as an Item inside strillix-dock's PanelWindow), so
  # it must never generate a layer rule or hyprglass namespace here.
  declaredWidgets = lib.mapAttrsToList (slot: w: {
    namespace = if w.namespace != null then w.namespace else "strillix-${slot}";
    inherit (w) blur;
  }) (lib.filterAttrs (_: w: w.kind == "surface") arr.widgets);

  # The glass namespaces: one list for hyprglass and for the blur rules
  # below. The lane's fixed set, not a per-rice choice: the center-left dock
  # (strillix-dock) IS glassed (its panels are mostly opaque marble — only
  # the TERMINALS temple is translucent, so the glass frosts THROUGH it while
  # the opaque Conductor/Meters/Power panels hide it); the summoned launcher
  # pane (strillix-launcher) rides the same glass (it is a Pantheon pane
  # too), frosting over whatever window it covers; the Exodos powermenu
  # (strillix-powermenu, AoideExodos.qml) takes the same summoned-overlay
  # recipe: its full-screen ink scrim and translucent steles frost over the
  # desktop behind. The bar (strillix-bar) is never glassed (opaque marble)
  # and the wallpaper is never blurred. A declared widget joins only when it
  # asks for blur; an unblurred one stays deliberately absent, same reasoning
  # as strillix-calendar below.
  glassNamespaces = [
    "strillix-dock"
    "strillix-launcher"
    "strillix-powermenu"
  ]
  ++ map (e: e.namespace) (lib.filter (e: e.blur) declaredWidgets);

  # ── hyprglass — Liquid Glass ──────────────────────────────────────────────
  # pkgs/hyprglass, loaded through the HM plugins list below: frost,
  # refraction and fresnel, which the flat gradient can't fake, on the glass
  # namespaces above and on translucent windows. Where it glasses a surface
  # it replaces Hyprland's own blur (its `layers.manage_blur` and
  # `manage_window_blur`, both on by default), so the blur rules below are
  # the look of those surfaces only without the plugin.
  #
  # THE RICE DECIDES, and the BAKE agrees with the STAGE: the two enable
  # keys below are `geometry.blurEnabled` as resolved above, the same two
  # keys `strillix-rice`'s `live::apply_live` sets through `hl.config`,
  # behind the guard below — so a rice that turns blur off (cadenza) reads
  # glassless whether booted or staged, and a rice with NO opinion gets
  # the host's bake (both on): a live stage sets no glass option for it
  # and reloads the bake first. `enabled` is the window glass — every
  # translucent window, the terminals included (the User asked for
  # hyprglass on the terminals and "any transparent layer"); glass under an
  # opaque window is skipped, so Firefox &c. are untouched. `layers.enabled`
  # is the layer-surface glass.
  #
  # `hl.plugin.hyprglass` exists only once the plugin has loaded, so the
  # block is guarded, the form hyprglass's own README gives.
  hyprglassLua = ''
    if hl.plugin.hyprglass then
      local hg = hl.plugin.hyprglass
      hg.config({
        enabled = ${lib.boolToString blurEnabled},
        layers = { enabled = ${lib.boolToString blurEnabled} },
      })
      for _, namespace in ipairs(${lib.generators.toLua { multiline = false; } glassNamespaces}) do
        hg.layer(namespace, { preset = "glass" })
      end
    end
  '';

  # NOTE: keybinds, input devices, tiling layout, misc, and BEHAVIOURAL window
  # rules are NOT here — they live in behaviour.nix beside this file, which
  # owns everything that must survive a re-rice untouched. This file keeps
  # only the theme-derived look plus the session plumbing below. The
  # appearance rules (kitty rounding, the strillix-* layer rules) stay
  # here on purpose: they are theme's business, not behaviour.
in
{
  config = {

    # ── Enable Hyprland via NixOS programs.hyprland ────────────────────────
    # programs.hyprland.enable installs Hyprland, sets up the session
    # entry, and configures the NixOS service layer. The flake input
    # (inputs.hyprland) is pre-declared in flake.nix.
    #
    # NOTE: the NixOS-level module has no extraConfig — the config FILE is
    # owned by home-manager's wayland.windowManager.hyprland below. System
    # layer = session/portal; home layer = hyprland.lua. package = null in
    # the home module so Hyprland is installed exactly once (system side).
    programs.hyprland.enable = true;

    # The package registers two sessions, `hyprland` and `hyprland-uwsm`, and
    # this lane runs the first: uwsm is not enabled, so its session would end
    # at once. Naming it is what a greeter with no session picker launches.
    services.displayManager.defaultSession = lib.mkDefault "hyprland";

    habit.home = {
      wayland.windowManager.hyprland = {
        enable = true;
        package = null; # system programs.hyprland provides the binary
        portalPackage = null; # and the portal
        configType = "lua"; # Hyprland 0.57 reads hyprland.lua alone

        # hyprglass — ABI-pinned to this Hyprland (see pkgs/hyprglass).
        # HM writes `hl.plugin.load(<path>)` at the top of hyprland.lua; the
        # plugin's own config is hyprglassLua, in extraConfig below.
        plugins = [ pkgs.hyprglass ];

        # ── systemd / Wayland env handoff (the session-assembly seam) ──────
        # This is what actually brings the desktop up. When enabled the HM
        # module writes, into hyprland.lua, a `hyprland.start` hook that runs
        #   dbus-update-activation-environment --systemd <vars>
        #     && systemctl --user stop hyprland-session.target
        #     && systemctl --user start hyprland-session.target
        # hyprland-session.target BindsTo graphical-session.target, so this
        # single hook imports HYPRLAND_INSTANCE_SIGNATURE / WAYLAND_DISPLAY /
        # XDG_CURRENT_DESKTOP into the systemd + D-Bus user environment and
        # pulls up graphical-session.target — which is what every Aoide user
        # service (quickshell, aoided, shellbridge) is `wantedBy`. Without it
        # a bare Hyprland launch would start the compositor and NOTHING else.
        #
        # The HM module defaults `systemd.enable` to true; we set it EXPLICITLY
        # so this contract survives a future edit to configType/settings that
        # might otherwise silently drop the handoff. `variables` keeps the
        # module default set (the vars listed above) — the clean HM path, not a
        # hand-rolled start hook.
        systemd = {
          enable = true;
          variables = [
            "DISPLAY"
            "HYPRLAND_INSTANCE_SIGNATURE"
            "WAYLAND_DISPLAY"
            "XDG_CURRENT_DESKTOP"
            "XDG_SESSION_TYPE"
          ];
        };

        # The look, as HM settings: each attribute renders as hl.<name>(...)
        # calls in hyprland.lua, and every writer's settings merge by key, so
        # the behaviour lane's and the screenshot dendrite's join these and no
        # writer orders against another.
        settings = {
          config = {
            general = {
              gaps_out = gapOuter;
              gaps_in = gapInner;
              border_size = borderWidth;
              # Stylix's hyprland target writes these two keys too; the
              # look's colours win.
              "col.active_border" = lib.mkForce "rgb(${lib.removePrefix "#" windowBorder})";
              "col.inactive_border" = lib.mkForce "rgb(${lib.removePrefix "#" windowBorderInactive})";
            };
            decoration = {
              inherit rounding;
              blur = {
                enabled = blurEnabled;
                size = blurSize;
                passes = blurPasses;
              };
            };
          };

          # The glass namespaces get blur + ignore_alpha (which keeps
          # transparent regions from rendering as a grey blur stripe), their
          # look when hyprglass is not loaded: while it is, it replaces
          # Hyprland's blur on a layer it glasses, and ignore_alpha then does
          # nothing there.
          # blur_popups blurs the bar's PopupWindow children (the gadget
          # popouts) while the bar itself stays unblurred.
          # strillix-calendar: the calendar popout rides its OWN layer surface
          # (SteleLayerPopout — not an xdg_popup of strillix-bar) precisely so
          # blur_popups cannot reach it: its papyrus sheet keeps an opaque
          # marble frame but cuts a transparent window over the day grid, and
          # that window must show the desktop CRISPLY (the User, 2026-08-13:
          # "no blur"). An unmatched layer namespace gets no blur by default —
          # this rule pins the exclusion EXPLICITLY so a future blanket layer
          # rule can't silently frost it; it stays out of the glass namespaces
          # for the same reason. A declared widget without blur gets the same
          # pinned blur-off.
          layer_rule =
            map (namespace: {
              match.namespace = namespace;
              blur = true;
              ignore_alpha = 0.05;
            }) glassNamespaces
            ++ [
              {
                match.namespace = "strillix-bar";
                blur_popups = true;
                ignore_alpha = 0.05;
              }
              {
                match.namespace = "strillix-calendar";
                blur = false;
              }
            ]
            ++ map (e: {
              match.namespace = e.namespace;
              blur = false;
            }) (lib.filter (e: !e.blur) declaredWidgets);

          # ── Terminal corners ────────────────────────────────────────────
          # The terminal's corners follow the rice, like every other window's:
          # rounded under a rice that asks for rounding, square under one that
          # does not. The rule stays explicit — rather than letting the global
          # carry the terminal — because kitty is the one class that has
          # wanted a radius of its own (a `rounding 3` that softened only the
          # terminal, before the radius-0 house style made the pin
          # indistinguishable from the global).
          window_rule = [
            {
              match.class = "kitty";
              inherit rounding;
            }
          ];
        };

        # The one raw-Lua block: hyprglass's own config, hyprglassLua above.
        extraConfig = hyprglassLua;
      };

      # ── Polkit authentication agent ───────────────────────────────────────
      # security.polkit (the daemon) is pulled up by programs.hyprland,
      # but a polkit DAEMON without an AGENT means privileged GUI actions
      # (mounts, network edits, the aoided rebuild gate's future polkit prompt)
      # have nothing to present the authentication dialog — they silently fail.
      # hyprpolkitagent is the Hyprland project's QT/QML agent: the smallest
      # choice consistent with this compositor stack. Defined as an explicit
      # user service (journald-logged, Restart=on-failure) rather than relying
      # on the packaged unit landing on the systemd search path — same idiom as
      # the strillix lane's shell service.
      systemd.user.services.hyprpolkitagent = {
        Unit = {
          Description = "Hyprland Polkit authentication agent (GUI privilege prompts)";
          PartOf = [ "graphical-session.target" ];
          After = [ "graphical-session.target" ];
          # Only meaningful once the Wayland session env is imported.
          ConditionEnvironment = "WAYLAND_DISPLAY";
        };
        Service = {
          ExecStart = "${pkgs.hyprpolkitagent}/libexec/hyprpolkitagent";
          Restart = "on-failure";
          RestartSec = 3;
        };
        Install.WantedBy = [ "graphical-session.target" ];
      };
    };

    # ── XDG portal for Hyprland ────────────────────────────────────────────
    xdg.portal = {
      enable = true;
      extraPortals = [ ]; # xdg-desktop-portal-hyprland added via programs.hyprland
    };

    # ── Environment variables for the Hyprland session ─────────────────────
    environment.sessionVariables = {
      # Wayland-first hints for common apps
      NIXOS_OZONE_WL = "1";
      MOZ_ENABLE_WAYLAND = "1";
      QT_QPA_PLATFORM = "wayland";
      GDK_BACKEND = "wayland,x11";
      SDL_VIDEODRIVER = "wayland";
    };
  };
}
