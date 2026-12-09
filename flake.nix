{
  description = "Aoide tracks and conducts terminal and agent sessions — collaborating across agents and hosts, human in the loop.";

  # ── Inputs ─────────────────────────────────────────────────────────────────
  # Pre-declared for all waves. Later waves ADD files in their own dirs and
  # never touch this file. Prefer nixpkgs versions of tools where possible;
  # these inputs are wired but the eval is kept robust to empty layers.
  inputs = {
    nixpkgs.url = "github:nixos/nixpkgs/nixos-unstable";

    home-manager = {
      url = "github:nix-community/home-manager";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    stylix = {
      url = "github:danth/stylix";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    quickshell = {
      url = "github:quickshell-mirror/quickshell";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    # skwd-wall — the external wallpaper provider a host can choose
    # (`habit.dendrites.wallpaper.provider = "skwd-wall"`), consumed by the
    # provider file that installs it
    # (`modules/dendrites/wallpaper/skwd-wall.nix`): the picker, the control
    # daemon and the paper renderer. NOT the suite `default` (it drags the
    # semantic-search lens and its model pack) and never the unfree steamworks
    # helper. `v2` is the release branch, whose own flake re-exports the `nix`
    # branch's packages; both nixpkgs hops follow ours, so the lock gains no
    # second nixpkgs.
    skwd-wall = {
      url = "github:liixini/skwd-wall/v2";
      inputs.release.inputs.nixpkgs.follows = "nixpkgs";
    };

    hyprland.url = "github:hyprwm/Hyprland";

    # habit — host composition, the constructor every host here is built by.
    # Its nixpkgs only feeds habit's own checks; the library takes `lib` from
    # whoever applies it.
    habit = {
      url = "github:dxcently/habit/v0.7.1";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    # nvf (Neovim-Flake) — the neovim dendrite's config framework (dxflake
    # form, verbatim). Inputs can only live here; the dendrite reaches it via
    # specialArgs (lib/strillix.nix threads `inputs` into home-manager too).
    nvf = {
      url = "github:notashelf/nvf";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    # The aoide core (CLI + daemon) as a self-flaked package — topology (b) of
    # `docs/architecture/PACKAGE-LAYOUT.md` ("Two binaries"): pkgs/aoide owns a
    # nixpkgs-only flake of its own and is consumed here as a path input,
    # NOT discovered by the packages walker
    # (lib/pkgs.nix skips any package dir carrying its own flake.nix).
    aoide = {
      url = "path:./pkgs/aoide";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  # ── Outputs ────────────────────────────────────────────────────────────────
  # All outputs the later waves need are pre-declared here and are tolerant of
  # the currently-empty layers. Plain (non-flake-parts) style, matching the
  # dxflake prior art the walker adopts.
  outputs =
    { self, nixpkgs, ... }@inputs:
    let
      systems = [ "x86_64-linux" ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems f;
      inherit (nixpkgs) lib;

      # Strillix's constructor: host assembly (selection, host module, home-manager).
      strillix = import ./lib/strillix.nix { inherit inputs lib; };

      # The machines this flake builds, through the constructor a consumer's flake
      # calls too (`lib.mkFlake` below). `mkFlake` reads `hosts/` — the ONE site that
      # does — so this file never names a machine. `_desktop`/`_laptop`/`_server` are
      # the templates to copy; `_mac` needs the darwin seam first. Its `root` is this
      # tree, which is Strillix's base already.
      machines = strillix.mkFlake {
        root = ./.;
        specialArgs = {
          username = "khoa";
        };
      };

      # The rices's own discovery — the same file a host's rice selection is
      # validated against, so the `rice-shape` check and the selection can never
      # disagree about what a rice is.
      ricesLib = import ./lib/rices.nix { inherit lib; };

      # The packages walker — auto-discovers pkgs/<name>/default.nix. One source
      # feeds the `packages` output, the auto-generated `pkg-<name>` checks, and
      # the host + vm overlays (lib/strillix.nix, tests/vm-boot.nix).
      #
      # `extra` is the walker's special-args escape hatch (lib/pkgs.nix's
      # header): `strillix-rices` ships the `aoide.*` option doc list, which
      # `callPackage` cannot fill — it is derived from this flake's `inputs` —
      # so it is named here, once, in the context that has them.
      pkgsWalk = import ./lib/pkgs.nix {
        inherit lib;
        extra = {
          strillix-rices = {
            inherit (self) aoideOptions;
          };
          # The desktop pins its own flake's aoide (default.nix), per system.
          aoide-desktop = pkgs: {
            aoide = inputs.aoide.packages.${pkgs.stdenv.hostPlatform.system}.default;
          };
        };
      };

      # The catalogue, read once: `lib.catalogue` and `nixosModules` are two
      # views of this one record (`modules/default.nix` is plain data). Its
      # `{ byClass = …; }` lines are rendered (lib/by-class.nix) before any view
      # reads them, so `catalogue` is the one value every view takes.
      registry = import ./modules;
      byClass = import ./lib/by-class.nix { inherit lib; };
      catalogue = byClass.renderCatalogue registry.catalogue;
    in
    {
      # ── NixOS configurations ───────────────────────────────────────────────
      # One per DISCOVERED host (`mkFlake` reads `hosts/`) — this file never names
      # a machine. Both outputs come from the same `machines`, so what
      # `nixosConfigurations.<name>` builds and what `inventory.<name>` says it
      # resolved can never disagree.
      inherit (machines) nixosConfigurations;

      # What each host actually resolved: its aggregations, every dendrite it
      # selected with the provider answering it and the file that answered, its
      # users, and which override records matched. Derived from selection in
      # habit's composition, never maintained by hand — this is the review
      # surface for "no accidental all-dendrite loading":
      # `nix eval --json .#inventory.yomi-strix`.
      inherit (machines) inventory;

      # ── Packages ───────────────────────────────────────────────────────────
      # Auto-discovered by lib/pkgs.nix: every `pkgs/<name>/default.nix` (not
      # `_`-shelved, and without its own flake.nix) self-registers here as
      # `callPackage ./pkgs/<name>`. Adding a package is one new folder — this
      # file never changes. `aoide` is the exception: it is self-flaked
      # (pkgs/aoide/flake.nix) and skipped by the walker — it arrives as the
      # `aoide` input, and `default` = that input's package.
      # See docs/BUILD.md and CONTRACTS.md §2.
      packages = forAllSystems (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          discovered = pkgsWalk.discover pkgs;
          aoide = inputs.aoide.packages.${system}.default;
          # aoide-static — the musl/`+crt-static` core build (pkgs/aoide's
          # own flake), for a machine with no nix store. Exposed alongside
          # `aoide`, never as `default` — see pkgs/aoide/default.nix's
          # `paint` argument and flake.nix's `aoide-static` package.
          aoide-static = inputs.aoide.packages.${system}.aoide-static;
          strillix = inputs.aoide.packages.${system}.strillix;
        in
        discovered
        // {
          inherit aoide aoide-static strillix;
          default = aoide;
        }
      );

      # ── Rices manifest/registry (C4/W3) ──────────────────────────────────
      # The SAME generator `modules/dendrites/strillix/runtime.nix`'s
      # `quickshellConfig` derivation uses at build time
      # (`lib/rices.nix`), exposed as a lean flake output so
      # `pkgs/aoide/crates/strillix-rice/src/widgets.rs` can shell out to `nix eval
      # --json .#ricesManifest` at RUNTIME and regenerate
      # `manifest.json`/`registry.json` whole — the hot-sync half of `rice
      # stage`, no rebuild. Deliberately system-independent (`nixpkgs.lib` is
      # itself system-independent — no `legacyPackages.${system}` needed) and
      # deliberately NOT `self.nixosConfigurations.*` or anything under it:
      # evaluating this attribute must never force a host's full module
      # system (`config.aoide.*`), only `lib` + `rices/` +
      # `lib/rice.nix` (nix is lazy — the rices loop above is a SEPARATE
      # thunk this output shares no dependency with beyond `lib`).
      ricesManifest =
        let
          sb = import ./lib/rices.nix { inherit lib; };
        in
        {
          manifest = sb.manifestAttrs;
          registry = sb.registryAttrs;
        };

      # ── aoide.* option derivation (P-I3, onboarding lane) ───────────────────
      # Every `aoide.*` option declared across modules/{nucleus,dendrites},
      # narrowed to {name, description, default} for `strillix
      # onboard`'s `aoide.nix` generator (docs/architecture/ONBOARD.md "The
      # vars-file generator"; lib/options.nix does the evalModules walk).
      # Deliberately NOT per-system like `packages`/`checks` below —
      # `ricesManifest` above sets the precedent (system-independent where
      # nothing system-specific is needed) and this repo targets
      # `x86_64-linux` only (`systems` above), so strillix shells a single static
      # flake ref (`nix eval --json <checkout>#aoideOptions`) with no system
      # attrpath to get right.
      aoideOptions = import ./lib/options.nix {
        inherit lib;
        aoideInputs = inputs;
        pkgs = nixpkgs.legacyPackages.x86_64-linux;
      };

      # ── Library ────────────────────────────────────────────────────────────
      # `mkFlake` is the constructor a flake calls: its `root` is the flake's own
      # tree, and it returns that flake's `nixosConfigurations` and `inventory`
      # (lib/strillix.nix's header says what it reads from the root).
      #
      # `composition` is habit's (`inputs.habit`), re-exported unchanged: the
      # selection constructor (docs/architecture/NIX-COMPOSITION.md "Selection
      # before platform evaluation"), a function of `{ lib }` still UNAPPLIED, so
      # a consumer applies it with the `lib` its own host evaluation uses and the
      # selection pass runs on the consumer's lib and not on this flake's.
      # `habit.lib.catalogues` is not re-exported: a consumer that merges
      # registries takes habit directly.
      #
      # Each entry is its file's own function, still UNAPPLIED (so a consumer
      # applies it with its own `lib`), except `mkFlake`, which is already applied to
      # this flake's inputs and `lib`: the machines it returns are built with Strillix's
      # own inputs, which a consumer chooses through `follows`. `catalogue` is the
      # same `name = <entry>` record `nixosModules.<name>` spells one name at a
      # time, rendered as lib/by-class.nix renders it, for a consumer that wants all
      # of them at once. `lib/options.nix` is NOT here: it reads this tree's modules,
      # which a consumer neither has nor should name.
      lib = {
        inherit (strillix) mkFlake;
        composition = inputs.habit.lib.composition;
        theme = import ./lib/theme.nix;
        # The rice record: called as a function (`lib.rices { inherit lib; … }`),
        # with `.merge` (lib/rices-merge.nix) for several rices directories as one.
        rices = {
          __functor = _: import ./lib/rices.nix;
          merge = import ./lib/rices-merge.nix;
        };
        inherit catalogue;
      };

      # ── The export surface a consumer builds against ───────────────────────
      # Everything here is for a flake that consumes Strillix as a stranger
      # (PACKAGE-LAYOUT's "Strillix's export surface"): it names no path inside
      # this tree, and the flake inputs Aoide's own lanes need are closed over
      # by `nixosModules.nucleus` instead of being threaded through the
      # consumer's `specialArgs`.
      #
      # `nixosModules` is the catalogue plus `nucleus` (the option contract; the
      # services every host carries are catalogue entries — `aoided`,
      # `melete-adapter`, `aoide-nix`, `aoide-packages` — and `aoide-secrets` and
      # `aoide-config` are catalogue entries a host selects by name; a consumer
      # selects from its own aggregation): one entry per catalogue
      # name, each the entry this flake's rendered catalogue holds for that
      # capability (the path of a plain module or of a provider-set directory,
      # or an inline provider set `{ providers.<p> = <path>; }`, as the
      # component slots are: what the constructor's `registry.catalogue` takes
      # — the same value, spelled one name at a time), and `nucleus` the ONE module that sets
      # `_module.args.aoideInputs`, which is also what `mkFlake` passes to every host as an
      # extra module. A consumer's catalogue is that attrset minus `nucleus`.
      nixosModules = {
        nucleus = strillix.nucleusModule;
      }
      // catalogue;

      # The option contract for Home Manager (lib/strillix.nix `standaloneNucleus`): a
      # standalone home imports it beside the habit selection.
      homeModules.nucleus = strillix.standaloneNucleus;

      # The base package overlay: every `pkgs/<name>` this tree discovers plus
      # `aoide`, the self-flaked core — the same set the `packages` output names
      # (R8: the paint binary is deliberately NOT here; it is the
      # `aoide` derivation's `strillix` output).
      overlays.default =
        final: prev:
        (pkgsWalk.overlay { stock = nixpkgs.legacyPackages.${prev.stdenv.hostPlatform.system}; }) final prev
        // {
          aoide = inputs.aoide.packages.${prev.stdenv.hostPlatform.system}.default;
        };

      # Aoide's rices directory, for a consumer whose hosts perform Aoide's
      # rices: a consumer hands it to `lib.rices` as `ricesRoot`, and the hook
      # of that call sets it as `_module.args.ricesRoot`.
      inherit (strillix) ricesRoot;

      # ── The front door: parts and rices (CONTRACTS.md §2, §5) ───────────────
      # `parts.<component>` is the PROVIDER module of a component slot's
      # `strillix` provider, as a bare path: the file that answers the slot, never
      # the catalogue's slot value (`{ providers = …; }`), which habit would
      # pass to the provider check and then fail on as an unknown option. A
      # consumer names its own slot's provider with it, beside its own:
      #   bar = { providers = { <own> = ./own-bar.nix; strillix = aoide.parts.bar; }; };
      # Read out of the catalogue, never named a second time: a module file is
      # named once (AGENTS.md house rule 7), and the catalogue is where that is.
      parts =
        lib.genAttrs
          [
            "bar"
            "launcher"
            "powermenu"
            "notifications"
            "wallpaper"
            "dock"
            "calendar"
            "switcher"
            "lock"
            "greeter"
          ]
          (
            # A slot's provider set is its catalogue value written inline, or the
            # `default.nix` of the directory it names (`wallpaper`).
            name:
            let
              entry = catalogue.${name};
              set = if builtins.isAttrs entry then entry else import entry;
            in
            set.providers.strillix
          );

      # Every committed rice with a `rice.nix`, name → that file: the aggregation
      # body the rice hook registers for it (`lib/rices.nix`'s `rices`, the
      # one discovery). A consumer performs one of them through its own hook over
      # `ricesRoot`; the parts above are the components those bodies pick.
      inherit (ricesLib) rices;

      # ── Checks ─────────────────────────────────────────────────────────────
      # The contractual coupling discipline (lib/checks.nix). They pass
      # trivially now (no lane declares surface owners yet) and become real as
      # the paint lanes populate `strillix.surfaces`. Also builds EVERY package as
      # `pkg-<name>` — one per DISCOVERED package (lib/pkgs.nix; whatever
      # currently lives under pkgs/ — no fixed list here to go stale) plus
      # `pkg-aoide` explicit from the `aoide` input, since the core is
      # self-flaked — so `nix flake check` exercises the packaging contract
      # for the whole set with no coverage gap. `fmt` and `discovery` enforce
      # the formatter and the pkgs/ discovery rule respectively — see
      # lib/checks.nix's header.
      checks = forAllSystems (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          checks = import ./lib/checks.nix { inherit lib pkgs; };
          hostCfg = self.nixosConfigurations.yomi-strix.config;
          # pkg-<name> per DISCOVERED package: the check IS the built package.
          # Reads pkgsWalk.discover directly (not self.packages) so the alias
          # `default` yields no redundant `pkg-default`. `aoide` is self-flaked
          # and skipped by the walker, so `pkg-aoide` is explicit — the input's
          # package, the same derivation `packages.aoide` and the overlays use.
          pkgChecks =
            lib.mapAttrs' (name: drv: lib.nameValuePair "pkg-${name}" drv) (pkgsWalk.discover pkgs)
            // {
              pkg-aoide = inputs.aoide.packages.${system}.default;
              # The static-musl variant builds too — a link-and-run proof,
              # not a second test run (default.nix's `doCheck` comment).
              pkg-aoide-static = inputs.aoide.packages.${system}.aoide-static;
              # Core's clippy gate, a derivation apart from the package build.
              aoide-clippy = inputs.aoide.checks.${system}.clippy;
            };
        in
        pkgChecks
        // {
          surface-ownership = checks.surfaceOwnership (hostCfg.strillix.surfaces or { });
          # A rice's runtime dirs are gitignored state; this fails if one was
          # committed anyway (it replaced `no-rice-read`, which scanned module
          # paths for those names and could not fire).
          rice-runtime-untracked = checks.riceRuntimeUntracked self;
          # Every discovered rice carries rice.nix + theme.json and holds no
          # other `.nix` (`lib/rices.nix`'s strayNixFiles, builtins.readDir —
          # the walker is gone). What a host builds in is the host's selection,
          # not this check's business.
          rice-shape = checks.riceShape {
            inherit (ricesLib)
              discoveredNames
              strayNixFiles
              escapingNixFiles
              runFiles
              borrow
              ;
            ricesRoot = ./rices;
          };
          # Every bar body embeds the shared `ricemode` slot and sonata carries
          # the floor it resolves to (lib/checks.nix's Check 13).
          bar-ricemode = checks.barRicemode {
            ricesRoot = ./rices;
            manifest = ricesLib.manifestAttrs;
          };
          # The two theme fan-outs (baked Stylix, stage seed) agree under an
          # `strillix.theme.override` — proved against a fixed fixture inside
          # lib/checks.nix, not this host's own config (see lib/theme.nix
          # and lib/checks.nix's Check 10).
          theme-fanout = checks.themeFanout;
          # Formatter enforcement — flake.nix:173 declares `formatter = nixfmt`;
          # nothing ran it before this check existed. Scoped to `self`, the
          # git-filtered committed tree (see lib/checks.nix's Check 4).
          fmt = checks.fmt self;
          # Style's other half — `statix check` over the same committed tree,
          # exempting the flat-option house style via statix.toml at the root
          # (see lib/checks.nix's Check 9).
          nix-lint = checks.nixLint self;
          # pkgs/ discovery completeness — see lib/pkgs.nix's `strayEntries`
          # and lib/checks.nix's Check 5.
          discovery = checks.discovery pkgsWalk.strayEntries;
          # No phantom commands in the docs — every backticked
          # `aoide …`/`strillix …` spelling in AGENTS.md + docs/agent/*.md,
          # INSTALL.md and the wiki resolves against the binaries built from
          # this source (see lib/checks.nix's Check 6).
          phantom-commands = checks.phantomCommands self inputs.aoide.packages.${system}.default;
          # Core's crate closure (derived from pkgs/aoide/Cargo.toml, walked
          # from crates/cli) never reaches strillix-rice/aoide-screen/strillix
          # and never shells out to nix — AGENTS.md's nix-independence claim
          # made a real gate (see lib/checks.nix's Check 7).
          nix-independence = checks.nixIndependence self;
          # Aoide and Strillix cross only where the golden says (see lib/checks.nix's Check 14).
          boundary = checks.boundary self;
          # The rices and the shell take the desktop from Strillix's desktop.json
          # and never read the compositor (see lib/checks.nix's Check 16).
          compositor-reads = checks.compositorReads self;
          # §9(b): the SHIPPED generator, evaluated exactly as the runtime
          # evaluates it, reproduces `#ricesManifest` over the committed
          # rices — offline, no flake, no checkout.
          generator-offline = checks.generatorOffline {
            strillixRices = (pkgsWalk.discover pkgs).strillix-rices;
            ricesRoot = ./rices;
            expected = builtins.toJSON {
              manifest = ricesLib.manifestAttrs;
              registry = ricesLib.registryAttrs;
            };
          };
          # §9(e): and it answers the same over a COPY of that rices outside
          # the repo — §7.4's "a rice is a self-contained folder" and "no
          # repo-absolute paths", which is what a machine's own rices needs.
          generator-relocatable = checks.generatorRelocatable {
            strillixRices = (pkgsWalk.discover pkgs).strillix-rices;
            ricesRoot = ./rices;
            expected = builtins.toJSON {
              manifest = ricesLib.manifestAttrs;
              registry = ricesLib.registryAttrs;
            };
          };
          # The built strillix stages an edited built-in rice the way a host does
          # (`rice refresh`, `rice mode stage`, `rice stage`) over the real
          # nix-instantiate; the run tree must carry the machine's copy
          # (lib/checks.nix's Check 15).
          generator-runtime =
            let
              builtIn = ricesLib.builtIn {
                declared = "barcarolle";
                available = [ ];
              };
            in
            checks.generatorRuntime {
              strillix = inputs.aoide.packages.${system}.strillix;
              strillixRices = (pkgsWalk.discover pkgs).strillix-rices.override {
                rices = builtIn;
                builtin = {
                  declared = "barcarolle";
                  rices = builtIn;
                  packages = ricesLib.packagesFor builtIn;
                };
              };
              rice = "barcarolle";
            };
          # VM boot test — boots the Aoide desktop config headless and asserts
          # the stack comes up (multi-user.target, aoide on PATH,
          # greeter enabled, aoided + shellbridge user services active, graph
          # commands pass).  Requires KVM on the build host.
          vm-boot = import ./tests/vm-boot.nix { inherit pkgs inputs lib; };
          # The login screen and the screen lock on a graphical VM: the
          # Quickshell greeter and LockHost for a rice that ships faces, ly and
          # hyprlock for one that does not. Requires KVM on the build host.
          vm-lock-greeter = import ./tests/vm-lock-greeter.nix { inherit pkgs inputs lib; };
          # Static artifact is genuinely portable — zero PT_INTERP segments,
          # no baked-in /nix/store path, schema/guide run with no nix on
          # PATH (see lib/checks.nix's Check 8 and tests/portability.nix).
          # Runs against aoide-static, never packages.default (which is
          # dynamically linked and legitimately fails both assertions).
          portability = checks.portability inputs.aoide.packages.${system}.aoide-static;
        }
      );

      # ── Dev shells ─────────────────────────────────────────────────────────
      # `default`: Rust (cargo/rustc) + nix tools. This is the build surface
      # the CLI/daemon agents develop in.
      # `testing`: distrobox + podman, for tests/distrobox.md's manual
      # portability suite. Kept separate from `default` — container tooling
      # is a test-tooling concern, not everyday-dev weight. `/etc/subuid` and
      # `/etc/subgid` already carry ranges for the user by NixOS default (no
      # `virtualisation.podman` configured anywhere), so rootless podman/
      # distrobox works from this shell with no host configuration — a
      # dendrite was considered and rejected: test tooling is developer
      # environment, not a host capability.
      # `desktop`: the GTK and WebKit inputs for pkgs/aoide-desktop, not `default`.
      devShells = forAllSystems (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
        in
        {
          default = pkgs.mkShell {
            name = "aoide-dev";
            packages = with pkgs; [
              # Rust — aoide CLI + aoided daemon
              cargo
              rustc
              rustfmt
              clippy
              rust-analyzer
              # Nix tooling
              nixfmt
              nil
              deadnix
              statix
              # The two-mesh harness makes its test CA with openssl
              openssl
              # The https tests front their charter addresses with socat
              socat
              # The two-mesh fence raises its loopback with ip and probes with curl
              curl
              iproute2
            ];
          };

          testing = pkgs.mkShell {
            name = "aoide-testing";
            packages = with pkgs; [
              distrobox
              podman
            ];
          };

          desktop = pkgs.mkShell {
            name = "aoide-desktop";
            nativeBuildInputs = with pkgs; [
              pkg-config
              cargo
              rustc
              clippy
            ];
            buildInputs = with pkgs; [
              webkitgtk_4_1
              gtk3
              libsoup_3
              glib
              cairo
              pango
              gdk-pixbuf
              at-spi2-atk
              harfbuzz
              librsvg
              openssl
            ];
            # The headless smoke run: cage is the compositor, grim takes its
            # screenshot. The font is the one text the smoke page draws with.
            packages = with pkgs; [
              cage
              grim
              dejavu_fonts
            ];
            FONTCONFIG_FILE = pkgs.makeFontsConf { fontDirectories = [ pkgs.dejavu_fonts ]; };
            # The VM has no /run/opengl-driver, so libglvnd finds no EGL vendor
            # and WebKit's eglGetDisplay fails. These point at the shell's mesa.
            __EGL_VENDOR_LIBRARY_DIRS = "${pkgs.mesa}/share/glvnd/egl_vendor.d";
            LIBGL_DRIVERS_PATH = "${pkgs.mesa}/lib/dri";
            GBM_BACKENDS_PATH = "${pkgs.mesa}/lib/gbm";
          };
        }
      );

      # ── Formatter ──────────────────────────────────────────────────────────
      formatter = forAllSystems (system: nixpkgs.legacyPackages.${system}.nixfmt);
    };
}
