# pkgs/hyprglass/default.nix — Liquid Glass decoration plugin for Hyprland.
#
# https://github.com/hyprnux/hyprglass — layered glass effects (gaussian
# blur, edge refraction, fresnel glow, adaptive brightness) on translucent
# windows AND layer surfaces. Aoide points it at the quickshell surfaces
# (strillix-bar / strillix-dock namespaces) from the compositor lane: the "gloss"
# layer of the rice's Aero glass, on top of Hyprland's own blur.
#
# Version discipline: a Hyprland plugin is ABI-locked to the compositor
# commit it was built against. mkHyprlandPlugin does not pin that pairing —
# it builds hyprglass against whatever hyprland nixpkgs ships (currently
# 0.57.2), not the version hyprglass's own hyprpm.toml pin table names; the
# ABI handshake at plugin load is what actually gates compatibility, and it
# passes because both are built from the same flake input. Bump hyprglass's
# rev/hash when upstream moves; nixpkgs' hyprland moves independently of it.
#
# The pin is the v1.2.0 tag, upstream's release for Hyprland 0.57.2. It
# carries the rotated-monitor fix, layer FBOs sized from the framebuffer
# rather than the monitor transform; the full account of that defect, with
# the four wrong diagnoses it took to get there, is
# docs/Aoide-Wiki/references/Glass-Stretch-on-a-Rotated-Monitor.md.
#
# v1.2.0 generates its item-helper protocol at build time, so it builds with
# wayland-scanner.
#
# Discovered by lib/pkgs.nix (the packages walker) → flake package
# `hyprglass` + host overlay attr `pkgs.hyprglass` (no nixpkgs collision).
{
  lib,
  fetchFromGitHub,
  hyprlandPlugins,
  wayland-scanner,
}:
hyprlandPlugins.mkHyprlandPlugin {
  pluginName = "hyprglass";
  version = "1.2.0";

  src = fetchFromGitHub {
    owner = "hyprnux";
    repo = "hyprglass";
    rev = "56714382e7ee6a46826bc8586f6d68b662c60c8a";
    hash = "sha256-yWfeuLNVhoLYDmrFrZ8YDoHSFObwvKoplwHvTulPWTs=";
  };

  nativeBuildInputs = [ wayland-scanner ];

  # Upstream Makefile: pkg-config hyprland/pixman/libdrm (provided by
  # mkHyprlandPlugin's dep set), emits hyprglass.so at the repo root.
  buildPhase = ''
    runHook preBuild
    make -j"$NIX_BUILD_CORES"
    runHook postBuild
  '';

  installPhase = ''
    runHook preInstall
    install -Dm644 hyprglass.so "$out/lib/libhyprglass.so"
    runHook postInstall
  '';

  meta = {
    description = "Liquid Glass decoration effects for Hyprland windows and layer surfaces";
    homepage = "https://github.com/hyprnux/hyprglass";
    license = lib.licenses.bsd3;
    platforms = lib.platforms.linux;
  };
}
