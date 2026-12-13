# Aoide Contracts

Versioned interfaces. The flake's `checks` fail a merge that breaks one; `aoide
update` detects contract bumps and routes them through the update playbook
before the rebuild discovers them (see `concepts/Governance` in the wiki).

The paint binary `strillix` answers to the shorthand `strx`: one binary, the same
surface and output under either name (`strx` is a symlink in the same package).

Each contract carries a version. Bumping a version is a breaking change and must
land with a migration note in `rices/update-playbook.md`.

---

## 0. Design philosophy — everything is a plugin

Not a versioned interface; the rule the interfaces below are shaped by. It is
recorded here because every contract in this file is downstream of it.

**Everything is a plugin.** A capability enters Aoide by *existing* at a
conventional path, declaring what it needs by *name*, and being removable
without a trace: delete the file and its one catalogue line, and nothing else
in the tree knows it was there. That line — in `modules/default.nix`'s
catalogue — is the only place a module file is named.

The repo already runs this way and did before it had a name for it. A dendrite
is one file (or one directory) plus **one catalogue line**, and no second list
follows it. `lib/pkgs.nix` discovers `pkgs/*`, and `lib/rices.nix`'s
`discover` finds `rices/<rice>/` — each a directory's one typed scan
(§2, §5) — the same way. `lib/walk.nix` is gone: a host imports what it
selected, and the check that catches a stray `.nix` in a rice folder reads the
directory itself. `modules/nucleus/default.nix` names its own files in
directory order: it is the unconditional option contract, so a layer nothing
selects has no name to be reached by, and its one line per file is what puts
them in the tree. The services every host carries are not in it: they are
catalogue entries, members of the `nucleus` aggregation. Each of those modules
is switched on by selection alone: its body is unconditional and it reads no
switch of its own. A widget resolves through `StagingEngine.resolveRice(rice,
slot)` — by slot *name*, falling back to sonata — so no surface ever imports a
concrete widget (§5). Paint dendrites read only the closed namespace whitelist
house rule 5 enumerates (`AGENTS.md` owns the list): named services, never
another module's internals. The catalogue is also what the selection
constructor reads: habit's composition (`inputs.habit`, exported as
`lib.composition`) resolves a host's selection in a pass that runs before any
module graph exists and imports only what that pass kept — a provider registry
resolves to the alternative the host named, and a file nothing selected is
never read.

Two names for the halves, taken from **Cordis** — *A Programming Paradigm for
Spatiotemporal Composability* (Shi, Zhang & Cui; preprint 2026-08-13,
`github.com/cordiverse/paper`), the plugin kernel under DeepSeek Harness, where
the model adapter, tool registry, session log and agent loop are all swappable
the same way:

- **Spatial composability** — a component declares its dependencies by service
  name and waits for them, instead of importing an implementation. Ours:
  `strillix.theme`/`strillix.layout`, slot names, the stage files in §4, the
  `aoide schema --json` tree that both doors generate from.
- **Temporal composability** — a component's effects are *revertible*: removing
  it unwinds everything it installed. Ours: `rice draft save`/`drop`, the
  staging→declare→rebuild boundary, and NixOS generations underneath. A change
  that cannot be backed out is not finished.

This is Nix's own thesis (declarative, additive, atomically reversible) applied
above the nix layer, and it is why the three doors — CLI, MCP, and A2A — are
one implementation with three façades rather than three features.

**What it forbids, concretely:** a second place a module file is named; a
module reaching into another module; a capability that only exists inside one
consumer; an effect with no inverse. When a design choice is open, take the one
that can be deleted.

### Enable facts — how a lane reaches nucleus

A lane cannot be read (first rule above), so the one question every layer has
to ask — *is there a shell / a session on this host?* — is answered by a FACT
that nucleus declares once, in `modules/nucleus/options.nix`. Each `enable`
fact is set only from its owner's directory: `false` unless the owner's module
is in the host, and a file of that dendrite sets it `true`. The module gets
there by selecting the dendrite or by a lane importing the owner's files by
path (`strillix`'s runtime imports `quickshell/system.nix`). `strillix.quickshell.config` defaults `null`, and
`strillix.wallpaper.provider` names the active alternative by defaulting to the
shell's own layer:

| Fact | What it means | Set by |
|---|---|---|
| `strillix.quickshell.enable` | a Quickshell shell surface exists here | its dendrite's system half, `dendrites/quickshell/system.nix` (the package and the `strillix-quickshell` service), which sets it `true` |
| `strillix.quickshell.config` (`nullOr str`, `null`) | the directory a shell runs; `null` is the bare case — package installed, no shell service | whoever supplies one: a lane, or the host |
| `strillix.enable` | the strillix runtime is present: the paint/rice binary is installed (`pkgs.aoide.strillix`) and the shell is wired | `dendrites/strillix/runtime.nix`, which every `strillix` component provider imports by path, and which sets it `true` |
| `strillix.stylix.enable` | the theme is baked at build time, painted by nix | its dendrite, `dendrites/stylix.nix`, which sets it `true` |
| `strillix.rices.greeter` (`nullOr (attrsOf str)`, `null`) | the declared rice's `greeter` slot record `{ owner, file }`; non-null switches the greeter lane from ly to greetd + the rice's Quickshell face | the selection hook (`lib/strillix.nix`, over `lib/rices.nix`'s `greeter`), beside `strillix.rices.builtIn`; not a host |
| `strillix.wallpaper.provider` (`str`, `"quickshell"`) | WHICH provider paints a rice's wallpaper here — the one fact that names an alternative rather than a capability | the chosen provider of the `wallpaper` registry (`dendrites/wallpaper/*`): `strillix` writes `"quickshell"` (the shell's own layer), `skwd-wall` writes `"skwd-wall"` |
| `strillix.components` (`attrsOf { provider; actions }`, `{ }`) | which component slots this host filled (`bar`, `launcher`, `powermenu`, `notifications`, `wallpaper`, `dock`, `calendar`, `switcher`, `lock`, `greeter`, or a consumer's own) and by which provider | each slot's chosen provider, in its own entry; published as `run/qml/components.json` (§4) |

The dendrite that owns a fact sets it `true`. The guard is `mkFact` in
`modules/nucleus/options.nix`: it reads the winning definitions and refuses any
whose file is neither the owner (the catalogue's file, or any file under the
catalogue's directory, or under `modules/dendrites/<name>/` when the catalogue
names none) nor the nucleus default, and refuses a tie
between the owner and a host write. So a host write that takes effect fails
eval, whether or not a dendrite is selected (a plain or `mkForce` write, or any
write while the owner is unselected). A host `mkDefault` that the owner outranks
never reaches the guard: it is dropped without error and cannot change the
value. Every reader then reads the FACT — never the owning lane's own option, and never
through one lane to reach another. That is the one place house rule 5 must hold
in both directions at once: the other dendrites and sibling lanes alike need to
know
whether a session exists, and neither may name the lane that made one. A lane
reading a fact is reading the contract's own declaration rather than another
module's internals; which of these names a *paint dendrite* may read is
whatever `AGENTS.md` rule 5's list currently enumerates.

`aoide.sessionTarget` is the same seam answering a different question — *which
target does `aoided` anchor to?* It is declared in the core half
(`pkgs/aoide/module/options.nix`), defaults to `default.target`, and a painting
lane sets it to `graphical-session.target`; the unit that reads it never learns
which lane did.

### The corollary for Quickshell: render surfaces only

**Quickshell paints; it never *is* the capability.** Every QML file in
`modules/dendrites/strillix/` and `rices/*/widgets/` is a render surface
that picks up an agnostic bridge or API by name. State, policy, IPC and system
access live behind a bridge (a CLI command, a stage file in §4, an IPC socket) that
is reachable **with only a shell**.

The test, applicable to a file you have never seen:

> Delete every `.qml` in the repo. Is this capability still reachable from a
> terminal? **No → it is in the wrong place.**

So: **a new API lands as a bridge first, and the QML picks it up second** — never
the reverse, and never only in QML. A surface may read, arrange, animate and
draw; it may not own the only copy of a fact, shell out to do work a command should
do, or decide policy.

#### The paint test — lane QML vs rice QML

The terminal test above decides **bridge vs QML**. This second test decides
where a file that already passed it lives: the lane keeps agnostic bridges and
APIs, the rice keeps everything that paints (§5). **A lane is not a component
library** — a shared visual component's home is the rice's `widgets/` dir under
an uppercase name, not `pkgs/strillix-shell/qml/`.

> A file stays in `pkgs/strillix-shell/qml/` **iff all three are YES**:
>
> 1. **Rice-blind.** Does the file name zero aesthetic decisions? Reading
>    `theme.paletteFg` is fine — that is picking up an API. *Deciding* that a
>    gauge is drawn `[▓▓░░]`, that a frame wears a pediment, that a face is a
>    kaomoji, that a morph takes 340ms because that is the house tier, or that
>    the accent cycle runs rust→murex→aegean — those are not.
> 2. **Rice-plural.** Would a second, unrelated rice use this file **unchanged**?
>    Not "could be adapted to". Unchanged.
> 3. **Bridge or mechanism.** Is its job one of exactly three: (a) publish system
>    or aoide state as **data**; (b) resolve, host, or inject a rice's own QML;
>    (c) be the process entry point that wires (a) into (b)? "It draws something
>    reusable" is not a fourth category.
>
> Any NO → it belongs in `rices/<rice>/widgets/`.
>
> **Tie-breaker**, when an agent honestly cannot call question 2: *would a
> reviewer file this file's diff under "design change"?* If yes, it is rice. A
> lane file's diff is always a mechanism change.
>
> **What the test is not.** It is not "does it paint" — `WidgetSlot` is an
> `Item` and `SurfaceSlot` hosts a `PanelWindow`, and both are lane. It is not
> "is it a `QtObject`" — `MoodFaces` and `MorphState` are `QtObject`s and both
> are rice. It is not line count — `AudioColonnade` is 1940 lines of rice and
> `StrillixIpc` is 24 lines of lane. It is not "is it shared" — shared across
> *widgets* is not shared across *rices*, and only the second earns a lane home.
>
> **The corollary for a new API**: a new capability lands as a lane bridge that
> answers **with data**, never with a component to instantiate, and the rice
> picks it up by name. Concretely: a lane bridge exposes `paletteAccent`; it
> does not expose `ctxBar()`. If the natural shape of the new thing is "a
> component every widget instantiates", it is not an API — it is a rice helper,
> and it goes in `widgets/` with an uppercase name.

Question 3 is the load-bearing one, and it is where every genuine argument in
this tree lives. The same text sits in
`pkgs/strillix-shell/qml/slots.md` — one wording, two homes, because a
ricing agent reading about where to put a helper is exactly the agent who needs
the rule.

---

## 1. Note schema — **v0**

The single seam between the frozen nix layer and the live desktop. Facets read
`strillix.theme` (the dress) and `strillix.layout` (the structure) and
**nothing else** — an enumerated, closed pair, not an open `aoide.*` (AGENTS.md
house rule 5). Both are declared in `modules/nucleus/options.nix`.

Notes are Aoide's design-token layer; the container format remains the W3C
design-tokens format. v0 lives inside the (future) W3C design-tokens container;
the semantic and component tiers are the open v1 design-system work. v0 is
deliberately minimal:

### Palette tier (closed — base16-derived)

| Key       | Type          | Default     | base16 |
| --------- | ------------- | ----------- | ------ |
| `palette.bg`     | hex `#rrggbb` | `#1e1e2e` | base00 |
| `palette.fg`     | hex `#rrggbb` | `#cdd6f4` | base05 |
| `palette.accent` | hex `#rrggbb` | `#89b4fa` | base0D |
| `palette.urgent` | hex `#rrggbb` | `#f38ba8` | base08 |

### Polarity field (v0 — `polarity`, beside `palette`)

A palette brings its polarity: the register its base16 ramp reads as. It is one
top-level scalar beside `palette`, and the two values are exactly these — this
is a VALIDATED key, unlike the baked-only font tier's convention (§1's font
tier): a document that carries it must spell one of these two.

| Key        | Type                 | Default   | Consumer                        |
| ---------- | -------------------- | --------- | ------------------------------- |
| `polarity` | `"light"`/`"dark"`   | `"light"` | the stylix lane → `stylix.polarity` |

`rice lint` refuses anything else — a misspelling, a number, a `{ $value }`
note object — by name; `null` (or the key absent, the ordinary case for a
document written before the field existed) is "no opinion" and the option
system's `"light"` stands. Unlike every colour tier, NO engine emitter carries
it: `theme resolve` and `emit stage`/`hyprctl`/`osc`/`file`/`kitty`/`hyprlock` are
byte-identical with and without it (`theme_goldens`' polarity fixture pins
that), because it is not a colour a surface paints — it is the register the
baked fan-out derives its colours from.

**Baked only, the font tier's posture** — but carried, not dropped. A rice
declares it in BOTH halves: `strillix.theme.polarity` in `rice.nix` (what the
stylix lane actually reads, through the option) and the same value in its
`theme.json` beside `palette` (§4), which is the notes-document record of it
and what `rice compose` copies for a scaffolded rice. GTK/Qt and Stylix read
the option at build time, so flipping it lands on the user-gated rebuild (§2):
`rice stage` does not apply it and `strx rice stage` makes no call for it. The
committed `theme.json` reaches `/stage/theme.json` through the activation
seed like every other top-level key (§4), so a staged document may carry a
`polarity` field — data nothing reads today, kept for a future live reader, and
never a claim that staging applied it.

### Component tier (v0 overrides — `bar.*` / `notif.*` / `window.*`)

Each field is `nullOr hex`; `null` means "fall back to the palette". Facets
apply the fallback, not the option system.

| Key                     | Falls back to     |
| ----------------------- | ----------------- |
| `bar.bg`                | `palette.bg`      |
| `bar.fg`                | `palette.fg`      |
| `bar.accent`            | `palette.accent`  |
| `notif.bg`              | `palette.bg`      |
| `notif.fg`              | `palette.fg`      |
| `notif.urgent`          | `palette.urgent`  |
| `window.border`         | `palette.accent`  |
| `window.borderInactive` | `palette.bg`      |

Hex format: `#?[0-9a-fA-F]{6}` (leading `#` optional). The theme engine
(native Rust, `crates/strillix-rice/src/theme/`) owns the authoritative `rice lint`
validator; the option type is a permissive gate only.

### Geometry tier (v0 optional overrides — `geometry.*`)

Additive-optional (same status as the base16 tier): every field is `nullOr`,
defaulting to `null`. A notes file with no `geometry` block behaves exactly
as before — the compositor lane applies the fallback, not the option
system. Rides `/stage/theme.json` for live application: `strx rice
stage` live-applies this tier (plus `window.border`/`borderInactive`) via
best-effort, guarded `hyprctl` calls (a config reload, then one `hl.config` eval) — see
§4's staged-geometry paragraph — in addition to baking the value at build time into
`hyprland.lua`. The option set is the rice's AND the host's: a host may set
any field (a host-wide `blurEnabled = false`, a `terminalOpacity` for one
rice), and the value the option resolves to is what the baked files carry and
what the declared twin and `/declared/venue.json` (§4) publish, so a
re-stage of the declared rice reproduces the bake.

| Key                  | Type          | Fallback | Hyprland option        |
| --------------------- | ------------- | -------- | ----------------------- |
| `geometry.gapsOut`    | `nullOr int`  | `8`      | `general:gaps_out`      |
| `geometry.gapsIn`     | `nullOr int`  | `6`      | `general:gaps_in`       |
| `geometry.borderSize` | `nullOr int`  | `2`      | `general:border_size`   |
| `geometry.rounding`   | `nullOr int`  | `0`      | `decoration:rounding`   |
| `geometry.blurEnabled`| `nullOr bool` | `true`   | `decoration:blur:enabled`; live, also `plugin:hyprglass:enabled` + `plugin:hyprglass:layers:enabled` |
| `geometry.blurSize`   | `nullOr int`  | `8`      | `decoration:blur:size`  |
| `geometry.blurPasses` | `nullOr int`  | `3`      | `decoration:blur:passes`|
| `geometry.terminalOpacity` | `nullOr number` in [0, 1] | the host's bake (kitty.conf) | none — kitty `background_opacity` (live only; see below) |

Border *colours* (`window.border` / `window.borderInactive`, component tier
above) already map to `col.active_border` / `col.inactive_border` and are
unaffected by this tier. `blurEnabled` also switches hyprglass (the
liquid-glass plugin the compositor lane loads), on BOTH fan-outs: the baked
`hyprland.lua` takes hyprglass's two enable keys (`enabled` and
`layers.enabled` in its `hg.config` call; `plugin:hyprglass:enabled` and
`plugin:hyprglass:layers:enabled` by option name) from this same field, and a
live stage sets them through `hl.config`, behind the guard the bake's own
hyprglass block uses (`if hl.plugin.hyprglass then … end`), so a host that
never loaded the plugin still takes the rest of the stage. So a rice with
blur off reads glassless whether it booted or was staged, and one with blur on
gets it back on either path.

A live stage resets, then overlays: `strx rice stage` (and every other
writer that applies a rice to the compositor, `rice mode stage`/`declarative`,
`rice back` and `strx reload`) first runs `hyprctl reload config-only`, which
re-reads the host's baked `hyprland.lua`, then sets, in one `hyprctl eval` of
`hl.config`, only the fields the rice has an opinion about. So a field with no
opinion shows the HOST's baked value, whatever the previous rice or an
out-of-band `hyprctl eval` left, and no baked value is copied into cargo. On a
host whose bake carries the declared rice's geometry, a no-opinion staged rice
shows that bake, as a booted desktop does. A rice with no `blurEnabled`
opinion sets neither `decoration:blur:enabled` nor the hyprglass pair, so the
glass a blur-off rice turned off does not outlive it.

`terminalOpacity` is the one geometry field that is not a Hyprland option:
it is kitty's `background_opacity`, and it is live-side only. A rice with no
opinion (`null`) shows the HOST's bake, the `background_opacity` in the host's
kitty.conf; there is no Aoide constant and nothing in cargo copies it. TWO
files carry a rice's value, and kitty reads them in order — the DECLARED
fragment first, the STAGE second:

- `/declared/terminal-opacity.conf` (§4) is one
  `background_opacity <n>` line the activation seed writes from the declared
  rice's effective value (the host's geometry included), and DELETES when
  there is none. It is what a host that has never staged anything opens its
  terminal at — without it, a fresh declarative boot would keep the bake
  while the glass beside it already followed the rice.
- `/stage/terminal-colors.conf` (§4) is the staged rice's colours plus,
  only for a rice with an opinion, its own `background_opacity` line, written
  by `rice stage`; every open kitty then reloads its own config
  (`kitty @ load-config`).

The kitty dendrite includes the declared file BEFORE the staged one
(`modules/dendrites/kitty.nix`, both `mkAfter` after Stylix's baked
base16 include): kitty takes the LAST value a repeated key sets, so an
opinionated stage stays authoritative, a stage without one falls through to
the declared fragment and then the bake, and the declared truth covers the
never-staged case. Nothing bakes a rice's own value into `kitty.conf` itself
(that dendrite reads no `strillix.theme`), so a new kitty takes it from those
two includes. `theme lint` rejects anything but a plain number in [0, 1] or
`null`.

### Wallpaper-art tier (v0 — the wallpaper note)

| Key         | Type            | Default | Falls back to                          |
| ----------- | --------------- | ------- | -------------------------------------- |
| `wallpaper` | `nullOr path`   | `null`  | the stylix lane's deterministic solid-colour PNG |

A literal nix path (copied to the store — never a `rice/` runtime read). The
the stylix lane bakes it as the base-context image; `null` bakes the solid-colour
fallback derived from `palette.bg`.

### Font tier (v0 optional overrides — `fonts.<role>`)

| Key               | Type                    | Default | Falls back to                                       |
| ----------------- | ----------------------- | ------- | --------------------------------------------------- |
| `fonts.monospace` | `nullOr {package,name}` | `null`  | the stylix lane's own face (Linux Libertine Mono O) |

The face the rice wears, per Stylix font role — `monospace` is the one role a
rice uses today: the terminal, where agents live. The role's shape IS Stylix's
own (`{ package, name }`) because that lane is the tier's one consumer and
passes the value through untranslated; `package` is a literal nix value (the
`wallpaper` note's precedent), required, so a face nothing installs cannot
silently fall back. The remaining roles (`sansSerif`, `serif`, `emoji`, and
`sizes`) stay the lane's.

**Baked only** — the `wallpaper` tier's posture, not geometry's: no
`stage/theme.json` twin and no engine schema entry, because nothing at runtime
reads a face and a terminal cannot be re-faced mid-session. The tier lives in
`rice.nix` alone: a rice does not mirror it into `theme.json`, since the
activation seed copies that document into `/stage/theme.json` verbatim
(§4) and nothing on the live side would read the copy. "No lint rule" is a
CONVENTION, not an enforced one: the theme schema closes `palette`, `base16`,
each component group and each widget record, but it never walks a document's
top-level keys — as `geometry` and `wallpaper` show — so a stray `fonts` key
in a rice's `theme.json` passes `rice lint` and rides the seed into the stage
file unread, rather than being rejected. A face change lands on the user-gated
rebuild (§2), and staging another rice does not re-face the terminal. Wanting a
live face is wanting a new emitter (OSC 50 against the terminal), not a change
to this tier.

### Override tier (v0 additive — venue recolour, `override.*`)

`strillix.theme.override.{bg,fg,accent,urgent,hot}` (each `nullOr` hex, default
`null`) is the one tier of the theme the VENUE authors, never the rice.
Semantics — the **recolour rule**: each set anchor rewrites every theme
colour equal to the rice's AUTHORED value for that anchor (palette, base16
slots, component-tier literals), computed in one simultaneous pass against the
authored values, in BOTH fan-outs — the baked Stylix scheme and the
`/stage/theme.json` activation seed. A recolour, never a re-key: slots
not carrying an overridden anchor's value stay the rice's (the ramp is the
rice's voice; wanting a different ramp is wanting a different rice). `hot`
overridden while the rice left it `null` sets `palette.hot` directly.
Consumers apply the rule through `lib/theme.nix`: the baked fan-outs call
`resolve` against the option set, the activation seed calls `stagePatch`
against the committed document — same two passes, same order, same
precedence, so the fan-outs cannot disagree. Read-side only: the option
system keeps storing the rice's authored values inert; no config-side
`mkForce`, so no option-system recursion. The RUNTIME writers of
`/stage/theme.json` (`strx rice stage`, `rice mode stage`, `reload`'s
staging arm — §4) derive every rice from the runtime rices, the place a
rice is edited. For the DECLARED rice they then lay the venue's slots over it
(`/declared/venue.json`, §4 — `lib/theme.nix`'s `venueDelta`, the venue's
part of the declared rice: the slots it recolours and the geometry it sets),
so the venue wins on those fields and an edit to the rice shows everywhere
else, while the rule itself stays in nix and Rust overlays only the data it
is handed. Staging
any OTHER rice applies no venue: the rule is the VENUE recolouring the rice it
declares. `rice mode declarative` is the one writer that restores declared
truth instead: its re-pin reads the declared twin
(`/declared/theme.json`, §4), recolour included, and an edit to the
runtime rice stays out of it.

| Key                | Type          | Default | Recolours       |
| ------------------ | ------------- | ------- | ---------------- |
| `override.bg`      | `nullOr hex`  | `null`  | `palette.bg` and its twins |
| `override.fg`      | `nullOr hex`  | `null`  | `palette.fg` and its twins |
| `override.accent`  | `nullOr hex`  | `null`  | `palette.accent` and its twins |
| `override.urgent`  | `nullOr hex`  | `null`  | `palette.urgent` and its twins |
| `override.hot`     | `nullOr hex`  | `null`  | `palette.hot` and its twins; sets it directly when the rice left it `null` |

Additionally, `override.base16.<slot>` / `override.{bar,notif,window}.<field>` set
that ONE named key slot-exactly — no propagation, no participation in the
recolour pass — and a named key wins over the recolour on its own slot;
naming a `base16` slot when the performed rice carries no base16 scheme is an
eval error.

**Migration to v1:** the update playbook migrates `rices/*/rice.nix`
and `theme.json` from v0 to v1 when the design-system workstream lands v1.

---

## 2. Dendrite shape — **v2**

A dendrite is one file (or a directory with `default.nix`) at
`modules/dendrites/<name>`, named once in `modules/default.nix`'s catalogue.
**v2 is a plain module**: the file is an ordinary NixOS module, and habit's
composition splits a selected one into two halves when it wraps it. The
module's own settings are its system half; what it sets under `habit.home` is
its home half, a Home Manager module handed to each user the dendrite reaches.
The other form is a **byClass record**, `{ nixos = …; homeManager = …; }`: a NixOS
module and a Home Manager module, with at least one of the two. It is data, not a
module: its catalogue line names it as `{ byClass = <file>; }` (or the record inline),
and `lib/by-class.nix` renders that marker into the plain module habit reads, which
imports the `nixos` module and sets `habit.home` to the `homeManager` module. The
constructor renders it lazily, so a record's file is read only when a host selects the
entry, and a file that is not a record is refused by name. This repo is the shape's
only consumer, and dxflake pins its own revision rather than following this one.

```nix
# modules/dendrites/<name>.nix
{ config, lib, ... }:
{
  options.aoide.<name>.<setting> = lib.mkOption { … };   # only what the body reads

  config = {
    # a dendrite carries its own dependencies (narrowest scope wins)

    habit.home = { pkgs, ... }: {
      # the user's half, if it has one
    };
  };
}
```

The module declares the options its body reads, if any, and its body is
unconditional, so selecting the dendrite is what turns the capability on. The
constructor (habit's composition) imports the file of what a host selected and
nothing else. A condition around `habit.home` carries down to what the half
sets, but not to its `imports` or `options`, which habit reads before any
condition is forced and refuses under one: such a half states them in a
`habit.home` of its own outside the guard.

Rules:

- **No switch of its own.** Selection is the switch: a dendrite declares no `aoide.<name>.enable`, and its body is unconditional.
- **A capability with alternatives is a provider set**, `{ providers.<p> =
  <path>; }` and nothing else, in one of two places: a directory whose
  `default.nix` is the set (`compositor`, `wallpaper`), with the directory as
  the catalogue entry, or the catalogue entry's own value, written inline
  (the component slots: `bar = { providers.strillix = ./dendrites/strillix/bar.nix;
  };`). Either way a provider file is named once, by the set, and the host
  picks one by name (`habit.dendrites.<slot>.provider`); a slot enabled with
  no provider fails eval naming the ones it has. An inline provider target may be
  a byClass record, `{ byClass = …; }`. A set held in a file may not: rendering a
  marker there would import that file for every host, so habit reads the marker
  as a module and refuses it.
- **A dendrite never reads another module** — only `config.aoide.*` options it
  declares itself, plus stock NixOS options.
- **Growth is additive**: a new dendrite is a new file plus one catalogue line,
  and that line is the only place the file is named. Upstream merges stay
  conflict-free by construction.
- **Shelving opt-out**: prefix a filename with `_` (`_wip.nix`) — a
  `_`-prefixed file is not catalogued and so is not a module, shelved without
  being deleted. Any path containing `/_` is skipped.
- Subfolders under `modules/dendrites/` are grouping only; a file inside one
  still needs its own catalogue line to be selectable.
- **A half another lane brings is a plain pair imported by path.** habit reads
  `habit.home` only on the selected module's top level, and applies a
  catalogue entry under its own key rather than its path, so a capability that
  more than one lane brings (the shell: `quickshell` and `strillix`'s runtime; the
  strillix runtime: `strillix` and every `strillix` component provider, except the
  greeter's, which runs before login and so brings none) lives in two plain
  files with no `habit` key — a system half and a home half
  (`dendrites/quickshell/{system,home}.nix`). The catalogue entry is a wrapper
  `{ imports = [ ./system.nix ]; habit.home.imports = [ ./home.nix ]; }`, and
  every lane that brings the capability writes the same two imports, so the
  module system lands each half once. The home import is always a list in
  `habit.home.imports`, never `habit.home = ./home.nix`: habit unifies a bare
  path into a module with no key, and two lanes would apply it twice. The home
  half closes over the system config through an internal `deferredModule`
  module, reached through the forwarded options: NixOS passes them through
  Home Manager's `sharedModules`, a standalone home through
  `homeModules.nucleus` (`lib/strillix.nix` `standaloneNucleus`, which imports
  `homeNucleus`). No home half reads
  `osConfig`.

- **The front door is provider modules and rice bodies, never a slot.** A
  consumer takes `parts.<component>` (each component slot's `strillix` provider,
  a bare path) and `rices` (the committed rices' bodies) from the root flake,
  and names its own slot's providers beside them. It never takes Aoide's
  catalogue wholesale for a slot name it defines itself, because one name from
  two catalogues is a collision. A part needs the nucleus module, the overlay
  and the rice hook's `rice`/`borrow`/`ricesRoot`/`riceDirs` arguments, and
  value slots need habit >= 0.4.0 (PACKAGE-LAYOUT's "Parts and rices, from a
  consumer's side").
  Additive: no version bump.

A paint dendrite is a plain module like any other, and the ones whose fact
another lane reads set that fact `true`. A lane reads the FACT
`modules/nucleus` declares (`aoide.<name>.enable`), not an option another lane
declares itself: the cross-lane seam exists so that a consumer can ask "is
there a shell here?" without reading the lane that made one. What it may read
is exactly what root `AGENTS.md` house rule 5 enumerates — by reference, never
restated here, so the two cannot drift.

### Repo shape (the root is closed)

The repo root is **closed**: new content lands **inside the existing tree at
its designated place** — never a new root entry:

- wallpapers (wallpapers) → `rices/<rice>/assets/`
- chimes (sounds) → `rices/<rice>/sounds/`
- per-rice assets → `rices/<rice>/`
- module assets → next to their module, as a directory dendrite or provider dir

Content paths are looked up in the Rice Map (`concepts/Rice-Vocabulary` in the
wiki). Creating a new **closed** root entry is a **contract change**, not a
convenience: it lands here first, with review — not sprayed into the tree.

The root's actual contents, machine-readable — one `name kind` pair per line,
`kind` one of `closed-file` / `closed-dir` (the closed set this section
governs — adding one is the contract change above), `runtime-file` /
`runtime-dir` (gitignored working-tree state, never committed), or
`clutter-symlink` (nix build output, see below). A `name` ending in `*` is a
glob, not a literal entry:

```
AGENTS.md        closed-file
.claude          closed-dir
CLAUDE.md        closed-file
CONTRACTS.md     closed-file
docs             closed-dir
evals            closed-dir
flake.lock       closed-file
flake.nix        closed-file
.git             closed-dir
.gitignore       closed-file
hosts            closed-dir
lib              closed-dir
LICENSE          closed-file
modules          closed-dir
pkgs             closed-dir
README.md        closed-file
rice             closed-dir
statix.toml      closed-file
templates        closed-dir
tests            closed-dir
users            closed-dir
.pi              runtime-dir
.pi-subagents    runtime-dir
evidence         runtime-dir
log              runtime-file
run              runtime-dir
state            runtime-dir
result*          clutter-symlink
```

`runtime-*` entries: `.pi/` and `.pi-subagents/` (pi / subagent session
runtime), `evidence/` (Strillix preview and screenshot captures, regenerated by the
suites that take them — runtime-only, absent from disk today), `log`
(content-pipeline + audit runtime, newline-
delimited JSON — a **file**, not a directory), `state/` (account/usage runtime,
e.g. `state/usage.json`), and `run/` (the deployed Quickshell tree rsynced from
the store by home-manager, `modules/dendrites/strillix/runtime.nix`). All are
disposable and never committed. `.gitignore` also reserves `catalog/` and
`index/` for the same content-pipeline runtime; neither exists on disk today.

`clutter-symlink` covers the nix build-output symlinks `.gitignore` matches
with `result` and `result-*` — an expected byproduct of `nix build`, not part
of the closed root and not governed runtime state either. They are listed as
the glob `result*` rather than by name because how many exist, and what each
is called, changes with every build. `aoide soundcheck`
(`pkgs/aoide/crates/upkeep/`) computes the live set from `git check-ignore`
and reports it under its own `clutter` check at `info` severity; this list
reuses that term rather than inventing another one.

None of the `runtime-*` or `clutter-*` entries are ever committed, so none
are a contract change to add to or write into. Only the `closed-*` set is
governed; "closed" is this section's own term, and membership in it is not
the same question as whether git tracks the entry (`.git` is closed and
untracked both).

### Package shape (`pkgs/` is walked too)

`pkgs/` self-registers by the same walk `rices/` still uses
(`modules/` self-registers through the catalogue instead — one line per
dendrite — and
`modules/nucleus/`, the option contract, through its own `default.nix`). Drop
`pkgs/<name>/default.nix` — a `callPackage`-able derivation taking standard
nixpkgs args — and `lib/pkgs.nix` (the packages walker) discovers it into **all
four** consumers from one source:

- the flake `packages.<system>.<name>` output,
- the host overlay (`lib/strillix.nix`'s constructor, over `lib/pkgs.nix` → `pkgs.<name>` inside every module),
- the vm overlay (`tests/vm-boot.nix` — literally the same import), and
- a `pkg-<name>` flake check that builds it.

Rules:

- **Shelving opt-out**: prefix the dir with `_` (`pkgs/_wip/`) to hide it from
  the walker without deleting it (same `_` convention as `modules/`).
- **Names must not shadow nixpkgs**: because the overlay injects the name into
  `pkgs`, a collision would silently mask a stock attribute. The overlay's
  collision guard `throw`s a legible error on an accidental clash. A
  **deliberate** shadow of an unrelated attribute (Aoide's `melete` harness vs
  nixpkgs' `melete` font) is a reviewed exemption listed in
  `lib/pkgs.nix`'s `intentionalShadows`.
- **Special args**: `callPackage` auto-fills standard nixpkgs args. A package
  needing a non-standard arg overrides it with an explicit `//` after the call
  in `lib/pkgs.nix`'s documented escape hatch — kept there (not in `flake.nix`)
  so the flake output and both overlays still read the one set.

Adding a package is **one new folder** — never an edit to `flake.nix` or `lib/`.

---

## 3. `aoide schema --json` output — **v0**

The machine-readable capability backstop at any agent tier. The MCP tool list
generates from it (`concepts/Agent-Interface`). Owned by the CLI (Agent B).

Top-level shape (stable keys):

```json
{
  "schemaVersion": "0",
  "aoide": "0.0.22",
  "commands": [
    {
      "path": ["rice", "compose"],
      "summary": "Scaffold a new rice under rices/<name>/ by copying --from's notes.",
      "args": [
        { "name": "name", "type": "string", "required": true }
      ],
      "flags": [
        { "name": "from", "type": "string", "description": "Source rice to copy notes from (default \"sonata\")." }
      ],
      "gated": false,
      "implemented": true,
      "exitCodes": { "0": "ok", "2": "usage", "1": "error" }
    }
  ]
}
```

Contract guarantees:

- Every command takes and emits `--json`.
- Errors are structured with meaningful exit codes.
- All operations idempotent; output reports exactly what changed.
- `gated: true` marks operations that route through the user rebuild gate.
- `implemented` (bool) — does this command actually run, or is it still a
  walking-skeleton stub (`dispatch()` returns the not-implemented envelope
  without calling a handler)? **Additive** (CONTRACTS.md §6 phase B): no
  version bump, same additive discipline as §1/§4's optional tiers — it lets
  a discovery consumer filter to only the live commands without a second
  command inventory. The A2A AgentCard (§6) is the first such consumer: its
  `skills` list is the commands with `implemented: true` and `doors` naming
  `a2a`, then `send` and `spawn`, which the card describes by hand (see §6).
- `examples` (optional string array) — invocation samples shown by
  `aoide <command> --help`. **Additive**, same discipline as `implemented`:
  omitted from `schema --json` entirely when empty, so a command without
  examples serializes byte-identical to before the field existed; consumers
  simply see the key when present.
- `internal` (optional bool, default omitted = `false`) — hook-plumbing a
  harness drives, never a human typing it directly (`session start/phase/
  end/hook`, task #101 R1 of the command-defrag lane). **Additive**, same
  discipline as `implemented`/`examples`: omitted from `schema --json`
  entirely when `false`, so a non-internal command serializes byte-identical
  to before the field existed. It hides noise from the HUMAN listing only
  (`aoide guide`'s command table skips `internal` rows) — every other door
  (`schema --json`; the MCP tool list and the A2A AgentCard list an internal
  command only where its `doors` name them) still enumerates it; `internal`
  is not a second
  `implemented`-style capability filter, it is purely a display hint for one
  consumer.
- `approves` and `launches` (optional bools, default omitted = `false`) — the
  marks the desktop app reads to refuse a grant that names the verb. `approves`
  is set on a verb that approves or denies a hold, re-parents, answers for a
  person, or types into a session, or that reaches a check that refuses a door
  that cannot approve. `launches` is set on a verb that starts an agent, or arms
  a timer, a sweep or a listener that starts a program later. The desktop app's
  floor also refuses six classes by name: the custody, trust and self-change
  verbs, Melete's tools, Mneme's writes and any Eidolon exec. The verbs among
  them carry neither mark, even where a rule fits one. The floor refuses, too, a
  grant for any call that carries `--node` or `--typed`. A verb is marked for
  what its own handler does: an action it hands to the dispatcher carries the
  marks of the verb it dispatches. `schema --json` shows which verbs carry each
  mark, and the golden snapshots in cli/src/registry.rs pin them. **Additive**,
  same discipline as `internal`: each key is omitted entirely when `false`, so
  an unmarked command serializes byte-identical to before. `Command::check`
  reads neither mark.
- `kind` and `verb` (optional strings; a blank key means "not decided yet"): the
  object a command is about, and what it does to that object. `kind` is one name
  from `KINDS` in `aoide-protocol`'s `registry.rs`; `verb` is one of `VERBS`:
  `list` a set, `show` one object, `watch` a stream a person reads, `act` on
  one, and `serve`: the command runs until something ends it and is not a stream
  of records (that is `watch`). A daemon, a listener and an adapter are `serve`.
  A command about no object says `none` for its kind, and `none` or `serve` for
  its verb; no other kind takes either.
  aoide's registry checks the value sets
  with `aoide-test-support`'s `every_command_has_a_kind` (the cli crate's test),
  and the core golden in cli/src/registry.rs pins every command's pair and each
  kind's verb coverage, with each `n/a` cell's reason as text. Strillix does not
  run that check yet: when strx tags its commands, its registry test makes the
  one call. `Command::check` reads neither key. In this section `kind` means a
  command's object only: the event feed's own `"kind"` lines and a refusal's
  `refusal.kind` keep their meanings. **Additive**, same discipline as
  `approves`: `schemaVersion` stays `"0"`, since a blank key is omitted and a
  declared one adds a key no consumer must read. `strx schema --json` stays
  byte-identical until Strillix declares its kinds.
- The `ask` kind (`aoide ask list`, `aoide ask watch`, `aoide ask answer`) is the
  open asks the `eidolon web` doors report, read from the `asks.json` section
  below. `list` and `watch` are reads, `answer` is `act` and approves. `list` and
  `answer` take CLI and Daemon doors only; `watch` takes the CLI door only.
- `doors` (optional string array on a command, and on a flag) — the doors that
  may call the command, from `cli`, `daemon`, `mcp`, `a2a`, `net`. **Additive**, same
  discipline: omitted from `schema --json` when it is the default `["cli",
  "daemon"]` (the terminal, and the aoided socket the terminal forwards
  through). A flag's `doors` is omitted when empty, which means the command's
  doors. Absent = `["cli","daemon"]`: a command closed to MCP and A2A until it
  declares them. `Command::check` is the one validator: a call through a door
  the command does not declare is refused as usage (exit 2) before the handler
  runs, and so is a flag that is present through a door its `doors` exclude.
- `level` (optional string on a command, `read-only` | `member` | `admin`) — the
  lowest level a net caller (a token's call through the `net` door) must hold to
  call the command. **Additive**: omitted from `schema --json` when it is
  `admin`, so absent means admin. `Command::check` reads it only when a net
  caller is set.
  The MCP tool list and the A2A AgentCard list only the commands that declare
  `mcp` and `a2a`, and hide the flags a door does not open.
  Over MCP, the session read commands (`session` roster, `session find`,
  `graph`) answer only for the caller's own attested subtree; they are
  clipped to it, not closed. The graph draws no project's path, roots or
  hosts, folds no mesh node, and names no remote parent. `session find`
  carries no mail facts. `session watch` refuses a run outside the subtree,
  and a `node/<query>` target, as an unknown id. `mail` read stays closed to
  MCP.
- Declared validation (all **additive**, same discipline: each key is omitted
  from `schema --json` at its default, so a command that declares none
  serializes byte-identical to before). On a flag: `value` (the `<placeholder>`
  help and synopses show), `required` (bool), `default` (string, applied when
  the flag is absent), `values` (the closed set of accepted values),
  `conflicts` (flags that may not accompany it). On a positional: `values`
  (the closed set of accepted values) and `requiredAfter` (an optional
  positional that is required when the one before it holds one of these
  values, `automate <name> grant <consumer>`). On a command: `oneOf` (groups
  of flag names of which at least one must be given, `[["id","to"]]`) and
  `brief` (a list line, 72 characters at most; absent means the first sentence
  of `summary`). One validator, `Command::check`, enforces them — and the
  `Arg.required` positionals — for every door: the CLI parser, then
  `dispatch()` for the CLI, MCP, A2A and the aoided socket alike. It applies
  defaults first, then refuses a missing positional, a positional outside its
  `values`, a `requiredAfter` positional left out, a missing required flag,
  an empty `oneOf` group, conflicting flags and a value outside `values` (with
  a did-you-mean), each as a usage refusal naming the item. A stub is never
  checked. The MCP tool's `inputSchema.required` lists the required
  positionals and the required flags that have no `default`.
- `section` (optional string on a command) and `sections` (optional top-level
  array) — the listing order, declared once per binary in its `Layout`
  (`crates/cli/src/commands/mod.rs`, `crates/strillix/src/commands/mod.rs`) and
  never on a `cmd!`. Every command of a listed head carries its head's
  `section`; `sections` is `[{"name": "Secrets", "heads": [{"name":
  "secrets", "brief": "…"}]}]`, in listing order, where a head's `brief` is the
  one-liner of a multi-command group. **Additive**, same discipline: both keys
  are omitted when the registry was never arranged, and a stub head carries no
  `section` (it lists itself last, under "Not yet implemented"). `aoide`'s
  sections, in order: Start here · Sessions & conducting · Mesh & mail ·
  Secrets · Agent interfaces · System. `strillix`'s: Start here · Rices &
  themes · Widgets & icons · Desktop apps · Clipboard · Screen control · Dialogs &
  notices · Agent interfaces · System.
- **Help screens, streams and color.** Bare `aoide`/`strillix`, `--help` and `help`
  print the overview — a tagline, one line per head under its section (a
  multi-command head shows `(N commands)`), a footer — on stdout at exit `0`.
  `<group>`, `help <group>` and `<group> --help` print that group's commands
  the same way (internal commands are never listed). Every listing — the
  overview, a group, the name lists of an unknown-command refusal, did-you-mean
  candidates, `guide`'s table — follows the layout's order, with stubs last.
  Columns are sized to their content and wrapped to the terminal (`COLUMNS`,
  else the tty width, else 80) with the text hanging under its own column.
  A genuine usage mistake exits `2` on stderr in the refusal shape. Color is
  the ANSI 16 base colors only (headings bold, command names cyan, `<args>`
  dim, `(required)` yellow, `[ok]` green, `[error]` red, `[usage]` yellow, `[not-implemented]` dim, `why:` dim, `fix:`
  green, suggestions bold, the stub section dim). It is on only when the
  stream written is a tty, never for `NO_COLOR`, `TERM=dumb` or `--json`, and
  never at the MCP, A2A or aoided-socket doors, where an outcome is data;
  the global `--color=auto|always|never` (also `--color <mode>`), read once by
  the CLI door before parsing and ignored after a bare `--`, overrides the
  environment but never `--json`. The trace's dim (`session trace`) follows this
  rule, except that `--color` does not reach it: the trace builds its text
  before the door renders.
- **Exit codes and the refusal shape.** `2` means the invocation can never be
  valid whatever the world looks like: a missing, unknown or ill-typed
  argument, flag or value, or a command typed at the wrong binary (`aoide` has
  no strillix verbs, so `aoide rice …` is an unknown command). `1` means a valid invocation the world refused: not
  found, unreachable, locked, not paired. `64` is a stub. A refusal is
  `[status] command: what` followed by `why:` and `fix:` lines; `--json`
  carries `data.refusal` (`kind`, `what`, `why`, `fix`, where `fix` is one of
  `{"run": …}`, `{"set": …}`, `{"wait": …}`, `{"none": reason}`) and
  `data.detail` (the raw OS or serde text, for logs; the text render never
  prints it). The human render of an error or usage outcome also prints each
  top-level `data` list of strings (`errors`, `problems`) under its key.
  `pkgs/aoide/crates/AGENTS.md` defines the shape for implementers. `aoide --version` prints `aoide <version>` and exits `0`; a result written to a closed stdout ends the process quietly with `141`. `aoided` takes only `--audit-log <path>`, `--version` and `--help`; any other argument, or `--audit-log` without a path, is this same exit-`2` refusal (a near flag is the fix) and the daemon is never started. By that rule `mesh charter show` with no charter in force and a `mail poll` a node refused exit `1`, and `mail send --hold` to `self/…` exits `2`. A blank or whitespace-only value counts as missing for a required argument, a required flag and a `one_of` group.
- `external` (optional array, task #138) — external subcommands: `aoide foo`
  with no registered `foo` falls through to an executable `aoide-foo` on
  `PATH`, the same pattern git/cargo use for their own plugins (`aoide
  clipboard-copy` → `aoide-clipboard-copy`, `strillix deploy` → `strillix-deploy`).
  Each entry is `{"name": "deploy", "command": "aoide-deploy", "path":
  "/resolved/absolute/path"}` — names and resolved paths only, never a
  second command inventory: no summary, no args/flags, no `gated` bit
  (`<name> --help` answers for the plugin's own grammar). **Additive**, same
  discipline as `implemented`/`examples`/`internal`: omitted from `schema
  --json` entirely when no plugin is installed, so a host with none emits a
  schema byte-identical to before this key existed. **An external command is
  NEVER gated, by construction, permanently** — it carries no schema entry
  to hang a `gated` bit off, and the operator typing it at a terminal IS the
  admission the user-rebuild gate exists to obtain; a plugin that needs a
  gated operation calls `aoide`/`strillix` back for it. It never becomes a
  `Command`: the fallthrough is CLI-door only, structurally (`door::run` is
  the only place that probes `PATH`, and only the two CLI entry points call
  `run`) — MCP, A2A, and the aoided socket dispatch a path lookup directly
  and never see an unregistered name resolve to anything. `aoide --help`/
  `strillix --help` list installed externals in a separate trailing section,
  never interleaved with the built-in command groups (a foreign binary
  carries no `--json`/exit-code/`gated` contract to advertise alongside
  them); `guide` never lists them — tier-0 onboarding is a fixed narrative
  about aoide's own four tiers, not a host-dependent plugin list.

**Per-binary schema (two binaries, P-A5 of the binary-split workstream,
`docs/architecture/PACKAGE-LAYOUT.md`, "Two binaries").** This schema is
per-binary, not singular: each binary's `schema --json` is its OWN
contract, with its own golden command-path snapshot — the two never
merge into one document, and neither one's golden test knows the other's
count.

- `aoide schema --json` — the core contract (the `protocol`/`storage`/
  `client`/`conduct`/`server`/`conductor`/`upkeep`/`secrets`/`cli` command
  surface: conducting, the project/session graph, A2A, nodes, presence,
  the daemon, usage, hooks, mail, the secrets broker, the
  Melete MCP client).
  `crates/cli/src/registry.rs`'s golden test pins the authoritative
  command-path set; `aoide schema --json` is the live enumeration. Notes
  on individual commands, newest first: `mail`/`mail send|read|show|mark|rm|
  ring`, the addressed, signed, append-only mailbase and its doorbell,
  messaging plan P-M1/P-M5a (see `docs/architecture/MAIL.md` and this
  document's own `state/mail/` subsection below); `mail route <node>/<name>
  [--mesh <mesh>]` — the four-step dry run of MAIL.md §Transit, a READ that
  sends nothing: it prints the next hop, the mesh the letter rides by then
  (`nextMesh`, rewritten only by a declared gate) and each step's reason.
  `--json` carries `from`/`to`/`name`/`mesh`/`next`/`nextMesh`/`held`/`dial`/
  `steps`, and `reason`/`detail`/`steps` instead when no step produced a hop
  — `dial` being `charter::dial_of`'s reading of the next hop's declared
  `address`; `secrets serve|exec|add|rm|grant|revoke`,
  appended newest, Workstream SECRETS P-V2; `secrets enroll`, appended
  newest, Workstream SECRETS P-V3; spelled `vault ...` until the P-V4b
  rename — paths rename in place, registration order and count unchanged;
  `secrets put`, appended newest, Workstream SECRETS P-V4c — the write
  half: backend `set` templates plus the built-in `file` backend, both
  documented in the "Secrets home" subsection below; `secrets set-totp`,
  appended newest, Workstream SECRETS P-V4e — flips an existing policy's
  `requireTotp` bit without hand-editing `policy.json`; the same phase
  also added `secrets enroll --show` (reprint an existing enrollment, no
  rotation, no new path) and a tty-hidden-input prompt for `secrets put`
  (no new path either — both ride the existing `enroll`/`put` commands);
  `secrets automate`/`secrets expose`, appended newest, Workstream SECRETS
  P-N1 — the per-secret automation gate (`on`/`off`/`grant`/`revoke`,
  "Secrets wire" subsection below) and the `remote` reachability flag
  (`on`/`off`, no non-local door reads it yet); `secrets pending`/`secrets
  approve`/`secrets dismiss`, appended newest, Workstream SECRETS P-N2
  — a TOTP-gated `resolve` with no code now PARKS instead of refusing
  outright (the requesting connection blocks until an operator completes
  the ask, or a configurable timeout elapses); see the "Secrets wire"
  subsection below for the full parked-ask lifecycle and the wire's new
  `wait`/`pending`/`approve`/`dismiss` shapes. `secrets watch`, appended
  newest, tracker #71 Part 1 — a foreground, line-mode terminal surface
  that tail-follows the mirrored aoide log and narrates every broker event
  (`released`/`parked`/`completed`/`dismissed`/`expired`), prompting inline
  for a parked ask when stdin is a terminal, and takes no code (ruling 98);
  `--json` emits one event
  object per line instead — see `crates/secrets/README.md`'s "Watching
  events" section for the exact shape; `secrets migrate`, appended newest,
  P-G2 (task #72) — moves an existing secret's stored value from its
  policy's current backend to a target one (default `age`) and flips the
  policy row, an admin command mirroring `add`/`rm`/`grant`'s direct-home
  shape — see `crates/secrets/README.md`'s "Migrating a secret between
  backends" section for the full flow; `events tail`, appended newest, P-D3
  (`docs/architecture/AOIDED.md`) — a foreground, line-mode follow of
  `aoided`'s own events feed (the secrets-feed mirror's name-only lines,
  the #69 hand-edit watcher and its `state` cues, and any future tick
  producer), `--class` filtering to matching event classes (comma-
  separated), blocking until Ctrl-C; CLI-only, the same door-policy shape
  `secrets watch` already holds
  for a foreground/blocking command — see `crates/server/README.md`'s
  "Named seams" section for the producer/tail mechanism; `node hub`,
  appended newest, P-D5 (`docs/architecture/AOIDED.md`'s "The hub option")
  — designates one registered node as THE hub (`node_store::Node.hub`,
  additive/v0-safe, same discipline `SessionRecord.headless` set the
  precedent for); `--clear` removes the designation; both directions are
  idempotent and report exactly what changed (set/moved/cleared/no-op)
  — see §6's "Remote reach" subsection for how the hub composes with
  the rest of the mesh; `resurrect` (`graph resurrect` at the time),
  appended newest, P-D8 (`docs/architecture/AOIDED.md`'s "L5 — harness
  summoning") — revives a project's resumable sessions off the durable
  session ledger (`state/session-ledger.jsonl`, §4 below); `--project
  <name>` resolves against `projects.json`. Selection: `--all` widens
  to every anchored ledger entry, `--id <ledgerSessionId>` narrows to
  one specific entry, and bare (neither flag) resumes the project's
  WHOLE undying set (`state/undying.json`, durable-sessions plan P-C4
  — see this section's own `state/undying.json` subsection below) —
  anchored entries currently marked durable, minus any id already alive
  (non-`done`) in `sessions.json`, deduped by `sessionId` keeping the
  newest `endedAt`. `--all`/`--id` never consult the undying mark. An
  empty bare-mode selection is an `Outcome::ok` no-op naming the undying
  set as empty for the project. Each surviving candidate then resolves
  through TWO arms (durable-sessions plan P-C6): a harness with a verified
  `resume_args` (`aoide_protocol::agents::AgentProfile`) spawns windowed
  running `<harness> --resume <id>`; a candidate the harness arm finds
  nothing for falls to the TERMINAL arm — a captured `restore` snapshot
  (P-C5) marks it a conducted shell, so it spawns windowed running its
  own login shell (`$SHELL` → passwd → `/bin/sh`, `-l`) instead. A
  candidate neither arm resolves is skipped with a taught message naming it,
  never a guessed invocation. Once a terminal candidate's spawn registers AND
  its target becomes READY (`aoide_conduct::graph::wait_ready`; a target that
  never does is reported `not-ready` and typed at by nothing), its `restore`
  snapshot drives one more step, in-process through `send`,
  never a direct socket write: a foreground command it was demonstrably
  running is TYPED at the prompt, never submitted (`--yes`, no `--submit`),
  unless `resurrect.rs::restore_argv_refusal` (the one list) refuses its
  recorded argv, which restores the cwd only. The refusals: a leading
  `NAME=value` word (`A=1 sudo x`); a control, bidi or invisible character, a
  newline or U+FFFD in any word (a control byte, `\r` included, would act as
  Enter at the prompt); a line over 4096 bytes; a privilege program anywhere in
  its launcher chain (a `PRIVILEGE_PROGRAMS` name, `busybox su` included); a
  shell-form argv such as `sh -c …`. The words are POSIX-quoted (`shell_join`),
  so the typed line re-parses to the recorded argv for an argv that passes.
  Never submitted, because an argv is attacker-choosable: a same-uid process
  can rewrite its own `/proc` cmdline, and reading argv cannot prove that
  nothing in it waits on a password prompt, so the human who reads the line
  presses Enter. Each `resurrected[]` row reports the step as
  `restoreDelivery`: `command` (typed, the target's readiness a fact),
  `command-unverified` (typed on a settled guess, for an agent with no
  profile), `refused: <why>` (a refusal above), `none` (nothing to deliver, an
  idle session included), `not-ready` (nothing typed), `skipped-unregistered`
  (no live pty) or `failed: <reason>` (the send failed).
  An idle session delivers nothing, its cwd
  alone is restored. `--dry-run` lists the rows the same invocation would
  act on and launches, holds and sends nothing; its data is in the bare
  `resurrect` section below. Also the command core the daemon's own boot-time
  auto-resume trigger calls in-process — see `state/stage/projects.json`'s
  `autoResume` paragraph below for that trigger's own contract. `identity`,
  appended newest, P-P1 (`docs/architecture/PAIRING.md`) — this instance's
  lazily-minted ed25519 keypair (`aoide-storage`'s new `identity` module,
  `state/identity/`): prints the public key (hex), a short display
  fingerprint, and the mint timestamp; minting on the first call is a
  `changed` entry, every later call an idempotent read. The private
  key never appears in `schema --json`, an `Outcome`, or any log —
  see §4's "`state/identity/`" subsection below for the wire/storage
  shape. `aoide pair [<name|url|id>]`, appended newest at P-P2
  (`docs/architecture/PAIRING.md`), collapsed to its current one-command
  shape at task #135 P3' (the old `request`/`pending`/`approve`/`reject`
  subcommands died outright, no aliases) — bare `pair` lists what's
  pending: an interactive menu over pending requests plus heard
  advertisers on a real CLI tty, the JSON-friendly listing off a tty /
  with `--json` / on a non-CLI door; an inbound entry is tagged
  `"revealed"`/`"approved"`, an outbound entry with its own `state`, and
  NO row ever carries the SAS/pairing code (P-PV2 — the code appears
  only inside the ceremony's own approve/confirm steps, never in a
  listing). A target argument
  dispatches by match: a pending request's id wins over a name match;
  a pending INBOUND request from the target is approved; a pending
  OUTBOUND one is resumed; a target matching nothing pending starts a
  NEW request — `<url>` dials directly, `<name>` sweeps discovery for
  `--secs` seconds (default 45) — sending a commitment
  (`aoide/pairRequest`) to the target's A2A door, immediately revealing
  it (`aoide/pairReveal`, same invocation, two sequential POSTs), and
  parking the outbound half locally (`aoide_storage::pairing`) before
  blocking up to `--wait` seconds (default 600, `0` parks and returns)
  polling every 5s — completing the pair in the one command. Approving
  an inbound request, whether reached via a fresh `pair <target>` or a
  resumed `pair <id>` on an already-parked one, re-derives the SAS
  before anything commits: the gate is the TYPED pairing code (task
  #120 P3 — the operator types the code as read off the requester's
  screen, `--code NNN-NNN` scripted; 3 cumulative mismatches auto-deny
  the request, and `--yes` never bypasses this), and a match writes a
  `pubkey`/`verified` node record on this end PURELY LOCALLY (Design A,
  task #119 — no wire call at all) and marks the parked entry approved
  for the requester's own poll to find. Resuming an outbound request
  POLLS the approver's door (`aoide/pairPoll`, over the SAME forward
  dial the request already used) and, once approved, gates on a SECOND,
  DIFFERENT typed code (the mutual-code redesign, R1) — the approver's own
  reply code, read off THEIR screen and relayed back out-of-band,
  `--code NNN-NNN` scripted the same way; 3 cumulative mismatches
  auto-abort the request, and `--yes` never bypasses this either — then
  commits the node record directly. `aoide pair reject
  <id|name>` is a clean local refusal on either queue, no wire call, no
  node record — on an outbound entry this doubles as the ceremony's
  abort command, usable at any stage. See §6's "Pairing wire" subsection and §7's "`state/nodes.json`" subsection for the exact wire shapes, the
  commitment/reveal construction, and SAS derivation. `node allow <name> <cap> on|off [--mesh <m>]` (`docs/architecture/PAIRING.md` decision 5) — flips one capability in a node's per-mesh `grants` (`"read"`/`"spawn"`/`"message"`, `aoide_storage::node_store::NODE_CAPABILITIES`, a closed set); idempotent (`on` on an
  already-on capability, or `off` on an already-off one, both report a
  no-op), refuses an unknown node or an unknown capability string with
  a distinct taught error for each (the capability check runs before
  the node lookup). A paired node is stamped `[pairing] defaultGrant`
  (`config.toml`, `["read"]` unless widened) the moment it FIRST becomes
  verified, or the `--allow` typed on that one `pair`
  (`upsert_paired_node`, both ceremony commit sites) — this command is for narrowing or
  widening that grant afterward, and is the ONLY other writer of the
  field. See §6's "Spawn and attribution" and §7's "`state/nodes.json`" subsection for the gate this feeds and the wire shape. `node spawn <name> [--yes] -- <text…>` (`docs/architecture/PAIRING.md`) — makes the spawn gate above reachable: POSTs a signed, spawn-shaped `message/send` (`contextId`
  omitted) to a PAIRED node's own A2A door, `<text…>` riding as the
  prompt `do_spawn` holds as the newly spawned session's opening turn
  (which agent runs is the NODE's own configured `aoide.a2a.spawnAgent`,
  never client-chosen). Refuses an unknown or unpaired node LOCALLY with
  a taught error naming `aoide pair` (an unsigned request could never
  satisfy the remote's `NodeRung::Signature`-only gate anyway); every
  OTHER refusal (grants lacking `spawn`, an unsigned/too-old caller, clock
  skew) is the remote door's own call, surfaced verbatim — this command
  never re-implements or second-guesses that gate. `--yes` skips a LOCAL
  `y`/`N` confirmation only (mirrors `pair`'s idiom); the
  remote door's own gate is the sole security authority either way. See
  §6's "Security posture" and §7's "CLI surface" subsections below for
  the wire shape and the live gate this closes. `node discover [--secs
  N]`/`node invite <name> [--secs N] [--yes]`, appended newest, P-P6
  (`docs/architecture/PAIRING.md`'s "Discovery (advertise-but-locked)"
  section) — the LAN discovery advertisement's CLI half. `discover`
  listens on a fixed UDP port a few seconds (default ~4) and prints every
  DISTINCT (name, source) heard (name, claimed ssh hop `user`@`host`,
  observed source address, first/last heard, a heard count) — read-only,
  it never writes `state/nodes.json`. `invite` runs its own discover
  sweep, resolves `<name>` against what was heard, and on EXACTLY one
  match runs the SAME `pair` core through a shared function
  (never a copy) against that advertisement's OBSERVED source address;
  zero or multiple matches refuse with a taught error listing every
  name that was heard. `--yes` skips only the local proceed-confirm
  — the ceremony's own SAS confirmation (both operators, both ends)
  is untouched either way. Advertising (the OTHER half — `a2a serve`
  emitting its OWN advertisement) is off by default, switched at runtime by
  `node advertise on|off` (task #120) or forced for a process's lifetime
  by `AOIDE_DISCOVERY_ADVERTISE`/`aoide.a2a.discoveryAdvertise` — see
  §6's "Discovery advertisement" subsection below for the wire format,
  the pinned constants, and the "discovery grants nothing" statement. Core
  is nix-independent (cargo build, no nix shell-outs) — see the HARD
  CONSTRAINT note in the binary-split plan; the secrets broker holds to
  the same constraint (plain unix socket + shell-outs, no nix eval). Held
  by the `nix-independence` flake check (`lib/checks.nix`), which walks
  core's crate closure from `crates/cli` through every path crate,
  target dependency tables included, and asserts that it never reaches
  the three Strillix-side crates (`strillix-rice`, `aoide-screen`,
  `strillix`) and never shells out to nix. `config`/`config set`,
  appended newest, task #135 P-C — the portable runtime config file
  (`$AOIDE_ROOT/config.toml`, `aoide_storage::config`),
  the direct consequence of that same portability constraint: a CORE
  command's configuration cannot live in a NixOS option, because on a
  non-nix host that option does not exist and "rebuild to change a grant"
  is not an operation. `config` prints the effective values, the path they
  resolved from, and whether that path is MANAGED (rendered read-only
  elsewhere, `$AOIDE_CONFIG`) or UNMANAGED (this host's own editable file);
  `config set <section>.<key> <value>` is the one schema-validated write,
  refusing a managed or unwritable config, an unknown key, and an
  out-of-vocabulary value with a taught error apiece and nothing written in
  any of them. Nix is ONE authoring front-end
  (`modules/dendrites/aoide-config.nix`, whole-file or nothing) that renders the
  file to a read-only store path and points `$AOIDE_CONFIG` at it — see
  §4's `config.toml` subsection below for the resolution order, the schema,
  and the intent-vs-state line.
- `mesh`, appended newest, task #135 P4 — a read-only drift report over the
  same file's `[mesh.<name>]` declarations (`aoide_client::mesh`, see §4's
  `config.toml` subsection for the section's own shape): for each declared
  mesh, compares every named node against the live registry
  (`aoide_storage::node_store::load_nodes`) and classifies each divergence
  as `missing` (no node record by that name), `unverified` (a record
  exists, pairing was never confirmed), or `via-mismatch` (verified, but
  the live `via` does not match the declared hop — a `null`/absent
  recorded `via` is the severe case, since a call with none dials the
  node's bare `url` directly, commonly this box's own loopback). A verified
  node named in no mesh is listed separately under `undeclared`, never
  counted as drift and never given a suggested fix. A section whose file
  key does not match this box's own `display::local_host_name()` gets one
  note line saying so (see §4's `mesh.<name>.nodes` entry) — a note, not a
  drift row, and it does not change the section's status or counts. Writes
  neither the config nor the registry — a comparison only. Drift is never
  itself a failure: every class above lands in the message and
  `data.report`, never a non-zero exit by itself. The one exception is the
  read — a config that fails to load returns `Outcome::error` with
  `data.reason` naming why and no `data.report`, same as any other command
  whose config read fails. **Every section also carries the mesh's kind and its
  node rows**: `kind` (`pair`/`charter`), `charterVersion` (the version in force
  for a charter mesh), `refusal` (the word this box's declaration set refuses the
  mesh with — a refused mesh fails closed for ITSELF alone, so its `nodes` stay
  empty and the other meshes still report), and `nodes`: one row per declared
  node of `{"name", "nicknames"?, "warnings"?, "status", "role", "gates"?,
  "keySource", "liveness"}`. `name` is the name the DECLARATION gives the node (a charter
  LINE's name for a charter mesh; a `nodes.json` nickname only ever rides beside
  it), `status` is `active`/`hold`/`down` exactly as declared, `role` is
  `relay`/`gate`/`member` (`gates` names the meshes a gate carries transit into),
  `keySource` is `charter`/`record`, and `liveness` is
  `reachable`/`unreachable`/`unverified` — an OBSERVATION from the outbox's own
  bookkeeping and the link's back-off, never a probe and never a dial:
  `unverified` is what nothing-observed reads, which is never `dead` and never
  the declared `down`. A pair-mesh name with no VERIFIED record is not one of
  these rows — routing cannot name it — so it stays where it already showed, in
  the section's `rows` as `missing` (no record) or `unverified` (a record not
  yet verified).
  `--json`'s `data.report` shape: `{"sections":
  [{"name", "source", "grant", "sameOperatorNote"?, "grants", "declared",
  "selfDeclared", "rows": [{"node", "class", …}], "kind", "charterVersion"?,
  "refusal"?, "nodes": [{"name", "nicknames"?, "warnings"?, "status", "role", "gates"?,
  "keySource", "liveness"}]}], "undeclared": [...],
  "charters": [{"mesh", "declared", "inForce", "version", "operator",
  "operatorKey", "trust", "trusted", "highWater", "rekeyed", "inert",
  "nodes"}]}` — `inForce` says whether a charter DOCUMENT is readable here
  (`false` with a row present means the mesh is charter-shaped without one: an
  operator key recorded by a join that has not accepted anything yet, or a
  stored document that no longer parses, and such a mesh refuses every request
  rather than falling back to the paired records).
  **P-CHARTER changed this shape non-additively**: the section's
  `sameOperator` BOOLEAN is gone, replaced by `sameOperatorNote` (an optional
  string, present only while a config still declares the retired key) — a
  consumer reading `sameOperator` sees the field disappear, and it does so
  because the flag was RETIRED (one operator is one charter signer, so the
  note only says nothing acts on it). `source` is `"charter"`/`"paired"`,
  each section carries the `grants` map it always had per node, and
  `charters` carries one row per mesh with a charter in force at this node.
- `mesh pair [<mesh>]`, appended newest, task #135 P5 — the converge: makes
  a declared mesh true by running the ORDINARY pairing ceremony against the
  nodes it is missing. Runs the same `mesh` comparison above (there is no
  second one), selects the `missing` and `unverified` rows in declared-name
  order, and drives each through `pair`'s own request path — same two POSTs,
  same park, same `--wait` poll, same typed code on both sides — dialing
  `http://127.0.0.1:<AOIDE_A2A_PORT or 8710>/` through that node's declared
  hop. The mesh may be omitted when exactly one is declared; otherwise it is
  named, and an unknown one lists the declared names. A `via-mismatch` is
  reported `skipped` and never touched: a converge never modifies an
  existing verified node, so a second run over a converged mesh is
  all-`skipped`. `mesh.<name>.grant` rides the ceremony as the capability
  set a FIRST verification stamps (absent = `[pairing] defaultGrant`), which
  is why `--wait 0` beside a declared grant is refused — the same refusal
  `pair --allow --wait 0` gives, for the same reason. `--wait`/`--yes` spell
  exactly what they spell on `pair`; `--yes` skips ONE pre-flight confirm
  covering the whole converge (which nodes, in what order, through which
  hops, at what grant) and never a pairing code.
  `mesh.<name>.sameOperator` is declared and NOT acted on: a mesh declaring
  it converges identically to one that does not, and the report carries one
  note saying so — never a row, a status, or a count. Per-node outcome, four
  words: `completed`; `parked` (resumable — its `id` names the entry `aoide
  pair <id>` finishes); `UNREACHABLE` (nothing committed and nothing parked,
  so it carries NO id — a request to an unreachable box parks nothing); and
  `skipped`. Ok whenever the converge ran, whatever it found;
  `Outcome::error` only for a config that fails to load
  (`reason: "config-unreadable"`) or for no mesh to name
  (`reason: "no-mesh-declared"`). `--json`'s `data.report` shape:
  `{"mesh", "rows": [{"node", "outcome", …}], "sameOperatorNote"?}`.
- `strx schema --json` — the Strillix-surface contract: onboard/rice/draft/
  mode/wallpaper/theme/quickshell/reload/screen/shellbridge/component/notifications/history/
  element, the painted surface. `crates/strillix/src/registry.rs`'s golden test
  pins the authoritative command-path set; `strx schema --json` is the live
  enumeration. The root-coupled extras beyond the named groups are `secrets ask`
  (P3) and `pair ask`/`pair show` (P-PV3, task #132 — `pair ask`
  is the ONE entry-dialog shape both pairing directions use under the
  mutual-code redesign, R1; `pair show` is the approver-side stay-open
  reply-code display it spawns after an inbound commit). `reload` (`strillix
  reload` design, settled 2026-08-31) is the one mode-aware iteration
  command of the agent rice loop — it absorbed `quickshell reload` outright
  (hard cutover, no alias: `quickshell` now registers only `healthcheck`,
  the placeholder-screen watchdog), reading `stage/mode.json` to dispatch
  shell-reload-only (declarative) or snapshot-then-sync-then-reload
  (staging/draft, the entry hanging off `rices/<rice>/history/` when staged
  or the routed draft's own `history/` when drafted, deduped against the head
  entry so an unchanged reload mints nothing). `element seed` (L-E1,
  docs/architecture/ELEMENTS.md) renders a rice's committed
  `elements/*/element.json` — non-QML rice targets (waybar, dunst, anything
  with a config file) — into `run/elements/`. Strillix alone may shell out to
  nix (`pkgs/aoide/crates/strillix-rice/src/widgets.rs`, the one product spawn
  of `nix-instantiate`).

A consumer wanting the whole desktop's capability inventory reads both.
This was never a version bump: `schemaVersion` stays `"0"` on both —
this section has never promised a fixed command inventory, only a
document SHAPE, and the shape above is unchanged for either binary. The
A2A AgentCard (§6) advertises whichever registry the serving binary
assembled — core's card advertises only core's registry, and only its
implemented commands (the card's `implemented` filter drops stubs, §6),
since `a2a serve` is core-only and strillix never registers it.

### MCP door — `initialize` (Tier 2, `concepts/Agent-Interface`)

The stdio MCP server's handshake result (`aoide-server`'s `mcp.rs`, wire
shapes in `aoide-protocol`'s `wire::mcp`):

```json
{
  "protocolVersion": "2024-11-05",
  "capabilities": {
    "tools": {},
    "experimental": { "claude/channel": {} }
  },
  "serverInfo": { "name": "aoide", "version": "0.0.22" },
  "instructions": "…"
}
```

`capabilities.tools` stays the empty placeholder it always was (no
`listChanged` yet); `capabilities.experimental["claude/channel"]` and
`instructions` both serialize unconditionally — a client that has never
heard of either simply ignores them. `experimental["claude/channel"]` (an
empty object; the Claude Code channel capability key, proven in
`docs/architecture/CLAUDE-CHANNEL-PROOF.md`) tells a Claude Code client this
server can push one-way events onto a per-session Unix socket
(`$XDG_RUNTIME_DIR/aoide/channel-<AOIDE_SESSION_ID>.sock`, `aoide-conduct`'s
`channel_socket_path`, bound only when `AOIDE_SESSION_ID` is set and
non-empty — the socket's own presence is the whole registration, no record,
no command, house rule 7); `instructions` spells out that events arrive
wrapped as `<channel source="aoide">…</channel>` and are one-way. Each line
written to that socket becomes one `notifications/claude/channel` JSON-RPC
notification, `{"content": <the line>, "meta": {"mailbox": <name>}}` when
the line names a mailbox (`meta` stays `{}` otherwise) — meta keys are bare
identifiers throughout, since a hyphenated key is silently dropped by the
harness. The listener thread and the request loop share one `Arc<Mutex<_>>`
around stdout so a pushed notification and a `tools/call` reply never
interleave on the wire.

A `tools/call` dispatches in this same process, so the send gate attests its
caller by walking this server's own ancestry (§3, "Approval doors"): a server
launched under a sealed session sends and spawns as that session, and any other
server's sends and spawns park.

### Daemon wire — the fourth door (`docs/architecture/AOIDED.md`, P-D2/P-D4)

`aoided`'s own control socket (`$AOIDE_DAEMON_SOCKET`, else
`$XDG_RUNTIME_DIR/aoide/aoided.sock`, `0600` user-private — no cross-uid
audience) is owned by the holder of two exclusive `flock`s, `<socket>.lock`
and `aoided.lock` in the state dir, for that process's life. A second
`aoided` refuses to start rather than replace either (`docs/architecture/
AOIDED.md` "Socket"). It speaks the secrets wire's framing verbatim: one
newline-delimited JSON request line → zero or more interim lines
(`"interim":true`) → exactly one final reply line, except after an interim
line that did not reach the client whole. Three ops, a closed set:

```json
{"v":0,"op":"ping"}
{"v":0,"op":"subscribe","classes":["secret","gate"]}
{"v":0,"op":"dispatch","path":["graph","view"],"args":[],"flags":{"json":"true"}}
```

- `ping` → `{"ok":true,"daemon":"aoided","pid":…,"version":"…",
  "sealPubkeyHex":"…"}` — the liveness probe. `sealPubkeyHex` (LANE
  IDENTITY P-ID2) is this daemon PROCESS's current seal-signing public
  key (§4's `seal` paragraph) — never secret, but the only channel any
  caller can trust for it: a same-uid-writable FILE sitting next to the
  seals it verifies would let whoever can forge a seal also forge the
  "trusted" key that vouches for it, so it is exposed here instead, on a
  LIVE reply only the real running daemon can write.
- `subscribe` → the connection becomes a one-way stream: each event on the
  daemon's own events feed (§1's event-bus record shape, name-only) whose
  `class` is in the request's `classes` array is written as an interim
  line as it happens. An empty/absent `classes` delivers NOTHING —
  default-deny per class, the same posture `Subscription` already models.
- `dispatch` (P-D4 — the fourth door onto the one schema this section
  already documents: CLI, MCP, A2A, and now Daemon) → `path`/`args`/`flags`
  build an `Invocation { door: Door::Daemon, .. }` LITERALLY — no dotted
  tool-name lookup the way MCP's `tools/call` resolves one. The final
  reply is one `{"outcome": <the full Outcome envelope, this section's own
  shape>}` line. The request carries no caller door, so the client half
  (`aoide_client::daemon::daemon_dispatch`) forwards a `Door::Cli`
  invocation only. A handler reached through MCP or the A2A door runs its
  direct path under its own door and never arrives here as `Door::Daemon`.

**The door policy is the registry's `doors`, and no other.** `Door::Daemon`
(`aoide-protocol`) is audited exactly like the other three. A command's
`doors` (§3) is checked by the one gate in `Command::check`, for every door
that calls `dispatch`, the daemon included. The daemon is in the default door
set because it is the CLI's forwarding hop and the wire carries no door, so a
forwarded call runs as Daemon. A command that declares `[cli]` alone refuses
that hop (`secrets add`, `a2a serve`), with a usage refusal before its handler
runs; a command closed to a door is refused there, never answered with
metadata. This module introduces no daemon-specific permission table, and none
is planned.

**What the doors bound.** The doors bound the protocol callers: MCP and A2A
clients, which reach the registry only through the declared set. A same-uid
process that writes to the aoided socket is the Daemon door, not a new one,
and it reaches every command the default set holds. A same-uid shell is the
CLI door. Neither is bounded by `doors`, and the registry does not claim to
bound either. A socket credential or a per-door token would be the boundary
for the Daemon door, and it is a separate lane. Untrusted input stops at the parse/
validate boundary: a malformed line gets one error reply and the connection
survives; a request line over the 1 MiB cap is dropped mid-stream (checked
incrementally, not only after a `\n` finally arrives) with one error reply
first when a node is still there to receive it.

An MCP spawn is judged by its argv, not only by its caller. A spawn from an
attested caller launches only when `wrapped_harness` recognises a registered
harness named by a bare name, resolved through the server's own PATH. A path to
a harness (`/tmp/x/claude`, `./claude`, `env /tmp/x/claude`) is held like any
other argv, and so is any argv the walk does not recognise. Held entries launch
only through `pending approve` on a human door. Nothing is refused outright. A launched harness is an agent with its
own shell, so it can steer its own child; that residual is accepted.

### The `state` cue on aoided's events feed

Every stage file `aoided` watches (the seven in `daemon::stage_roster`) raises
a `class:"state"` line when its `(mtime, len)` moves, whoever moved it: a hand
edit (which also raises its `hand-edit` audit line), a dispatched write, or the
tick's own reconcile, seal and reap writes. The line keeps the feed's usual
envelope:

```json
{"v":0,"ts":1756100000,"class":"state","kind":"changed","source":"aoided","payload":{"files":["sessions.json"]}}
```

`payload.files` names the file by base name, as a `hand-edit` line's
`payload.file` does. The line is a cue to re-read and is name-only: it says
that the file changed, never what changed. A subscriber receives it through
`subscribe` with `"classes":["state"]`, and `aoide events tail --class state
--json` prints it verbatim.

Coalescing is per file: at most one `state` line per file per second. A change
that lands inside that second writes nothing at once. The first observation
after the second closes writes one line for the file: a sweep (the tick's), or
the next atomic write of that file through aoided's write seam, so a burst
cannot flood the feed. A write that changes two files raises one line for each,
so one `session start`, which writes `sessions.json` and `graph.json`, raises
two.

A change `aoided` did not make keeps its `hand-edit` line, and so does a foreign
write that one of `aoided`'s own writes then replaces. The watcher sees a change
as a move in a file's length or mtime, so it misses a write that keeps both: a
same-uid writer can set the mtime back. It sees only what happens while it is
registered. A write made while `aoided` is down, or at start before the watcher
registers, is part of its first baseline and raises no line: the start-up
migration, and the seed of an absent or corrupt `sessions.json` or `hooks.json`,
which keeps no copy of the file it replaces. One race remains: a foreign write
that lands between the watcher's check and its fold, around the rename of
`aoided`'s own write, is folded, with one `state` line and no `hand-edit` line.

While `aoided` runs, no change the watcher sees is lost to the state cue: each
change is written as a line or owed to one. Its watcher starts from what is on
disk, so a consumer re-reads every file when it attaches.
An unfiltered `aoide events tail` prints every class, `state` included; the
`state` cue is what `--class state` prints.

---

## 4. Stage file formats — **v0**

Two live-side (rehearsal) state trees, both gitignored runtime, never
committed, never load-bearing for the nix build (enforced by
`checks.rice-runtime-untracked`), split by who owns them (command-defrag lane,
2026-08-27 — root `AGENTS.md`'s "Aoide (core) vs Strillix/Strillix" boundary
applied to the stage tree itself):

- **`/stage/`** — rice/paint staging. `theme.json`, `mode.json`, the
  draft-routing symlink target, `grimoire.json`, `apps.json`, `terminals.json`,
  `desktop.json`. Emitted by the
  notes package, `strx rice`/`wallpaper`/`draft`, `strx apps publish`
  (`apps.json`; the `aoide-apps` user unit that keeps it current is planned),
  `strillix shellbridge --run` (`terminals.json`, `desktop.json`) and QML itself
  (`grimoire.json`); read by Quickshell. This is strillix's tree.
- **`state/stage/`** — CONDUCTING state: `sessions.json`, `hooks.json`,
  `projects.json`, `graph.json`, `pending.json`, `notifications.json`,
  `jobs.json`. Written by shellbridge and the `aoide`/`aoided` binaries
  (`aoide graph`, `aoide notifications`, `aoide job`); read by the conductor TUI
  and by Quickshell. This is core's tree — the `aoide`/`aoided` binaries alone
  read and write it, never `strillix`, and QML READS it (display only,
  CONTRACTS.md §0's corollary) but never writes it.

`state/` is owner-only and is the privacy boundary for everything under it;
file and subdirectory modes inside it are not relied on. Every storage write
under it locks `state/` first, and `aoided` does the same before it binds,
refusing to start when it cannot. Under is judged by where the write lands,
so a path through a symlinked alias or with a `..` in it counts when the
kernel puts it inside `state/`. The lock refuses, before any chmod, a
`state/` that is relative, whose path has a `..` in it, or that is a symlink
(the open never follows the last component). It also refuses a filesystem
root, and a home directory or one of its parents. Those are judged on
canonical paths, and again on the directory the open returns, so a symlinked
home is protected by its real path. Every home a run could mean is guarded
together: a non-empty `$HOME`, the passwd home of the effective uid, and the
passwd home of `$AOIDE_USER` when it is set (`/home/<name>` for a name with no
entry). A `state/` the OS will not make
`0700` fails the write and names the path and the fix: a chmod when this user
owns it, a chown when another user does. Start-up locks a `state/` that
exists, and a tree the start-up migration moves into `state/` is locked there
too; when it cannot be, `aoide`, `aoided` and `strillix` exit on every run rather
than read it, the run that moved the tree and each run after. On Windows the
boundary holds only for a `state/` aoide created: an existing one is never
re-tightened.

The boundary is against other users. A process running as the same user reads
and writes all of `state/` whatever its mode, and nothing here stops it.

**The runtime root (L-C2, strillix-carrier lane, task #107).** Every core
runtime tree below — `state/` (and `state/stage/`) — hangs off ONE root:
`$AOIDE_ROOT` when set to an **absolute** path, else `<home>/.aoide` derived
from `$AOIDE_USER`/`$HOME`. The rice runtime (the rice stage, the declared
twin, the composed `rices/`, `run/qml/` and `run/elements/`) hangs off
`$STRILLIX_ROOT` instead (default `~/.strillix`).
Nix-free — core code carries this default with no NixOS assumption.
`~/Aoide` is no longer a runtime root on any host; it is purely the dev git
checkout, reached through the separate `$AOIDE_FLAKE_ROOT` seam (default
`<home>/Aoide` — §1's `flake_root()`, unchanged by this lane) that
`soundcheck`, `rice declare`'s commit-in step, and the rices `nix eval`
registry regen all read the checkout through.

**The shipped score templates (L-C3, same lane).** A repo-less host — no
`$AOIDE_FLAKE_ROOT` checkout on disk at all — has nothing to compose FROM
and no `flake.nix` for the rices `nix eval` regen above to evaluate
against. `$STRILLIX_TEMPLATES` names a THIRD dir for exactly that case:
`<templates>/<rice>/theme.json` is what `rice compose --from <rice>`
(`strillix-rice`'s `commands::rice`) falls back to reading once
`rices_dir(from)` comes up empty; `<templates>/manifest.json` and
`<templates>/registry.json` are what `strillix-rice::widgets`'s registry/
manifest regeneration falls back to reading once `flake_root()` has no
`flake.nix` to shell `nix eval` against — both nix-free, never a `nix`
invocation. A third consumer (task #41): the first `rice stage <name>`/
`rice mode stage <name>` for a rice the RUNTIME `rices_dir(name)` lacks
entirely — never composed on this host, only shipped — copies
`<templates>/<name>/`'s whole tree in via
`commands::rice::seed_rices_from_templates`, once, before
`handle_rice_stage` (the sync) ever reads the rices. That seed goes through
`commands::refresh::refresh_rice`, the function `strx rice refresh` runs, so it
writes the rice's record (`/declared/rices/<rice>.json`, below) too; a
rices dir with anything in it already, even partially, is left untouched by
the seed, so a second stage of an already-seeded rice is a no-op by the same
check. Two tiers,
absolute-path-wins like every override above:
`$STRILLIX_TEMPLATES` itself, else a sibling of `current_exe()`'s
directory (`<exe_dir>/../share/strillix/rices`, gated on that directory
actually existing — `aoide_protocol::bin`'s sibling-binary resolver shape,
applied to a directory). On a NixOS host the env tier always wins, but only
where it can be READ: `STRILLIX_TEMPLATES` is paint data (only
`strillix-rice` reads it, only `strillix` links `strillix-rice`), so it is wired ONLY
onto units whose process execs or spawns `strillix` —
`modules/dendrites/strillix/shellbridge.nix`'s
main `shellbridge` service, `modules/dendrites/quickshell/system.nix`'s
`strillix-quickshell` unit (the QML it starts execs `strillix`) and
`modules/dendrites/strillix/runtime.nix`'s `strillix-rice-reload` unit (it runs `strillix
reload`) — plus
`modules/dendrites/aoided.nix`'s
`environment.sessionVariables` (an operator's own interactive `strx rice
compose`) and that unit's own `Environment=` (so a restart after a switch
picks up the new rices instead of the login session's copy), itself gated on
`strillix.enable` so a host that never installs
`strillix` never carries the var into its shells either. It does NOT ride the
core-only units (`aoided` itself, `aoide-mcp`/`aoide-a2a`/`aoide-usage`/
`aoide-pair-watch`, `aoide-graph-reap`, `aoide-secrets-watch`, the melete
adapter) the way `$AOIDE_ROOT`/`$AOIDE_FLAKE_ROOT` do — those exec plain
`aoide`, never `strillix`, so carrying `pkgs.strillix-rices`'s closure onto them
would drag paint data onto a headless core for nothing. `pkgs/strillix-rices`
bakes a verbatim copy of the committed `rices/` tree plus
`manifest.json`/`registry.json` (via `lib/rices.nix`, the SAME generator
the checkout-host `nix eval` path and the strillix lane's own build-time
carry both call) at nix build time. The sibling-of-binary tier exists for a
future non-nix tarball install instead. Neither tier resolving is a taught
error naming both locations, never a panic; a rice with a `_widgets/` shelf
(borrowed widget ownership) still needs a real flake checkout even with
templates present — resolving a shelf requires `composeRice` in the nix
evaluator, which the templates fallback cannot run.

The registry/manifest regeneration is a THREE-layer merge, not a bare
baked-baseline-plus-current-rice write: the baked file is the baseline,
then the EXISTING on-disk file's entries for every rice that still has a
directory in the host rices are overlaid on top of it (a rice whose
directory is gone is pruned, never kept immortal), then the
currently-staged rice's own freshly-scanned entry is patched in last,
winning over both — only when that rice HAS a host-rices directory to
scan; a shipped rice re-pinned from the declared twin before any seed keeps
its baked entry, since an empty patch would delete it. Without the overlay layer, composing and staging a
second rice on a repo-less host would silently drop the first rice's
entry — it lives in neither the frozen baseline (a runtime composition) nor
the second rice's own scan.

**Stage-dir resolution (the CLI ↔ unit seam), one function per tree.**
`/stage/`: precedence `$AOIDE_STAGE_DIR` when set to an **absolute**
path → else `$STRILLIX_ROOT/stage`. `state/stage/`: same
`$AOIDE_STAGE_DIR` absolute-path precedence (the one env var the systemd
unit and every test already set continues to win for BOTH trees at once — a
relocated stage tree relocates as a unit, and stays authoritative ABOVE
`$AOIDE_ROOT`) → else `$AOIDE_ROOT/state/stage`, itself
`$AOIDE_ROOT/state` (`$AOIDE_STATE_DIR` when absolute, else composed off
`$AOIDE_ROOT`) with `/stage` appended. A relative or empty override is
ignored for either tree, or for `$AOIDE_ROOT` itself (a runtime path is
never resolved against an arbitrary cwd). On the default layout, with no
override set, the two trees resolve to two different directories under the
same root, as intended; an `$AOIDE_STAGE_DIR` override (every test fixture
that sets one) still names one directory for both, exactly as it did before
the split.

**The one-shot migration (L-C2).** It moves a pre-L-C2 host's
`~/Aoide/{state,log}` trees wholesale into the new root's equivalents — each
piece gated independently on its OWN override (`$AOIDE_STATE_DIR`/
`$AOIDE_AUDIT_LOG`) being unset, so a host that already relocated one tree
never has a sibling moved out from under it. It never moves a rice path.
Idempotent, and deliberately NOT wired into any path getter — the two core
binaries (`aoide`, `aoided`) call it explicitly, once, at process start
(`fs::migrate_root_once`; see that function's own doc for why
a path getter is the wrong place to hang a process-wide side effect, the
kind `with_stage_lock`'s pervasive fan-out makes unsafe there).

### Enduring agent binding and explicit context retrieval

`aoide session bind --id <session> --agent-id <key>` binds an existing local
executor to an explicit enduring key. Keys use lowercase letters, digits,
and hyphens, starting with a letter or digit; an opaque lowercase UUID is
suitable. The key is independent of session names, harness IDs, personas,
and optional knowledge-service configuration. The same binding is
idempotent. Invalid keys, unknown sessions, and conflicting bindings fail
without mutation. Binding grants no authority and changes no mail reader.

`SessionRecord.enduringAgentId` and its graph node field are additive
optional strings, omitted when unset. Ordinary session UPSERT preserves
them. `LedgerEntry.enduringAgentId` captures the field on exit, serializes
null when unbound, and defaults to null on old ledger lines. No automatic
resurrection binding or handoff is implied.

`SessionRecord.project` and the graph node's `project` are optional explicit
project names, omitted when automatic cwd anchoring applies. `session project
--id ID --project NAME` assigns a registered project; `--clear` restores
automatic anchoring without changing cwd. The exit ledger retains the value
as `project` (null when absent), and resurrection restores it when registered.
That stored project is distinct from the *effective* project a session
renders under: `aoide-conduct::graph::effective_project_for` derives the
latter (own explicit project, else the nearest owning ancestor's own claim,
else the session's own workspace default, else its own cwd anchor) and never
writes it. Ledger-driven views do NOT run that ladder: `resurrect --project
<name>` and the conductor's history label match a ledger entry by its explicit
`project` or its cwd only, so live membership can name a project those views
will not offer for that session.
`SessionRecord.project` and the graph node's `project` keep publishing the
stored value only; `aoide session`'s bucket names and the conductor's
per-project counts read the derived view, except that `aoide session` files a
row built from a remote node's graph document under the stored `project` that
node published, and under no project when it published none, never by its cwd.
An additive `effectiveProject` (string) rides beside the stored `project` on
two documents, present only when the resolver finds one — never a dangling
null: the `graph.json` session node, and every `aoide session --json` row in
both groupings (`--hosts` and the default project grouping, built from one
`session_view_json`). It is LOCAL ONLY: rows a remote node's graph document
supplies never carry it (no local session slice to walk), and `node list`
rows do not carry it either. The same rows carry `nativeRole` under the
record rule above (present only when the record carries one); a row built
from a remote node's graph document relays that node's own published
`nativeRole` and never synthesizes one. The same rows also carry an additive
`parentSessionId` (string), present only when the row's spawner is a
session in the same grouping — for a `--hosts` node, a session that node
itself lists — so a consumer can rank a far forest; a cross-node parent
rides `remoteParent` instead, never this key.

**`workspaceProject` — the workspace's default project, stamped at birth.**
A session record MAY carry an optional `workspaceProject` (string), naming
the project its compositor workspace was BOUND to when the session's
`workspace` first went from absent to present. It is a DEFAULT, never a
choice: `SessionRecord.project` stays the explicit member and always outranks
it, the owner rung sits between them (a child an agent spawns belongs to the
agent's work wherever its window lands, and the owner's own default is visible
to that walk), and the workspace default outranks the cwd anchor because
binding a workspace is an act an operator performed while a cwd is incidental.
`workspaceProject` is written ONLY by
`aoide-conduct::graph::observe_workspace` — the one seam `workspace` itself is
written through, called by every compositor stamp site (the one window
placement step that `session window attach` and the roster verb's bindings
share, and the synthetic bare-terminal publisher) — and only when the
record has no explicit `project`, no
`workspaceProject` yet, and its workspace carries a binding. It is therefore
STAMPED ONCE: never re-stamped when a window moves, never cleared by movement,
never adopted retroactively (binding a workspace affects new births, not the
sessions already sitting on it). An observation that LAPSED counts as a NEW
BIRTH: a record whose `workspace` was cleared — a window whose client reported
no workspace — and later re-observed on a now-bound workspace IS stamped. The
seam's rule is that state transition, not a permanent ever-stamped flag. A
session whose default names a project that has since been removed falls
THROUGH to the next rung — a default naming nothing is not a choice, and the
stored field is left as it is; re-registering that name later RE-FORMS every
membership the field still spells. Additive/v0-safe: absent on every record predating it and on every record whose host
has no compositor adapter, `skip_serializing_if` keeping a record without it
byte-identical on the wire.
`session kill --id ID` is a local daemon-only SIGTERM request for an exclusively
owned, conducted process verified against the daemon seal and pinned by Linux
pidfd. Its successful response confirms signaling, never process exit.

`aoide context --id <session>` fetches that executor's configured persona
and memory. Both commands accept local CLI/Daemon doors only, require
aoided, and have no direct fallback. The fetch resolves credentials in
**aoided's environment**, never from caller-forwarded secret values. The
context CLI waits at most 120 seconds for the daemon reply, covering the
sequential 15-second upstream requests and cleanup. A timeout reports
incomplete context without retrying; existing daemon callers retain their
two-second bound. The optional configuration is:

```toml
[context.agents."7e3f5976-98b2-44a4-827c-c687a0d9526e"]
vault = "knowledge"
personaNote = "personas/rook.md"
memoryNote = "memory/rook.md"

[context.vaults.knowledge]
endpoint = "https://mneme.example/mcp"
vault = "Personal"
tokenEnv = "MNEME_TOKEN"
```

These dynamic maps follow the validated, non-`config set` mesh convention.
A mapping must reference a declared vault and explicit vault-relative `.md`
paths, without traversal. Endpoint user info/query credentials are refused;
`tokenEnv` stores a variable name, never a token value. Binding needs none
of these maps; fetching requires them.

The client initializes an MCP session, sends `notifications/initialized`,
preserves the optional `Mcp-Session-Id`, and calls Mneme's `RPC` tool with
explicit server-local vault names. JSON/SSE replies are matched by ID;
HTTP denial, protocol errors, and `isError` results fail explicitly.
Before each read, the requested path must appear exactly in `list_notes`.
This prevents an already-missing canonical reference from silently selecting
an alias. Listing and reading remain separate operations: a concurrent path
change can still cause Mneme's `read_note` alias fallback. Coordinated
writers must keep referenced paths stable while a fetch runs.

The result carries executor/enduring identity, logical vault, endpoint,
server vault, and per-note `role`, `requestedNote`, `content`, `sha256`,
`retrievedAt`, and `pathListedBeforeRead`. `consistency` is
`sequential-not-atomic`; `sourceRevision` is null because no revision is
coupled to these reads. A failure returns a nonzero outcome,
`complete=false`, explicit errors, and any earlier notes separately. It
never reports a fabricated resolved path or a complete atomic snapshot.
Assigned MCP sessions receive a bounded DELETE on completion. `sessionCleanup`
reports `closed`, `unsupported` (HTTP 405), `failed`, or `not-applicable`;
cleanup never replaces the primary fetch result. There is no cache, vault
write, prompt insertion, or access grant.

### `$AOIDE_ROOT/config.toml` — **v0** (task #135 P-C, the portable runtime config)

The one file in this section that carries INTENT rather than state. Every
other format below records what HAPPENED — a session's live record, a node's
committed grant, a parked ask, a switch that was flipped. This one records
what an operator WANTS, ahead of anything happening, and nothing ever
migrates between the two: a value written by code lives in `state/*.json`, a
value written by a human lives here.

It exists because core is portable. `aoide`/`aoided` are cargo-buildable on
any Linux, with no nix shell-outs and no NixOS assumption (root `AGENTS.md`),
so a CORE command's configuration cannot live in a NixOS module option — on a
non-nix host that option does not exist, and "rebuild to change a grant" is
not an operation. `node_store::Node.hub` set the precedent: a runtime field,
set by a runtime command, portable by construction.

**Resolution**, two tiers, absolute-path-wins like every other override in §4
above, and IDENTICAL at every entry point (`aoide`, `aoided`, the stdio MCP
façade all reach one function, so there is no per-door variant to drift):

1. `$AOIDE_CONFIG` set to an absolute path → that file, **managed** —
   rendered read-only by something else, so `aoide config set` refuses it
   with a taught error naming both it and the unmanaged path to use instead.
2. else `$AOIDE_ROOT/config.toml` → **unmanaged**, the operator's own
   editable file and the one `aoide config set` writes.

A relative or empty `$AOIDE_CONFIG` is ignored outright rather than resolved
against a cwd. A MISSING file is every default, never an error (the same
tolerate-missing stance `state/advertise.json` and `state/nodes.json` hold). A
file that EXISTS but does not parse, carries an unknown key or section, or
holds a value outside its vocabulary is a LOUD error naming the offence — this
file carries grants, so a typo must never resolve to a silently-ignored key.

**TOML, one runtime format.** This is the one file a human edits, and the
reasoning behind a grant belongs beside it, which JSON has nowhere to put.
YAML's implicit coercion and whitespace sensitivity are the opposite posture
to the one a grants file needs. `pkgs.formats.toml` renders the nix side
through the same format, so both worlds speak one schema.

**Nix POINTS, never copies.** `modules/dendrites/aoide-config.nix`'s
`aoide.config.settings` renders through `pkgs.formats.toml` to a read-only
store path and `AOIDE_CONFIG` names it (exported into interactive shells via
`environment.sessionVariables`, and into every aoide user unit via the user
manager's `DefaultEnvironment`). Immutability IS the provenance: there is no
marker field to lie or go stale, and the two worlds never write the same path,
so a rebuild structurally cannot eat a CLI edit. Management is **whole-file-or-
nothing** — selecting `aoide-config` is the switch (it has no `enable` of its
own), and partial management (nix owning one section while the CLI owns
another) is deliberately not offered: two writers on one document is the split-
brain the design exists to avoid.

Schema v0 — two SETTABLE sections plus the DECLARED families, and a new
section lands with the consumer that reads it, never ahead of one:

```toml
# Comments are the point of the format: this is the one file a human edits.
[pairing]
defaultGrant = ["read"]
homeMesh = "home"

[upkeep]
verifyCommand = "nix build --no-link .#checks.x86_64-linux.fmt .#checks.x86_64-linux.nix-lint"

[mesh.home]
grant = ["read", "spawn"]
sameOperator = true

[mesh.home.nodes]
sakaki = "ssh://khoa@192.168.1.202"
```

**Rollback safety: nothing core ships writes a P-CHARTER key into this file by
default.** `[pairing] homeMesh` and `[mesh.<name>] operator` are keys the
pre-P-CHARTER binary refuses to PARSE (`TOML parse error … unknown field
'homeMesh'`, measured against the deployed 0.0.25), so a machine that takes a
charter, joins a mesh, migrates its registry or runs any other default path
must come out of it with a `config.toml` the older binary can still read.
Every one of those paths writes STATE instead — `mesh join --operator` records
the operator key in `state/mesh/<mesh>/trust.json` (`charter::trust_operator`),
never in the config, and a LAN join records the same key the same way — so a
rollback is a binary swap, not a config edit. The keys ARE written when an
operator sets them explicitly (`aoide config set pairing.homeMesh …`, or by
hand for the nix-rendered `[mesh.<name>] operator` line), which is the one
documented way to opt in, and the one thing a rollback has to know about.
`cli/tests/node_connectivity.rs::no_default_path_writes_a_key_the_deployed_binary_refuses`
drives those paths and asserts it.

**What that paragraph covers, and what it does not.** It covers THIS FILE and
one class of hazard: a `config.toml` key the older binary refuses to PARSE.
Rolling back is not free in two other places, and no default path can make it
so, because both are the same shape — a NEWER encoding the older binary reads
differently, and neither has a compat write:

- **The wire.** `>= 0.0.26` signs a sixth field (`X-Aoide-Mesh`) that
  `< 0.0.26` has no arm for, so every signed command from the newer node to
  the older one is refused `-32007` while the reverse still works — a pair
  that looks healthy and is one-way. The rules, the operations and the reason
  there is deliberately no fallback are §6's "Mixed versions". The answer
  signature runs one way too: a client older than it reads unsigned answers as
  it always did, so rolling a client back widens what it believes.
- **`state/nodes.json`.** The migration folds each record's `allows` into
  `grants[<home>]` and REMOVES the legacy key, and an older binary's own
  `save_nodes` serializes the whole registry from its own structs — which
  know `allows` alone — so its first write drops every `grants` and
  `narrowed` entry on disk. §7's `grants` record has the detail.

Both follow from the same decision: the mesh is a signed field and a real
scope, so the state that describes it is a new encoding, not a second copy.
Upgrading every node is the remedy the fleet's own rollout takes.

- `pairing.defaultGrant` (list of strings, default `["read"]`) — the
  capability set a node is granted when it FIRST becomes verified. The
  vocabulary IS §7's own closed node-capability set
  (`aoide_storage::node_store::NODE_CAPABILITIES`, `"read"`/`"spawn"`/
  `"message"` (P-M2) — the same one `node allow` enforces), never a second list; an unknown
  capability is refused by name, exactly as an unknown key is. Read by both
  ceremony commit sites (`approve_inbound`/`approve_outbound`, through
  `resolve_grant`) unless that invocation named `--allow`; a config that does
  not load REFUSES the commit rather than falling back to the built-in
  default, because the one file carrying grants must fail loudly.
- `pairing.homeMesh` (string, default `"home"`) — the mesh that owns this
  box's pre-charter grants, and the mesh a signed request that names no mesh
  is evaluated in. It is where §7's one-shot migration folds every record's
  old `allows` into `grants[<home>]`, and it is the fallback
  `aoide_storage::node_store::resolve_mesh` answers a bare `node allow`/
  outbound request with when nothing else names one. Validated as a mesh
  name (the same grammar a `[mesh.<name>]` key takes), so a typo fails at
  load instead of becoming a silently empty grant scope.
- `upkeep.verifyCommand` (string, default `""`) — the shell command the
  check lane (`aoide session hook`'s SessionStart/Stop wiring,
  `aoide_upkeep::checklane`) runs to answer "is the working tree clean": a
  scoped `nix build` over the fast check attributes on a nix host,
  `cargo test`/`make check`/whatever the project uses on a non-nix host. A
  free-form scalar, not a list from a closed vocabulary — core cannot know
  what "clean" means on every host, so this is the one config value it never
  passes judgment on. Empty (the default) disables the lane outright. **On a
  nix host, this MUST name the fast checks only** (the example above:
  `fmt`/`nix-lint`, joined by `lib/checks.nix`'s own `discovery`/
  `rice-shape`/`rice-runtime-untracked`/`surface-ownership` — the check lane's
  fast-lane budget), never bare `nix flake check` — the lane runs
  SYNCHRONOUSLY inside the hook, so an unscoped invocation also evaluates the
  slow attributes (vm-boot, `pkg-*`, portability), which routinely run for
  minutes and can stall every `SessionStart`/`Stop` up to the harness's own
  hook timeout. The command is `nix build`, not `nix flake check`: the latter
  takes no attribute fragment, so scoping is only expressible as a build of
  the check derivations.
- `verba` — a RETIRED section. A `[verba]` table is accepted and read by
  nothing, so a file written before the section went still loads (it would
  otherwise be an unknown section, refused); `config set` refuses its keys as
  unknown, and the table is never written back out.
- `mesh.<name>` (task #135 P4, zero or more, keyed by the operator's own
  mesh name) — a declared mesh this instance believes it belongs to,
  compared against the live node registry by `aoide mesh`
  (`aoide_client::mesh`, see §3's CLI ledger). `mesh.<name>.nodes` is a
  `name -> ssh hop` map (`aoide_storage::tunnel::parse_via`'s own
  `ssh://[user@]host[:port]` shape) — a map, not an array of records, so a
  duplicate node name within one mesh is structural, not a second check to
  write. **A node name MAY be declared in several meshes** (P-CHARTER: a
  mesh is a trust scope, and the same machine legitimately sits in more
  than one with a different grant in each; `state/nodes.json` is keyed by
  name alone, so its one record carries the grant map) — what may not is
  two different *keys* for one node anywhere, "one node, one identity key,
  in every mesh", refused where both declarations are in hand
  (`aoide_storage::routing::declarations`). One key
  is expected to name the box the file lives on: `aoide mesh` matches
  against `display::local_host_name()` by exact string equality, so that
  key must be exactly what the function returns — an FQDN or mixed-case OS
  hostname can never be declared here at all, since mesh/node names share
  `node_store::valid_node_name`'s lowercase-digits-hyphen vocabulary (the
  same known gap `pair`'s own self-detection carries for a custom
  `--node-name`, `docs/architecture/PAIRING.md:599-612`). A mesh missing
  that key still compares its other nodes normally; `aoide mesh` adds one
  note line saying this box was not found under it (`selfDeclared: false`
  in `--json`), never a drift row.
  `mesh.<name>.grant` (list of strings, default absent) is the capability
  set `aoide mesh pair` stamps at a FIRST verification — it rides the
  ceremony exactly as a typed `aoide pair --allow` would, so a re-pair never
  re-grants and `node allow` stays the only way to change a live one.
  Absent means "this mesh declares no override," and the commit then falls
  through to `resolve_grant` (`aoide_client::commands`), which reads
  `pairing.defaultGrant`. An EMPTY list is the distinct "grant nothing"
  intent, never the same thing as absent.
  `mesh.<name>.sameOperator` (bool, default `false`) declares every node in
  the mesh is operated by the same human. It is declared and NOT acted on:
  `aoide mesh pair` converges a mesh declaring it identically to one that
  does not — every node paired with both codes typed — and says so in one
  note on its report. The question it asks is answered by the signed charter
  (`docs/architecture/HTTPS-MESH-API.md`, "Charters"): one operator is one
  charter signer, so the key is never acted on and retires with P-CHARTER.
  `mesh.<name>.relays` (list of node names, default absent),
  `mesh.<name>.status` (a node name to `hold`/`down`, default absent) and
  `mesh.<name>.gates` (another mesh's name — never this one's — to the node
  of THIS mesh that carries transit into it, default absent) are a PAIR
  mesh's transit table
  (`docs/architecture/MAIL.md` §Transit); a charter mesh's comes from
  its signed charter and a section that declares an `operator` is refused
  for all three. Each name must be a node of this mesh, a status must be
  `hold`/`down`, and a gate this file can answer for must be answered —
  `aoide_storage::config::validate_pair_transit`, with the cross-file half
  in `aoide_storage::routing`. `aoide_storage::routing::Declaration` is the
  ONE read of either kind, per MESH (`routing::declarations` returns one
  entry each, so a mesh that cannot be read is refused by itself), and the
  router the four steps belong to reads it here and nowhere else.
  This section is validated the same as the two above it — an invalid
  mesh/node name, an out-of-vocabulary `grant` element, an unparseable
  hop, or a node declared twice is a LOUD error naming the offence — but
  it is declared, never settable: its keys are the operator's own names,
  not a fixed table `aoide config set` could walk, so
  `aoide config set mesh.*` is always
  `SetRefusal::UnknownKey`, the same refusal an unknown key anywhere else
  gets. Writing a mesh is a text edit to this file; `aoide mesh` is the
  read-only comparison against `state/nodes.json` and `aoide mesh pair` is
  the converge that closes it — this file records intent only,
  `node_store::Node` gains no field for it, and the only writer of the
  registry stays the pairing ceremony.

The schema lives in code as a walkable TABLE (`aoide_storage::config::SCHEMA`
— sections, keys, each key's [`ValueKind`] (a closed-vocabulary list, or a
free-form scalar) and how to read it off a typed config), and the validator,
the `aoide config` listing, and `aoide config set` all walk that one table.
`aoide config set <section>.<key> <value>` is the only writer: it refuses a
managed config, an unknown key, an out-of-vocabulary value (scalars have none
to violate), and a config already on disk that does not load — each with a
taught error and nothing written — then edits the file's own TEXT in place
(`toml_edit`, so an operator's comments survive a write that a
serialize-the-struct round trip would erase), re-parses the result through
the identical gate the next read applies, and commits it atomically. `[mesh.
<name>]` is typed and fully validated by the same `validate` pass but
deliberately outside `SCHEMA` — its keys are operator-chosen, not a
`&'static` table entry — so it is parsed and checked on every load without
ever becoming reachable through `config set`.

### `/stage/theme.json` — **v1**

The resolved, flattened note values for Quickshell (QML reads this; hot-reload
at rehearsal). Derived from the same `strillix.theme` as the baked `rice.nix`
fan-out, so staged and adopted state cannot diverge. `stage/theme.json` is
the sole stage note file.

Beyond `strx rice stage <name>`/`wallpaper set`/other emitters writing this
live, it is also **seeded from the active rice's committed notes, with the
venue's `strillix.theme.override` applied and the host's geometry laid over the
rice's own, on every activation**
(`home.activation.strillixSeedStage`, `modules/dendrites/strillix/runtime.nix`,
via `lib/theme.nix`'s `stagePatch`) — so a host that boots without ever
running `rice stage` still has a correct, recoloured live stage twin from
boot. The seed is declared truth, written whatever the mode: when
`stage/mode.json` names a staged or drafted rice, `strx reload` (the strillix lane's
`strillix-rice-reload` user unit, run Before the shell at login and restarted with
it on every switch) re-stages it over the seed. The same script publishes the
declared twin below, which `rice mode declarative` re-pins from, and the
venue (`/declared/venue.json`, below: the slots it recolours and the
geometry it sets), which the staging writers lay over the declared rice's
runtime copy — so their next re-stage reproduces the venue's recolour and
geometry rather than reverting the stage twin to the rice's own.

**Additive in v0:** this path MAY be a SYMLINK rather than a plain file —
`rice mode draft <name>` (§4's `stage/mode.json` entry) routes it into a
saved `rices/<rice>/drafts/<name>/theme.json`. A one-shot read
follows a symlink transparently; a WATCH does not — it stays on the inode it
loaded and sees no event after the entry is swapped (leaving or rerouting a
draft). So any command that SWAPS the file or symlink at `stage/theme.json`
(changes its type or target) MUST write `stage/mode.json` LAST (every
successful `rice mode` transition does, and so does `strx reload` when it
re-routes a draft; content writers going through `atomic_write` swap nothing
and owe nothing),
and a watching reader re-reads `theme.json` on every `mode.json` change
(`mode.json` is always a real file, atomically replaced; the shell's
`ThemeState.qml` is that reader). A transition that cannot stage its rice
changes nothing: `rice mode stage` and `rice mode declarative` plan before they
remove the symlink, so the entry and the `draft` marker stay as they were. A
failure after the plan, and the activation reseed, sit outside the guarantee:
the reader is re-armed by the next `mode.json` write (after a reseed in draft
mode, `strx reload`'s re-route) or the shell restart. Writers going through `aoide_storage::fs::atomic_write`
transparently write through the symlink too; the activation seed does not. It
RENAMES its declared file over the entry (`mv -f`, never a write through the
link), so the draft's own file is untouched and the link is gone. `strx reload`
heals that in draft mode: when `stage/theme.json` is not the symlink to the
marked draft's `theme.json` it re-routes it, and when that draft file is gone
it refuses by name and writes nothing. `rice mode stage`/`rice mode
declarative` remove the symlink (leaving a plain real file) whenever they run.

```json
{
  "schemaVersion": "1",
  "palette": { "bg": "#1e1e2e", "fg": "#cdd6f4", "accent": "#89b4fa", "urgent": "#f38ba8" },
  "bar":    { "bg": "#1e1e2e", "fg": "#cdd6f4", "accent": "#89b4fa" },
  "notif":  { "bg": "#1e1e2e", "fg": "#cdd6f4", "urgent": "#f38ba8" },
  "window": { "border": "#89b4fa", "borderInactive": "#1e1e2e" }
}
```

Component values are **fully resolved** in the stage file (fallbacks already
applied) — Quickshell reads concrete colours, never `null`.

Writes are atomic (write-temp-then-rename) so a hot-reload never reads a torn
file.

**Additive in v0:** the staged file MAY carry an optional top-level `rice`
field (string) — the name `strx rice stage <name>` was invoked with. Set by
`handle_rice_stage` (mirrors the `parentSessionId` additive precedent in
§4's sessions.json). Absent means "no rice identity" (a notes file staged some
other way). `ThemeState.qml`'s `riceName` property reads it to resolve
per-rice flavor widgets (§5) — readers must tolerate both forms.

**Additive in v0:** the staged file MAY also carry an optional top-level
`polarity` scalar (§1's polarity field) when the active rice's committed
`theme.json` carries one — the activation seed copies the document through
`stagePatch`, so every top-level key the rice wrote rides along. Baked-only
data: nothing reads it on the live side, `rice stage` does not apply it, and a
rice that leaves it out (in `rice.nix` and `theme.json` alike) yields the
option system's `"light"`.

**Additive in v0:** the staged file MAY also carry an optional top-level
`geometry` block, mirroring §1's geometry tier (`gapsOut`/`gapsIn`/
`borderSize`/`rounding`/`blurEnabled`/`blurSize`/`blurPasses`/
`terminalOpacity`, each `nullOr`).
Absent means "this rice carries no geometry opinion" (§1's additive-optional
tier). `strx rice stage` reads it (alongside `window.border`/
`borderInactive`) to build its best-effort `hl.config` eval — a missing
block, or a missing/null field within it, sets no option for that field:
the `hyprctl reload config-only` that precedes the eval (§1) has put the
host's baked value there. The reload runs even when no option resolves, so a
rice with no window and no geometry block still clears the previous rice's. `terminalOpacity` is not a Hyprland option at all — it rides
`/stage/terminal-colors.conf` only when the rice has an opinion, and the
host's bake shows otherwise. Readers must tolerate both forms.

### `/stage/wallpaper.json` — **v1**

The live wallpaper: the image path, the rice it was staged for, whether the
user picked it, and whether a picked still tiles.

```json
{ "schemaVersion": "1", "path": "/home/u/.strillix/wallpapers/dusk.png", "rice": "dusk", "pick": true }
```

Every write stamps `schemaVersion` (`"1"`); no reader gates on it.

`path` is what the wallpaper layer renders; absent or empty, the layer falls
back to the baked `STRILLIX_WALLPAPER` store path (a rice whose `wallpaper` note
is `null` bakes a deterministic solid from `palette.bg` — §1's wallpaper-art
tier), and the active rice's own `wallpaper` board — if it authors one — may
draw over either. The file is what `StrillixWallpaper.qml` FileView-watches: any
writer hot-swaps the wallpaper live, with no IPC call. Writes are atomic
(write-temp-then-rename), and this file is NEVER symlink-routed — not even in
`Draft` mode, where the routing symlink carries `theme.json` alone.

**`rice` — additive in v0 — is the rice staged when the file was written, and
every writer stamps it.** **`pick` — also additive in v0 — is `true` only for
the USER's own choice** (`strx wallpaper set`); absent, the file is the rice's own
default. **`kind` — additive in v0 — is WHAT the pick is: `"static"`,
`"video"`, or `"we"`** (a Wallpaper Engine scene), spelled as the engine spells
them. Absent reads as `"static"`, which is every file written before the field
existed. **`weId` — additive in v0 — is a scene's identity**, the workshop id,
in place of `path`: a scene has no file to render, so `path` is absent for one
(`staged_identity`: the path for a still or a video, the id for a scene). The
kind follows the file's extension for a path (`paper-control`'s own
`VIDEO_EXTS` rule — `mp4`/`mkv`/`webm`/`mov`/`avi`/`m4v`/`flv`/`wmv`/`h264`/
`ivf`, case-insensitive; an animated `.gif` is a video upstream and a still
here, since this crate does not decode the file), and is the engine's own
`%type%` when the engine reports the pick. A pick is a pick with EITHER identity;
the marker alone, with neither, is nothing (`staged_is_pick`).

**`tile` and `position` — additive in v0 — say how a still pick is laid on the
screen.** `tile: true` repeats the picture at 1:1, one image pixel to one
screen pixel, instead of cropping it to fill; absent is no tile, which is every
file written before the fields existed. `position` is `"tile"` or `"fill"` only
when `strx wallpaper set --position` forced one; automatic (no `--position`, or
`--position auto`) writes none. A still tiles when its position is `tile`, or
when it is automatic and its file name — the last path component, lowercased —
contains `_tile`; a video and a scene carry neither field (`wallpaper::pick_tiles`
is the one rule). Readers take `tile` under the same rule as `path`: only while
a pick applies (its `rice` matches the staged rice and `pick` is `true`), and
only for the pick's own `path`, never for a fallback. The pattern is anchored
with one tile centred on the screen (Qt's `Image.Tile` with its default centred
alignment): the shell's layer (`StrillixWallpaper.qml`) paints it at 1:1, and a
preview of the desktop paints it shrunk the way it shrinks the screen it stands
for, anchored the same way. A reader that shows FILES rather than the pick (a
picture browser's thumbnails) may mirror the name rule for display. Only
`wallpaper set` decides the fields; an entry, a draft and a kept pick carry them
verbatim. An external provider lays its picks out itself and reads neither
field.

**The rule is one rule, and it is read-side: a wallpaper applies only while its
`rice` equals the rice staged right now** (`stage/theme.json`'s own `rice`
field, `commands/mode.rs`'s `current_staged_rice`). A wallpaper whose `rice` names
anything else is IGNORED: the layer falls back to the baked/palette default
above, and the staged rice's own board may draw. A wallpaper with NO `rice` field
is legacy, written before writers stamped it, and applies as before. This is
what carries a pick across a rebuild — the activation seed rewrites
`stage/theme.json`'s `rice` to the declared rice and publishes the declared
rice's own wallpaper as the default (below) unless a pick already stands in the file,
for any rice. A seed leaves a pick byte-identical, so a pick for the declared rice
still applies and one for a different rice is hidden, not destroyed; while a
foreign pick stands the declared picture is not published, and `strx wallpaper set
--clear` (which drops that pick) brings it back. When `stage/mode.json` names a staged or drafted rice,
`strx reload` puts it back after the seed and the pick applies again: staging
stages it again, and `stage_for_rice` keeps a pick stamped for that same rice;
a draft is re-routed, and the `wallpaper.json` nobody touched names the rice that
is staged once more.

`pick: true` additionally stops the wallpaper layer instantiating the rice's
`wallpaper` board at all — the pick is what shows, and the board, with its
repaint timer, is DESTROYED rather than hidden (`pkgs/strillix-shell/qml/
slots.md`, `StrillixWallpaper.qml`). An unauthored `wallpaper` board has NO
baseline floor: that slot draws for a rice that authors its own
`widgets/wallpaper.qml` and for nothing else (§5; slots.md's wired-slot row).

Writers, and the exact shape each leaves:

| Writer | Effect on `stage/wallpaper.json` |
| --- | --- |
| `strx rice stage <rice>` | the rice's derivable wallpaper — its own desktop picture `rices/<rice>/wallpaper/<rice>-desktop.{webp,png,jpg,jpeg}` (first match in that order), else the shared `/wallpapers/<rice>.{webp,png,jpg,jpeg}` — as `{"path": …, "rice": …}`; with no derivable wallpaper the file is REMOVED — so a wallpaper staged for another rice does not stand over this one. A pick already stamped for THIS rice is left untouched (reported as `wallpaperStage: "pick-kept"`); `rice-shape` refuses a declared `strillix.theme.wallpaper` not named `wallpaper/<rice>-desktop.<ext>` |
| `strx wallpaper set <path\|name> [--position auto\|tile\|fill]` | `{"path": …, "kind": …, "pick": true, "rice": …}` for the rice staged at write time — the `rice` field omitted only when nothing is staged, which writes the legacy shape — plus, for a still, `"position"` when `--position tile` or `fill` forced it and `"tile": true` when it tiles. `--position` with a video or a `we:<id>` token is a usage refusal (`position-not-a-still`, exit 2) that writes nothing, and the registry refuses it beside `--clear` or `--from-skwd` |
| `strx wallpaper set we:<id>` | `{"kind": "we", "weId": …, "pick": true, "rice": …}` — a scene, whose identity is the workshop id and which has no `path` at all. `we:` with an empty id is not a scene token (the argument is then resolved as a file, and fails like any other missing file) |
| `strx wallpaper set --from-skwd --kind <static\|video\|we> <path\|id>` | the provider's own report, RECORDED: the shape above with `kind` as the provider named it, and no `position` or `tile` (the provider lays the picture out itself). Applies NOTHING back, and is a no-op with no write (exit 0, `recorded: false`) when the host's provider is not `skwd-wall` (the word in `/stage/wallpaper-provider` below), when the identity is this host's step-aside image (`STRILLIX_SKWD_WALL_STANDIN`), or when the staged pick already names that same `(kind, identity)` for that rice. The ONLY writer exempt from the `declarative` lock: a provider's picker is not a stage writer, and refusing the record would leave this file describing something the screen is not showing |
| `strx wallpaper set --clear` | the staged rice's own default, exactly as a re-stage of it writes it (its derivable wallpaper, or the file removed). Never keeps a pick; the envelope's `droppedPick` and `wallpaperStage` come from the marker read before the write |
| `strx rice mode declarative` | NOTHING — a lock is not a rice switch. Its re-pin writes `theme.json` alone, and a pick stamped for another rice is hidden by the read-side rule rather than dropped |
| `strx rice back <entry>` | the target entry's wallpaper value VERBATIM — an entry minted while a pick stood restores it as a pick, `rice`, `position` and `tile` and all; an entry with no wallpaper removes whatever stands |
| `strx rice draft save <name>` | a verbatim copy into `rices/<rice>/drafts/<name>/wallpaper.json` (§4's drafts entry; never a routing target) |
| the strillix lane's `home.activation.strillixSeedStage` | when the declared rice sets `strillix.theme.wallpaper`, `{"path": <that store path>, "rice": <declared>}` — the declared rice's own picture as the default — unless `wallpaper.json` already holds a pick for any rice, which is left byte-identical (`lib/wallpaper-seed.sh`, proved by `tests/wallpaper-seed/run.sh`). With no `strillix.theme.wallpaper` it writes NOTHING; the read-side rule above is what keeps a pick off another rice |
| the greeter tree build (`modules/dendrites/greeter.nix`) | inside the tree only, `{"path": <tree>/rices/<owner>/wallpaper/<owner>-logon.{webp,png,jpg,jpeg}, "rice": <declared>}` when the face's rice ships a logon picture (`wallpaper/<owner>-logon.<ext>`, first match in that order); otherwise `{"path": <tree>/rices/<owner>/wallpaper/<basename of strillix.theme.wallpaper>, "rice": <declared>}` when the declared rice sets `strillix.theme.wallpaper` (copied into the tree when the face's `wallpaper/` folder lacks it); with neither, no file. The greeter's `LockPreview` draws it as the logon background; the tree's `wallpaper/` folder rides along whole |

`stage_for_rice` — the one implementation of the stage half, shared by
`rice stage` and the mode re-pins — keeps a standing pick iff
`pick.rice == <rice being staged>`, and otherwise writes that rice's own
default through `stage_rice_default` (its derivable wallpaper, else no file).
`rice mode declarative` passes `stage_wallpaper: false` and skips it whole: a lock
keeps the wallpaper file exactly as it stands, and a pick it hides read-side comes
back when its own rice is staged again. The lock's own entrypoint refusal
(`commands/wallpaper.rs`) exempts `--from-skwd` — the record door writes what an
external provider is ALREADY showing, so the file describes the screen instead
of drifting from it; a plain `wallpaper set` and `--clear` are refused there as
they always were.

### `/stage/wallpaper-provider` — **v0**

One word: the name of the provider that paints a rice's wallpaper on this host.
It is the fact `strillix.wallpaper.provider` (nucleus, §0's enable-facts table)
written into the runtime root by the `strillix` lane's activation seed, beside the
staged theme that seed already publishes. `quickshell` — the shell's own
`strillix-wallpaper` layer — is the default and the answer when the file is absent
(a host that never activated the lane); any other word is a provider of the
`wallpaper` registry (`dendrites/wallpaper/`) that paints picks itself.

Two readers take it, and it is one question asked twice: `ThemeState.qml`
(`wallpaperProvider`) and `strillix-rice`'s `wallpaper_provider::provider()`. Neither
derives it a second way — the file IS the answer — so choosing a different
provider (a rebuild) moves the CLI and the QML together, and neither can be
right while the other is stale.

**`strx wallpaper sync`** is the bridge, and the only write Aoide makes to an
external provider: the provider is given the staged pick while one applies
(`skwd-helm apply <path|we:<id>> -o '*'` — always every output, since a
per-output apply is the one shape the provider's own no-op guard does not
wallpaper), and is told to show nothing when none does — its own `clear` verb where
the release has one, the transparent step-aside image otherwise. That is what
makes a rice switch step
aside with no extra call: the pick stops applying, so the provider stops showing
it. The shell's own layer is given nothing — it watches `stage/wallpaper.json`
itself. A pick RECORDED while the lock was on is re-applied by the next sync
exactly like one the user made: the lock governs who WRITES `stage/wallpaper.json`,
never what a provider paints. It runs after every write that changes what should show: `wallpaper set`
(plain), `wallpaper set --clear`, `rice stage` (and therefore `rice mode
stage`/`declarative`, which route through it) and `rice back`; never from
`--from-skwd`, which only records. It is best-effort and never fatal, the same
tier as the staged geometry's `hyprctl` call — and it is what the external
provider's own unit runs in `ExecStartPost`, so a restarted provider re-asserts
the staged state without a rebuild.

### `run/qml/components.json` — **v0**

The component slots this host filled: `strillix.components` (§0's facts table)
as the shell reads it, one entry per slot, keyed by slot name.

```json
{ "bar":      { "provider": "strillix", "actions": {} },
  "launcher": { "provider": "rofi",   "actions": { "open": ["rofi", "-show", "drun"] } } }
```

`provider` is the provider's name in the slot's provider set; `actions` maps
an action name to the argv a non-`strillix` provider answers it with (empty
for a `strillix` one). Only a slot the host selected has an entry, so an absent
key means "nobody fills this slot here".

The strillix runtime's build (`modules/dendrites/strillix/runtime.nix`) writes it
at the TOP of the deployed tree, beside `shell.qml`, and the deploy carries
it to `run/qml/components.json`. It is build data, not rice data: staging
syncs only under `run/qml/rices/`, so no stage, draft or back ever changes
it, and house rule 10 (staging restores the staged rice) does not cover it.
A rebuild is the only writer.

Three readers. `shell.qml` reads it once at load and instantiates a component
anchor only when its slot is a key; an absent or unreadable file is the empty
set, so nothing is instantiated (`pkgs/strillix-shell/qml/slots.md`, "The
component gate"). The healthcheck (`crates/strillix-rice/src/health.rs`) intersects
the surfaces `run/qml/rices/surfaces.json` declares (§5) with its keys, so a
declared surface whose component the host did not select is never reported
lost; there an absent or non-object file intersects nothing. `strx component
<slot> <verb> [arg]` (`crates/strillix/src/commands/component.rs`) resolves a
cross-component call against it: a `strillix` provider is the shell's own `component`
IPC target (`ipc call component act <slot> <verb> <arg>`, answering `true` or
`false`); any other provider runs the argv its `actions.<verb>` declares, with
the arg appended and no shell; an absent slot or an undeclared verb is a taught
refusal, exit 1.

### `/declared/theme.json` — **v0**

The DECLARED rice's notes: the active rice's committed `theme.json` with the
venue's `strillix.theme.override` applied and the host's resolved geometry (the
non-null fields of `strillix.theme.geometry`) laid over the rice's own
(`lib/theme.nix`'s `stagePatch`, §1's override and geometry tiers), its
top-level `rice` field set to that rice's name, keys sorted (`jq -S`, matching `serde_json::Value`'s BTreeMap ordering). Written by
the SAME activation seed that writes `/stage/theme.json` above
(`home.activation.strillixSeedStage`, `modules/dendrites/strillix/runtime.nix`) —
one `jq` run, two destinations. In `staging` and `draft` mode the session's
`strx reload` (the `strillix-rice-reload` unit) then re-stages the stage twin
from the staged or drafted rice, and the declared twin stays as the seed wrote
it.

Why it exists: `stage/theme.json` is the LIVE stage, rewritten by runtime
writers, so it cannot itself say what the venue declared. This file is the
venue's read-only statement of that: declarative mode is declared truth, so
`rice mode declarative`'s re-pin restores the declared rice from it, venue
recolour and geometry included, whatever the runtime rices now holds. It also names WHICH
rice is declared, in its own `"rice"` field. The staging writers do not read it
for notes: they derive from the runtime rices, where a rice is edited, and
lay `/declared/venue.json` (below) over the declared rice. A plain file,
never a symlink (nothing routes it — the draft routing above applies to
`stage/theme.json` alone). **Absent** means the lane has never activated on
this host; the re-pin then falls back to the runtime
`rices/<name>/theme.json` unchanged, which is the ordinary behaviour
on a host with no venue override anyway.

Readers: `rice mode declarative`'s re-pin, for the declared rice ONLY — the
scoping test is the file's own `"rice"` field compared against the name being
re-pinned, and any other rice re-pins from its own runtime notes. The same
field is how the runtime learns which rice is declared: `rice mode
declarative`'s no-`<name>` form resolves its rice off it (falling back to
`stage/theme.json`'s own `"rice"` breadcrumb when the file is absent), and the
staging writers ask it whether the venue applies to the rice they stage.
Nothing in the Rust crates writes it — `handle_rice_stage` only reads.

### `/declared/venue.json` — **v0**

The venue's part of the DECLARED rice, as data: a JSON object keyed by theme
tier (`palette`, `base16`, `bar`, `notif`, `window`, `geometry`). A colour
tier's value is the slots the host's `strillix.theme.override` changes in the
active rice's committed `theme.json`; `geometry`'s is the fields the host's
`strillix.theme.geometry` sets to a value other than the document's, such as
`{"palette":{"bg":"#191724"},"geometry":{"terminalOpacity":1}}`. It is
`lib/theme.nix`'s `venueDelta` — `stagePatch`'s result minus the committed
document — so a slot or field the venue leaves alone is not in it, and the file
is `{}` when the host sets neither. Written by the SAME activation seed as the
twin above (`home.activation.strillixSeedStage`,
`modules/dendrites/strillix/runtime.nix`): a temp file made in `/declared/` and
renamed over the target, so a reader never sees a torn file. The rules stay in
nix (§1's override and geometry tiers, guarded by `checks.theme-fanout`); no
Rust crate computes it or writes this file.

Readers: the staging writers — `strx rice stage <name>`, `rice mode stage`,
`reload`'s staging arm — when the rice they stage is the declared one. They lay
it over the runtime rice's parsed notes: each tier object in the file sets its
keys on the same tier of the notes. A colour tier the notes do not hold as an
object is skipped (the venue recolours, and there is nothing to recolour);
`geometry` is created when the notes hold none or null (the venue sets that
value). The venue therefore wins on the slots it recolours and the geometry it
sets, and an edit to the runtime rice shows everywhere else. Staging any other rice applies
no venue, and `rice mode declarative`'s re-pin reads the twin above, which
already carries it. **Absent** is the identity: a host that never activated the
lane stages the runtime rice as it is. A file that cannot be read or parsed is
a taught refusal (`rice.stage`, `Kind::Failed`, fix `strx rice mode
declarative`), raised before anything is written; a rebuild republishes it.

### `/declared/rices/<rice>.json` — **v0**

The record of what `strx rice refresh` last wrote into a built-in rice's machine
copy: `{"schemaVersion":"0","rice":"<rice>","source":"<templates>/<rice>",
"files":{"<relpath>":"<sha256 hex>"}}`. `files` maps each file's path under the
rice folder to the hash of the shipped bytes written there; it is what lets
refresh tell a file the machine never edited (its hash is still the record's)
from one it did. `source` is informational: where the shipped copy was read
from, never consulted.

It is not rice content. It lives beside the declared twins, outside
`rices/<rice>/`, so the rice folder stays exactly the rice: the §7.5
folder-equality gate, `rice declare`, `rice list`, `rice history` and the widget
sync never see it, and it is never declared into the checkout nor taken. Sole
writer: `strx rice refresh`, including the stage-time seed, which runs the same
function (`pkgs/aoide/crates/strillix-rice/src/commands/refresh.rs`); written last and
atomically, under the stage lock. Sole reader: `rice refresh`. **Absent** is
"nothing recorded": every file that differs from the shipped one is
`unrecorded` and kept.

### `/declared/terminal-opacity.conf` — **v0**

One line, `background_opacity <n>` (`n` in [0, 1]), in kitty's own config
syntax — the DECLARED rice's terminal opacity, and nothing else.

Writer: `home.activation.strillixSeedStage`'s seed script
(`modules/dendrites/strillix/runtime.nix`), the same run that publishes the two
`theme.json` twins above and below. It writes the active rice's
`strillix.theme.geometry.terminalOpacity` (§1), and **deletes the file when that
is `null`** — an absent file is what makes kitty fall through to the host's
`background_opacity`, and a value left over from a previous rice must not
outlive it. Read-only for everyone else: no runtime writer touches it, and no
Rust crate writes it.

Reader: the kitty dendrite's `mkAfter` block
(`modules/dendrites/kitty.nix`), which includes it BEFORE
`/stage/terminal-colors.conf` (§4) so a live stage — whose file carries an
opacity line when its rice has an opinion — wins (kitty takes the last value a repeated key sets). That
ordering is the whole contract: the declared file covers a host that has never
staged anything, and a stage overrides it the moment one runs. Absent (no
activation yet, or a rice with no opinion) means the baked opacity stands;
kitty logs a missing include and continues.

### `/stage/mode.json` — **v1**

Which of THREE modes the rice system is in — concepts/Self-Ricing's
mode-toggle extension (`RiceMode`: `Staging | Declarative | Draft`). Absent
means `declarative` — the safe default, since nothing has ever unlocked
staging writes; never an error.

- **`staging`** — hot-load unlocked: `rice stage`/`wallpaper set` write live, as
  plain real files.
- **`declarative`** — nix/home-manager is the only writer; staging writers
  refuse. One exemption, and it is not a drift: `wallpaper set --from-skwd`
  records what an external wallpaper provider is already showing
  (CONTRACTS.md §4's wallpaper.json entry), because the file must describe the
  screen.
- **`draft`** — `stage/theme.json` is a SYMLINK routed into
  `rices/<rice>/drafts/<name>/theme.json` via `rice mode draft
  <name>`. `rice stage`/`wallpaper set` still write normally — neither is
  symlink-aware; the routing is transparent (see below).

```json
{
  "schemaVersion": "1",
  "mode": "draft",
  "rice": "sonata",
  "draft": "neon-night",
  "stagingRice": "cadenza",
  "since": "2026-08-14T00:00:00Z"
}
```

Every save stamps `schemaVersion` (`"1"`). No reader gates on it: a file
without the stamp loads as the same marker.

Every command that changes the type or target of `stage/theme.json` writes
this file LAST, because a watching reader re-arms on it (§4's
`/stage/theme.json` entry).

`rice`/`draft`/`stagingRice`/`since` are optional (omitted, not `null`, when
absent — the `SessionRecord`/`Node` Option convention). `rice` names the
rice a `staging`- or `draft`-mode session is pointed at. `draft` is
`Some(name)` **if and only if** `mode == "draft"` — every other mode always
carries `draft` absent; nothing in the codebase ever sets one without the
other. `rice mode draft <name>` sets both together on entry; `rice mode
stage`/`rice mode declarative` both clear `draft` (and tear the routing
symlink down) whenever they transition OUT of `draft` mode. `rice draft drop
<name>` refuses rather than clearing this field, if `<name>` is the
currently-routed draft (see below). Beyond that refusal, `rice mode status`
surfaces `draft` and `strx reload` acts on it (below). `since` is when the
current mode was entered.

`strx reload` is the reader that restores the marked mode at login and after a
switch, when the activation has laid the declared rice over the runtime tree
(the strillix lane runs it from its `strillix-rice-reload` unit). It acts on `mode`,
`rice` and `draft`: `staging` re-stages `rice`, `draft` re-syncs the draft in
place, `declarative` reloads the shell only. It never changes the mode. In
`draft` it first re-routes `stage/theme.json` to the marked draft when the
activation seed renamed a declared file over the link, then saves the SAME
marker again after its sync, so this file is written LAST — the rule of §4's
`/stage/theme.json` entry, which is what re-arms the shell's theme
watch. A draft whose `theme.json` is gone is refused by name, writing
nothing.

**Additive in v0 (khoa, 2026-08-17):** `stagingRice` remembers the last rice
staged in `Staging` mode, by `rice mode stage <name>` or `rice stage <name>` — distinct from `rice`, which `rice mode
declarative` legitimately overwrites to name the rice it re-pinned to (the
declared rice `/declared/theme.json` names, else the currently staged
one). Locking declarative must never touch or clear `stagingRice`, so a
later bare `rice mode stage` (no name — what a draft row sends to unlock) can still
resolve back to what was being staged, instead of losing that memory the
moment a declarative round-trip overwrites `rice`. Absent when never set (a
fresh `mode.json`, or one written before this field existed); readers fall
back to resolving off `stage/theme.json`'s own `"rice"` field in that case.

### `rices/<rice>/drafts/<name>/` — **v1**

A saved rice-draft: a scratch snapshot for iterating on more than one live
variant of a rice without declaring any of them (concepts/Self-Ricing's
draft extension). Nested under the rice it varies — `<rice>` is always
resolved off the CURRENT stage, never a free-floating namespace, because a
draft is fundamentally a variation of an ALREADY COMPOSED rice.

```
rices/sonata/drafts/neon-night/
├── theme.json   a real file — the draft's own content
├── wallpaper.json    snapshot of stage/wallpaper.json, ONLY if the stage had one
│                  at fork/save time (wallpaper.json is NEVER symlinked/routed —
│                  only theme.json is)
└── history/     this draft's history (§4's rices/<rice>/history/NNNN.json)
```

The rice tree lives under `$STRILLIX_ROOT/rices/` (`$STRILLIX_ROOT` defaults to
`~/.strillix`); a rice's own `wallpaper/` picture folder and `history/` entry
store sit beside its `theme.json`.

**Strillix's trees leave core's root.** `strx migrate` moves `run/qml`,
`run/elements`, `state/skwd-wall`, `state/captures` and `state/pointer-pos.json`
from `$AOIDE_ROOT` to the same places under `$STRILLIX_ROOT`, merging into a
tree the strillix root already holds: an entry it lacks moves, one with the same
bytes is deleted from the old root, and one with other bytes stays where it is,
is named, and makes the verb exit nonzero. It deletes the `$AOIDE_ROOT/song`
marker file the rice tree's earlier move left; a `song` directory stays where it
is. The home activation runs it on every switch, `strx migrate --check` lists
the old paths a run would move and moves nothing, and no other verb moves
anything. The core `aoide` and `aoided` binaries never run it.

No metadata file: the draft name is the directory name, the base rice is
the directory it's nested under, and saved-at is `theme.json`'s mtime.
Gitignored (`rices/*/drafts/`, same category as `/stage/`):
`rice declare` never carries a draft into the checkout, and pure flake eval
reads only TRACKED files, so a draft copied there by hand never reaches
evaluation, and a `.nix` committed there would be a stray the `rice-shape`
check names. A draft is durable scratch,
**never committed or declared truth**; that distinction from
`rices/<name>/`'s own committed files is the entire point.

**Reached by ROUTING, not copying.** `rice mode draft <name>` (§4's
`stage/mode.json` entry) points `stage/theme.json` at a SYMLINK into the
draft's own `theme.json` — forking it from whatever's currently in the
stage first if the name is new, reusing the SAME write `rice draft save`
performs. From then on, every writer of `stage/theme.json` (`rice stage`,
a hand-edit, Quickshell's own FileView reload) transparently lands in the
draft file, because `aoide_storage::fs::atomic_write` resolves and writes
through a symlink at its destination rather than letting POSIX `rename()`
replace it — general behavior in that one function, not draft-specific.

`rice draft save [<name>]` is a SEPARATE, mode-independent command: it forks
whatever's currently live (reading transparently through a routing symlink
if one is active) into a new-or-updated draft snapshot without switching
modes — upserting (re-saving an existing name overwrites its `theme.json`
and, if the current stage no longer carries a wallpaper, removes a stale
`wallpaper.json`). A name omitted at save is minted as the lowest free
`draft-<n>` among the staged rice's `drafts/` entries and returned as
`data.name`. `rice draft drop <name>` deletes a draft outright; a missing
name is an error, not idempotent-silent, and dropping the CURRENTLY-ROUTED
draft is refused (`draft-is-live`) rather than silently also tearing down
the routing and falling back to `staging` — switch modes first
(`rice mode stage`/`rice mode declarative`), then drop it.

### `rices/<rice>/history/NNNN.json` — **v1**

One entry: a full-content snapshot of the routed scope's `theme.json` (and
`wallpaper.json`, when the stage had one) plus its widget bodies, minted on
every rehearsal write. The store is `rices/<rice>/history/` for a rice staged
directly, and `rices/<rice>/drafts/<name>/history/` for a routed draft. `marks.json`
and `head.json` sit beside the records.

```json
{ "schemaVersion": "1", "entry": 3, "parent": 2, "at": "2026-10-18T00:00:00Z",
  "sessionId": "s-1", "cause": "stage", "theme": { }, "wallpaper": { },
  "widgets": { } }
```

`schemaVersion` is `"1"` on every save (`aoide_storage::history::HISTORY_SCHEMA_VERSION`).
An entry record without the stamp loads with an empty `schemaVersion`. `parent`
is absent for a scope's first entry.

### `/stage/terminal-colors.conf` — **v0**

The staged rice's terminal look in kitty's own config syntax: one
`<key> #rrggbb` line per colour, then at most one `background_opacity <n>`
line (`n` in [0, 1], present only when the rice has an opinion), `#` comment lines, nothing else. The kitty dendrite
(`modules/dendrites/kitty.nix`) `include`s it after Stylix's baked colour
include AND after `/declared/terminal-opacity.conf` (§4, the declared
rice's own opacity line), so every NEW kitty opens in the staged rice while a
host that has never staged anything still opens at the rice's declared
opacity; kitty skips a missing
include with a log line, and the baked colours and
opacity stand.

Writer: `strillix-rice`'s `commands::rice::stage_terminal_colors`, the one
writer every stage path shares — `rice stage`, `rice mode stage`, `rice mode
declarative`'s re-pin (which renders it from the declared twin when that is
the rice re-pinned, so leaving staging restores the declared colours), `rice
back` and `strx reload`'s draft sync. It rides each caller's mode gate and
adds none. The content is the `kitty` theme emitter's output
(`theme::emit::kitty`): the tinted-kitty base16 template Stylix bakes,
key for key. A note with no base16 tier gets the scheme the stylix lane
synthesises from its palette and component tiers (`synthesisedScheme`;
`theme::emit::kitty::synthesised_base16` is its twin), so the file always
carries every slot and is complete on its own: a push needs no reset first,
and no slot of an earlier rice survives a palette-only stage. Every value
is hex-linted before it is written; a non-hex value drops its line, never
reaches the file. The opacity line is `geometry.terminalOpacity` (§1) and
appears only when the rice has that opinion; otherwise kitty falls through to
the declared fragment and then the host's bake.

After each write every OPEN kitty reloads its own config through its control
socket: `kitty @ --to unix:<sock> load-config` with no path, for each
`$XDG_RUNTIME_DIR/kitty-<pid>` unix socket (the dendrite's `listen_on`), then
an `ls` of that instance to count its windows. With no path kitty re-reads its
own kitty.conf and every include, so an open window ends where a new one
opens; a reload moves `background_opacity` only for an instance started with
`dynamic_background_opacity yes` (the dendrite sets it). Every window's font
zoom resets to the configured size on each reload. Best-effort, bounded per
call, never fatal; the outcome envelope's `terminal` object reports
`{status, message, instances, windows, failed, file}`.

### `/stage/hyprlock.conf` — **v0**

The staged rice's lock-screen dress in hyprlang variables, nothing else: `#`
comment lines and, only when the rice ships a lock picture (§5), exactly ten
variable definitions in the order below. A rice that ships none writes the
comment lines alone and dresses nothing, so the lock stands exactly as the
venue's own look has it.

| Variable | Value | Source |
| --- | --- | --- |
| `$strillix_lock_color` | `rgb(rrggbb)` | `palette.bg`, the ground behind the picture |
| `$strillix_lock_image` | absolute path | the rice's `lockscreen.<ext>` (§5) in the RUNTIME rices, `$STRILLIX_ROOT/rices/<rice>/` |
| `$strillix_lock_field_y` | `-26%` | `theme::emit::hyprlock::FIELD_Y`: the password field's centre, percent of output height below the middle |
| `$strillix_lock_field_outer` | `rgb(rrggbb)` | `window.border` |
| `$strillix_lock_field_inner` | `rgb(rrggbb)` | `notif.bg` |
| `$strillix_lock_field_font` | `rgb(rrggbb)` | `notif.fg` |
| `$strillix_lock_field_check` | `rgb(rrggbb)` | `palette.accent` |
| `$strillix_lock_field_fail` | `rgb(rrggbb)` | `notif.urgent` |
| `$strillix_lock_name_y` | `-21%` | `theme::emit::hyprlock::NAME_Y`: the account name's centre, between the tile and the field |
| `$strillix_lock_name_font` | `rgb(ffffff)` | `theme::emit::hyprlock::NAME_FONT`, a constant: no tier knows a picture's luminance |

The mapping reuses decisions the rice already made: `notif.bg`/`notif.fg` is
the pair it checks for contrast as plate and ink, and `window.border` is its
focus ring, with every component fallback (§1) applied. A colour is written
`rgb(rrggbb)`, lowercase, never with `#`, which starts a hyprlang comment. A
non-hex colour, or a picture path that is relative or carries a control
character, `#`, `$`, `{`, `}` or `\`, is an emitter error and nothing is
written.

Writer: `strillix-rice`'s `commands::rice::stage_lockscreen`, the one writer,
called from every site that calls `stage_terminal_colors` (above): `rice
stage`, `rice mode stage`, `rice mode declarative`'s re-pin (rendered from the
declared twin when that is the rice re-pinned), `rice back` and `strillix
reload`'s draft sync. It rides each caller's mode gate and adds none, writes
through `atomic_write`, and is never fatal: the outcome envelope's
`lockScreen` object is `{status: "written", file, image}`,
`{status: "skipped", message}` (the notes did not resolve or the emitter
refused; the previous file stays) or `{status: "write-failed", message}`. The
picture's path comes from the runtime rices alone, never the checkout or a
nix eval (root `AGENTS.md` rule 10). A rice with no picture rewrites the file
to the comment lines, which clears what an earlier staged rice left. `strillix
theme emit hyprlock <rice> [--rice-dir DIR]` renders the same content, the
picture being the `lockscreen.<ext>` found in `DIR`.

No push: hyprlock reads its config afresh at every lock, so the next lock is
already dressed.

Reader: hyprlock's own config — the strillix lane ships it as
`/etc/xdg/hypr/hyprlock.conf`, the system-wide file hyprlock reads when the
user has no `~/.config/hypr/hyprlock.conf`, and a host that writes its own
takes on the same obligations. It defines the ten variables with its own look
as their values, `source`s `/declared/hyprlock.conf` (below) and then this
file, and only then writes its widgets, which name the variables. hyprlang
substitutes the LAST definition for every line parsed after it, so a dressed
file overrides the defaults and an undressed one leaves them, and the staged
rice wins over the declared one the moment one is staged. The lane's
`$strillix_lock_name_font` default is fully transparent, so a lock no rice dresses
shows no name, and its name label carries a shadow, which is what lets the
white read over any picture.

Includer obligations. A variable appears only in the background's `color` and
`path`, the input field's `outer_color`, `inner_color`, `font_color`,
`check_color`, `fail_color` and `position`, and the name label's `position`
and `color`. Never in a `text`, `placeholder_text`, `fail_text` or
`check_text` (hyprlock runs `cmd[]` in them), an `onclick`, a `reload_cmd`, or
any `general:*` or `auth:*` key.

The lock never fails open. A rice's content reaches the file only as a
validated hex colour, one of three constants and a vetted path, and a file of
variables cannot add a widget, an `onclick`, a `source`, a `general:*` or an
`auth:*` key. Verified against hyprlock 0.9.6 and hyprlang 0.6.8: a missing,
empty or garbage sourced file is a collected config error that hyprlock logs
(`Proceeding ignoring faulty entries`) and then locks; an unclosed `{` in a
sourced file is dropped at end of file; the picture decodes after the lock is
held, and a missing or undecodable one draws the solid ground colour. Only a
missing MAIN config exits before locking, and that file is the lane's own
store link (or the host's), never rice-controlled. Re-check on every hyprlock or hyprlang
bump.

A rice with no picture writes no variables, so it cannot undo a dress an
earlier file set: the stage file clears what an earlier STAGED rice left, but
it does not mask the dress `/declared/hyprlock.conf` carries.

### `/declared/hyprlock.conf` — **v0**

The DECLARED rice's lock-screen dress, in the format of
`/stage/hyprlock.conf` above: `#` comment lines and, when the rice ships a
lock picture (§5), the ten variables.

Writer: `home.activation.strillixSeedStage`'s seed script
(`modules/dendrites/strillix/runtime.nix`), the run that publishes the other
declared files. The content is rendered at BUILD time by the strillix binary, `strillix
theme emit hyprlock <notes> --rice-dir <rice folder>`, over the same
venue-recoloured notes the declared `theme.json` twin carries (`stageTheme`,
§1's override tier), so the declared lock is recoloured exactly as the declared
shell is, and the colour mapping lives in the emitter alone, never in a nix
twin that could go stale. The picture is the build's store copy of the rice's
`lockscreen.<ext>`: a fixed path for as long as that activation lives. The seed
only copies the store file into place (write-temp-then-rename), so Rust never
writes `/declared/`.

Always present on a host that declares a rice: comments only when the rice
ships no picture, so no earlier rice's dress outlives a switch. Read-only for
everyone else.

Reader: hyprlock's config (above), which sources it BEFORE
`/stage/hyprlock.conf`. That ordering is the whole contract: the declared
file dresses the lock of a host that has never staged anything, and a stage
overrides it the moment one runs. A missing file is a logged config error and
the lane's defaults stand.

### `state/stage/sessions.json` / `hooks.json` — **v0**

The shellbridge roster + live hook phases (full field tables in
`modules/dendrites/strillix/shellbridge.nix`). Session records: `{ sessionId, agent,
windowAddress, cwd, state, startedAt }`; hook records: `{ sessionId, phase,
updatedAt }`.

**`death` — a turn that never closed, recorded by the wrap or the session's own
end.** A hook record of a child that a conducted wrap hosts MAY carry
`phase: "done"` and `death`: `{ lastTool?, outcome?, exitCode?, signal?,
spawner? }`. Two writers put both on the record in one upsert under the stage
lock, each only while the child's phase reads `working` or `awaiting`; a closed
phase is left alone. The wrap writes it when its harness is seen to end, naming
the end as an exit code (`exit`), a signal number (`signal`), or the wrap's own
deadline (`timeout`); `outcome` is absent when the wrap cannot name it. A
`session end` of the child by the child itself, by `aoide session end` or its
harness's `SessionEnd` hook, writes it with `outcome: "end"` and no status, when
the edge names a spawner; with none it only closes the phase. The child ends
itself when the caller the door attests is its harness or runs under it, the
harness pid being in that caller's `/proc` ancestry. The attested caller is the
hook process, the daemon's `SO_PEERCRED` pid for a forwarded call, or else the
calling process itself; a door that attests none ends nobody. A session that has
not ended (its roster `state` is not `done`) is anchored to its harness, the
first pid of its `hookAncestry` else its `pid`, while that process is alive. A
caller that does not run under the harness moves neither the record's chain nor
its parent, and writes no fact:

- a `SessionStart` for the id is a no-op that exits ok. Its audited outcome
  names the session and the harness pid, and its data carries the reason
  `harness-anchored`;
- a per-turn hook is not refused. It sets the phase like any hook. It may bind
  a window the record lacks, unless a live harness outside its chain anchors the
  record, in which case the bind is refused. A bind moves neither the chain nor
  the parent, and no fact;
- `aoide session start` with `--window` or `--parent` that would change the
  stored value, and `aoide graph link` that would re-parent the record, are
  refused with the same reason, and write nothing;
- `aoide session end`, a `SessionEnd` hook and `aoide session phase --phase
  done`, which is the same call, are refused and write nothing: no `hooks.json`
  phase, no `sessions.json` state, no exit ledger line, no subagent cascade, no
  ssh tunnel or check-lane baseline change. The outcome is ok, its message
  begins `refused:` and names the session and the harness pid, and its data
  carries `reason: "harness-anchored"`. Its fix line is `aoide session kill
  --id <id>`, which reaches a conducted session only; a bare-terminal harness
  ends with its own process.

The audit log keeps an outcome's message, so it names the session and the
harness. So no hook, `session end` or `session phase` from a stranger re-homes
the record, ends it, or changes its phase or presence before the end. The
anchor lets go once the harness has exited or the session has ended. A `SessionEnd` hook whose `reason` is `clear` or `resume`, the two
reasons after which the harness process lives on under another session id, ends
the session with no fact: nothing ended mid-turn, the conversation moved to a
new id, and the old id is free for a `claude --resume` of it in another terminal
to adopt. The reason is read from the raw payload field and matched byte for
byte against the profile's `session_end_continues`, never normalised; `logout`,
`prompt_input_exit`, `other`, any value not listed and an absent field all write
the fact. The chain stores no start time, so a pid reused by an unrelated live
process holds the anchor until that process exits. The reaper spares the
record while its stored chain names a live harness: its orphan
arm and its staleness bands (72 hours at rest, a week mid-turn, from the
record's last sign of life) never judge it, and the pid signal still judges the
record's own pid. A record with no stored chain is judged as before, and the
bands judge a record again once its harness has exited. The caller's ancestry is
read when the end is served, so a harness that has exited first leaves the hook
re-parented and outside it: that end is plain, and the line is missing rather
than false. `lastTool` is the tool in flight, when there
was one. `spawner` is the session the death is said to, resolved while the wrap
still runs by the same climb a route takes (§ `pingback.json`) over the roster
as it stands, with no seal check: the recorder holds no daemon key, so the
ping-back verifies the spawner before it says anything. It is absent when the
edge names nobody. A wrap sent SIGTERM, SIGHUP or SIGINT (only one sent to its
own pid, by `kill(2)`) forwards it to its harness once, SIGKILLs the harness
after five seconds if it has not gone, records the death, and then ends by that
same signal. A signal the terminal raised keeps its default action, and a
disposition that was ignored on entry stays ignored, since the harness inherits
it. A wrap killed by SIGKILL writes nothing; its death is inferred by the
ping-back instead, with no status.

`death` is the unclaimed state. The ping-back says it once and then clears it
from the record (§ `pingback.json`), so a record that reads `phase: "done"`
with no `death` is an ordinary finished session. Until it is said, the reaper,
the session-start eviction, the superseded-tombstone pass, the orphan sweep and
`session prune` spare the record (see *Held* under `pingback.json`).

Before the death is written, the wrap owns it. The reaper leaves a hook child
alone while three things hold: the conducted wrap that hosts it runs (its pid
alive, and the wrap is not itself reaped in that pass), the child's phase reads
`working` or `awaiting`, and the child has a spawner to be told of its death.
It does so even when the child's harness is dead: the wrap records the death
when its own child ends, and a reap would close the phase first and leave
nothing to record. A child with no spawner, such as one whose wrap was started
in an ordinary terminal, is reaped like any other, since no line would follow.
What the wait costs is a stale reading: a harness that dies under a wrap that
outlives it (a shell host, whose own child is the shell) leaves the child
reading `working` until that wrap ends.

The child's session record in `sessions.json` is set to `done`: the process is
dead, and presence reads it so. `done`, not `idle`: `done` says the process is
over, and the claim, not the state, decides when the record may go. No other
path writes `death`. `aoide session phase` folds the phase it is given to its
canonical rest and writes no fact, so no caller can make a spawner hear a
death; `aoide session end` writes only the `end` a session performs on itself,
to the spawner its own edge names. A later live phase replaces the phase and
drops `death`, so the fact is heard only while it is still the phase. A second
`done`, from a repeated `session end` or a duplicate `SessionEnd`, leaves the
record and its fact exactly as they are.

**`shell` and `wrappedProgram` — what a conducted wrap runs.** A session
record MAY carry two fields, both written by the conducting process at
REGISTRATION (`stamp_wrap`, on both `upsert_session` arms, so re-registering an
id flips both together):

- `shell` (bool), `true` only for a session whose wrapped command IS a shell
  (`aoide_conduct::graph::program_is_a_shell`: the program's own basename
  against the shell list, with `env`/`nix develop -c`/`setsid`/`timeout`/
  `nice`/… resolved to what they forward to).
- `wrappedProgram` (string), the program the same launcher walk resolves the
  wrapped argv to, by basename (`conduct.rs::wrapped_program_name`). It is `claude` for `-- env claude`, and
  `taskset` for `-- taskset -c 0 claude`, because a launcher the walk does not
  model names itself. It is absent when the walk names no program: `script` (a
  shell whatever its argv), `su`, a `nix` form without a `-c` payload, and any
  form a launcher's own option table refuses. The walk refuses rather than
  guesses: an option the table does not list, `env -S` (its split string is a
  whole command line), and `--help` all name nothing, because a wrong count of
  option tokens would read a value as the program. A login spelling's leading `-`
  is dropped for a shell name only:
  `-bash` names `bash`, and `-claude` names `-claude`.

**An automatic line is typed into a pty only by a positive proof, one rule for
**An automatic line is typed into a pty only by a positive proof, one rule for
every automatic reader.** The record's `wrappedProgram` must equal the first
launch token of the profile its `agent` names (`conduct.rs::is_its_harness`). A
`conduct` or `spawn` with no `--agent` is labelled by the walked program
(`default_label`), so `env claude` is `claude`, and the A2A spawn labels its
wrap with the harness it proved. Two readers type automatically under it: the
ping-back and the doorbell's PTY arm. The A2A door types nothing: it parks every
send and holds every opening turn (§6). Its spawn still asks the walk before any
process starts, through the argv twin `conduct.rs::wrapped_harness`, which reads
before a record exists. Three other paths type without a human and are outside
this proof, each under its own rule. `aoide send` and `aoide spawn --prompt`
type the text their caller hands them into the target it names (`spawn --prompt`
passes `--yes`, so no human approves it; over MCP `--yes` is never read, and the
attested parent rule delivers it); the caller is whatever process ran the
command, an agent included, and nothing here inspects the content. The send
gate's parent and sibling autogate delivers by its own rule (`send.rs`). The
boot resurrect retypes a recorded command's shell-quoted words and refuses
`sudo`, a privilege program and a shell-form argv
(`resurrect.rs::restore_argv_refusal`); an idle session gets its cwd only, with
nothing typed. The proof is that basename, and it is stated
as one: a symlink named `claude` that points at `bash`, or a script named
`claude` that execs a shell, passes it. It rejects the launchers the walk does
not model and a label that does not match the wrap. It does not stop a same-uid
process that names a shell after a harness; for that class the defence is inert
content, since every line takes one pass as it is written (`wire_line`), and
every shell metacharacter in it is made inert, with `!` and `"` among them.

The refusals, in order, are `conduct.rs::auto_type_refusal`'s: a shell first
(`agent` `""` or `shell`, a `restore` snapshot, or a `wrappedProgram` that is a
shell), then a wrap the proof does not clear. Each reader names them in its own
words. The ping-back writes `shell-parent` and `unverified-wrap`; the doorbell
writes the same two, with `unverified-wrap` only on its headless arm; an
unreadable stage holds as `unverified-wrap`. The A2A door types nothing: it
parks every send (§6), so none of these labels is its own. The ping-back also
refuses by `not-conductable` and `parent-done`. The label alone never decides
it: `agent` is a caller's choice, and `--agent pi -- bash` names a registered
profile over a shell.

**One-time cost.** The proof reads the `wrappedProgram` a registration
stamped, so a change to the walk reaches a wrap at its next registration, and a
wrap with no stamp is unproven until it re-registers. That is acceptable because
a walk error needs an argv chosen by the same uid or by the operator's
`spawnAgent`, which is the class the basename proof already accepts. Both fields
absent (the default, skipped on serialization) mean `false` and no program,
byte-identical to every record written before they existed.

**Additive in v0:** a session record MAY carry an optional `parentSessionId`
(string) naming the session that spawned it — the graph's spawned-by edge. Set
by `aoide graph link` (cycle-checked), cleared by `aoide session prune` when the
parent is removed. Absent means "no spawned-by edge"; readers must tolerate
both forms, and rewriters must round-trip fields they do not know.

**`attestedSpawner` — which parent the kernel confirmed.** A session record MAY
carry an optional `attestedSpawner` (string): the parent id that
`aoide conduct`'s registration saw in its OWN `/proc` ancestry — the parent
record's pid was really above the registering process, or the parent is the
agent whose `hookAncestry` it matched (`window::spawner_is_attested`). It is a
birth fact stamped by the registering process, set or cleared on every
registration (a parent counts when its pid is really above the registering
process, or it is the agent whose `hookAncestry` matched; a registration made
after the spawner returned, such as a detached spawn that was reparented to
init first, has no ancestry left and gets no stamp), and holds the id itself
rather than a flag, and a reader trusts the edge only while
`attestedSpawner == parentSessionId`. Every writer of `parentSessionId` goes
through one setter, which drops the stamp whenever the edge moves to a
different id or to none, so a stamp names only the edge it was minted for. The
send gate's parent and sibling autogate read the pair. A `session start` with
`--parent` can rewrite the edge of a record that no live harness anchors, with
no evidence at all; the hook door's sealed-ancestry walk moves a hook-registered
record's edge without attesting it, and never moves a conducted wrap's edge.
It exists because a detached `aoide spawn` leaves its child reparented to
init, so
the ancestry cannot be re-derived later. Absent for every parent the kernel did
not back (an explicit `--parent` or ambient `AOIDE_SESSION_ID` naming a session
the registering process does not run beneath, and every wrap registered by
`aoide wrap`) and every record predating it; additive, round-tripped like every
unknown field.

**`remoteParent` — the SAME edge across machines, deliberately a SECOND
field.** A session record MAY carry an optional `remoteParent` object,
`{node, key, sessionId}`: the session that spawned it on ANOTHER node.
`parentSessionId` stays local-only and is never given a qualified or foreign
value — every reader of it (the autogate grant and sibling rule in
`conduct/graph/send.rs`, the grouping in `graph/model.rs`, `graph link`'s
cycle check, `taskreport`'s mailbox) treats it as a local id, so a foreign
value there would dangle at best and match a same-named local session at
worst, which would grant local autogate to a stranger. `key` is the
authoritative identity — the ed25519 pubkey the receiving door verified the
request against (`docs/architecture/PAIRING.md`, "Identity IS the key") — and
`node` is only the display label the door knew at stamp time: a reader prefers
the current `nodes.json` name for `key`, so a local rename never orphans the
link. Additive/v0-safe like every optional field above — absent on every
locally-registered record and every record predating this field, and a record
without it serialises byte-identical to before. Its caller-side mirror is
`state/stage/remote-children.json`, below.

**Who may write it, and with what.** Exactly one writer, the receiving A2A
door: `a2a::do_spawn` stamps it through
`aoide_conduct::graph::stamp_remote_parent` (one retry loop, alongside the
`origin` stamp — `a2a::stamp_spawn_provenance`), and builds the value from the
node record the request's own signature resolved to, never from a header or a
body string. `node`/`key` are that record's, `sessionId` is the caller's
`metadata["aoide/from"]` claim (§6, below). Nothing else mints one: there is no
env var and no `conduct`/`spawn` flag for it (`session_conduct` reads none, and
refuses nothing because there is nothing to read), and `resurrect` never
carries it forward. Like `origin`, the field is **attribution, not
authentication** — `sessions.json` stays a plain, same-uid-writable file, and
same-uid is already loopback-trusted on its own host, so writing this field is
no new authority: a local writer can hand itself a stamp, never a signature.
One security decision does read it, though, and §6 states it: the Inject arm's
deliver-now decision for a claimed remote parent keys on `remoteParent` as read
off disk. What binds that read is the key comparison the door makes against the
key it just verified — the stored `key` must equal the verified signer's, and
the stored `sessionId` must equal the claim — so a hand-set `remoteParent` can
only ever name a node whose OWN signature this door verified, on the one
session id that record carries. It is
change-only as a stamp, exactly like `origin`/`seal` (a same-value re-stamp
writes nothing; a genuinely different value overwrites, since the guard is the
value already on the record, not a "has this ever been set" flag).

**How it reaches a surface.** Three projections, all derived, all additive:
`graph.json`'s session node and `aoide session --json`'s row carry
`remoteParent: {node, sessionId}` (the name resolved through the key, no key
itself), the roster line appends `↑ <node>/<sessionId>`, and the caller-side
mirror below adds `remoteChildren: [{node, sessionId}]` plus a `↓ <n> remote`
tag on the parent's own row. None of them writes a record, and the child keeps
its own `anchors`/`leads` edge: `parentSessionId` stays `None`, so no local
`spawned` edge is ever minted for a remote parent — not even when a LOCAL
session happens to carry the very id the far caller signed.

**Additive in v0:** a session record MAY also carry an optional `contextTokens`
(integer) — the input-side token count (`input_tokens +
cache_creation_input_tokens + cache_read_input_tokens`) of the freshest
`type:"assistant"` line's `message.usage` in the session's on-disk Claude Code
transcript, i.e. "how full is this session's context window at its last
request" (`output_tokens` is deliberately excluded — that's what the turn just
produced, not what sat in the window when it was sent). Refreshed at the same
hook boundaries as `model`/`say`. Mirrors the `needsSudo`/`model` additive
precedent: absent for shells and until the session has produced an assistant
turn, and readers must tolerate both forms and round-trip fields they do not
know. The dock reads the published `contextCeiling` field (below) to turn the
raw count into a meter, rather than deriving its own percentage ceiling from
`model` client-side.

**Additive in v0:** a session record MAY also carry an optional `contextCeiling`
(integer) — the context-window ceiling, in tokens, for the session's current
`model` (200k or 1M, per the model-id split `aoide_protocol::context_ceiling_for_model`
encodes). aoide computes this from `model` at the same hook boundaries as
`contextTokens`/`model`; clients read the published fact instead of deriving
their own ceiling. Re-derived whenever `model` changes, so a mid-session model
switch re-caps the meter automatically. Same lifecycle as `contextTokens`:
absent for shells and until the session has produced an assistant turn, and a
legacy record without it falls back to a conservative 200k client-side.

**Additive in v0:** a session record MAY also carry an optional `question`
(string) — the line a conducted program is waiting on while its `state` is
`awaiting` off its SCREEN, for a wrap whose harness reports through neither
hooks nor a trace (a `codex`, an `aider`, a REPL, an installer in a plain
conducted shell). It is the pty's last non-empty CR/LF line, read off the recent
output with escape sequences and control characters stripped, flattened to one
line, `"` softened to `'`, and cut to 80 characters keeping its end. It exists
while that line has stood unchanged for 3 seconds on a row of
`conduct/src/graph/prompt.rs`'s closed table (`[y/N]`, `[Y/n]`, `(y/n)`,
`(y,N)`, `(yes/no)`, `? (yes)`, a password or passphrase prompt, `Press Enter` /
`Press return` / `press any key` with `continue` close after it, a trailing
`Continue?` / `Proceed?` / `Overwrite?`, a `rm:` / `cp:` / `mv:` / `ln:` line
ending in `?`), the child is still running, and no Enter has landed on that
line's row and no program output has answered a typed key. A repaint of the same
text keeps it; a changed line, a later row, Enter, output that answers a typed
key, the child exiting or the session ending clears it: the key disappears and
the `awaiting` it set returns to `idle`. A printable key alone does not clear
it, so a password typed and not yet submitted is still asked. An echoed key
holds the question until its Enter or real program output: the echo is not
output. A single-key reader that echoes its key and then goes silent stays
`awaiting` until its next output (a stale state, never a repeated announcement).
A read that cuts an escape sequence or a multi-byte character holds up to 64 of
those bytes for the next read, so a split echo does not answer; a read carrying
an invalid UTF-8 byte is judged whole as it stands. A second question printed on
the same row after an answered one is never announced. The `sudo` row also sets
`needsSudo`, and that row is never announced to a spawner.
The line is held in three places, each capped at 80 characters and sanitised:
this field, the ping-back cursor's `screen` entry (`pingback.json`), and the
audit line of a ping that carried it. The screen reader's own working buffer
(the recent output it reads) is memory only. The session log
(`state/sessions/<id>.log`) tees the same pty bytes as they pass, so the
screen's text reaches disk there, and only there; nothing reads that file back
into the screen. A non-shell
session with a hook phase or a trace never carries one: the hook phase, then the
trace, then the screen decide its `state`, and the screen only for a wrap nothing
else speaks for. A shell's `state` is its own snapshot (foreground command, then
screen), whatever hook records it holds; the screen is silenced only for an
interactive shell at its bare prompt. Readers tolerate its absence and round-trip fields they do not know.

A conducted shell's idle verdict is `shell_at_prompt`'s ordered reads, the
first that answers ending it: an argv that runs `sudo`, `doas` or `su`, working
before any process is read (below); a foreground command holds the terminal,
working; an interactive shell at its bare prompt, idle by the process-group
check alone. A command shell (`bash -c …`, `sh ./run.sh`) has no prompt, so the
reads after those decide it: a live child (`sh -c 'make; true'`), working; with
a baseline (below), the shell's executable is not the file its spawn started,
working (`sh -c 'sleep 30'` exec-optimizes, whatever comm the command renames
itself to), or it cannot be read at all, working, since a process that made
itself non-dumpable (a setuid `sudo`, `doas` or `su`, or a program with
`PR_SET_DUMPABLE 0`) reads that way; the shell's CPU time (`utime + stime`)
rose since the previous tick, working (a builtin-only loop such as
`while :; do :; done`); with no baseline, comm names no shell, working;
otherwise idle. `restore.idle` is the same verdict, computed once per tick, so
the two never disagree.

The baseline is the wrap's own memory: the identity of the file the spawn
started, resolved once (`PATH` searched as `execvp` searches it: an executable
regular file, with the default path when `PATH` is unset; a `#!` script's
baseline is its interpreter) and read from that path after the spawn. It is
never read from `/proc`, where a shell that has already exec'd shows its
command. The exe and CPU reads come from `/proc/<pid>` on Linux. A CPU sample
that cannot be read is no evidence either way, so the reads after it still
decide. Comm is consulted only with no baseline, so a setuid program's password
prompt reads working through its unreadable exe, not through its name.

There is no baseline on a non-Linux host, where the exe and CPU reads are
skipped; for `busybox`, whose applets all run inside its one file, known by the
name of the file the spawned path resolves to through symlinks, so an `sh` that
is a symlink to it has none; and for a file the kernel will not start itself,
which is spawned by its name as before: a text file with no `#!`, which
`execvp` runs through `/bin/sh`, and a file a `binfmt_misc` handler runs
(`pty.rs::kernel_starts` knows only `#!` and ELF). For these comm decides, and
comm is the process's own to set: a command that renames itself to a shell's
name (`prctl(PR_SET_NAME)`) with no child and flat CPU reads idle. A hard link
to `busybox` named `sh` is not caught: only symlinks are followed to the name,
so that shell has a baseline like any other.

The accepted losses: a `&` background child under a command shell keeps it
`working` for as long as that child lives; a command shell started under an
exec launcher (`env`, `nice`, `timeout`) reads `working` from its first tick,
because the launcher's file is its baseline, and a command shell is running a
command anyway, so the error is toward `working`; a `#!` script whose
interpreter is `env` is baselined at `env`, so it reads `working` once its
interpreter runs, the same error; `sh -c 'exec bash'` where `sh` and `bash` are
one file (the usual sh-is-bash host) is no exec at all, since the executable is
unchanged: it reads like any shell, idle while only builtins run and working
once it has a child or burns CPU, the same loss as the builtin `read` below; and
a command shell blocked in a builtin `read` has no child and burns no CPU, so it
reads idle, and the screen's prompt detection is what hears it.

A conducted shell whose argv runs `sudo`, `doas` or `su` is never idle, for its
whole life: `shell_at_prompt` answers working before any process is read
(`ShellWatch::privileged`, set by `runs_a_privilege_program`). The argv names
the program (`sudo bash`, `doas bash`, `su -`) or reaches it through a launcher
the walk follows (`env sudo x`, `nice su`, `nix develop -c doas x`); a launcher
the walk does not model (`xargs`, `flock`) hides it. These three are the only
privilege programs the walk reads as a shell, and only a shell has an idle
verdict or a restore. `run0`, `runuser`, `pkexec`, `sudoedit`, `setpriv`,
`chroot`, `sg`, `newgrp`, `dzdo`, `ksu` and `busybox su` are not detected: each
is a non-shell wrap with no restore, so it is outside this rule. The restore
refusal reads a wider list (`PRIVILEGE_PROGRAMS`), since a recorded foreground
can be any of them.

The first prompt of such a session asks for a password, and nothing read off the
process table tells that prompt from the root shell's after it: a privilege
program that is not setuid keeps its own executable there, with no child and
flat CPU. So `restore.idle` stays false for it. Its `activity` and
`restore.argv` come from its own conducted line, never the root foreground it
hands the terminal to (`doas` execs into the root shell, `su` hands the
foreground to its child), so no root command's argv reaches the stage file. It
is never an interactive shell either, so its password prompt is heard and reads
`awaiting`: by sudo's own witness for `sudo`, and by the screen's password row
for `doas` and `su`. The accepted losses: a quiet root prompt reads
`working · <line>` (`working · sudo bash`); while a root command runs, the dock
label shows the privilege line, not the command; and resurrect refuses it, since
its recorded argv is a privilege program, and restores the cwd only.

One further loss lies outside this rule, in a session that does not itself run
`sudo`, `doas` or `su`, where the foreground group is read as it is. A `sudo` or
`su` typed at an interactive shell's prompt that takes no pty of its own hands
the terminal to its command, so the recorded argv is the root command's, with no
privilege word in it, and resurrect types that line without the `sudo`. That
holds for `su`, and for `sudo` only with `!use_pty`: sudo 1.9.14 and later
default to `use_pty`, so `sudo` stays in the foreground, its argv reads `sudo …`
and resurrect refuses it. This mechanism is inferred from the process-table
reads and unverified against a real `sudo` or `su`. It is harmless either way,
because the line is typed and never submitted.

**Additive in v0:** a session record MAY also carry an optional `tool` (string)
— the agent's latest TOOL CALL as a one-line label (`"Bash: cargo test"`): the
tool's name plus the first argument naming its subject, read off the same
transcript tail as `say` at the same refresh points (hook boundaries, and every
`aoide session reap` sweep). Distinct from `activity`, which stays what it was:
the tool running RIGHT NOW, hook-set and cleared when the turn settles. `tool`
survives that settle, so a resting session still shows what it last reached
for; a reader wanting "is something running" reads `activity`/`state`, not
this. Same lifecycle as `say`: absent for shells and until the session's first
tool call, readers tolerate both forms and round-trip fields they do not know.

**Additive in v0:** a session record MAY also carry an optional `logPath`
(string) — the absolute path to the pty-master transcript of a
conduct-owned pty (`state/sessions/<sessionId>.log`, below). Stamped once,
right after the session registers, by every `aoide conduct` invocation,
headless and interactive alike (task #15, "everything tees"); a hook-only
agent session (no pty at all) never sets it. Absent means "no conduct-owned
pty for this session" (the hook-only case); readers must tolerate both
forms and round-trip fields they do not know.
An `agent:"eidolon"` record — enrolled from the producer's presence tree by
the reconcile in `conduct/src/graph/eidolon.rs`, never by `aoide conduct`, and
never dropped by label: the reconcile removes only the enrolments it wrote
itself, so a conduct-owned wrapper (`conduct`/`spawn`) labelled `eidolon` keeps
its record, its task keys and its native child's parent edge —
carries `logPath` too, with a different referent: the producer's own session
journal exactly as its `meta.json` `log` names it, re-read on every pass,
never a conduct-owned pty. It is the path a resume of that session hands
back to the producer; nothing in Aoide reads or writes the file.

**Additive in v0:** a session record MAY also carry an optional `task` (string)
and `instructionsPath` (string) — a MANAGED TASK RUN's slug and the absolute
path of its write-once instruction sidecar (`state/sessions/<sessionId>.instructions.md`,
mode `0600`, beside the `logPath` transcript above and sharing its lifecycle).
Stamped ONCE at registration by the run's own `conduct`, from the
`spawn --task` / `--instructions` flags it re-execs with. The slug is also the
run's MAILBOX name (`self/<slug>`, `docs/architecture/MAIL.md` — the slug is
validated with the same name predicate `mail send` applies), and it outlives a
respawn, so the RUN is identified by `sessionId`, never by the slug or a
petname. The sidecar holds only the operator's own bytes: no credential, no
token, no environment. The child reaches it by path — `AOIDE_TASK` and
`AOIDE_TASK_INSTRUCTIONS` in its environment, `instructionsPath` on the record —
and absent means "not a managed task run" (every legacy record and every
ordinary session); readers must tolerate both forms and round-trip fields they
do not know.

**Additive in v0:** a session record MAY also carry an optional `exitCode`
(integer) and `endedAt` (string, ISO-8601 UTC) — a managed task run's REAL end
facts. `exitCode` is written from the child's own exit path
(`ExitStatus::code()`) and is **ABSENT, never `0`, when there is no status to
report**: a run killed or reaped has no exit code, so the key is simply not
there and no consumer may read its absence as success. `endedAt` is stamped by
that same exit path, and by `do_session_end`/the reaper for a run that never
reached it (a kill or a liveness reap — no code, this instant only). Both are
wrapper-run facts: an ordinary session's record carries neither.

**Additive in v0:** a managed task run's exit report is filed by the daemon
tick, and its delivery cursor is `state/stage/taskreport.json` (beside
`state/stage/pingback.json`), keyed by the run's `sessionId` →
`{endedAt, exitCode, outcome, msgid, mailbox, wake}`. The cursor advances only after the letter is
in the mailbase, so a filing failure is retried on the next tick and a finished
run whose report is not yet filed is retained against the sweep's prune
(`prune_done`) — for a run summoned by the A2A door (`origin` `node:*`, the
shape only that door writes) this is the ONLY retention it gets: once its
report is filed (letter or the no-mailbox rail), it is swept like any untasked
session, because a remote caller must not be able to grow this roster
permanently (`prune_done_scoped`'s doc). Reads of it are read-only: no lock, no
write, no cursor advance.

**Additive in v0:** a session record MAY also carry an optional `outcome`
(string, a CLOSED set) — a managed task run's discriminated end:
`exit` (with `exitCode`), `signal` (the agent died by a signal; **no**
`exitCode`), `timeout` (the wrapper's own wall-clock deadline fired),
`stopped` (no status: reaped or killed outside the wrapper).
`exitCode` is written ONLY for `exit`, so its absence is a fact rather than a
missing measurement, and a kill is never dressed as a numeric code.
`--timeout <secs>` (on `conduct` and, through the one argv builder, `spawn`) is
the supervisor's clock — never inactivity — and on expiry the wrapper kills the
direct child it spawned, keeping the post-kill status as `killedWith`
(secondary evidence in the command envelope, never the child's result).

**Additive in v0:** a session record MAY also carry an optional `reportTo`
(string) — the mailbox a managed task run's exit report is addressed to
(`spawn --report-to`/`conduct --report-to`, validated with the same name
predicate as any mailbox). The report lane resolves the destination as
`reportTo`, else the run's `parentSessionId` when THAT is a legal mailbox name,
else the documented role mailbox `conductor`; a canonical id that is not a legal
mailbox name is never rewritten into one, and a run with no parent and no
`reportTo` is reported without a letter. The run's own slug mailbox
(`self/<slug>`) carries only the letters sent TO the child — never the report —
and the lane's cursor entry records the facts it used:
`{endedAt, exitCode, outcome, msgid, mailbox, wake}`.

**Additive in v0:** `aoide_storage::mail::unread_for(name, reader)` returns
`(mark, entries)` for one reader and WRITES NOTHING — a reader-selected peek
(no `save_cursors`, no mark created, no `read_for`/`mark`). It is the only
reader-selected, entry-returning read in the mailbase and what `session watch`'s
child-queue rail is rendered from, which is why watching a run consumes neither
the child's nor the observer's unread state.

**Additive in v0:** a session record MAY also carry an optional `petname`
(string, `<word>-<word>`) — a human-readable display handle minted once, at
record creation, from a fixed adjective/noun wordlist. Unique only among
CONCURRENT live sessions (a `state:"done"` record's name is free to reuse);
never re-minted on a later update/resume/restart, never a lookup key, and
never encodes the host or a session's role — those are resolved separately at
render time. `sessionId` stays the sole canonical key everywhere. Absent means
"minted before this field existed" (a legacy record); readers must tolerate
both forms and round-trip fields they do not know.

**Additive in v0:** a session record MAY also carry an optional `kind`
(string) — what KIND of thing the record is, published so a widget never
infers it from the `agent` string: `agent` (a Claude/agent session), `shell`
(a conducted terminal), `subagent` (a Task the agent spawned — a leaf of the
conductor tree, its own child record with its own harness-native-subagent
classifier, parented to the harness session from the hook payload, closed on
its own stop event and swept if its parent ends; its id is `sub:<tool_use_id>`
or `sub:<agent_id>`, and the `sub:` prefix is reserved to the hook door's
sub-agent arms: `conduct`, `spawn`, `session start` and a hook's SessionStart
refuse an id under it with reason `reserved-id`, and the eidolon and Codex-app
reconcilers, which read their ids off disk, enrol none under it), `a2a` (§6 —
an external A2A agent folded into the session DAG), or `app` (a task inside an
app aoide does not conduct — e.g. a desktop Codex/ChatGPT thread, keyed by the
app's own native thread id, `agent:"codex"`, `state:"idle"` at enrolment and
thereafter `working`/`idle` read off its own rollout's turn bracket by the
capture merge (`codex_app.rs::apply_codex_capture`), never `awaiting`; no
`agent` profile, hook, `conductable`, or `socket` exists for it). `app` is explicitly
EXCLUDED from `is_agent_kind` and from the reaper's staleness/dedup arms —
a shared app-server pid backs every thread it holds a lock for, so it must
never stand as proof any one of them is alive. Absent means "unclassified" (a
legacy record); `upsert_session` backfills it once, at the next touch, from
`agent != "shell"`. `conductable` (bool) marks a session spawned under `aoide
conduct` (it owns a PTY + control socket) — the same-window eviction and the
reaper's own dedup pass both treat a `conductable` record as the control-
socket owner, never a foreground-agent duplicate, regardless of its
published `kind`.

**Additive in v0:** a session record MAY also carry an optional `nativeRole`
(string) — the thread-role label the NATIVE harness itself published for
that session, present only when one was captured, never inferred or
enumerated by aoide and never a dangling null. Today the one writer is the
desktop-Codex capture merge (`codex_app.rs::apply_codex_capture`), which
copies `session_meta.thread_source` (`user`/`subagent`/`guardian_review`)
verbatim whenever the capture carries one — always-set like `say`/`tool`,
never cleared by a capture read failure — with its provenance pointer under
`sources["nativeRole"]`. It is a published fact BESIDE `kind`, never a
reclassification of it: a parented app thread with `nativeRole:"subagent"`
still carries `kind:"app"`, `agent:"codex"`, and every `app` refusal above. A
consumer that nests a native subagent under its root keys off this field
and `parentSessionId` together, never off `kind` alone.


**Additive in v0 (task #89):** a session record MAY also carry an optional
`hookAncestry` (array of integer pids, at most 8, self-first) — the
`/proc` `ppid` walk from the hook-firing process up to its harness. It lands in one locked write
with each of three events: the registration (a SessionStart, or the first hook
event of an unknown id, `aoide session hook`), a per-turn fill of a chainless
record, and a per-turn heal. It is the chain of the harness's latest process, self-first from the harness up (at most 8 pids). The hook process and every shell or forwarding launcher beneath the harness are never stored. The harness is found by walking up from the hook's parent: the first process whose argv[0] basename is neither a shell nor a forwarding launcher (`conduct`'s `is_invocation_plumbing`) is the harness. The walk reads process ancestry only, so a process that owns a window is an ordinary process to it. Where no harness is found, the door moves no chain.
It is replaced only where `ancestry_may_move` allows. A record whose session has ended takes it, and so does one whose own processes, its `pid` and its harness (the first stored pid, else the `pid`), are dead or inside the new chain. A record with either alive outside the new chain keeps the stored one, and a SessionStart from there is refused whole (§ `death` above), so two live processes under one session id do not trade it: the one that holds it keeps it until it exits. Only those two processes anchor, since a shell of the old chain outlives its harness. A per-turn fill and heal are stricter. A chainless record takes the chain unless a live process of its own holds it outside the hook's chain (`lives_apart`). A stored chain is healed only on a dead-to-live transition: no pid of the record, its own pid or a stored chain pid, is alive outside the hook's chain, and the hook's chain holds a live harness the stored chain lacks. Both chains start at the harness, so a direct child, a compound `sh -c`, an exec-in-place `sh -c` and a capture pipeline `sh -c 'tee … | HOOK'` read the same harness (`window.rs`'s `a_direct_child_hook_finds_its_harness_at_once`, `a_hook_under_a_compound_sh_c_finds_its_harness_past_the_shell`, `a_hook_under_an_exec_in_place_sh_c_finds_its_harness` and `a_capture_pipeline_hook_finds_its_harness_past_the_pipeline_shell` pin the four). So a live stored chain is not rewritten per turn. The heal reads no compositor. Two residuals. A hand-run hook under an `aoide conduct` wrap or a multiplexer server (tmux, screen) takes that process as its harness, since the plumbing list names shells and forwarding launchers only. A hook behind `timeout`, `script`, `nix`, `su`, `doas` or `sudo` takes that launcher as its harness, and its stored chain heals once per turn, since each turn's launcher is a new pid: `program_is_a_shell` reads those names, the plumbing list does not. The `--capture` install renders its tee pipeline with no flag. A capture command written by an older build carries a flag the door no longer parses (`unrecognized flag`), until `hooks install --capture` re-renders it. 
A later
`conduct`/`spawn`
registration with no explicit `--parent` walks ITS OWN `/proc` ancestry and
looks for a live, not-`done`, agent-kind session whose `hookAncestry`
intersects it — the closest (deepest) matching ancestor wins as parent, so a
nested headless `conduct`/`spawn` launched from inside an agent's shell tool
lands as that agent's CHILD rather than, via a stale ambient
`AOIDE_SESSION_ID`, as a sibling of the enclosing terminal. The placement rule
(`window_bindings`) also reads it: a pid-less hosted session binds to a window only while any live process of its chain, a tab shell included, stands beneath that window's owner (never a pid, never a payload
claim). Absent means "no ancestry recorded" (a legacy record, or any
non-hook registration); readers must tolerate both forms and round-trip fields
they do not know. Consumed internally only — never rendered.

**Additive in v0 (task #89):** a session record MAY also
carry an optional `headless` (bool, default/absent means `false`) — a
PERMANENT, self-reported registration fact stamped exactly once, by `aoide
conduct --headless` right after registration, and never cleared afterward.
It is deliberately distinct from "`windowAddress` happens to be empty right
now": the first implementation of windowless lineage (below) keyed off the
empty address alone, and on a live compositor a headless wrap's OWN record
still passes a `/proc` ppid-ancestry walk straight through to its ENCLOSING
terminal (`setsid()` detaches the tty/session-leader relationship, not the
OS parent-child one), so the unconditional discovery call would silently
stamp that terminal's window onto the wrap and re-poison the whole lineage
chain. `headless` closes that gap: it is `true` for a headless wrap
regardless of what its `windowAddress` field happens to hold, so an errant
address can never be mistaken for a real window. Absent means "not a
headless wrap, or a legacy record" (ordinary address-emptiness still
applies); readers must tolerate both forms and round-trip fields they do
not know.

**Additive in v0:** a session record MAY also carry an optional `spawned`
(bool, default/absent means `false`) — a PERMANENT registration fact stamped
exactly once, inside the child `aoide spawn` re-execs, and never cleared. It
records that the record exists because an agent spawned it, in EITHER launch
mode: `spawn --windowed` execs a real terminal running the same `aoide
conduct`, and carries the flag no less than the headless default does. It is
stamped in the child rather than by `spawn` after registration because
`spawn` returns `registered: false` once its socket wait times out, and a
spawn that got that far wrong is precisely the one most likely to be
abandoned.

`spawned` is the "left over by an agent, not opened by a human" test, and it
is decidable only because `aoide spawn` is the sole writer: a terminal the
operator opened themselves can never carry it. `parentSessionId` cannot serve
that purpose — the reaper clears a child's parent edge when the parent leaves
the roster, so it is empty at exactly the moment a shell becomes leftover.
Absent means "not a spawn, or a legacy record"; readers must tolerate both
forms and round-trip fields they do not know.

**Additive in v0 (task #20):** a session record MAY also carry an optional
`exempt` (bool, default/absent means `false`) — set or cleared by `aoide
session grant exempt on|off [--self | --id <id>]`, the second kind in the
`session grant <kind>` grammar alongside `undying` (`state/undying.json`
below), the safety valve for `session reap --now` — which otherwise takes
every idle spawned shell,
including one an agent is merely between commands on. It vetoes exactly two
of the reaper's judgments: `is_session_dead`'s third signal
(`stale_abandoned`, all three of its bands) and the whole
`abandoned_spawned_shells` arm — never the pid-gone signal, a
pre-boot ghost, a superseded duplicate, an orphaned subagent, or a
done-sibling tombstone, which fire on positive evidence a session is gone or
is structural cruft rather than on staleness. It survives `--now`
structurally, not as a special case: both vetoed judgments filter an exempt
record out of candidacy before any band or human-gesture question is asked,
so a person pressing `[ reap ]` still cannot take a live exempt session.

Unlike `undying` (below), whose meaning STARTS at death, `exempt`'s meaning
ENDS there: a resurrected session mints a fresh id (see `resurrect` below),
so a surviving mark would only ever be a stale id, and the field lives on
the record itself rather than a durable state file — it vanishes with the
record the moment a genuine death signal takes it, never lingering, never
needing a cleanup sweep of its own. There is no inheritance: a spawned child
mints its own record with `exempt` absent, and an agent that wants its own
worker shell shielded marks it after spawn. `--id` must name a session
CURRENTLY on the roster — a dead/unknown id is a refusal here (`` `<id>` is
not on the roster — an exemption lives on a live session's record ``),
deliberately the opposite of `undying`'s own post-mortem posture below,
because an exemption has nothing to mean once there is no record to hold it.
Absent means "not exempt, or a legacy record"; readers must tolerate both
forms and round-trip fields they do not know.

**Additive in v0 (spawn readiness, 2026-09-26):** a session record MAY also
carry an optional `sessionStartAt` (string, ISO-8601 UTC) — WHEN that
harness's own `SessionStart` hook was recorded for this record. One writer:
the hook door's `SessionStart` arm (`send.rs`), on every SessionStart a
resume included, except one judged on a protected live wrap, which writes
nothing (rule 2 below). It exists so a launch can tell "this harness said
hello, to THIS launch" from "a record exists, from some earlier run":
`aoide spawn --prompt`, `resurrect`'s restore delivery and the A2A door's
opening turn all wait on a child record of their wrapper carrying a stamp at
or after their own start instant, and an unstamped (or older-stamped)
leftover under a reused id is not readiness. Absent means "this harness's
hooks never claimed this record" — never a readiness fact; readers must
tolerate both forms and round-trip fields they do not know.

**The A2A opening turn.** A session record MAY also carry an optional
`openingTurn` (string): the verdict on the opening turn an A2A spawn asked for
(§6, "Spawn holds its opening turn"). The A2A door stamps these words, and no
others:

- `pending`: accepted; the worker is waiting for the held entry.
- `held-pending`: the opening turn is queued in `state/stage/pending.json` for a
  human.
- `skipped-empty`: there was nothing to queue.
- `queue-full`: the node already holds the queue's per-source cap (§3,
  `pending.json`). Nothing is queued.
- `hold-failed`: the queue write failed, or the prompt was over the queue's
  per-entry byte cap (§3, `pending.json`). Nothing is queued.
- `busy`: the opening-turn worker pool was full. Nothing is queued; ask again.
- `no-worker`: no worker thread could start. Nothing is queued.

`unknown` is what a boot pass writes over a stranded `pending`, when the process
that owed the verdict died before it could stamp one. The field is a historical
fact: stamped once and never cleared. A `tasks/get` long after the spawn reports
the opening turn, while the record's own `state` carries the live word. Its one
reader is `tasks/get`, which reports it as the task's `status.message`: an A2A
`Message` object (`role: "agent"`, one text part reading `opening turn:
<verdict>`), as §6 types that field. Absent on every locally spawned session.

**Additive in v0 (P-D7, `docs/architecture/AOIDED.md`'s "L5"):** a session
record MAY also carry an optional `harnessSessionId` (string) — the
harness's OWN session id, straight off the raw hook payload's own
`session_id` field. Stamped by `aoide session hook` on EVERY event
that carries one — not only at registration, and not gated on whether the
event maps to a graph action at all (an event the door has no other use for
still stamps it, as long as a record with that id already exists, and bar an
event that names a protected live wrap, which the door ignores whole, rule 2 of
"Same-uid processes and the live sealed wrap" below) — and
regardless of whether it equals this record's own `sessionId` (for a
hook-registered record the two values are the same today, since the record's
own id is minted FROM this field; the field is still stamped unconditionally
so a later consumer, e.g. `aoide resurrect`'s ledger reader, never has
to know which registration path produced a given record to find the id a
harness's own resume flag needs). Absent means "no hook has touched this
record yet" (a legacy record, or a wrap with no hook-driven agent inside
it); readers must tolerate both forms and round-trip fields they do not
know.

**Additive:** a session record MAY also carry `transcriptPath`
(string), the transcript file a hook named for the session once the profile's
admission passed. `aoide session hook` stamps it change-only
(`conduct/src/graph/session_store.rs` `stamp_transcript_path`) and only through
`admit_transcript_path` (`conduct/src/graph/send.rs`). A refusal writes an
audit line (command `session.transcript-path`, status `refused`) and stamps
nothing. Claude's admission (`protocol/src/agents.rs` `claude_transcript_refusal`)
runs four checks in order and names the first that fails:
`not-a-regular-file` (a symlink refuses), `not-owned-by-this-user`,
`name-is-not-the-session` (`<session_id>.jsonl`), and `not-under-projects` (the
grandparent directory is `projects`, and no `..` component). A profile with no
admission (`kimi`, `pi`, `eidolon`) refuses every named path as
`no-transcript-admission`.

**Additive in v0 (P-D8, `docs/architecture/AOIDED.md`'s "L5"):** a session
record MAY also carry an optional `resumedFrom` (string) — the durable
session ledger's `sessionId` (see `state/session-ledger.jsonl` below) this
record was revived from, stamped once by `aoide resurrect` (or the
daemon's own boot-time auto-resume trigger, which calls the same command
core in-process) right after the resurrected session registers. Session
ids are never recycled: a resurrected session always mints a FRESH
`sessionId`, and `resumedFrom` is the only link back to the ledger entry
it continues. A (re)staged `graph.json` — automatic at every project/session
mutation, or via `aoide session prune`'s manual resync — projects a populated
`resumedFrom` as an additive `resumed` edge (see `graph.json` below) beside the ordinary
`spawned`/`anchors` edges. Absent means "not a resurrection" (the ordinary
case, and every legacy record); readers must tolerate both forms and
round-trip fields they do not know.

**Additive in v0 (P-P3, `docs/architecture/PAIRING.md` decision 7; record
authority tightened at LANE IDENTITY P-ID0, G16/G5):** a session record MAY also
carry an optional `origin` (string) — `"node:<name>"` for a session
`aoide-server`'s A2A door spawned on behalf of an identified, PAIRED node (§6's
"Spawn and attribution"). `aoide_conduct::graph:: session_store::stamp_origin`
(now `pub`, crossing the crate boundary) is the sole STAMP function, change-once
like `headless`, with exactly two legitimate callers: `aoide-server`'s
`a2a::do_spawn` calls it DIRECTLY on the just-spawned record, from the door
where the node name is actually authenticated — the only place a `node:*` value
may originate. `graph/ conduct.rs::session_conduct` calls it for a LOCAL-CLASS
value off its own inherited `AOIDE_SESSION_ORIGIN` env, and REFUSES a `node:*`
shape read from that env (a taught refusal, not a panic): inherited env is
exactly what a same-uid process can set on itself before invoking `aoide
conduct` directly. A THIRD path exists and is refused the same way, not silently
trusted: `aoide resurrect` (`graph/resurrect.rs::origin_to_carry`) reads a
revived session's `origin` back off its OWN durable ledger entry
(`state/session-ledger.jsonl`, below) to restore a LOCAL-class session's class
across a revival (G6) — but `origin_to_carry` refuses to carry a `node:*` shape
found there, because the ledger is an UNSEALED append-only file: a same-uid
process can append a line claiming `origin:"node:X"` and then run the ungated
local `resurrect`, which has no door and no seal behind it to re-mint that
authority. So at the record-STAMP layer, `node:*` now comes ONLY from the door
or is refused everywhere else it could be read back in. **This does not mean the
on-disk files are sealed.** `state/session-ledger.jsonl` and `sessions.json` are
both still plain, same-uid-writable files — a hand-crafted `sessions.json` entry
claiming `"origin":"node:X"` is still readable-as-truth by anything that reads
the file directly (a future consumer, a dashboard, a careless `jq`); P-ID0 only
closes the STAMP path a live `aoide resurrect`/`conduct` invocation takes.
Sealing the files themselves so a forged on-disk value can be told apart from a
genuine one is P-ID1 (the daemon-signed credential, below) — minted and stored,
verified on the per-session control socket's own accept and consumed by the send
gate as of P-ID2, and both remaining sockets (shellbridge's verdict socket,
`aoided`'s own dispatch socket) get a peercred floor of their own as of P-ID3
(below). Absent means "not a node-initiated spawn" (a locally-launched
`conduct`/`spawn`, the ordinary case, and every legacy record); readers must
tolerate both forms. Unlike `resumedFrom`, `origin` gets NO `graph.json`
projection — like `headless`/ `hookAncestry`, it is consumed internally
(projected verbatim into `state/session-ledger.jsonl`'s own `origin` field at
session exit, below, AND read back on `aoide resurrect` to carry a LOCAL-class
session's own provenance forward onto its revived record — G6, same phase,
`node:*` excluded per above) rather than rendered into the live graph. **The RAW
field is attribution, never a gate**: a same-uid process can still forge a
LOCAL-class `origin` string, so nothing gates a security decision on the field
as read off disk. The AUTHENTICATED form is the sealed credential below
(P-ID1+): a consumer trusts only the `originClass` carried inside a seal that
VERIFIES against the daemon's live key — the secrets broker's origin gate
(P-ID4, the "Secrets home" section's origin-gate paragraph) is the model
consumer, and the consumer NAME presenting a request stays unauthenticated
either way (a separate, unbuilt axis — the lane accounting below). What P-ID0
closes: the specific `node:*` forgery shape (a local process claiming to BE a
node-spawned session, whether via env or via an unsealed ledger line) is refused
at every record-STAMP path this codebase drives; what the files themselves are
and are not is the paragraph above, and the sweep-relaunder residual (the
origin-gate paragraph in "Secrets home") names the forged-LOCAL-row shape that
still slips through under OQ1-A.

**Additive in v0 (LANE IDENTITY P-ID1/P-ID2) — the sealed session
credential.** A session record MAY also carry an optional `seal` (string,
hex) — an ed25519 signature (`aoide_storage::sealed_id::mint_seal`) over a
canonical `\x00`-separated string built from five fields, each followed by
the separator: `sessionId`, `pid`, `pidStarttime`, `originClass`,
`issuedAt` — and an optional `sealedIssuedAt` (number, unix seconds),
stamped alongside `seal` in the SAME call. `sealedIssuedAt` exists because
`issuedAt` has no live fact a verifier can re-derive it from (unlike
`pidStarttime`, below): without storing it, checking a signature would mean
brute-forcing every plausible mint instant, which P-ID1's own original test
suite did as a test-only expedient before this field existed. `seal` and
`sealedIssuedAt` share ONE lifecycle — always `Some` together, always `None`
together. `sealedPidStarttime` (number, additive) is the `pidStarttime` above
in plain text, and `sealedBootId` (string, additive) is the kernel's boot id at
seal time (`/proc/sys/kernel/random/boot_id`; the constant `windows` on Windows,
see "Platform" below). Both are stamped in the SAME call
as `seal`. They are the protection fact for a conducted wrap (see "Same-uid
processes and the live sealed wrap" below). Neither is authenticated, so a
same-uid writer can set or clear them. A record that lacks either one predates
the field, or had no readable boot id, and is never protected. Nothing
backfills them.
**`sessionId`/`originClass` ride VERBATIM — no trim, no case-folding**
(review fix: the original shape copied `wire_auth::canonical_string`'s
trim+lowercase wholesale, but `sessionId` is the session store's own
case-sensitive primary key and `originClass` is P-ID4's own origin-gate
lookup key — folding either would let a seal minted for one exact identity
verify against a differently-cased one). `pid`/`pidStarttime`/`issuedAt`
are their plain canonical decimal digit strings. `pidStarttime` is
`/proc/<pid>/stat`'s field 22 (1-indexed) — at MINT time read by
`aoide_conduct::graph::pid_starttime` over whatever pid the record carries;
at VERIFY time (P-ID2, below) a verifier does NOT trust a stored
`pidStarttime` at all — it re-reads `/proc/<pid>/stat` FRESH for the SAME
`pid` and reconstructs the identity from that live value, never from
anything persisted. This is the pid-reuse defense: a stale mint-time value
for a pid the OS has since recycled to a different process simply fails to
match the live read. **A `pidStarttime` of `0` at mint time (the documented
degrade when `/proc/<pid>/stat` is unreadable then — a pid that had already
vanished) is UNVERIFIABLE, never "verified": no live process ever reports
starttime `0`, so a verifier's fresh `/proc` read can never produce a
matching `0` — a stored `0` cannot be revalidated, not a weaker-but-valid
seal.**

**A record's `pid` is the kernel's fact, and it never moves by request.**
The seal binds `pid` + `pidStarttime`, and `session kill`, the reaper, the
claim check and the attested-ancestry walks all read it, so no door may rewrite
it from caller-supplied text. The one rule (`aoide_storage::session::
pid_may_move`, applied by `upsert_session` and the hook door's refresh): a
record's `pid` is set when it has none and is a no-op when equal; a record that
is `conductable`, sealed, or has EVER been sealed never moves its pid, dead or
alive (a dead wrap is the reaper's to end); only a plain hook record whose
process is gone (a harness restarted under its own id) is replaced. Liveness
is the reaper's probe, `kill(pid, 0)`, and an unanswerable probe reads as
ALIVE. Core never stamps the owning app's pid. A hook payload's `pid` is taken only when it names the hook process or one of its own `/proc` ancestors (`send.rs::vouched_payload_pid`): a payload may name its harness, never the app that owns the window. `aoide conduct --id <existing conducted or
sealed id>` is refused: a conducted id is born once, and a restart registers a
fresh id. Sealing happens once per record: `everSealed` (bool, additive,
set by `stamp_seal`, never cleared) bars the daemon — both the tick and the
dispatched-`session start` path — from sealing a record that ever carried a
seal, so a seal that goes missing can never be re-minted over another pid.
A `session start --id <id>` on a protected live wrap is decided by the start
door itself, after the daemon hop, by rule 2 below, so no daemon, daemon key or
`AOIDE_DAEMON_SOCKET` decides it. A record whose pid was reused, whose process
has ended, or that is not a conducted wrap is not refused, and is not re-sealed.

**Same-uid processes and the live sealed wrap.** The rules in this section are
read by the CLI's own doors. They are not a boundary against a process that runs
as the operator. Assume an infected agent is already on the box and in the
mesh: it can run any command the operator can, and nothing below stops it.

A record is a *protected live wrap* only when all six hold.
`identity::is_protected_live_wrap` is the one predicate that decides it, and
every refusal below asks it:

```
conductable == true
seal present
sealedPidStarttime present and nonzero
sealedBootId == this boot's id (/proc/sys/kernel/random/boot_id)
pid alive: /proc/<pid>/stat state is not Z or X (read with the starttime)
sealedPidStarttime == the live pid's current starttime (field 22)
```

No key, no daemon socket, and no signature check sit on this path. A daemon
restart, or an `AOIDE_DAEMON_SOCKET` that answers nothing, cannot lift it. It
holds while the process with that pid and start time lives, whatever the daemon
can verify. A zombie (exited, not yet reaped) is not alive, and a record from an
earlier boot is never protected.

Platform: the predicate works on Linux, and on Windows through its own arm. On
other unixes `pid_starttime` is `None`, so nothing is protected there. On
Windows `sealedBootId` is the constant `windows` (`attest::boot_id`), so that
clause always holds and is not a boot check. The Windows starttime is the
process's absolute creation `FILETIME`, unique per process instance, so an
earlier boot's value cannot match a live process; the starttime clause carries
the check there. Rated low.

Three rules hold, each on the doors named:

1. *A protected live wrap is ended only by its own exit.* `session end`, a
   `session phase` carrying a terminal token (`exit`, `finished`, `complete`,
   `done`), and `session prune` refuse it with a taught error that names the
   wrap and `aoide session kill --id`; prune keeps the record and reports it as
   held. A hook's `SessionEnd` naming it is ignored like every hook that names
   it (rule 2), and leaves the record to its own exit. The reaper spares it
   whichever liveness signal named it. The wrap's
   own exit path, and the reaper once the pid is gone, end it. A record that is
   dead, unsealed, not conducted, or whose starttime or boot does not match ends
   as it always has.
2. *A protected live wrap is re-registered only as it is, and no hook reports
   under its id.* The start door
   (`session start --id`) and the harness hook's SessionStart (`session hook`,
   `do_hook_session_start`) are one act, judged once before any write
   (`live_wrap_verdict`). It compares four fields of the wrap: `agent`, `cwd`,
   `window` and `parent`. A start that supplies none of them differently answers
   `ok` and writes nothing, so a harness may register again (`--agent`,
   `--cwd`) and keep the seal and the starttime. A start that would change one
   is refused with reason `live-sealed-wrap` and writes nothing. A refused hook
   start also appends an audit line on the door the hook arrived on, since the
   hook discards its outcome at one call site. The daemon route and the direct
   route run the same check. `session bind` follows the same shape for
   `enduringAgentId`: the first bind writes it, the same value is a no-op, and a
   different value is refused as `conflicting-binding`, as on every record.

   On the hook door that covers the whole SessionStart arm. A hook start
   judged on a protected wrap, refused or not, leaves `sessions.json` and
   `hooks.json` as they were: no `sessionStartAt`, `harnessSessionId`,
   `contextCeiling`, `hookAncestry` or `kind`, no phase fold, and no
   check-lane run. Spawn readiness (`wait_ready`) never reads the wrap's own
   `sessionStartAt`: it reads the harness child's record under the wrap.

   `window` counts as a change even from empty, so a protected wrap stored with
   no window refuses a hook that discovers one.

   Every other hook arm refuses the same record outright. A harness never
   reports under its wrap's own id: what a wrap hosts is a hook child, which
   reports under an id of its own. So a hook whose payload `session_id` names a
   protected live wrap is ignored whole, whatever its event, before any arm
   runs, and answers `no-op (live-sealed-wrap)`. That covers a phase, a
   permission prompt (which would otherwise raise the notifications' approve/deny
   card, carrying the payload's text, for the wrap), a tool start or end, a
   sub-agent event, a session end and an event the profile does not map. None
   of them writes a phase, `contextCeiling`, `harnessSessionId`, a window, a
   chain, a sub-agent node or an end, and none raises a summons. Each is
   audited on the door the hook arrived on, naming the wrap and never the
   payload. SessionStart is the one event left to its arm, which judges it
   field by field against the same record (`session_store::protected_wrap`) and
   writes nothing either way, as above. A harness child's hooks name the child,
   so they are unaffected, and so is the readiness that reads the child.

   That guard reads `session_id` alone. A sub-agent event also names a
   `sub:<id>` through `tool_use_id`, `parent_tool_use_id` or `agent_id`, and a
   wrap registered under the prefix before it was reserved is still a protected
   wrap. The four writers those fields reach (a sub-agent spawn, end and
   re-key, and an owner's phase and activity) each skip an id that names one,
   so a forged payload cannot re-kind, rename, drop or write to it. A re-key is
   judged on its source id.

   The hook chain (`hookAncestry`) is not one of the four fields, and on a
   conducted wrap it routes nothing: the ping-back's hook source never tracks a
   conducted record (`pingback/hook.rs`, `tracked`), whatever chain it carries.
   A rule on when a protected wrap's chain may change would guard nothing.
3. *The autogate reads only the spawn-time edge.* A target's parent counts for
   the parent-of-target and sibling rules only where its `attestedSpawner` names
   that parent (§ `sessions.json`). A bare `session start --parent`, a `graph
   link`, or a moved edge earns no autogate: the send is held pending. `graph
   link` refuses a protected wrap as its child, with reason `live-sealed-wrap`.
   The hook door attests nothing, and it never moves a conducted wrap's edge.
   When a prune or a reap drops the record a protected wrap's edge names, the
   wrap keeps `parentSessionId`, since it is alive, and loses `attestedSpawner`,
   as a moved edge does. A later registration under that id is not the spawner,
   and a send from it is held pending. Graph placement treats the missing parent
   as none and falls back to project anchoring.

   A sub-agent record leaving the roster (a sub-agent end, a re-key, or the
   cascade of its owner's end) leaves no stamp to drop. A `sub:` record is never
   a spawner: `conduct`, `spawn`, `session start` and a hook's SessionStart
   refuse the prefix and the native-id reconcilers skip it (the `kind` field
   above), so a sub-agent node is made only by the sub-agent hooks, and
   `spawner_is_attested` stamps a parent only when its pid stands in the
   registering process's ancestry or its hook chain covers it, which a
   sub-agent node, with neither, does not have. A re-key still never
   re-parents a protected wrap.

**Who can set the marker.** `sealedPidStarttime` and `sealedBootId` are written
in one place, `stamp_seal`. Two callers reach it: the daemon's tick, and the
daemon's mint after a successful dispatched `session start`
(`seal_freshly_registered_session`, `server/src/daemon.rs`). So a CLI `session
start`, routed through the daemon, can seal a record that carries a pid and no
seal. The mint does not set `conductable`, and the predicate needs it, so only a
conduct registration or a hand edit makes a protected wrap. A hand edit of
`sessions.json` can do all of it: it can give ANY live same-uid process's
record `conductable`, a `seal`, that process's starttime, and this boot's id,
and that record is then protected
from end, prune, phase, and start until the process exits. It can also clear
the fields and unprotect a live wrap. Neither is stopped. The marker is unkeyed
by design: the seal's key is the grant side's concern, not this one's.

The seal proves one thing: `aoided` saw pid P at starttime S when it minted. It
does not prove where the wrap came from. The tick seals every unsealed,
pid-bearing, live record it finds, including one a hand wrote, so a hand-edited
roster is NOT a barrier. The real fix is the daemon-owned session identity
(stance B), specified in `docs/architecture/SESSION-IDENTITY.md` on branch
`design/session-identity-b`. That file is not in this tree, and it is not built.

**The accepted loss.** A protected wrap whose seal no longer verifies, because
`aoided` restarted and minted a new key, stays protected. It ends only when its
process exits. Its `aoide session kill` and its autogate still verify the seal,
so they refuse it until it registers again. A legacy record, with no
`sealedPidStarttime` or no `sealedBootId`, is never protected. Nothing backfills
it.

**What a same-uid process can still do.** None of these is stopped. The daemon
checks none of them, and an infected agent can do each one.

- Signal the wrap's own process. `SIGKILL` ends a wrap whatever its record says:
  the marker protects the record, not the process.
- Hand-edit `sessions.json`, as described above. The hand-edit watcher reports
  it; nothing stops it. `parentSessionId` and `attestedSpawner` are not under
  the seal, which covers only `sessionId`, `pid`, start time, `origin`, and
  `issuedAt`.
- Rewrite a record that is not protected through `session start`. The seal
  covers none of `agent`, `cwd`, or `window`.
- Name a different daemon. The grant side (`session kill`, the autogate, the
  broker's origin gate) reads its key from the caller's `AOIDE_DAEMON_SOCKET`.
  Pointed at a socket that answers nothing, those grants refuse, which is fail
  closed. Pointed at a fake daemon, a process can pass only a seal its own key
  signed, and that needs a hand-edited roster, already listed above.
- Keep a closed-window wrap live. This is the cost of pid-only liveness: a wrap
  whose window has closed, but whose process still lives, stays live and deliverable
  until that process exits.
- Speak in the mesh. The grant side gates sends (`send.rs`). A send it admits
  carries whatever text its sender chose, and nothing here limits that text.

This is an accident guard for the cooperating CLI paths. It stops a process that
is not hostile, or a bug, from ending or rewriting a live wrap by mistake. It is
not a containment boundary against an infected agent on the box. The
predicate reads no daemon state. The grant rules (`session kill`, the autogate,
the broker's origin gate) read the daemon's key.

**The signing key is NOT `state/identity/`'s on-disk node-wire key.** Under
OQ1-A (the User-answered threat-model question, LANE IDENTITY's design pass)
the seal's secrecy rests on PROCESS LIVENESS, not file permissions: `aoided`
mints a SEPARATE ed25519 keypair once per process, at startup
(`aoide_storage::identity::mint_ephemeral`), and holds it ONLY in memory —
never written to disk, never the `identity/ed25519.key` file above. The
reasoning: a same-uid attacker (this codebase's whole threat model, see
"LANE IDENTITY (#63)" in the plan file) can read any `0600` file under the
operator's own uid, including the on-disk node-wire key, so a seal signed
with THAT key would not be secret against it. It cannot, however, read
another live process's heap without `ptrace` — and `ptrace` of a non-child
same-uid process is exactly what Yama `ptrace_scope>=1` blocks by default on
the target host. **Yama is the trust root; if it is off, this degrades
honestly to liveness-only** (still requires a live `aoided` process to have
signed it, but no longer resists a same-uid `ptrace` attach) — stated here
rather than hidden, the same honesty discipline `origin`'s own paragraph
above holds for its own boundary. **Verifying a seal needs the daemon's
CURRENT public key, fetched fresh over its existing `ping` reply's
`sealPubkeyHex` field** — never cached, never read from a file: a pubkey
sitting next to the seal it vouches for on the SAME same-uid-writable
`sessions.json` would let whoever can already forge a seal also forge the
"trusted" key that verifies it, which is cryptographically void, so a live
round trip to the actual running daemon process is the only channel worth
asking (`aoide_storage::attest::daemon_seal_pubkey_hex` — the ONE
implementation as of P-ID4, with `aoide_client::daemon::
daemon_seal_pubkey_hex` delegating; the walk + fresh-starttime verify live
beside it in the same module, shared by the send gate and the secrets
broker's origin gate — the credential's consumers, see the "Secrets home"
section's origin-gate paragraph for the second one). **This channel is
only as trustworthy as the daemon socket's same-uid exclusivity, and under
OQ1-A that is NOT attacker-proof**: the open hole (`docs/architecture/
AOIDED.md` "Socket") lets a same-uid process serve a forged
`sealPubkeyHex` from an impostor `ping` reply. **P-ID3's dispatch-socket
peercred floor does NOT close this** — it is a CROSS-uid floor (see below);
a same-uid attacker is by definition the SAME uid the floor admits, so this
residual is OQ1-A-inherent and stays open. This buys the attacker
nothing beyond the door already open (the raw per-session socket a
same-uid process can already connect to directly, OQ1-A-inherent): the
seal's value is against a caller that follows its OWN tooling honestly
(`aoide send`, a script, an agent that never forges argv/env but also
never opens a raw socket) — it does not, and was never claimed to, resist
a same-uid attacker willing to impersonate the daemon itself. An
unreachable OR impostor daemon still means every seal is UNVERIFIABLE
against ANY key the caller can independently confirm is the real one, not
a fallback to trust — the credential's whole security property rests on
a live, genuine daemon existing to ask, and confirming genuineness is
outside this phase's scope.

`aoide_conduct::graph::session_store::stamp_seal` is the sole STAMP
function (change-once, the same shape `stamp_origin` set the precedent
for), with TWO legitimate callers as of P-ID2: `aoide-server`'s daemon
`dispatch` handler (P-ID1's original caller — mints right after a
successful `session start` dispatch whose record already carries a pid),
and the daemon's own tick-driven `seal_unsealed_live_sessions` sweep,
which closes the gap P-ID1 shipped as scaffolding: the common real-world
registration — `aoide conduct -- <agent>` — writes its record DIRECTLY,
never through `dispatch` at all, so under P-ID1 alone it was never sealed.
The sweep seals ANY live, pid-carrying session missing one within one tick
(~1s) of registering, regardless of which path registered it.

**The per-session control socket's accept reads `SO_PEERCRED` and the send
gate consumes the seal, as of P-ID2.** `aoide_conduct::graph::conduct`'s
per-session injection socket (`$XDG_RUNTIME_DIR/aoide/session-<id>.sock`,
above) reads the CONNECTING process's kernel-truth uid/pid off every
accepted connection and refuses one outright — never forwarded to the
pty — when the CONNECTOR'S OWN nearest live registered session (walking
its ancestry nearest-first, `aoide_conduct::graph::identity::
is_self_originated`) resolves to the socket's OWN session. **Deliberately
NOT "the target's pid appears anywhere in the connector's ancestry"**
`session_conduct` registers WITHOUT detaching,
so a legitimate CHILD session's pid is a genuine OS descendant of its
parent's registered pid — a raw-ancestry-containment check refused the
single most common flow, a child sending to its own live parent, with a
bare broken pipe `--yes` cannot route around (this runs downstream of the
gate, at the TARGET's own accept). Resolving the connector's NEAREST
session instead means a nested child's own registration is found first,
never its parent's, so only a connection whose nearest resolvable session
genuinely IS the target gets refused; an unresolvable connector fails
OPEN (allowed) — this is a narrow UX/loop defense, not the security
boundary. This is the un-bypassable replacement for the OLD client-side
`is_self_send` guard `graph/send.rs` used to carry: that guard only ever
protected a well-behaved caller of `aoide send`; a raw connection to a
session's own socket bypassed it entirely, and still can for any OTHER
identity claim (see the still-open door named below). The SEND GATE itself
(`sender_is_parent`/`siblings_share_live_parent` in `graph/send.rs`) keys
on a KERNEL-ATTESTED sender session instead of the OLD, forgeable
`AOIDE_SESSION_ID` env read: `aoide send` walks ITS OWN real `/proc`
ancestry (as unforgeable a kernel fact, for the SAME real process, as a
peercred read of it would be) to find a session whose seal verifies.
`AOIDE_SESSION_ID` remains ONLY as attribution (audit lines, the
provenance prefix `resolve_sender` builds) — removed from every GATE
predicate. **What P-ID2 does NOT close**: a genuinely unrelated same-uid
process connecting directly to a session's socket (bypassing `aoide send`
entirely) still injects with no gate at all — the per-session socket's
accept refuses only the ONE narrow self-injection shape above, since the
socket carries raw bytes with no envelope and so cannot tell an
explicitly-`--yes`'d send apart from an ordinary one at the receiving end
without a wire protocol this phase does not add.
Absent `seal`/`sealedIssuedAt` means "no daemon has sealed this record yet"
(a session that predates a daemon's current life, or one from an
old build); readers must tolerate both forms. No `graph.json`
projection — like `origin`/`headless`/`hookAncestry`, it is consumed
internally, never rendered into the live graph.

**The remaining two sockets get a peercred floor (LANE IDENTITY P-ID3).**
Phase 0 mapped every legitimate connector to each: shellbridge's socket
serves the QML notifications/bar widgets clicking a summons verdict or a
focus/power/rice-mode/usage-refresh/recheck action, `strx notifications push`
(dunst's own script hook), and `session permit` raising its own summons —
every one of them the OPERATOR's own uid, none of them the daemon's;
`aoided`'s dispatch socket serves the CLI's own `daemon_dispatch` proxy (a
session-write handler trying the resident daemon before its direct
stage-write fallback) and any other same-uid caller of `aoide` itself.
`aoide_protocol::shellbridge::serve` and `aoide_server::daemon::accept_loop`
both read `SO_PEERCRED` on accept through `aoide_protocol::peercred::
peer_cred`, the one copy every identity gate shares (`aoide-secrets`
re-exports it). Both refuse a connection outright, never forwarded, whose
peer uid does not match the process's own euid, fail-closed exactly like the
secrets broker's `admin_gate` on an unidentified peer. The bridge's floor is
`aoide_protocol::shellbridge::cross_uid_gate`, pure and unit-tested without a
real different-uid connection; `aoide-server` keeps its own gate in
`daemon.rs`. **This is a CROSS-uid floor, not a same-uid guarantee** — under OQ1-A every legitimate
connector named above already runs as the SAME uid a prompt-injected agent
would, so a same-uid process forging `{"cmd":"notificationsverdict",...}` on
shellbridge's socket, or a raw `{"op":"dispatch","path":["send"],...}` on
`aoided`'s, is refused by neither floor. This is the identical OQ1-A
residual the per-session control socket already carries (P-ID2's own "what
P-ID2 does NOT close" paragraph above) restated at these two sockets, not a
new gap this phase opened — stated honestly rather than papered over with a
floor shaped to look like more than a cross-uid check.

Two ATTRIBUTION leaks close alongside the floor, both the SAME shape a
`send`/`session_send` handler running INSIDE a long-lived door process
(rather than inside `aoide send`'s own short-lived CLI invocation) can fall
into: `resolve_sender` (`graph/send.rs`) falls back to reading
`AOIDE_SESSION_ID` off the CALLING process's own env whenever a request
carries no `--from` — attribution only, never the gate (`sender_is_parent`/
`siblings_share_live_parent` above never consult it). For a `send` reaching
`deliver_local` from INSIDE `aoided`'s own process (a raw
`{"op":"dispatch","path":["send"],...}` request, or the CLI's own
`daemon_dispatch` proxy for OTHER session-write commands riding the same
wire), "the calling process's own env" is `aoided`'s — not the connecting
client's, which never crosses this socket at all. `aoide_server::daemon::
invocation_from_dispatch_request` now stamps an absent `from` flag
EXPLICIT-EMPTY (`--from ""`, `resolve_sender`'s own documented "no
attribution" form, the same mechanism `session pending approve`'s re-drive
already relies on) rather than leaving it absent to fall through to
`aoided`'s ambient env (G8). `aoide_server::a2a::do_inject` — which calls
`session_send` the same direct, in-process way for an inbound A2A message —
stamps `--from` on every inject, the door's own `node:<name>` or
`addr:<address>`, so a remote inject can never pick up whatever
`AOIDE_SESSION_ID` the `aoide a2a serve` process happened to inherit at launch
either (G9). **Neither
attribution fix touches the GATE.** `real_attested_sender`'s
`std::process::id()` walks whichever process is actually executing
`deliver_local` — for a request proxied through `aoided`'s dispatch socket
or injected through `a2a serve`, that is the DOOR's own process, not the
original caller's. In production that process's real `/proc` ancestry
(`init -> systemd -> aoided`, or `init -> ... -> aoide a2a serve`) never
resolves a live sealed session, so a proxied `send` with no `--yes`/
autogate fails closed to `pending` by construction, not
because either fix re-derives the connecting caller's real identity (it
doesn't), but because the door process's own ancestry is architecturally
incapable of impersonating one. Threading the connecting peer's real pid
into the gate itself — so a proxied `send` resolves the ACTUAL caller
rather than merely failing closed — would touch `graph/send.rs`'s gate,
out of this phase's scope fence; deferred, not forgotten.

**The lane's accounting — what LANE IDENTITY (#63) enforces, and what it
leaves open.** Enforced, end to end: `origin` is write-once and
door-stamped (P-ID0); every live, pid-carrying session carries a
daemon-sealed credential (P-ID1, the `seal` field above); the send gate
and the per-session socket's accept key on kernel facts plus a verified
seal, never env (P-ID2); shellbridge and the dispatch socket hold a
cross-uid peercred floor (P-ID3); the secrets broker's `allowRemoteOrigin`
gate is the credential's first policy consumer (P-ID4, the "Secrets home"
section); the node wire resolves identity by verifying KEY, never claimed
name (P-ID5, §6). Open, each named deliberately rather than implied
closed: (1) consumer-name authentication — the seal authenticates the
SESSION and its CLASS, never the self-asserted `consumer` string; a
separate, unbuilt axis. (2) OQ1-B, the own-uid daemon — not taken; Yama
`ptrace_scope>=1` plus process liveness stay the trust root, and the
same-uid daemon-impersonation and sweep-relaunder residuals (above, and
the origin-gate paragraph) are inherent to that choice. (3) A cross-uid
attestation channel — the packaged `aoide-secrets` broker cannot reach the
operator's daemon socket or session roster, so the origin gate is dormant
in that deployment. (4) An authenticated registration path — the closer
for the sweep-relaunder shape. (5) Per-surface dispatch-door gates riding
the attested-caller lookup. (For readers following the plan file's "LANE
IDENTITY (#63)": G1–G17 are its gap catalogue, OQ1-A/OQ1-B its
threat-model fork — OQ1-A is the answered choice.)

**Additive in v0 (P-C5, durable-sessions plan):** a session record MAY also
carry an optional `restore` (object) — a conducted SHELL's continuously-
captured restore snapshot, written change-only by `aoide-conduct`'s PTY
tick (`conduct_refresh_shell`, ~1 Hz) alongside `cwd`/`activity`/`state`:

```json
"restore": { "cwd": "/home/khoa/Aoide", "idle": true, "argv": null }
```

- `cwd` — the shell's live working directory at the last tick (`None` when
  unreadable).
- `idle` — the shell's `shell_at_prompt` verdict: the pty's foreground process
  group is the bare shell (or none), and for a command shell nothing runs
  under it (no live child, and its pid still a shell). Never true for a
  session whose argv runs `sudo`, `doas` or `su`. The SAME predicate `state` is
  derived from. Kept as its own field rather than read back off `state` later:
  the reap sweep overwrites `state` to `"done"` BEFORE its ledger write
  (`reap.rs`'s own ordering, `session reap`), so idleness would otherwise be
  unrecoverable by the time the ledger line is written.
- `argv` — RAW, uncollapsed, unclipped `argv` off `/proc/<pid>/cmdline`
  (`proc_argv`) of the running process while not idle: the foreground group
  leader, or the shell's own pid when a command shell runs under itself, which
  records the shell's own command line (`sh -c …`). A session whose argv runs
  `sudo`, `doas` or `su` records its own conducted argv instead (`doas bash`),
  never the root foreground it hands the terminal to. `None` while idle. Never
  the DISPLAY label `activity` carries (`proc_command` basename-collapses
  `argv[0]` and truncates at 48 chars) — re-exec'ing that string would run
  the wrong or a truncated binary.

A record that still carries a `typed` key inside `restore` loads with that
key dropped; no writer emits it.

`argv` and the session log (`state/sessions/<id>.log`) are a terminal record,
like shell history: a secret written on a command line is stored with `argv`,
here and in the ledger line, and whatever the pty echoed is in the log. The log
holds the pty's output only, so input a program reads with echo off never
reaches it. Both are private to the user under `state/`.

Absent for every non-shell session and every legacy record predating this
field; readers must tolerate both forms. No `graph.json` projection — like
`headless`/`hookAncestry`/`origin` above, it is consumed internally
(projected verbatim into `state/session-ledger.jsonl`'s own `restore` field
at session exit, below) rather than rendered into the live graph. Never
computed at reap time: by the time a sweep condemns a session its process is
already gone (that is the signal it reaped on), so a `/proc` read there
returns nothing, every time — the snapshot is always the last one the live
tick took, up to ~950ms stale at worst.

**Windowless lineage (task #89):** a session is
windowless BY CONSTRUCTION — no `windowAddress`, no window-owning pid ever
attached to it — in either of two cases: (1) it IS ITSELF a conducted
(`conductable`) session with `headless == true`, or with `headless` absent
and its own `windowAddress` empty; or (2) its `parentSessionId` chain passes
through a session matching case (1). Enforcing this is not "four sites" —
it is a discovery GATE plus a listener SELF-CHECK plus every backfill call
site:
- the discovery gate: `aoide conduct --headless`'s own registration path
  never calls window discovery at all when `headless` is set — an
  unconditional call would resolve to the enclosing terminal's window; a
  headless wrap's own
  record must never be handed a window by the placement rule, not merely
  have one filtered out downstream;
- the listener self-check: the placement rule (`window_bindings`, which the
  roster verb applies and the desktop's sweep asks)
  and the per-turn chain fill (`ensure_session_chain`, reached from `aoide session
  hook`) all route through
  `windowless_by_lineage`, which now checks the session's OWN record first
  (case 1 above) before ever walking its parent chain (case 2) — so a
  headless wrap's own record is caught by the same function that catches
  its descendants, not by a second parallel mechanism.

A session with no parent, or whose chain anchors in a windowed conducted
session directly (an interactive `conduct` with a real `windowAddress`),
keeps the ordinary backfill. The backfill is core's decision over the windows the desktop hands it (`window_bindings`): the roster verb applies each binding itself, and the desktop's sweep asks for the same bindings and records each through `aoide session window attach <id> <address> [--workspace <n>]`, a daemon verb that fills an empty window, moves the workspace when the same window reports again, and refuses a second window while the first is held. Core reads no compositor, and the owning app's pid is never stamped as the session's pid. The
desktop's other window facts come through the same door: `aoide session window closed <address>`
judges the sessions that ran in a closed window and releases their claims, and
`aoide session codex sync` reconciles the desktop's codex threads. `aoide session window roster`
(a JSON array of terminal windows on stdin) places the sessions those windows host and then
publishes the untracked-terminal records, all in one stage write; the desktop does not send it,
since the terminal list is Strillix's own (`terminals.json`). The same-window eviction
(immediately above `graph.json`'s render, below) never retires a sharing
window by itself. A same-window record is retired only as a superseded twin
(`superseded_by`): it has no live process of its own outside the new
record's chain, and its chain (when it has one) meets the new chain at the
same depth. A member of the newly registering session's own lineage (every
ancestor AND descendant, walking `parentSessionId`) is never retired, and a
live sibling sharing the window is never retired. The reaper's own
same-window dedup pass (`aoide session reap`'s `superseded_agent_duplicates`)
applies the identical `superseded_by` rule and the identical lineage carve-out,
so a window hosting six live sessions keeps all six. A conducted PTY host
(`conductable`) is never a candidate for either pass. "No live process of its
own" is judged against the record's stored `hookAncestry`. A record takes a
fresh chain at a SessionStart unless its pid or its harness lives outside the
new chain (`ancestry_may_move`), so a stale chain survives only a SessionStart
that was missed or refused. The residual is a SessionStart that was missed or refused: such a record holds a stale chain until a per-turn hook from its live harness heals it (`hookAncestry` above), and until then a same-depth sibling registration can still retire the record. A chainless record with no pid is never a twin (`superseded_by`).
Tab-shell residual: a chain whose tab shell stands beneath the window owner binds that window through the placement rule (`window_for_hook_chain`), but its heal is blocked while the tab shell lives outside the hook's chain (`lives_apart`), so such a stored chain stays stale until the shell exits.

**Additive in v0 (P-CX-5):** a session record MAY also carry an optional
`sources` (object, string → string): a provenance map from a captured
field's own wire name to `"<absolute rollout path>#<record ordinal>"`, the
exact on-disk record the value was read from rather than one of aoide's own
hooks. The ordinal is the record's true line number in that file minus one,
as the file exists at the moment of the read — never a position inside a
bounded tail window. One producer today: the desktop-Codex capture
(`aoide-conduct::graph::codex_app::sync_codex_app_threads` over
`graph/codex_capture.rs::capture_for`) sets an entry only for a `kind:"app"`
field it actually captured — `say`, `tool`, `activity`, `model`,
`contextTokens`, `contextCeiling`. A field with no entry was not captured
from a pointed source; a reader treats that as a fact, never a gap to fill.
Entries merge across ticks and are never replaced, so a field that is still
shown keeps its pointer after a tick whose window no longer covers the
record that set it. Absent on every record no capture reader has touched.
The field is general, not Codex-only, but carries one producer at a time by
design: a second reader pointing at its own native source earns its own
schema review here, never a second field beside this one.

### The session TRACE — **v0** (P-EIDOLON E6, `docs/architecture/EIDOLON-TRACE.md`)

The one on-disk contract in this section Aoide READS and does not own: a
harness's own trace. `eidolon` — Aoide's on-box agent — publishes its journal
(`<stem>.eid`, bitcode, private to eidolon) as one JSON line per record, in one
of two producer generations: an INSTALLED one that mirrors the journal beside
itself as `<stem>.jsonl` and names that file from its presence metadata, and the
CURRENT one that writes no mirror at all and instead exports the journal on
demand through its own read-only door, `eidolon log --json <journal> [--after
<id>]`. Aoide serves both. The producer is eidolon; the reader is Aoide.
`docs/architecture/EIDOLON-TRACE.md` is the canonical prose statement; the two
halves below are quoted from it, and a change to either is an edit THERE first.

**File (installed generation).** `<sessions_dir>/<stem>.jsonl`, beside
`<sessions_dir>/<stem>.eid` with the same stem
(`~/.local/share/eidolon/sessions/1789603005561.jsonl`). Created with the
journal, appended for the journal's life; `resume` reopens it for append. The
journal is written first and is authoritative; the mirror follows it. A mirror
write that fails is reported once on stderr and never fails the turn. A mirror is
read only while it is CURRENT: a journal that exists and is strictly newer is
positive evidence the mirror stopped tracking the run, and a frozen mirror never
becomes live state.

**Door (current generation).** `eidolon log --json <stem>.eid [--after <id>]`,
opened read-only (`Session::open_readonly`, upstream `0432133`), so a torn tail
reads as absent rather than being repaired or truncating. `--after` emits only
records with an id greater than the one given (ids are the dense `#n` the text
rendering prints); a serialize error aborts mid-print with a non-zero exit, so a
reader discards partial output. Before `0432133` `log` opened the journal
read-write, which is why Aoide proves the generation first — `log --help`
listing `--after` — before each export, without caching the answer. An
unavailable or negative answer prevents that export. Probe and export are
separate invocations; replacing the runtime between them can still race.

The record in `state/stage/sessions.json` for such a session carries its
`logPath`: for a session enrolled from its presence, the journal the session
named; for a conducted session, its wrapper log, `session_logs_dir()/<id>.log`,
which is never a journal. `aoide session trace` takes its sources in order: the
presence metadata at
`$XDG_RUNTIME_DIR/eidolon/<id>/meta.json`, whose `log` field every generation
writes and whose `trace` field the installed one adds; then the record's
`logPath`, or, for a session that has left the roster, the newest exact ledger
line's `logPath`. Each `logPath` is a source only outside `session_logs_dir()`.
Aoide's presence parse yields both, and
`aoide_protocol::agents::eidolon_transcript_locate` answers the mirror while it
is current, else the journal when the door is there, else `meta.json`.
`aoide session trace` resolves a path the same way, through
`TranscriptSpec::locate` — never a path of its own.

**Line.** `serde_json::to_string(&Record)` + `\n` — the record's own serde
form, which `Record`/`RecordKind` already derive, so the shape is not
designed, only exposed: externally tagged enum, snake_case content blocks.

```json
{"id":0,"parent":null,"ts_ms":1789603005561,"kind":{"SessionStart":{"model":"ollama:deepseek-v4.1-flash","cwd":"/home/khoa/Aoide","system":null}}}
{"id":1,"parent":0,"ts_ms":1789603005570,"kind":{"UserMessage":{"role":"user","content":[{"type":"text","text":"# Brief A: …"}]}}}
{"id":2,"parent":1,"ts_ms":1789603009102,"kind":{"AssistantMessage":{"role":"assistant","content":[{"type":"thinking","thinking":"…","signature":"…"},{"type":"text","text":"Let me read the slot catalog first."},{"type":"tool_use","id":"call_8vr43zri","name":"read","input":"{\"path\":\"modules/facets/quickshell/qml/slots.md\"}"}]}}}
{"id":3,"parent":2,"ts_ms":1789603009140,"kind":{"ToolResult":{"tool_use_id":"call_8vr43zri","content":"     1\t# Per-rice widget slots — catalog\n…","is_error":false}}}
{"id":120,"parent":119,"ts_ms":1789606380000,"kind":{"TurnBudget":{"calls_left":8}}}
{"id":131,"parent":130,"ts_ms":1789606421000,"kind":{"TurnSettled":{"stop_reason":"end_turn","usage":{"input_tokens":9570000,"output_tokens":71900,"cache_creation_input_tokens":0,"cache_read_input_tokens":9430000}}}}
{"id":77,"parent":76,"ts_ms":1789626990000,"kind":"Cancelled"}
{"id":40,"parent":39,"ts_ms":1789626500000,"kind":{"AskUser":{"call_id":"call_x","prompt":"Overwrite?","answer":null}}}
{"id":41,"parent":40,"ts_ms":1789626501000,"kind":{"ContextSize":{"tokens":134700}}}
{"id":55,"parent":54,"ts_ms":1789626700000,"kind":{"ExternalMessage":{"from":"orchestrator","channel":null,"text":"STOP: write the report now"}}}
```

`id`/`parent` are the journal's own record ids — `parent` is the branch, so
a `fork_at`/`Excluded` shows up as records whose `parent` is not the previous
line. `ts_ms` is eidolon's clock at append. Every `RecordKind` variant
appears; the ones Aoide reads:

| record | Aoide reads it as |
|---|---|
| `SessionStart{model,cwd}` / `ModelChanged{model}` | `model` |
| `UserMessage` (first) | `title` (the first thing asked) |
| `AssistantMessage.content[type=text]` (last) | `say` — what it last said |
| `AssistantMessage.content[type=thinking]` | shown by `session trace`, never summarised into a field |
| `AssistantMessage.content[type=tool_use]` (last) | `tool` — the call in flight, until its `ToolResult` lands |
| `ToolResult{is_error}` | a tool failed (ping-back) |
| `AskUser{answer:null}` | state `awaiting` |
| `TurnSettled` | state `idle`; stop reason + usage |
| `Cancelled` | state `stopped` |
| `TurnBudget{calls_left}` | the harness told it to wrap up (ping-back) — `TurnDeadline{secs_left}`, if a journal still carries one, is a LEGACY record kind: nothing writes it |
| `ContextSize{tokens}` | `context tokens` |
| `PolicyVerdict{outcome}` | shown by `session trace` |
| `ExternalMessage{from,text}` | what a steer said, and who |

**State rule** (the reconciler's, in `graph/eidolon.rs`): the LAST record
decides, and only Aoide's five canonical states are ever written
(`protocol/src/state.rs` `canonical_state`: working · awaiting · stopped ·
idle · done). `TurnSettled` → `idle` (at rest, as `busy: false` reads
today); `Cancelled` → `stopped` (the vocabulary's "turn ended by a stop");
`AskUser` with `answer: null` → `awaiting`; anything else → `working` (a
turn is open). No trace file → today's rule (presence `busy`, TUI-only) —
an older eidolon, still enrolled, still `unknown`-folded-to-`idle`.

**Reading it from a shell.** `aoide session trace <id> [--tail N]
[--follow] [--json]` renders the run step by step: one line per record,
`#<id>  <hh:mm:ss local>  <kind>  <summary>`, where an assistant message
shows its thinking (dimmed, cut) then its text then each `→ tool(name)`, a
tool result shows its first line prefixed `!` when `is_error`, and a settled
turn shows its stop reason and input/output tokens. `--tail N` shows the
last N records (default 50); `--follow` re-reads for new lines until Ctrl-C
(CLI-only); `--json` carries `data.lines`, the journal's own JSON lines: raw
unsafe characters removed, JSON escapes kept, so a decoded line holds untrusted
strings, and a consumer shows `data.steps`. Read-only — no
stage write, no daemon. A session whose harness keeps no trace, or whose
presence names none, is a taught error naming which of the two it is, never
an empty listing. A session that has left the roster is named by its ledger
line, by exact `sessionId` only: its journal is the trace, its message says it
ended and when, and `--follow` prints the window and returns. A `done` record
prints its window with no ended line, and `--follow` returns for it too.

### The chat line — **v1** (`pkgs/aoide/crates/protocol/src/chat/mod.rs`)

One JSON object per message event, the same shape for every harness. A chat
reads a session's source (an Eidolon journal record, a Claude Code transcript
line) through that harness's chat adapter and prints these lines; the adapter
is the only place a source's own format is read.

| field | rule |
|---|---|
| `v` | `1`. A consumer ignores fields it does not know; a new required field bumps `v` |
| `session` | the aoide session id the verb resolved |
| `id` | the source's own record id, stable across reads: a consumer de-duplicates by it. A state line's id is `state:<state>:<n>`, `n` counting the state transitions of one run, so a state that comes back is a new line |
| `ts` | the source's own epoch milliseconds, or `null` (a Claude Code line is `null`: its adapter reads no timestamp yet); never a read time |
| `role` | closed: `user`, `agent`, `tool`, `system`. A consumer treats any other name as `system` |
| `from` | who spoke when `role` does not say it (a peer, an operator's label) |
| `text` | stripped of the characters no terminal may be handed, clipped to 4000 characters (`clipped: true`). Hostile data: a consumer renders it as text only |
| `thinking` | `true` when the text is the agent's thinking |
| `tool` | `{name, input?, result?, error?}`: a call (`input`), or its result (`result`, `error`) under the same `name`. Every string is stripped and clipped to 200 characters |
| `ask` | `{id, kind, prompt, answers?, options?, fingerprint?}`. `kind` is `approval` (`answers`) or `question` (`options: [{label, description}]`); `fingerprint` is a Claude permission prompt's permit record |
| `state` | `waiting` or `settled` |
| `clipped` | `true` only when the text was cut |

Keys are sorted and an absent optional field is left out, so one line has one
spelling. The constructor strips every string it is given, once; the fields are
private, so no caller holds a raw string in a line.

The example block below is the fixture
`pkgs/aoide/crates/protocol/tests/fixtures/chat-v1.jsonl`. Its first line names
the fixture. A test fails when the block and the fixture differ.

```jsonl
pkgs/aoide/crates/protocol/tests/fixtures/chat-v1.jsonl
{"id":"1","role":"user","session":"s-1","text":"hello <script>","ts":1789603005570,"v":1}
{"id":"2","role":"agent","session":"s-1","text":"Let me read the slot catalog.","ts":1789603009102,"v":1}
{"id":"2.0","role":"agent","session":"s-1","text":"I should read the catalog first.","thinking":true,"ts":1789603009100,"v":1}
{"id":"2.1","role":"tool","session":"s-1","tool":{"input":"{\"path\":\"slots.md\"}","name":"read"},"ts":1789603009102,"v":1}
{"id":"3","role":"tool","session":"s-1","tool":{"name":"read","result":"1 # Per-rice widget slots"},"ts":1789603009140,"v":1}
{"id":"4","role":"tool","session":"s-1","tool":{"error":true,"name":"read","result":"ENOENT: no such file"},"ts":1789603009200,"v":1}
{"from":"peer-7","id":"5","role":"system","session":"s-1","text":"ping","ts":1789603010000,"v":1}
{"id":"6","role":"system","session":"s-1","state":"waiting","ts":null,"v":1}
{"ask":{"answers":["yes","no"],"id":"call_x","kind":"approval","prompt":"Overwrite?"},"id":"7","role":"agent","session":"s-1","ts":1789626500000,"v":1}
{"ask":{"id":"call_q","kind":"question","options":[{"description":"warm palette","label":"sunrise"},{"description":"cool palette","label":"dusk"}],"prompt":"Which rice?"},"id":"8","role":"agent","session":"s-1","ts":1789626510000,"v":1}
{"ask":{"fingerprint":"3f9a","id":"perm-1","kind":"approval","prompt":"Bash: rm -rf build"},"id":"9","role":"system","session":"s-1","ts":null,"v":1}
```

The verb that prints these lines is `session chat <id> [--follow] [--json]`
(`pkgs/aoide/crates/conduct/src/graph/chat.rs`). It is `kind session`, `verb
watch`, answers the terminal and the daemon hop only, and reads no stage
except the session record and the permit card. `--follow` prints one JSON
object per line under `--json`, then its closing envelope.

### `state/stage/projects.json` — **v0**

Registered project anchor roots for the graph. Written by
`aoide project add/edit/remove` (atomic, idempotent); read by bare
`aoide graph` and by `restage_graph` at every mutation site.
The mutation runs inside `aoided` under the stage lock — a terminal's own
invocation forwards to the live daemon and errors (`aoided must be running
for project management`) when none answers, except `aoide onboard`, which
registers the clone locally through the same locked mutation before any
daemon exists to forward to.

```json
{ "schemaVersion": "0", "projects": [ { "name": "aoide", "path": "/home/khoa/Aoide", "roots": ["/home/khoa/Aoide"] } ] }
```

**A project spans several roots.** A project entry MAY also carry an
optional `roots` array — the FULL ordered root list, `path` mirrored at
`roots[0]` (ROOTS SERIALIZED COMPLETE): a project touched by `project
add`/`project edit`/`project remove` always has `roots` written out in
full, never omitted and never "just the extras" (`#[serde(default)]`,
no `skip_serializing_if`, so a one-root project still carries
`"roots":["/path"]` on the wire). A record predating this field still
reads as one root, via `Project::roots()` (below). `project add NAME
PATH…` appends one or more roots to an existing project (or registers a
new one), never replacing what is already there; `project edit NAME
PATH…` is the one command that REPLACES a project's whole root list
outright, first path becoming `path`, the rest folded into the same
`roots` list — the name stays immutable and `autoResume` is untouched.
`project remove NAME [PATH]` drops one root (promoting the next into
`path` when `path` itself was removed) or, with no `PATH`, the whole
project — and a deleted project's workspace bindings go with its record.
Removing a project's LAST root does NOT delete it: the project is left
standing with no folder, a NAME-ONLY project ("A project with no folder"
below). Every reader enumerates roots through `Project::roots()`
(`path` first, then `roots`, deduplicated) rather than the raw fields —
a hand-edited record whose `path` does not match `roots[0]` is read, not
silently rewritten.

**A project with no folder.** A project entry MAY carry neither `path` nor
`roots` (`{"name":"cadenza","path":"","roots":[]}`): `aoide project add NAME`with no path at all registers a NAME-ONLY project — a name a workspace can be
bound to and a session can name explicitly, but that can never anchor a
session by cwd, because `Project::roots()` is empty and the anchoring rung
matches by root prefix. The cwd is NEVER a default root: registering the
directory you happen to stand in is how a project anchors sessions nobody
meant it to. A folder is added later with `project add NAME ROOT` and removed
again with `project remove NAME ROOT`, which leaves the project name-only
once more. Nothing else about the record changes — it keeps its
`autoResume`/`hosts`/`lead` state and its workspace bindings.

**Also additive in v0: `workspaces` — the workspaces that SHOW this project.**
A project entry MAY carry an optional `workspaces` array of INTEGER compositor
workspace ids (`"workspaces":[3,5]`), the same integer
`SessionRecord.workspace` already holds (Hyprland's named and special
workspaces carry negative ids; a future virtual-desktop adapter maps to the
same integers). `#[serde(default, skip_serializing_if = "Vec::is_empty")]`
keeps it off the wire for a project no binding has touched — the
`hosts`/`autoResume` discipline, so every `projects.json` written before this
field stays byte-identical. Written by `workspace set` (under the same stage
lock local roots go through; daemon-owned, like every other `projects.json`
mutation) and by `workspace clear` — and, from a desktop click, through the
desktop's socket's `workspaceaction` (W-P5), which execs those same two
commands through the door and writes nothing itself. ONE INVARIANT: a workspace id appears in AT
MOST ONE project — `workspace set` MOVES it off whatever project held it —
while two workspaces may show the same project. A binding is not a root: it
anchors nothing by cwd, a rootless project may carry one, and `project remove
NAME ROOT` leaves bindings alone; the bare `project remove NAME` takes them
with the record. Read with `aoide workspace list [--json]`, which merges the
bindings with every workspace a local session reports (`observed` is `false`
by name on a host where no session reports one).

**The binding's desktop door and read path (W-P5).** The RECORD is
`$AOIDE_ROOT/state/stage/projects.json`, field `projects[].workspaces` (an
integer array per project — invert it for a workspace → project map), and the
desktop's READ is this document's top-level `workspaces`/`ties` block (S3,
below) — the resolved projection the bar/dock widgets already hot-reload, so a
binding arrives in the same atomic rewrite as the roster. `aoide workspace
list --json` prints the same block for a terminal door. A
click binds or unbinds by sending ONE line to
the desktop's socket (`$XDG_RUNTIME_DIR/strillix/bridge.sock`): `{"cmd":"workspaceaction","action":"set|clear",
"workspace":<int, omitted = the focused one>,"project":"<name>","new":<bool>}`,
answered with one JSON reply — `{ok, message, action, workspace, project?,
data?}`, the CLI's own `message`/`data` verbatim, `project` only on `set`.
`workspace` is ABSENT only on the `no-compositor` refusal (`{ok:false, action,
reason, message}` — nothing was resolved to name), and BOTH `workspace` and
`action` are absent on a `bad-request` refusal (nothing parsed to echo back). A
malformed line that NAMES this verb is answered rather than dropped, the rule
the core socket's `sessiontrace` holds — one rule for every parked caller.
The action resolves an omitted `workspace` to the focused one, then re-execs
`aoide workspace set|clear` (an explicit id only) and writes nothing itself, so
the invariant above holds no matter which door the mutation came through.

**Additive in v0 (P-D8, `docs/architecture/AOIDED.md`'s "L5"/"Open
knobs"):** a project entry MAY also carry an optional `autoResume` (bool,
default/absent means `false`, `skip_serializing_if` keeps a `false` value
off the wire — the same additive-bool discipline `SessionRecord.headless`
set the precedent for). Set via `project add --auto-resume`
(idempotent-upsert; `project edit` never touches it, and there is still no
way to flip it back off other than hand-editing `projects.json`). Consumed by the
daemon's own boot-time auto-resume trigger (`aoide-server`'s `daemon.rs`,
the decided answer to this design's one open knob): once per BOOT — never
on a same-boot `Restart=on-failure` restart, guarded by a marker recording
the boot epoch (`btime` out of `/proc/stat`) the trigger last ran under —
for EVERY `autoResume` project, unconditionally, the daemon calls `aoide
resurrect --project <name>` in-process (`Door::Daemon`), the
identical command core the CLI command runs. There is no liveness check at
this layer (durable-sessions plan P-C4): that used to gate on the whole
project (any non-`done` session anchored to it skipped the call entirely),
which was wrong once a project could carry MULTIPLE durable sessions — one
live terminal would have suppressed reviving the rest. Liveness now lives
inside `resurrect`'s own bare-mode selection, per undying candidate
(see this section's own `resurrect` entry above), so a project whose
whole undying set is already live simply resolves to an empty-set
`Outcome::ok` no-op. A per-candidate spawn failure (e.g. a headless host
with no `$AOIDE_TERMINAL`) degrades gracefully — logged, never a crashed
tick.

**Also additive in v0:** a project entry MAY carry an optional `hosts`
array — organizational membership in OTHER registered nodes, orthogonal
to the local `roots` above. Each entry is `{ "name": "<node>", "roots":
["<path>", …] }`: `name` is a node already present in `state/nodes.json`
(checked at mutation time inside the same stage lock the `roots`
validation holds — an unregistered name is refused with
`reason:"unknown-host"` and writes nothing), and `roots` is that host's
OWN root list, a verbatim string never validated against THIS machine's
filesystem (no `is_dir`, no canonicalization) and never folded into
`Project::roots()`, which stays local-only. `#[serde(default,
skip_serializing_if = "Vec::is_empty")]` keeps `hosts` off the wire for a
project no `--host` invocation has touched, the discipline `autoResume`
set. Set through the SAME three commands as local roots, scoped by a
`--host <node>` flag: `project add NAME [PATH…] --host NODE` adds `NODE` as
a member (membership-only when no path follows — a path is explicit for
every command now, and a bare `project add NAME` registers a name-only
project) and appends any given paths
to that host's own root list, idempotently; `project edit NAME PATH… --host
NODE` REPLACES that host's root list exactly (local roots and every other
host untouched); `project remove NAME --host NODE` drops the whole
membership, or `project remove NAME PATH --host NODE` drops that one host
root (membership survives at zero roots). Hosts dedupe by name in
first-seen order; a host's roots dedupe within it. `project list` prints
each host under its project with its roots, and `data.projects[].hosts`
mirrors the record verbatim in `--json`. Membership is organizational: it
grants nothing, pairs nothing, and infers no root from a local path.

**Also additive in v0:** a project entry MAY carry an optional `lead` — the
session id of the ONE session placed directly under the project, with every
other parentless session of the project hanging off it (`graph.json`'s
`leads` edges, below). Written by `aoide project lead <name> <session>`
(the session must be in the `sessions.json` roster at mutation time — an
unknown project name or an unrostered session is refused, `reason`
`"unknown"`/`"unknown-session"`, and writes nothing) and cleared by `aoide
project lead <name> --none`, which removes the key outright.
`#[serde(default, skip_serializing_if = "Option::is_none")]` keeps `lead`
off the wire when unset, the discipline `autoResume`/`hosts` set. `project
list` prints it under its project as `lead <session>`, and the conductor's
"Lead project" context action is this same command with the session's own
effective project. A lead that later leaves the roster is not an error —
the graph reads it as no lead at all until it is replaced or cleared.

```json
{ "schemaVersion": "0", "projects": [ { "name": "aoide", "path": "/home/khoa/Aoide",
  "roots": ["/home/khoa/Aoide"],
  "hosts": [ { "name": "chiyo", "roots": ["/srv/khoa/Aoide"] } ] } ] }
```

### `state/stage/graph.json` — **v0**

The **fully resolved** project/session DAG, written (atomic) automatically by
every project/session mutation and by `aoide session prune`'s manual resync,
for Quickshell to hot-reload — like stage notes, QML reads concrete
values and computes nothing. Project nodes anchor session nodes by cwd
(longest path-prefix wins across EVERY root of EVERY project, so nested
projects and a project's own second root both anchor correctly); `spawned`
edges come from `parentSessionId`. A session with a resolved parent carries
only its `spawned` edge; root sessions carry an `anchors` edge (or none when
unanchored).

**Additive edge kind in v0 (P-D8, `docs/architecture/AOIDED.md`'s "L5"):**
a session node whose `sessionsFile` record carries a populated
`resumedFrom` (above) ALSO gets a `resumed` edge, `from` the resurrected
session `to` the ledger `sessionId` it names — beside, never instead of,
its own `spawned`/`anchors` edge (the ledger `sessionId` it names is not
itself necessarily a node in the current graph — it may have already been
pruned from `sessions.json` by the time the resurrection happens, since the
ledger is exactly the memory that survives that prune; a `resumed` edge's
`to` is therefore a bare id reference, not a guaranteed node lookup).

**Additive edge kind in v0:** a project naming a live `lead` (projects.json
above) hangs its other parentless sessions off that lead with a `leads`
edge (session → session). The lead is the one node the project anchors
(`anchors`), whatever the lead's own cwd says; every OTHER parentless
session whose project resolves to that same project carries a `leads` edge
from the lead instead of its own `anchors` edge. Resolution is
`Project.lead` first, then the ordinary cwd anchoring, and the lead nests
roots only — a session with a resolved parent still carries nothing but its
`spawned` edge. A lead absent from the current roster is not an error and
changes nothing: the project's roots anchor exactly as they did before a
lead was ever named.

```json
{
  "schemaVersion": "0",
  "nodes": [
    { "id": "project:aoide", "kind": "project", "name": "aoide", "path": "/home/khoa/Aoide", "roots": ["/home/khoa/Aoide"] },
    { "id": "session:abc123", "kind": "session", "agent": "claude", "cwd": "/home/khoa/Aoide", "state": "running", "windowAddress": "0x…", "startedAt": "…" }
  ],
  "edges": [
    { "from": "project:aoide", "to": "session:abc123", "kind": "anchors" },
    { "from": "session:abc123", "to": "session:def456", "kind": "spawned" }
  ]
}
```

A session node MAY carry the sessions.json `petname`, `nativeRole` and `task`
fields above, present under the same rule; its `role` key still comes from
`kind` alone. `task` is a managed run's slug, and rides only when it is
non-empty, so an ordinary session's node carries no `task` key.
A project node MAY likewise carry the projects.json `hosts` array above,
present under the same rule (non-empty only) — `{ "id": "project:aoide", …,
"hosts": [ { "name": "chiyo", "roots": ["/srv/khoa/Aoide"] } ] }`; a
project no `--host` invocation has touched carries no `hosts` key at all.
It MAY also carry that project's `lead` session id, under the same rule
(only when one is named) — `{ "id": "project:aoide", …, "lead":
"abc123" }`; the id is echoed as stored, whether or not the roster still
holds it.

**Additive in v0, at the TOP LEVEL: `workspaces` + `ties` — the compositor
block (core-seams §E; the S3 slice).** Two keys beside `nodes`/`edges`, built
by the same `build_graph` and printed identically by `aoide graph --json` and
`aoide workspace list --json` (ONE builder, `doc::workspace_block`, so the two
doors can never disagree — the command's own `data` carries both keys even when
empty, while the document omits them):

```json
"workspaces": [
  {"workspace":3,"project":"aoide","projects":["aoide"],"sessions":["s1","s2"],
   "live":2,"working":1,"awaiting":0,"activeAt":"2026-09-26T14:02:31Z"}
],
"ties": [
  {"kind":"project","from":3,"to":5,"project":"aoide","activeAt":"…"},
  {"kind":"spawned","from":3,"to":7,"pairs":[["s1","s9"]],"activeAt":"…"}
]
```

`project` is the BINDING and is absent when the workspace is unbound;
`projects` is the binding PLUS the effective projects of that workspace's live
sessions; `sessions` lists every session whose record carries that workspace id
and `live`/`working`/`awaiting` are counts over it (`live` is "not `done`" — a
`stopped` session has ended a TURN, not died). A **project tie** is emitted
once per shared project for each pair of workspaces whose `projects` intersect
(a clique at three or more workspaces; the rice collapses lanes itself). A
**spawned tie** runs from the parent's — or its nearest WINDOWED ancestor's —
workspace to the child's, only when the two differ, so a headless child has no
tie of its own and its activity shows on its parent's workspace. Every
`activeAt` is the latest hook `updatedAt` for that session, else its
`startedAt`, and a row's or tie's is the max over the sessions contributing to
it: session nodes carry the same per-session value, which a watcher compares
between two reads to pulse.

**Both keys ride only when something is in play** — some session reports a
workspace, or some project has a binding — and a session node's `activeAt`
rides with them, since it feeds the block; a headless host's document
therefore stays byte-for-byte what it was before this block existed. **Local
sessions only**: another node's rows reach this document only nested under a
fresh node's `children`, which the block never reads. The block is a
PROJECTION: `projects.json` above stays the binding RECORD and the mutation's
own write.

**Additive in v0: the two cross-machine parentage keys.**
`remoteParent` — `{ "node": "<current name>", "sessionId": "<id>" }` — rides a
session node whose `sessions.json` record carries that field
(the `state/stage/sessions.json` section above), and
`remoteChildren` — `[ { "node", "sessionId" }, … ]` — rides a session node whose
id is the `parentSessionId` of one or more rows in
`state/stage/remote-children.json` (below), in that file's own order. Both are
display projections: `node` is resolved to the CURRENT `nodes.json` name for the
stored node key at publish time, and the key itself is never republished. Each
rides only when it has something to say, so an ordinary locally-spawned session
node stays byte-for-byte as before.

Neither mints an edge. A remote parent is not a node in this document, so the
child carries NO `spawned` edge for it — a `spawned` edge would have to name a
foreign session id as a local one, and every reader of `parentSessionId` (the
autogate grant, the sibling rule, project inheritance, `graph link`'s cycle
check) reads that field as local. The two sides still agree without a new edge
kind: the far graph nests under its own `node:<name>` root as `children`, and
that document carries the child's own `remoteParent` naming this parent — with
the child's local descendants beside it under their ordinary `spawned` edges —
so `par1 → nodeb/C → nodeb/G` resolves through `remoteChildren` plus the
node fold alone, with no wire call of its own.

Who walks that: `aoide session` (both groupings and `--json`) joins each
`remoteChildren` row to the probed fold by `(node name, sessionId)` and renders
the far chain indented under the parent's own roster row — `par1`, then
`nodeb/C`, then C's far descendants beneath it — with the row's own `fold`
(`fresh`/`stale`/`not pulled`) as the JSON's marker, so the view and the JSON
cannot disagree. A row the fold does not carry is still shown, marked
`(not pulled)`, never hidden; a row found in a fold past
`node_store::NODE_CACHE_TTL_SECS` is marked `(stale)` — the ledger link itself
never expires, so it can render with nothing current behind it. The conductor
TUI's own DAG (`conductor/src/graphview.rs`) does NOT yet walk either key: it
reads project/session nodes only, so this chain is terminal-only for now.

The far node chooses the document's shape, so the join is bounded by its size
and not by its arrangement. A fold's session is drawn under the FIRST link, in
roster order, that reaches it; a later link to a drawn session keeps its row
and has no rows under it. The `subtree` of a `remoteChildren` entry is
`[ { "sessionId", "subtree": [ … ] }, … ]`, nested to 32 levels. A row deeper
than that stays in preorder in the deepest nested list as `{ "sessionId",
"subtree": [], "depth": <n> }`, so a chain of any depth nests a bounded number
of levels and loses no row; the text render likewise draws 32 levels of
indentation, then `…`.

### `state/stage/notifications.json` — **v1**

The notification ledger the Quickshell notifications draws from. Its
`schemaVersion` is `"1"`. dunst owns
`org.freedesktop.Notifications` but draws NOTHING (`skip_display` on every
rule); it hands each notification to `strx notifications push` through its `script`
hook, which forwards it over aoided's shellbridge socket. **aoided is the
single writer** — dunst runs its scripts asynchronously, so two
notifications arriving together would otherwise race a read-modify-write and
one would be lost. QML only ever READS this file; a click sends a socket
command (`notificationsverdict` / `notificationsdismiss`) and never writes.

Newest LAST. A non-empty `stackTag` replaces the entry holding the same tag
rather than appending, and the ledger is capped at 20 (matching the dunstrc's
`history_length`). `progress` is `-1` for "no value"; `timeoutMs` is `0` for
"never expires" — the QML notifications owns the dismiss clock, because a
notification dunst never displays is never expired by dunst either.

`kind` is `toast` or `summons`. A summons is an agent blocked on a permission
prompt, published by `aoide session permit` rather than by dunst; it carries the
waiting `sessionId` and is drawn with real approve/deny buttons whose verdict
routes back through the shellbridge to `send`, the one gated injection
door. Sender text is DATA on both sides of the seam: carried verbatim, never
parsed as markup or as a command.

```json
{
  "schemaVersion": "0",
  "notifications": [
    { "id": "7", "app": "notify-send", "summary": "…", "body": "…", "icon": "/nix/store/…png",
      "urgency": "critical", "progress": 40, "category": "", "stackTag": "",
      "timeoutMs": 0, "receivedAt": "2026-08-17T12:00:00Z", "kind": "toast", "sessionId": "" }
  ]
}
```

#### Approval doors — who may approve a gated send

`Door::can_approve` (`pkgs/aoide/crates/protocol/src/audit.rs`) is the one
predicate. It is exhaustive over `aoide_protocol::Door`, so a new door has to
be decided there. The taught line a refused approval carries is
`DOOR_CANNOT_APPROVE`.

```
door            reached by                              approves?   a send through it
--------------  --------------------------------------  ----------  ----------------------------------
Cli             `aoide` at a terminal, a local agent    yes         --yes, global switch, parent and
                with a shell                                        sibling rules, pending approve
Daemon          aoided's own dispatch: the conductor,   yes         the same routes as Cli
                the notifications (shellbridge verdict), and
                any same-uid client of the aoided socket
Mcp             `aoide mcp serve --stdio` only          no          the parent and sibling rules,
                                                                    when the server runs under a
                                                                    sealed session; else queued
A2a             `aoide a2a serve`, loopback included    no          queued only; an inbound inject, or
                                                                    a spawn's opening turn, parks
                                                                    whatever its origin, token or
                                                                    signature
```

- A send from a door that cannot approve parks, records its pending entry
  under a source its door derives (§3, `pending.json`), touches no socket,
  and returns the taught line. `approvalRefused: true` marks a parked send
  that asked for `--yes`.
- The MCP door is attested like the CLI. `aoide mcp serve --stdio` dispatches
  in its own process, so the gate walks that process's `/proc` ancestry to a
  session whose seal verifies against the daemon's live public key
  (`real_attested_sender`; an unreachable daemon is an unidentified sender). A
  caller so identified earns the two rules that rest on identity: its session
  is the target's parent, or shares a live parent with the target (opt-out
  `AOIDE_CONDUCT_SIBLING_AUTOGATE`). Either delivers, and the delivered
  payload and the audit line name the attested session, with the `--from` the
  caller typed beside it as a claim. Nothing else on this door delivers:
  `--yes` and `AOIDE_CONDUCT_AUTOGATE` are never read, and a send with no
  sealed ancestor, or to a session the sealed one has no rule for, parks. The
  door still approves nothing. `session pending approve` and `deny`,
  `session permit` and `mail ring` stay refused for an attested caller,
  whatever it asks for, and so does every command that would rewrite an
  existing session's parent (`session start --parent`, `graph link`,
  `session hook`, `conduct`): the parent rule reads that field, so
  each answers `reason: door-cannot-approve`. A new session id still
  registers under a parent.
- The A2A door has no sealed ancestor, because it runs inside aoided, and the
  tier-3 network façade (`modules/dendrites/aoided.nix`) has none either. Every
  send through them parks. There is no separate network door.
- Attestation names who launched the MCP server, not who writes to its stdin.
  A network bridge someone runs inside a conducted terminal lends that
  terminal's rights to its remote callers, so such a bridge belongs outside any
  conducted session.
- An MCP `spawn` is judged the same way. From an attested caller it launches
  with that session as the child's `--parent` (a `--parent` naming any other
  session is refused), and its `--prompt` is the parent's own send to its
  child, which the parent rule delivers. From an unattested caller the whole
  spawn parks, as a `pending.json` entry carrying `spawn` (§3) under the `mcp`
  source, and nothing launches until a human runs `session pending approve`,
  which launches it as that approver's door. The `--id` of such a spawn must be
  plain (at most 128 characters of A-Z a-z 0-9 . _ : -, outside the reserved
  `sub:` namespace) and name no live session, or the spawn is refused
  `reason: "bad-id"` or `"id-in-use"`, for an attested caller too. `approve`
  judges the same id again and refuses `id-in-use` if a live session now holds
  it.
- An MCP `resurrect` is judged the same way, because it launches processes. An
  attested caller revives the sessions it names. From an unattested caller (and
  from the A2A door, which never has a sealed ancestor) `resurrect --project …`
  parks whole as a `pending.json` entry whose `spawn.path` is `["resurrect"]`
  (§3), nothing launches, and `session pending approve` runs it as that
  approver's door. Bare `resurrect`, which reads the working directory's
  manifest and launches its own commands, is refused there with `reason:
  "bare-resurrect-not-held"` and a taught line naming `--project`, since the
  approver would replay it from another directory and see none of what it runs.
- A restore is not a send a caller makes. `resurrect`'s restore typed into a
  revived session rests on the door's `--yes`, so over MCP it parks and reports
  `held-pending`, attested or not.
- `session permit` is refused on a door that cannot approve (`reason:
  "door-cannot-approve"`, taught line `DOOR_CANNOT_APPROVE`). It files no
  summons card, and the refusal is audited. A card is how a human is asked for
  a verdict, so a caller that cannot approve cannot raise one. The card is
  also refused for a session that is not `awaiting` (`reason:
  "not-awaiting"`).
- `mail ring` is refused on a door that cannot approve, before any forward, so
  it types nothing into a reader. The daemon's own rings are unaffected.
- `session pending approve` for an entry whose target is not live yet (no
  conductable record with a socket on disk) is refused with `reason:
  "target-not-live"`, and the entry stays queued. An A2A spawn's opening turn
  can be held before its child registers, so approve again once it does. A
  target with no record is told it is not live (not registered yet, or ended),
  and approve again once it is live, or deny. A target whose record exists but
  cannot be typed into is told it is registered, and approve again
  once it can be typed into, or deny it. A held spawn has no target yet, since
  approving it is what creates one, so it skips that check.
- `session pending approve` for a gone entry is refused with `reason: "gone"`,
  before the take, and the entry stays queued until `deny`. An entry is gone
  when its target's record is `done`, or when no record exists for its target
  four hours after the entry was queued. A held spawn is never gone.
- The MCP door has no generic passthrough. Every command is its own tool,
  and `spawn` and `conduct` take one `command` argument, which is one argv
  element, so an MCP caller cannot express `aoide send --yes` as a child
  process.
- The mail listener (`aoide mail serve`) serves mail deposit, poll and
  binding only. It reaches no send.
- A local agent with a shell still approves through `aoide send --yes` and
  `session pending approve`. The local case is unchanged, and its own design
  comes later.

### `state/stage/pending.json` — **v0**

The held-injection queue: entries `aoide send` writes when its gate doesn't
clear immediate delivery (none of the delivering rules below), and the A2A
door's `message/send` Inject path parks into the same queue, VERBATIM, for every
caller (`crates/server/src/a2a.rs::do_inject`) — one queue, two writers, no
second pending-queue implementation. The gate's delivering rules are `--yes`,
the global switch, parent-of-target, sibling-of-target, and the reciprocal
child-of-target — the last is the daemon's OWN one-line report about a parent's
eidolon child, never a send: it never reaches this file at all, so a child's
progress is never held pending while a stranger's send still is. `--yes` and
the global switch decide only for a send that arrives through a door that can
approve (the table below). The parent and sibling rules decide for those doors
and for an MCP send whose server runs under a sealed session, and on any other
send a door that cannot approve parks whatever it asks for. Read and resolved
by `aoide session pending list/approve/deny`: `list` enumerates every entry (a
malformed one — a stale hand-edited line — surfaces as `"state": "malformed"`
rather than failing the read), giving each well-formed entry `pending`, `gone`
when its target can never take it (see the `approve` bullet above), or
`expired` once it is seven days past its `queuedAt`, or at once when its
`queuedAt` is empty or does not parse; each carries `expires` (`queuedAt` plus
seven days, or null). `approve` re-drives the entry through the SAME
gated injection door with `--yes`, in-process, and only on a door that can
approve (the table below); `deny` only on a door that can approve (the same
table). Either resolution
REMOVES the entry from this file — the record of what happened is the audit log
(`session.pending.approve` / `.deny`), not a persisted "resolved" archive. An
entry carries no id of its own; `list`'s `id` is its array position, which
shifts on the next resolve. The optional `from` field is the entry's source: the
only identity an approver is shown, and the key the cap below counts. The door
the send arrived through derives it, and a door a remote caller can reach never
reads it off what the caller typed. The A2A door records `node:<name>` for a
caller that proved the node and `addr:<address>` for every other caller (§6).
The MCP door records `mcp:<session>` for a caller with a kernel-attested session
behind it and `mcp` for every caller with none. The CLI and daemon doors record
the attribution the send resolved (`--from`, else `AOIDE_SESSION_ID`). It is
carried through `approve`'s re-drive so the delivered send still names whoever
queued it, not whoever approved it, and is absent (never a parse failure) on an
entry written before this field existed or one that names no source. The
optional `claimed` field holds the label an MCP caller typed as `--from`,
cleaned to one line with every control and bidi character gone. It is a claim,
kept apart: it keys nothing, `list` shows it under that name (`claims "…"`), and
approval never delivers it. The spellings a door derives are its alone. A
`--from` of `node:…`, `addr:…`, `mcp` or `mcp:…` on any other door is refused
before anything is queued, with `reason: "reserved-from"` and a taught line, and
audited as `refused`; the refusal sits where an entry is created, so approval
still re-drives an entry with the source it was queued under. The audit line of
a send names that source as `from` and an MCP caller's label as `claims`, never
the label as the sender. The optional `spawn` field, `{ "path": ["spawn"],
"args": […], "flags": {…} }`, makes the entry a held launch instead of a held
send: the command (`spawn`, or `resurrect` from a caller that could not be
attested; an absent `path` is `spawn`), argv and flags the launch will run with,
`sessionId` being the id its child will register under, and for a resurrect
the label `resurrect:<project>` (the revived sessions mint their own ids), and
`text` the command line an approver is shown. `list`
renders it as that whole command, `approve` launches it as the approver's door
rather than typing into a target, and `deny` drops it with nothing launched. An
entry whose `spawn` does not parse, or names a `path` other than `spawn` or
`resurrect`, is `"state": "malformed"` and is never read as a send. The queued
`submit:true` flag means only "submit the line" — the concrete keystroke (`\n`,
or `\r` for kimi) is resolved at DELIVERY time from the target session's own
agent profile, never memoized at queue time. `list`'s HUMAN line renders both
the target and `from` through the canonical display grammar (petnames plan P3 —
`<host>/<role>/<petname> (…<tail4>)`, terse petname+tail for `from`); the JSON
fields `data.pending[].sessionId`/`.from` stay the entry's raw canonical ids,
verbatim, always; `.claimed` is the stored label, cleaned once more. What a
human reads is what replays: the HUMAN line, and every other view of an entry
(the conductor's PENDING rows included), spells each character a terminal would
act on as a visible escape (`\n`, `\x1b`, `\u{202e}`), never stripping one and
never printing one, and doubles a backslash so a spelled escape cannot be taken
for text. `.text` stays as it replays and, for a held spawn, is its whole
command line.

The queue holds at most `PENDING_CAP_PER_SOURCE` (32) entries per source, where
the source is the entry's `from`, a held spawn counting against the `mcp` bucket
with the sends that share it; every entry with no `from` counts as one more
source (`crates/conduct/src/graph/send.rs::record_pending`). Because the door
derives the source, a caller cannot rotate it to dodge the cap, and cannot name
another source to fill that source's bucket. The count and the
append run under one stage lock, so two senders racing for the last slot cannot
both take it. A send past the cap is refused with `reason: "pending-full"`,
`from` and `cap` in its data, and audited as `refused`. Nothing already queued
is touched, and every other source still queues. The cap holds on every door,
the CLI's included. One entry is bounded too: `record_pending` refuses an entry
that serializes past `PENDING_ENTRY_MAX_BYTES` (64 KiB), a spawn's argv and
flags counting with a send's text, with `reason: "pending-too-large"`, `bytes`
and `maxBytes` in its data, audited as `refused` by the head of its text alone.
The file as a whole is bounded too: `PENDING_FILE_MAX_BYTES` (8 MiB) measured on
the stored, pretty-printed form `write_stage` writes, refused with `reason:
"pending-file-full"` and the same audit. A full file answers the A2A door as a
full queue (§6).
The A2A door's own answer to a full source is in §6 ("This door parks every
send").

A held entry expires seven days after its `queuedAt`, read off the stamp each
time and never stored. `record_pending` drops every expired entry under the
same stage lock before it counts a source's cap or the file bound, and writes
one `session.pending.evict` audit line per entry it drops (`status:
"evicted"`, the head of its text as `untrusted_data`), whichever door queued
the hold, to the audit log that queuing call writes to; a failed append is not
retried. A queue at its file bound therefore takes a new hold again once an
expired entry is evicted. `approve` refuses an expired entry with `reason:
"expired"`, before anything is taken or launched; `deny` removes it. A gone
entry is refused the same way with `reason: "gone"`, and eviction leaves it
alone: it stays queued until it is denied or reaches its seven days.

Approval does not re-decide what the hold decided. `approve` takes the entry it
read, under the stage lock, only when the entry's content still matches the
`fingerprint` `list` prints, passed as `--expect <fingerprint>`. The flag is
declared on `session pending approve` and `deny`, and both require it: the
conductor's rows and its held-spawn confirm pass it on every approve and deny. A
bare index is refused before the take with `reason: "expect-required"`, and the
refusal prints the entry it names (state, target, sender, age, the head of its
text) and the command that names it by fingerprint. A wrong fingerprint takes
nothing, and a blank one is refused with `reason: "expect-empty"`. The entry
must also still pass the shape check a hold applies
(`PendingSpawn::is_known`: a plain `--id` outside `sub:`, no `--parent`, a
`resurrect` with a `--project`); one that does not is malformed and stays where
it is. A held resurrect stores the plan it showed in `spawn.shown`, one line per
candidate with the restore it would type. Approval launches that selection and
refuses, before the entry leaves the queue, when the ledger now yields a
different one. A held spawn's `cwd` and a relative argv[0] are recorded absolute
at hold time, and an `@file` instructions body is copied into the entry, so the
approver's own directory cannot change what runs. `--instructions -` is refused
at hold time, since it would read the approver's stdin. A bare argv[0] (no `/`)
still resolves through the approver's `PATH` at launch; that is the one input a
hold does not pin. A held resurrect that revives nothing is not a success:
approval answers `launched: false`, `reason: "nothing-revived"`, with each
candidate's `failed[].reason`, and the entry is gone, because approval consumes
it.

```json
{
  "schemaVersion": "0",
  "pending": [
    { "sessionId": "conduct-6364-1786576226", "text": "/compact keep only operational records", "submit": true, "queuedAt": "2026-08-13T14:01:10Z", "from": "conduct-1122-1786570000" },
    { "sessionId": "conduct-6364-1786576226", "text": "run the tests", "submit": true, "queuedAt": "2026-08-13T14:02:31Z", "from": "mcp:conduct-1122-1786570000", "claimed": "orchestrator" },
    { "sessionId": "spawn-held", "text": "aoide spawn --id spawn-held -- ./agent.sh", "submit": false, "queuedAt": "2026-08-13T14:03:02Z", "from": "mcp", "spawn": { "path": ["spawn"], "args": ["./agent.sh"], "flags": { "id": "spawn-held" } } }
  ]
}
```

`send`'s delivered payload carries the same attribution: when a sender
resolves and the text names the node (see `names_the_node` — a bare keystroke
answer like a permission-verdict digit never does), the payload is prefixed
`from <sender>: ` on its first line only, so the receiving agent can see who
sent it — attribution, not authentication; both `--from` and
`AOIDE_SESSION_ID` are ordinary same-user process state, spoofable by
anyone who can already write to the target's control socket.

### `state/stage/asks.json` — **v0**

The open asks of the `eidolon web` doors, pulled by aoided's puller
(`crates/conduct/src/graph/asks.rs`). Written under the stage
lock, mode 0600, atomic rename. The puller writes it; `ask answer` writes it too (a
204 or a 409 drops the entry). Read by `aoide ask list` and `ask answer`.
The file is `{"written": <unix seconds>, "asks": [...]}`; each entry is:

- `sessionId` (string): the session whose record names the door's log.
- `port` (integer): the door's port. The file keeps no token and no address.
- `askId` (integer): the door's own counter. It repeats across door restarts,
  so the key is `sessionId` + `port` + the door's hello, and `tokenDigest` is the
  hello's identity: the sha256 (hex) of the door's token bytes as the puller read
  them when it opened the stream. `ask answer` refuses unless the token its own
  pin reads hashes to the same digest.
- `tokenDigest` (string): that digest. The token itself is never stored.
- `ask` (object): the ask as the door's frame gave it. Untrusted agent text;
  readers show it in `aoide_protocol::untrusted`'s visible form, every
  character it would hide spelled as an escape, never removed.
- `firstSeen` (integer, unix seconds): when the puller first saw the ask.

An entry leaves when its door settles it, when the door goes, or when a new
hello arrives on that port. A hello clears only the entries of its own door.

The file has no cap on its entries. A door is a process of the same user, so a
flood of asks from one is an accepted residual.

### `state/stage/jobs.json` — **v0**

The record of the local jobs `aoide job add` writes and `aoide job remove`
drops. It is `{ "jobs": [ … ] }`, and each job is one object:

- `name` — `[a-z0-9-]{1,48}`, unique. It names the unit files. A record that
  holds any other name, or one name twice, is unreadable: `add`, `remove`,
  `list` and an unnamed `runs` refuse it with `the job record cannot be read`,
  and write nothing.
- `calendar` — the `OnCalendar=` text that `systemd-analyze calendar` accepted.
- `argv` — the absolute program path, then its arguments, verbatim.
- `cwd` — an absolute directory, or `null` when no `--cwd` was given.
- `timerSha256`, `serviceSha256` — the hex digest of each unit file as written.
- `addedAt` — ISO-8601 UTC. `addedBy` — the door the add came through (`cli`
  or `daemon`).

The unit files live in `$XDG_CONFIG_HOME/systemd/user/` (default
`~/.config/systemd/user/`), as `aoide-job-<name>.timer` and
`aoide-job-<name>.service`. The timer's `Unit=` names the service, and there is
no `Persistent=`. The service is `Type=oneshot`, with `WorkingDirectory=` only
when a `cwd` was given, `Environment="AOIDE_ROOT=<root>"`, and `ExecStart=`
running the recorded argv. Each word is double-quoted and escaped the way the
unit format reads it; the golden test in `graph/job.rs` pins the exact bytes.
Nothing is looked up on PATH except `systemctl`, `journalctl` and
`systemd-analyze`.

`add` runs the probe (`systemctl --user show --property=Version`) and checks the
calendar before it takes the stage lock. An `--on` that starts with `-`, or
holds `%` or `\`, is a usage error, refused before the probe. If
`systemd-analyze` gives no answer, `add` refuses as failed, not as a usage
error, and writes nothing. Under the lock, `add` writes both units atomically,
records their digests, runs `daemon-reload`, and runs `enable --now` on the
timer. If systemd refuses after the record is written, the job stays recorded,
and `remove` clears it. `remove` runs the same probe before the lock. Under the
lock it deletes each unit that still hashes to the record: it runs `disable
--now` on the timer first, when that file is aoide's, deletes the units, runs
`daemon-reload`, and drops the record. A unit already gone is skipped and named
in the outcome. When the timer is gone, the outcome also prints `systemctl
--user stop aoide-job-<name>.timer`, which aoide never runs itself. A unit that
was edited, or is a link, makes `remove` refuse and delete nothing; the outcome
then prints the lines that remove them by hand.

Every `systemctl`, `journalctl` and `systemd-analyze` call answers within 10 s,
plus up to 2 s while its pipes drain. A call that outlives its 10 s is killed
and reaped. For a child that can be killed, a wedged user manager stalls a stage
writer for about 24 s at most, since `add` and `remove` each make at most two
calls under the lock. A child the kernel holds in uninterruptible sleep is never
reaped, and its call waits with it; under the lock, the stage lock stays held
until the child leaves that state. A call that gives no answer is never read as
a no: `add` and `remove` refuse, `list` reads `unknown` and ends the asking, and
`runs` lists the job under `unread` and ends its reads, or refuses when a name
was asked for or no call answered. Only a call that gives no answer ends `runs`'
reads or `list`'s asking. A tool that answers or fails slowly on every call
costs each call its own bound, with no total budget.

`list` gives each job one status. The first of `missing` (a unit is gone),
`changed` (a unit's bytes differ from the record) and `stale` (argv0 is gone or
not executable) that holds decides it. Otherwise the timer's state is read with
`systemctl --user show --property=ActiveState --value <timer>`: `ok` when it
answers `active`, `inactive` when it answers `inactive` or `failed`, and
`unknown` for any other answer or a non-zero exit. A read that gives no answer
is `unknown` and ends the asking: `list` makes no further state read, and each
later job that reaches that step is `unknown`. It adds `foreign` for each
`aoide-job-*` unit that no record names. Jobs fire only while the user manager
runs, and aoide never enables linger.

`runs` reads the user journal one job at a time. With a name it makes one call:
`journalctl --user _SYSTEMD_USER_UNIT=aoide-job-<name>.service -o json
--output-fields=MESSAGE,_SYSTEMD_USER_UNIT --all --no-pager -n 200`. Without a
name it makes that same call for each recorded job, in name order, until a call
gives no answer. When no job is recorded it makes none, and answers
`no local jobs`. Each call's window is that one job's own unit, its newest 200
entries, so no other job's rows can use it up. `--all` keeps a field over 4096
bytes whole, since journalctl otherwise prints it as null. An answer past the 4
MiB read ceiling is discarded, so its call gives no answer. An entry is a row
when its MESSAGE is one JSON object with a known `status` (`completed`,
`parked`, `failed` or `refused`) and its own `_SYSTEMD_USER_UNIT` is
`aoide-job-<job>.service`. A `UNIT` or `USER_UNIT` field that a client sets
names no job. A status line that journald split (longer than its `LineMax`, 48
KiB by default) gives no row. Rows are sorted oldest first by the entry's
`__REALTIME_TIMESTAMP`, and a tie keeps name order. A row carries its job, the
entry's time, and any of `session`, `run`, `report`, `question`, `reason` and
`error` that the object sets. A row is the job's own claim: it is read through
the `journalctl` on PATH, and aoide attests neither that tool nor the claim. A
job's own output shares its unit's 200-entry window, so a run that logs more
than 200 lines after its status line pushes that row out of `runs`. A same-uid
process can start a unit named `aoide-job-<name>.service` and write rows under
that job's name.

Without a name, a call that exits non-zero lists its own job under `unread` as
`{"name": ..., "why": ...}`, and the reads go on. The first call that gives no
answer lists its job under `unread` the same way, and it ends the reads: each
later job is listed under `unread` as `not asked: journalctl did not answer for
<silent job>`, and no further call is made. When no call answered, the verb
refuses with the first failure, as the named form does; a read with some answers
stays ok, with its `unread` rows. With a name, any failure refuses the verb. A
`journalctl` that is not on PATH refuses the verb whenever a call is made. Those
texts are untrusted: `--json` carries them as strings, and the text render shows
them visibly.

### `state/stage/pingback.json` — **v0**

The ping-back's per-child cursor, for its three sources. An
`agent:"eidolon"` child whose trace the reaper tick has examined (P-EIDOLON
slice E5b, `docs/architecture/EIDOLON-TRACE.md`'s "Second slice") has a
`seen`/`silentAt` entry; a local-parented child of any other registered
harness that reports through hooks has a `hook` entry; a local-parented
conducted wrap whose program has neither has a `screen` entry. Each is keyed by
the child's own native session id (the eidolon presence id, verbatim — the
same id `sessions.json` carries); a child belongs to exactly one source, so an
entry carries one half.

```json
{
  "user-0001": { "seen": "131", "silentAt": "120" },
  "user-0002": { "seen": "40" },
  "6fdc5334-4396-49ec-9208-22345802864d":
    { "hook": { "phase": "working", "at": "2026-10-07T18:38:30Z", "silent": true } }
}
```

`seen` is the last trace record id examined — delivered or merely passed
over — and `silentAt` (absent until a silence line has been sent) is the
record id that line was sent for; any new record re-arms it by removing the
key. Both are opaque record ids, rendered as strings exactly as the trace's
own `#<id>` is (the journal writes numbers; nothing promises it stays one).
`seen` is also what a poll hands the door's own `--after` — the same id in the
same role — while the door's cursor (process memory inside the protocol
reader) stays an output bound: it is dropped whenever the journal behind it
cannot be identified, and it is never a delivery authority.
This file is written ONLY by `graph/pingback.rs`, and only inside the
resident daemon: it is read, decided over and rewritten (atomically,
temp-then-rename) inside one short `state/stage/.stage.lock` section BEFORE
the delivery — so a line is delivered at most once, and a crash between the
claim and the write loses a line rather than duplicating one. A child whose
eidolon record leaves the roster drops out of this file on the same pass.
There is no command that reads or edits it: it is a cursor, not a queue.

**`hook` — additive in v0.** A hook-source child's entry is
`{ "phase", "at", "silent"?, "died"?, "route"? }`. `phase` is the canonical
phase (`canonical_state`) of the child's `hooks.json` record last examined, so a
recorded death reads `done`; `at` is its `updatedAt` verbatim. `silent`
(absent while false) latches the 12-minute silence line for that `at`. `died`
(absent while false) latches that a death was said for that `at`, by the
record's fact or by the gone path. A hook event is a `phase` or `at` that
differs from the cursor's, and clears both latches. `route` —
`{ "host", "to", "tag", "last", "harness"? }` — is the edge last resolved while
the child was live: the host wrap whose seal carried it, the spawner it is said
to, the rendered `[<agent> <petname>]` tag, the tool in flight (`"working"`
when there is none), and `harness` — `{ "pid", "start" }`, the harness process
as the sighting found it alive, its pid and its `/proc` start time. `harness`
is absent when the harness was not alive.

**The decision, for a child the tick gathers this pass** (tracked, with a
`hooks.json` record, and a route that verifies now):

- its recorded death — a `done` record with `death`, stamped under 24 hours
  ago and no more than a minute ahead of the clock — is said whatever phase the
  cursor last saw, and no latch gates it. The
  line carries the fact's status (`(exit N)`, `(signal N)` or `(timeout)`) when
  it names one, and the fact's tool (else the session's last `activity`,
  `working` when none). A fact whose `outcome` is `end` is said as
  `ended mid-turn · last: <tool>` instead, with no status;
- the first examination of a child (no `hook` yet) is a BASELINE: it claims
  nothing, except a recorded death under 24 hours old, which is said;
- `awaiting` is claimed on ENTERING that phase (a restamp of it is not another
  entry). `settled` is claimed when the cursor last held `working` or `awaiting`
  and the record now reads `stopped` or `idle` (the later `stopped`→`idle` decay
  says nothing). `silent` is claimed when the record reads `working` and its `at`
  is at least 12 minutes and under 24 hours old, once per `at`;
- there is no inferred death here. A dead harness under a sealed, live host is
  not a death yet: the host records it, or the host dies and the gone path
  judges the child. A `done` phase with no `death` is a session ending through
  its own hook and claims nothing. `hooks.json` carries no reason for a state,
  so the `awaiting` line has none.

**Write order.** The claim runs inside one stage-lock section. It decides, then
writes the cursor (atomically, temp-then-rename), then clears from `hooks.json`
the facts it said. A cursor write that fails delivers nothing; a clear that
fails delivers nothing either, and the fact is said again on a later pass.
Lines are delivered after the lock is released. Because a said fact is cleared
from its record, deleting `pingback.json` after a death went out cannot repeat
it.

**Held.** A recorded death under 24 hours old (and no more than a minute dated
ahead of the clock) is held while it has someone to be said to: its fact names a
`spawner`, or the cursor caches a route for it. A held record is spared by the
reaper, the superseded-tombstone pass, the orphan sweep, `session prune`, and
the session-start eviction (which skips it, rather than rewrite its record). A
record with neither has no line to wait for, and is not held. Neither is checked
against a seal here, since every caller holds the stage lock and no daemon key:
a death whose recipient never verifies is held until its stamp is 24 hours old,
and is then pruned unsaid.

**The gone path.** An entry whose child the tick did not gather this pass, and
a recorded death no entry holds yet (its wrap ended before any tick saw the
child), is judged from its cached route and from what the tick reads (the
roster, `hooks.json`, the seals), in this order:

- its record is on the roster with its pid alive: kept while the child is
  tracked, dropped once it is not. A live child that only lost its edge is
  never said of;
- no `hooks.json` record: dropped silently. An absent record cannot show an
  open turn, so a clean end, or a record pruned under a live harness, is not a
  death;
- the stamp is a day old or more, or dated more than a minute ahead of the
  clock, or there is no fact and the entry is latched `died`, or its cursor
  phase or its record's phase is not `working` or `awaiting`: dropped silently;
- no cached route: a recorded death is said over the `spawner` its fact names
  instead, with the child's own record giving the host wrap and the tag; with
  no spawner, or no record, dropped silently;
- no fact, and the cached route's `harness` still runs under its recorded
  `start` (an orphan): kept, and nothing is said while that harness lives;
- no fact, and the route's host wrap is not gone (its record is on the roster
  with its pid alive): kept, whether its seal verifies or not. A live host
  records the death itself when its own child ends, so nothing is inferred
  while it runs;
- otherwise the route must be distinct (child, spawner and host are three
  sessions), its spawner must verify at the claim (inside the stage lock), and
  its host wrap must be gone (absent, or its pid dead) or still verify. Then the
  child is said of as `died mid-turn` over `route`, with the fact's status and
  tool when a fact is recorded (`ended mid-turn`, with no status, for an `end`
  fact), and with no status when it is inferred. A host that is still up but no
  longer verifies keeps a recorded death's entry instead.

A `done` host whose pid still runs is judged by its seal, like any live host.

**A burst of deaths.** One pass puts at most three death lines (`died mid-turn`
or `ended mid-turn`) to one spawner from the children of one host wrap. The rest
are counted into a single line, `and <n> more ended or died mid-turn`, and every
fact is still cleared as said. A wrap that hosted many children, ghosts minted
through the hook door included, cannot flood its spawner with one line each.

The line goes to the child's SPAWNER, never to its `parentSessionId` (a hook
child's own host wrap). Over a live edge the host wrap must be a conducted
wrap whose pid is in the child's `hookAncestry` and whose daemon seal verifies
against the live daemon key; the spawner is its `parentSessionId` only while
that equals its `attestedSpawner` (§ `sessions.json`), and a conducted spawner
is sealed too. A seal re-derives the pid's start time, so a pid reused by
another process after its wrap died, or a pid hand-edited into
`sessions.json`, fails it, and an unreachable daemon fails every check closed.
A `route` is written only while both wraps it names verify, the same test a
live edge passes. On the gone path the spawner is checked at the claim, inside
the stage lock;
the host wrap need not, once it is gone, because a conducted wrap's program IS
its harness and its seal fails when it exits. A host that is still up but no
longer verifies keeps the entry instead of the line.

**Trust model.** This file is unsealed data. The hook source reads a cursor's
route, tag, tool and harness back as facts, so a same-uid writer can:

- **fabricate** an entry about a child id that never existed, with a route to
  any sealed, receptive session the writer chooses; the line is delivered to
  that session. This is the same reach `aoide send --yes` already gives any
  same-uid caller;
- **suppress** a genuine death, two ways: by writing `route.harness` as a
  process the writer knows is alive, under the start time it reads for that
  process (pid 1 always runs and its start time is readable, so the entry is
  kept as an orphan until its record is a day old, then dropped silently); or by
  deleting a recorded `death` fact, or the record, before the tick reads it.
  Both are the same class as editing the cursor's latches;
- **fabricate a death** by writing a child's `hooks.json` record as `phase:
  "done"` with a `death` fact: it is said as a death on the child's route, or
  to the `spawner` the fact names once that session verifies, the same reach as
  a fabricated cursor entry. A `session phase` to any phase but `done` cannot
  write a fact. A `done` phase is `aoide session end` (§ `sessions.json`), which
  writes an `end` fact only when its attested caller is the child's own harness
  or runs under it, and only to the spawner the child's own edge names. The live harness anchors the chain that
  edge is read through: no hook from outside it re-homes the record's chain or
  parent first, and no `session end` or `session phase` from outside makes the
  record `done`, so it cannot be pruned and registered anew (§ `sessions.json`).
  `session start --window`, `--parent` and `graph link` cannot move a live
  record's window or parent from outside its harness, and a route needs the
  host wrap's pid in the chain. So besides a file edit, only a process the
  child's harness itself runs can produce one while that harness lives, and
  that process can equally end the child's turn. After the harness has exited,
  or the session has ended, a new chain may adopt the id, and the line it can
  then cause says that a session already over ended with its turn open. A
  forged per-turn hook can still bind a window onto a windowless record that no
  live harness anchors, which moves no fact. This is the same class as editing the
  `hooks.json` phase itself;
- **redirect** a live child's lines. On the live path the recipient is read
  through the host's `parentSessionId` and `attestedSpawner`, which live in
  `sessions.json` and are not under the seal (the seal covers the wrap's own
  pid and start time, not its spawner edge). A same-uid edit of those two
  fields moves the line to another session.

**Session identity, same-uid residuals.** The anchor (§ `sessions.json`)
closes a stranger's move of a live record, and nothing else. Still open, each
a same-uid class awaiting design B, in which the daemon owns session identity:

- a done id is squattable. After a `/clear`, the old id is `done` and free, so
  one forged `SessionStart` and one forged `UserPromptSubmit` hold it against
  the owner's `claude --resume` (the release of a `done` anchor is what lets a
  legitimate resume adopt the id);
- a process the victim spawned counts as its harness. A descendant of the
  harness, such as a Bash-tool child or a sub-claude, is inside the caller's
  chain, so it ends the session in full, with an `end` fact to its spawner while
  the harness lives, or re-homes it after the harness has exited;
- liveness is read in the caller's own pid namespace. A namespaced caller
  cannot see the harness and reads it dead, so its local-path end is plain;
- the pid fill on a chainless record. A per-turn hook fills a pid-less,
  chainless record with an ancestor pid of its own, which then reads as the
  harness;
- the wrap-end ordering. A wrap whose shell exited while its orphaned harness
  lives is refused its own end, so the record reads `working` until the
  harness exits: a missing line, never a false one.

Closed by the anchor: a stranger's `session end`, `session phase --phase done`
and SessionEnd hook are refused and write nothing while the harness lives,
including a daemon-routed end with no stamped peer (fail-closed); a stranger's
`session start` moves no window or parent of a live record, `graph link`
re-parents none, and a per-turn bind onto an anchored record is refused; and
the reaper neither window-, orphan- nor staleness-judges a record whose stored
chain names a live harness. The residual classes above are the ones a same-uid process
still reaches without the daemon.

Nothing in the hook source hardens the file itself; the lane accepts these as
the same-uid boundary. The designed fix is stance B: the seal covers the
spawner, so an edge is verified rather than read. It is designed on the
`design/session-identity-b` branch.

A child whose route does not verify when its death is owed keeps its entry
while the death is recent (under 24 hours old), so a later tick that verifies
it still says it; past that the entry is dropped. A child that never had a
recipient has no entry. A reader that does not know `hook` ignores it.

**`screen` — additive in v0.** A screen-source child's entry is
`{ "screen": "<question>" }`: the `question` (§ `sessions.json`) last
announced for it. There is no baseline — the wrap publishes only once its line
has stood for 3 seconds, so the first examination may already find a question,
and that is news. A question that differs from the cursor's is a new episode and
is claimed (`[<agent> <petname>] asking: "<question>"`, the question cleaned and
quoted again as eidolon's `asking:` line is); the same question is not claimed
again; a record that no longer holds a question while `awaiting` clears the
key, so a later ask is claimed. The limit: a question that is answered and asked
again with the same text between two passes is one continuous question to the
cursor, and its return is not claimed; there is no episode counter. A question
that carries `needsSudo` is never
claimed: it is the human's password, and the record shows only its lock badge. The child IS the wrap, with no hook session
under it: its own pid must carry a verifying daemon seal, and the line goes to
its `attestedSpawner` resolved by the same climb the `hook` source uses — a
wrap no spawner attested (a terminal the User opened) has nobody to tell and no
entry. A question with no recipient yet keeps its cursor unclaimed and is heard
on the pass that finds one. A reader that does not know `screen` ignores it.

### `state/stage/remote-children.json` — **v0**

The caller-side half of `remoteParent` (above): the children THIS node
spawned on OTHER nodes over their A2A door. The child's own node records who
its parent is on the child's record; this file records, on the parent's own
node, which children that parent asked for — and carries the ping-back pull
cursor each of them is up to.

```json
{
  "schemaVersion": "0",
  "children": [
    { "parentSessionId": "conduct-17991-1790312541", "node": "sakaki",
      "key": "<ed25519 pubkey hex>", "sessionId": "a2a-4411-1790",
      "spawnedAt": "2026-09-25T04:00:00Z", "linesAfter": 0, "drained": false }
  ]
}
```

`parentSessionId` is this node's OWN local parent — the session that asked
for the spawn — so the child stays attributable after a restart; `key`
(identity) and `sessionId` name the child, and `node` is only the display
label known at spawn time. An entry is keyed by the child's identity
`(key, sessionId)`, and an append for a child already present is a no-op, so
a re-acked spawn never doubles a row. `linesAfter` is the remote ping-back
cursor: the highest event `seq` already delivered to `parentSessionId`. It
only ever moves forward — a replayed pull can never rewind it — which makes
the delivery at-most-once in the same direction `pingback.json`'s own cursor
holds: a crash between the two loses a line, never duplicates one.
`drained` is the row's one-way latch: the parent has drained the child's
`Exited`, so the pull stops asking about it — a ring is never pruned and a
child that has left this node's roster never pushes again, so without the
latch every later tick would ask a far node about a session with nothing left
to say. It is `false` until set and nothing ever clears it; like every other
`false` flag in this tree it is omitted when false, so a row written before
the field existed is byte-identical to one written today. Both fields are
written only by `aoide-conduct`'s `pingback_pull`: the cursor through
`claim_lines_after`, which reads the stored value and advances it in ONE
`with_stage_lock` section and hands back the cursor the caller may deliver
from — so two overlapping passes (the daemon's loop and a `session reap`
re-entering through a connection thread) cannot each hand over the same events
— and the latch after the line, from `mark_drained`. A failed claim delivers
nothing, and a pull resolves the far node by `key` alone — never by `node`, so
a rename cannot break a pull and a re-pair cannot silently dial a node the
child does not live on.

Written only through `aoide_storage::remote_children`, inside one short
`state/stage/.stage.lock` section and atomically (temp-then-rename); a missing
or corrupt file reads as empty. Like `remoteParent` it is attribution, never a
grant: a same-uid process can write it, and the door gates only on the key
comparison it makes itself against the verifying node. A row's own half of the
link is the `parentSessionId` it names, so rows LEAVE with the parent that leaves
the roster — `conduct`'s `drop_remote_child_rows` retains the ledger against the
removed ids, and BOTH roster-exit paths call it once their own `sessions.json`
write has landed (the reaper's `reap_inner`, for its automatic pass and for the
superseded tombstones it drops through `drop_sessions` directly, and
`session prune`'s explicit sweep). Committing the roster first is the point: a
stage write that fails leaves the ledger untouched rather than a live parent with
its rows already gone. A row whose parent still lives is untouched, and a row
whose far child died is never reconciled — nothing on the child's side reports
the death, so `↓ n remote` and the entry persist until the parent leaves.

### `state/stage/pingback-remote.json` — **v0**

The remote ping-back ring (P-RSA S8, `docs/architecture/EIDOLON-TRACE.md`'s
"Second slice"): what a child whose parent sits on ANOTHER node has published
for that parent to pull. It is the sibling of `remote-children.json`'s
`linesAfter` cursor — that one is the parent-side "how far have I read", this
one is the child-side "what is there to read" — and it exists because the
events may not be pushed and may not be mailed (CONTRACTS.md §6,
`aoide/linesAfter`).

```json
{
  "schemaVersion": "0",
  "children": {
    "a2a-4411-1790": {
      "last": 3,
      "key": "<ed25519 pubkey hex, the parent's node>",
      "at": 1790313000,
      "events": [
        { "seq": 2, "event": { "settled": { "stop": "end_turn", "calls": 1, "mins": 56,
                                            "say": "read the slot catalog", "errors": 0 } } },
        { "seq": 3, "event": { "exited": { "code": 7, "outcome": "exit" } } }
      ]
    }
  }
}
```

Keyed by the CHILD's own session id — the id its node knows it by, and the
`tasks/get` id its parent pulls with. `seq` is per child, starts at 1, and
only ever climbs; the ring retains at most 16 events per child (the cap is
also the wire bound, so a read never promises what was already dropped) and a
push past it drops the OLDEST. `last` is the highest `seq` ever pushed for
that child, which is what lets a parent whose cursor fell off the retained
window resynchronize instead of re-reading an empty answer forever.

`key` is the parent's node key — the same string this node stamped on the
child's `remoteParent` when it admitted the spawn — written on the child's
FIRST event and never replaced. It is the ring's own gate input, and it is
here because the ring OUTLIVES the record: the door's history arm compares the
caller's verifying key against this, and against the record only as a
fallback, so the parent can still read its child's last events once the record
is pruned (CONTRACTS.md §6). `at` is the unix second the ring last took an
event — its retention clock. A ring whose child's record is gone is kept for a
week and then dropped by the child-side pass
(`aoide_storage::pingback_remote::retain_rings`), because a ring is rewritten
whole on every spool and an unbounded set of dead children would cost every
live event a rewrite proportional to their number. A ring for a child still on
the roster is never a candidate, and neither is one that keeps taking events.

`event` is the reaper's own closed event vocabulary, written by
`aoide-conduct`'s `PingEvent` and OPAQUE here — a queue that parsed its own
payload would be a second definition of the event. Every string in it is
already cleaned by the sender (control characters and every unsafe invisible
mark stripped, clipped to 80 with `…`), and a reader re-cleans and re-clamps
every field it re-renders rather than trusting another node's sanitizing. The
events are claimed by the same at-most-once cursor as `pingback.json` and
written after it: a crash between the two loses an event rather than
duplicating one, the direction the whole lane loses in.

Written only through `aoide_storage::pingback_remote`, inside one short
`state/stage/.stage.lock` section and atomically (temp-then-rename); a missing
or corrupt file reads as empty. Like `remote-children.json` it is attribution,
never a grant: the door that serves it gates the read on the caller's own key
against the ring's `key` (CONTRACTS.md §6).
There is no command that edits it.

### `state/stage/mesh.json` — **v0**

The widget-shaped sibling of `aoide node list`'s roster (P-14 M2): staged
ONLY by `aoide node list --mesh`, atomically (`aoide_storage::stage::
write_stage`, write-temp-then-rename), never by bare `node list` — one
writer, one file, so a widget `FileView`s it the same way `aoide usage`
reads `state/usage.json`. `--mesh` skips the discovery sweep entirely
(candidates are absent BY CONSTRUCTION, `advertising` reads `false`
throughout — never a filtered-down sweep result) and reuses the SAME
roster core `node list` itself probes off (`who.rs`, one prober):
`nodes[]` holds the local row first, then every registered node in
registry order, each `{mark, name, isLocal, paired, verified,
advertising, presence, addr, lastSeen, liveSessions, cachedSessions,
sessions[]}` — the `liveSessions`/`cachedSessions` pair (per row, and
again as document totals `data.liveSessions`/`data.cachedSessions`) is
the only new tally: `liveSessions` counts `online`/`stale` sessions
only, `cachedSessions` counts every session that survived the shared
`presence != "done"` filter but isn't live (`last-seen`/`unknown`) — a
`done` session is already gone from `sessions[]` by the time this fold
runs, same as bare `node list`. Each session entry carries an additive
node-scoped `id` (`"<rowName>/<sessionId>"`, inverting `storage::
addr::resolve` tier 5's `node/<rest>` grammar) beside its bare
`sessionId` (kept verbatim for local action routing), plus `title`/
`model`/`kind`/`parent` when the owning session published them — local
from `sessions.json`'s own `title`/`model`/`kind` fields plus the
resolved parent id, remote from a node's graph document (`title`/
`model`/`role`→`kind`, and the `spawned` edge's `from` minus its
`session:` prefix) — absent stays absent, nothing defaulted or
cross-host-resolved. A cached (offline-host) session's presence is
rewritten through `who.rs::cached_presence` before it ever reaches this
document: `done` alone survives verbatim, everything else becomes
`last-seen` (the cache carries a `fetchedAt`) or `unknown` (it doesn't).
An offline row keeps the existing `(as of <fetchedAt>)` label; a remote
row carries no `pid`/`windowAddress`/`workspace`, same as today. The
message line counts LIVE sessions only. No periodic refresh timer writes
this file (a later phase's job) — it is written exactly once per `--mesh`
invocation.

```json
{
  "schemaVersion": "0",
  "host": "sakaki",
  "generatedAt": "2026-09-12T04:00:00Z",
  "liveSessions": 1,
  "cachedSessions": 2,
  "nodes": [
    { "mark": "●", "name": "sakaki", "isLocal": true, "paired": true,
      "verified": true, "advertising": false, "presence": "online",
      "addr": null, "lastSeen": null, "liveSessions": 1, "cachedSessions": 0,
      "sessions": [ { "id": "sakaki/s1", "sessionId": "s1",
        "label": "sakaki/root/s1", "petname": "quiet-birch", "agent": "claude",
        "state": "working", "presence": "online", "cwd": "/home/khoa/Aoide",
        "title": "Fix the mesh gate", "model": "claude-opus-4-5", "kind": "root" } ] },
    { "mark": "○", "name": "chiyo", "isLocal": false, "paired": true,
      "verified": true, "advertising": false, "presence": "unreachable",
      "addr": null, "lastSeen": "2026-09-12T03:58:00Z",
      "liveSessions": 0, "cachedSessions": 2,
      "sessions": [
        { "id": "chiyo/s9", "sessionId": "s9", "label": "chiyo/root/s9",
          "petname": null, "agent": "claude", "state": "idle",
          "presence": "last-seen", "cwd": "/srv/khoa/Aoide" },
        { "id": "chiyo/s10", "sessionId": "s10", "label": "chiyo/child/s10",
          "petname": null, "agent": "claude", "state": "working",
          "presence": "last-seen", "cwd": "/srv/khoa/Aoide", "parent": "s9" }
      ] }
  ]
}
```

### `/stage/grimoire.json` — **v0**

The Grimoire launcher's own usage ledger (`GrimoireLedger.qml`), separate
from every other stage file in this section: it is QML-created, not staged
by `aoided`, and has no CLI command of its own — a fresh install has no
`grimoire.json` until the first launch. Tracks how often each `.desktop`
entry is launched so the Grimoire's frequency chapter ("most commonly
opened") can rank real usage instead of guessing. Rice-agnostic by design:
the ledger is a data seam, not chrome, so launch-frequency history stays
put across a `rice stage`/rice switch rather than moving with the rice.

**The single writer is the QML itself** — `GrimoireLedger.qml` calls
`DesktopEntry.execute()` directly with no `aoided` command in between (the
same no-new-command idiom `launcher.qml` already established) and persists
through a `FileView` with `atomicWrites: true` (write-temp-then-rename, so a
hot-reload or a crash mid-write never reads a torn file). Parsing follows
`ThemeState.qml`'s `FileView` idiom: a guarded try/catch degrades a
missing/garbage file to an empty map rather than throwing. Capped at the
top 200 entries by count so a machine with years of uptime doesn't grow the
file unbounded; pruning only ever drops the coldest tail, never an entry a
chapter/search is about to render.

```json
{
  "schemaVersion": "0",
  "launches": {
    "firefox": { "count": 22, "lastAt": "2026-08-25T04:18:38.610Z" }
  }
}
```

### `/stage/apps.json` — **v0**

The installed desktop apps with their icons already resolved to files, as the
shell's launcher lists them. A surface paints this file instead of parsing
`.desktop` files and icon themes itself (§0's corollary: QML is a render
surface, never an API).

**The single writer is `strx apps publish`**, over `crate::xdg`, the
workspace's one freedesktop key-file reader (`.desktop` files, `index.theme`
files and `gtk-3.0/settings.ini` are the same grammar). The `aoide-apps`
user unit (planned) will run
`strx apps publish --run`, which every 2 s recomputes a
fingerprint of everything the document is built from and rebuilds only when
it changed. Stamped, each by canonical path: every data dir; in it every
`*.desktop` below `applications/` (the file's own canonical target, size,
mtime); `$XDG_CONFIG_HOME/gtk-3.0/settings.ini` (target, size, mtime); every
`<icon base>/<theme>` the icon chain asks for (the configured theme, its
`Inherits`, `hicolor`), present or not (directory mtime), and in each one that
exists its `index.theme` (size, mtime) and every subdir that index lists
(directory mtime, 0 when absent; a file added to a directory bumps it); and
the loose-icon dirs, each icon base dir and each `pixmaps` dir (directory
mtime). Icon files themselves are not stamped. Every path is re-resolved on every tick and nothing holds an inode or a
watch, so a nix profile swap (a new canonical path) is seen. The file is
replaced, atomically (`aoide_storage::fs::atomic_write`), only when the new
document minus `at` differs from the file on disk minus `at`. There is no
stage lock: the file has one writer and is replaced whole.

**Readers.** QML through `bridge.apps` (`AppsState.qml`, planned, phase L5d); agents through
`strx apps list --json`, whose `data` is this exact document, built fresh and
never read back from the file. `strx apps show <id> --json` returns one entry
in the same shape plus `file` (the winning `.desktop`), `listed` (bool) and
`filtered` (null, or one of `not-application`, `no-name`, `no-exec`,
`no-display`, `only-show-in`, `not-show-in`, `try-exec`).

```json
{
  "schemaVersion": "0",
  "at": "2026-10-07T09:00:00Z",
  "theme": "windows10",
  "iconSize": 48,
  "fallbackIcon": "/etc/profiles/per-user/khoa/share/icons/windows10/48x48/mimetypes/application-x-executable.png",
  "entries": [
    { "id": "kitty", "name": "kitty", "genericName": "Terminal emulator",
      "comment": "Fast, feature-rich, GPU based terminal",
      "icon": "/etc/profiles/per-user/khoa/share/icons/windows10/48x48/apps/kitty.png",
      "keywords": ["terminal", "console"], "categories": ["System", "TerminalEmulator"],
      "terminal": false, "startupWMClass": "kitty",
      "actions": [ { "id": "new-os-window", "name": "New OS Window", "icon": null } ] }
  ]
}
```

- `schemaVersion`: always `"0"`. `at`: ISO-8601 UTC of the build, the only field
  write-if-changed ignores.
- `theme`: the icon theme the lookup chain started from — `gtk-icon-theme-name`
  from `$XDG_CONFIG_HOME/gtk-3.0/settings.ini` when some base dir holds that
  theme's `index.theme`, else `hicolor`. The chain is that theme, its
  `Inherits` depth-first (a repeat is skipped), then `hicolor`.
- `iconSize`: always `48`, the nominal size every icon was resolved for, at
  scale 1. `fallbackIcon`: `application-x-executable` resolved through the same
  chain, or `null`; a body paints it for any entry whose `icon` is `null`.
- `entries`: sorted by (`name` lowercased, then `id`). Every entry is listable
  and launchable by id (`strx launch <id>`, planned, phase L5b). All keys are
  always present.
  - `id`: the desktop-file id — the path relative to `applications/` with `/`
    turned into `-`, minus `.desktop`. The first data dir wins (`$XDG_DATA_HOME`,
    then `$XDG_DATA_DIRS` in order). Ids may hold spaces and punctuation
    (`Tabletop Simulator`, `osu!`).
  - `name`, `genericName`, `comment`, `keywords`, action `name`: localized from
    the first set of `LC_ALL`, `LC_MESSAGES`, `LANG`, in the spec's match order
    (`lang_COUNTRY@MODIFIER`, `lang_COUNTRY`, `lang@MODIFIER`, `lang`, then the
    plain key). `genericName` and `comment` are `null` when absent; `keywords`
    and `categories` are `[]`.
  - `icon`: the absolute path of an existing regular `.png`, `.svg` or `.xpm`
    file, or `null`. Never an icon name.
  - `terminal`: `Terminal=true`; `strx launch` (planned) opens such an app in a
    conducted terminal. `startupWMClass`: `StartupWMClass` verbatim, or `null`;
    it matches a running window's class to its entry, and the matching is the
    body's job.
  - `actions`: in `Actions=` order; only those whose `[Desktop Action <id>]`
    group exists and holds a `Name` and an `Exec`. Each is `{id, name, icon}`.

**Never present:** `Exec`, `Path`, `TryExec`, the `.desktop` file path,
`NoDisplay` or `Hidden` entries, MIME associations, recents, any ranking. What
runs is decided by `strx launch <id>` (planned), never by a field of a file under the
stage tree.

**Every text field is untrusted** (`name`, `genericName`, `comment`, `keywords`,
`startupWMClass`, action names): a body renders it as `Text.PlainText` and never
as a command or markup.

**Listing filter.** The first data dir holding an id wins, and that winning file
alone decides whether the id is listed. The id is dropped when the winning file:

- is unreadable, not UTF-8, over 1 MiB, or has no `[Desktop Entry]` group;
- has `Hidden=true` (the id is deleted even if a later dir also has it);
- has a `Type` other than `Application`, or no `Name`, or no `Exec`;
- has `NoDisplay=true`;
- has `OnlyShowIn` with no match in `XDG_CURRENT_DESKTOP` (an unset
  `XDG_CURRENT_DESKTOP` never matches), or `NotShowIn` with a match;
- has an absolute `TryExec` that is not an executable regular file. A relative
  `TryExec` is never looked up: a user unit's `PATH` is not the session's.

**Icon resolution** (`resolve(name, 48)`):

1. An absolute `Icon` is used only if it is an existing regular file ending in
   `.png`, `.svg` or `.xpm`.
2. An empty name, or a relative name containing `/`, resolves to `null`.
3. Otherwise, for each theme in the chain, over only its scale-1 subdirs: a
   subdir's distance is how far 48 lies outside its range (`Fixed`: `|Size -
   48|`; `Scalable`: outside `MinSize..=MaxSize`; `Threshold`: outside `Size ±
   Threshold`; 0 is an exact match), a `Fixed` size below 48 ranks after every
   `Fixed` size at or above it, and the first file at the least distance wins,
   in `Directories`, then base dir, then `png`, `svg`, `xpm` order. The first
   theme in the chain holding any file for the name decides.
4. If no theme matched, the first `<dir>/<name>.<ext>` over the base dirs, then
   each data dir's `pixmaps/`, then `/usr/share/pixmaps`.

Base dirs are `$HOME/.icons`, then each data dir's `icons/`; a theme's index is
the `index.theme` of the first base dir that has one. `icon-theme.cache` is
never read.

### `/stage/terminals.json` — **v0**

The terminal windows the compositor shows: the desktop's own terminal list,
under the rice runtime root, so a reader sees every terminal whether or not
anything tracks it, and whether or not aoided runs. Core is not told: a
terminal becomes a session only when something tracks it.

**The single writer is the window listener of `strillix shellbridge --run`**
(`pkgs/aoide/crates/strillix/src/hypr/terminals.rs`). It writes the whole file
(write-temp-then-rename) when the list changes, checked on each window event
and each 5 s tick, and again on each reconnect to the compositor. With no
compositor it writes nothing, so the file can still name windows that closed
until the next write.

A row is a window the compositor shows (`mapped`) whose class is a terminal's
(`TERMINAL_CLASSES` in `terminals.rs`, compared lowercased), in the
compositor's client order. `workspace` and `pid` are `null` when the
compositor gives none; `cwd` is read from `/proc/<pid>/cwd`, `""` when it
cannot be. The file names no session: a reader finds the sessions in a
terminal in `state/stage/sessions.json`, as the records whose `windowAddress`
is the row's `address`, compared without case or a `0x` prefix.

```json
{
  "schemaVersion": "0",
  "terminals": [
    {
      "address": "0x55aabbccdd00",
      "class": "kitty",
      "title": "~/src",
      "workspace": 2,
      "pid": 4242,
      "cwd": "/home/user/src"
    }
  ]
}
```

### `/stage/desktop.json` — **v0**

The desktop the compositor shows: its monitors, workspaces and windows, which
of them has focus, which workspaces hold an urgent window, and the keyboard
layout, under the rice runtime root, so a widget reads the desktop from one
file and needs no compositor connection of its own. Core is not told.

**The single writer is the desktop model of `strillix shellbridge --run`**
(`pkgs/aoide/crates/strillix/src/hypr/desktop.rs`), a thread with its own
connection to the compositor's event socket. Each event starts a burst or
joins the one under way. Once the socket has been quiet for 10 ms, and 50 ms
after the burst's first event at the latest, the model asks the request socket
for `ja/clients` (every window, mapped or not), `j/workspaces`, `j/monitors`,
`j/activewindow` and `j/devices`, and writes the whole file
(write-temp-then-rename) when it differs from the one last written. It
rebuilds the same way every 5 s with no event, and at once on the bridge's
`desktoprefresh`, and writes the file on each reconnect even when nothing
changed. A rebuild that cannot read all five
answers writes nothing, and the file keeps what it last held. The writer
connects again 2 s after a dropped socket or a failed connect, and a failed
connect leaves the empty desktop (no monitors, workspaces or windows) in the
file, so a compositor that goes away shows as the empty desktop 2 s later.
With no `HYPRLAND_INSTANCE_SIGNATURE` or no `XDG_RUNTIME_DIR` it puts down
the empty desktop once and stops.

- `focusedMonitor` is the name of the monitor with focus, `""` when none has it.
- `activeWindow` is the window with focus, as its `address` and `title`, and
  `null` when no window has it.
- `keyboardLayout` is the active keymap of the seat's main keyboard, the one
  `j/devices` marks `main`; `""` when there is none.
- `monitors` are in the compositor's order, each with its `name` (what the
  bridge's `focusmonitor` takes), `focused` (true for the monitor with focus)
  and `specialWorkspace` (the `key` of the special workspace it shows, `""`
  when it shows none).
- `workspaces` are the numbered ones by `id`, then the named ones by `key`,
  then the special ones by `key`. `key` is the compositor's address for the
  workspace, what a window's `workspace` holds, and what the bridge's
  `focusworkspace` takes: the number of a numbered workspace (`"4"`), the bare
  name of a named one (`"chat"`), `special:<name>` for a special one, the only
  kind `togglespecial` takes. `id` is the number, `null` for a named or special
  workspace, and `special` is true for a special one. `name` is the name the
  compositor shows, and `monitor` the name of the workspace's monitor, `""`
  when it has none. `active` is true for a workspace a monitor shows, as its
  workspace or its special workspace, and `focused` for the workspace the
  focused monitor shows (never a special one). `urgent` is true while one of
  its `windows` is marked urgent. `persistent` and `layout` are the
  compositor's `ispersistent` and `tiledLayout`. `windows` holds the addresses
  of its windows, in the order of the file's `windows`.
- `windows` are the mapped windows, in the compositor's client order: `address`
  (`0x` and hex digits), `class`, `title`, `workspace` (its workspace's `key`),
  `focusHistoryID` (0 for the window focused last), `at` and `size` (`[x, y]`
  and `[width, height]`), `hidden` and `floating`, each as the compositor
  reports it.

Urgency is known only from the event socket. `urgent>>ADDR` marks a window,
and the mark lasts as long as Hyprland's own hint: it clears when the window
takes focus (`activewindowv2>>ADDR`), stays through an unmap
(`closewindow>>ADDR`; an unmapped window is not in `windows`, so it makes no
workspace urgent until it maps again), and goes with the window. The next
rebuild ties the mark to the window `ja/clients` lists at that address, by its
`stableId`, which no other window of that compositor takes; once that window
is no longer listed the mark goes, even when a new window holds the address. A
new `urgent` event ties the mark afresh. Only events on the model's own
connection count: a mark made while it was not connected is not seen, and one
whose window took focus in that time stays until the window takes focus again
or is gone. `at` and `size` are as of the last rebuild: a window that moved
with no event shows its old place until the next one, 5 s later at the most.

```json
{
  "schemaVersion": "0",
  "focusedMonitor": "DP-1",
  "activeWindow": { "address": "0x55aabbccdd00", "title": "~/src" },
  "keyboardLayout": "English (US)",
  "monitors": [
    { "name": "DP-1", "focused": true, "specialWorkspace": "" }
  ],
  "workspaces": [
    {
      "key": "1",
      "id": 1,
      "name": "1",
      "special": false,
      "monitor": "DP-1",
      "active": true,
      "focused": true,
      "urgent": false,
      "persistent": false,
      "layout": "dwindle",
      "windows": ["0x55aabbccdd00"]
    }
  ],
  "windows": [
    {
      "address": "0x55aabbccdd00",
      "class": "kitty",
      "title": "~/src",
      "workspace": "1",
      "focusHistoryID": 0,
      "at": [10, 10],
      "size": [1900, 1060],
      "hidden": false,
      "floating": false
    }
  ]
}
```

### `state/mail/` — **v0** (messaging plan P-M1, 2026-09-07)

The addressed, signed, append-only mailbase — the durable per-host message
store. Three files, one `state_dir()` (§2's ordinary `AOIDE_STATE_DIR`-
then-`AOIDE_ROOT/state` resolution): the `aoided` timer, the `aoide a2a
serve` door unit, and the CLI all resolve the same directory.

```
boxes/<name>.log   append-only, one entry per line: a letter's box
boxes/_legacy.log  letters whose name the grammar refuses, and migrated lines
                   their own box had no room for
receipts.log       receipts, rotated to receipts.log.1 at 4 MiB
cursors.json    { "<name>": { "<reader>": { "seq": n, "rung": n } } }
seq             the last sequence number issued (written before its line)
.ring.lock      the doorbell's own lock file (P-M5a-2) — `flock`ed for
                the whole select-inject-stamp ring, never the mailbase
                writers' `.stage.lock` (a DIFFERENT file, in `stage_dir()`,
                held only ever briefly and never across socket I/O). It
                serializes the resident daemon's own concurrent rings
                (and a restart overlap) — the daemon process itself, not
                this file, is the policy and audit boundary: a ring
                executes only inside `aoided`. `mail ring` from a door
                that can approve forwards there instead of taking this
                lock itself. A door that cannot approve is refused before
                any forward.
```

`rung` is additive in v0 (omitted while zero): the doorbell latch — the
highest arming `seq` this reader has been rung for (MAIL.md "Delivery
and the doorbell").

An entry is a signed envelope plus local, never-signed facts:

```json
{
  "seq": 4127,
  "receivedAt": "2026-09-07T14:01:10Z",
  "type": "letter",
  "via": "self",
  "envelope": {
    "header": {
      "version": "1",
      "from": { "node": "yomi-strix", "name": "conductor" },
      "to": { "node": "yomi-strix", "name": "rebuild-reports" },
      "type": "letter",
      "mintedAt": "2026-09-07T14:01:10Z",
      "originMesh": ""
    },
    "text": "status update on the migration",
    "sig": "<hex ed25519>",
    "msgid": "<hex sha256>"
  }
}
```

The envelope is three strictly-defined byte sequences — `docs/architecture/
MAIL.md`'s "The envelope" is the source, this is where the shape becomes
contract:

```
header = NUL-joined, fixed order: version · from.node · from.name ·
         to.node · to.name · type · mintedAt · originMesh
sig    = origin's ed25519 over  header ‖ 0x00 ‖ text
msgid  = hex sha256 over        sig ‖ header ‖ 0x00 ‖ text
```

Verbatim bytes: no trim, no case fold, no JSON — key order and whitespace
can never make two hops disagree, and a receiver re-derives the header
from the fields and rejects if `msgid` does not recompute. `node` is
always this box's own name (`display::local_host_name()` — `self`
resolves to it when the envelope is minted and the literal never enters a
header); `originMesh` is the mesh the send is signed in — the
destination's own mesh where it grants the capability, else
`[pairing] homeMesh` — and it is signed with the rest of the header, so a
letter minted unnamed could never be deposited to a peer trusted only
outside the home mesh (`docs/architecture/MAIL.md` §Transit; mint sites
`aoide_client::commands`' `mail send` and `aoide_storage::mail`'s
`mint_outbound_letter_in_mesh`). A destination trusted in more than one
mesh with the home mesh not among them refuses the send
(`mesh-ambiguous`, naming them) rather than minting with no mesh; `""` is
carried by everything that never chose one — `mail send --to self/<name>`,
every receipt this box files about itself, and a receipt an older build
sends for a letter that arrived UNNAMED, which rides that letter's own
`originMesh` back — not a third mesh choice.

`seq` is local to the node, like an NNTP article number — never crosses a link;
it is the next number of the `state/mail/seq` counter, issued under the lock
and never reset by a prune. `type=letter` is `mail send`'s own filing, into the
box its `to.name` names. There is no `type=transit` entry: a hop this node
made for a sealed container is recorded in the audit log, and the ciphertext
waits in `state/outbox/<next>/`, which is what a retry resends and what that
node's own poll reads. `type=receipt` carries what a delivered message lands
with (from, target, text, receivedAt) inside the envelope shape, signed by the
box identity (`identity::load_or_mint` — a box that has never paired mints its
key on its first letter) — `aoide_conduct::graph::send::deliver_local`'s success
path files receipts through `mail::file_receipt`, the ONE seam covering every
route a delivered message takes to land in a local session — `do_inject` files no entry
of its own, see its doc comment. A held A2A inject or opening turn files nothing
until a human approves it through `session pending approve`, which re-drives it
through `session_send`. An OUTBOUND `--to node/<x>` send (P-M2) files nothing
into THIS box's own boxes at send time — it mints a signed envelope and
dials it at once, in the sending process, over `aoide/mailDeposit`. It spools
the envelope into `state/outbox/` (below) only when the dial returns it or the
hop is a `hold` one: a delivered letter is written nowhere (ruling 131). The
daemon's own periodic sweep carries the other entries (charters, transit) of
that node, and a hop's drain carries a relayed container on at once. The letter
lands
in a box only on the FAR box, once ITS OWN `mail_deposit` files it;
since ruling 131 no receipt entry is spooled for a letter this box files; an
older build's receipt for it still lands here as a deposit.

Every mutation of the mailbase runs under the stage lock and refuses when
the lock is not held: `try_stage_lock` (`storage/src/fs.rs`) blocks for
the same `LOCK_EX` `with_stage_lock` already uses, and returns `Err` only
when the lock file itself cannot be opened or created — a writer waits
behind another, never runs unlocked. Write order is what makes a crash
safe: under the lock, write the new `seq`, then append the entry to its box
or `receipts.log` and fsync (a torn tail is cut first). A crash between the
two leaves a gap in `seq`, never a reused number, and the dedup key is the
line itself, so a re-offer of a `msgid` that never landed files it.

Read/resolved by `aoide mail`/`mail send`/`mail read`/`mail show`/`mail
mark`/`mail rm` (the outbox's own `mail outbox`/`mail outbox rm` are a
separate surface over `state/outbox/`, below): bare `mail` prints the
names with unread mail BY THIS READER; `mail send --to self/<name> --
<text>` files a letter directly, and so does `--to <hostname>/<name>`
when `<hostname>` is this box's own canonical name
(`storage::display::local_host_name`) — the two spellings are one
destination; `mail send --to <node>/<name> -- <text>` (P-M2, `node` any
OTHER registered, VERIFIED node) mints and spools instead of filing
directly here — see `state/outbox/` below for that
path in full; either form refuses before writing anything when `<name>`
falls outside `^[a-z0-9][a-z0-9-]*$` (`storage::node_store::
valid_node_name`) — never clamped. A self-filed letter's data also
carries a `ring` field (P-M5a-2): the doorbell report forwarded through
`daemon_dispatch` (`{"name","rung","deferred","skipped"}`, `mail
ring`'s own shape) when a resident daemon answered, or the literal
string `"no-daemon"` when none did, or `"refused"` when the caller's door
cannot approve (nothing is forwarded then) — filing itself always still
succeeds either way, so `ring` never turns an accepted send into a
reported failure. `mail send` also takes `--subject <text>`, `--cc
<addr>[,<addr>…]`, `--thread <id>` and `--reply-to <msgid>`; with any of
them (and comma-separated `--to`) the letter's signed `text` is an
`AOIDE-LETTER/1` JSON document (subject, to, cc, body, optional 64-hex
`threadId`/`replyTo`) — the Header above is unchanged, every unique
recipient gets its own independently signed envelope through the same
scalar filing/spooling path, all addresses validate before the first copy
is written, and a reader that does not decode the marker prints the text
verbatim (`docs/architecture/MAIL.md`, "Letter presentation and
copies", is the full statement). `mail read --for
<name>`/`--all-names` prints new entries and advances ONLY the calling
reader's mark under that name (`--reread` reprints already-read ones —
the mark still only ever advances forward). A reader is the conducting
session id (`AOIDE_SESSION_ID`) when set, and the mailbox name itself
when it is not — so an unconducted read moves a pseudo-reader and never a
live agent's mark, and two readers of the same name never consume each
other's mail. `mail show <msgid>` prints one entry without touching any
cursor; `mail mark --for <name>` advances the caller's mark the same way,
without printing; `mail rm --older-than <Nd|Nh>` is the only pruning, and
dedup memory goes with the line, so a pruned letter re-offered later is filed
again, unread (forgetting re-delivers; it never loses). The store is capped:
a box holds 16 MiB, one origin key a quarter of one and a quarter of the store,
and all boxes 240 MiB
(MAIL.md §Store, "Caps and compaction"). A capped refusal is `box-full` and
files nothing; compaction drops only lines every reader has read.

On first open by any command (read or write), a legacy `inbox.json`
migrates field-by-field into typed `receipt` entries under the same lock
the write path uses, then renames to `inbox.json.migrated` in the same
critical section — so a second process opening concurrently finds either
the old file or the finished base, never a half-copied one. The old
per-entry read flag has no high-water counterpart and is not carried:
every migrated entry is unread once. `context` (an optional passthrough
no call site ever set) is dropped, not migrated.

The same first open — under the same lock acquisition as the inbox
migration above — rewrites a legacy flat `cursors.json`: `{ "<name>": {
"seq", "readers" } }`. A name's value is old-shape only when its `seq`
field is a bare JSON number rather than nested inside a per-reader
object, so a reader literally named `seq` is never confused with the
flat shape in either direction — a legacy row listing it in `readers`
migrates into `{"seq":{"seq":n}}`, which already matches the new shape
and is left untouched by a second pass. Every reader named in `readers`
inherits the name's old `seq`; a name with no recorded reader keeps its
mark filed under the name itself. No sentinel file marks the rewrite
done: the per-name shape check is itself the idempotency guard, so a
second open is a clean no-op.

### `state/outbox/` — **v0** (messaging plan P-M2, 2026-09-07)

The per-node BSO-style spool (MAIL.md "Outbox") — where a `mail send --to
<node>/<name>` envelope (`node` neither `self` nor this box's own
hostname) waits between minting and confirmed delivery. One
directory per node, four kinds of file, one `outbox_dir()` (the ordinary
`state_dir()` resolution, `$AOIDE_STATE_DIR/outbox/`):

```
state/outbox/<node>/<msgid>.json   one OutboxEntry per pending envelope
state/outbox/<node>/link.json      that LINK's own backoff state (absent
                                    = not held off)
state/outbox/<node>/.bsy           a drain's lock file — never data
state/outbox/<node>/.poll          a poll's lock file — never data; one poll of a node at a time
state/outbox/<node>/.ack/<acked>   older build's marker, inert (ruling 131).
                                   Nothing reads, writes or removes one.
```

Nothing reads a `.ack/` marker or `reacks.log` to decide anything, and nothing
removes one: removing an entry deletes that entry's file and nothing else. The
markers and `reacks.log` an older build left are inert and safe to delete by
hand (MAIL.md, Wire, Inert files). A tool that moves or archives entries out of
`state/outbox/<node>/` need not know `.ack/` exists.

```json
{
  "envelope": { "...": "the signed Envelope, byte-identical to mint time" },
  "flavor": "hold",
  "tries": 2,
  "lastTryAt": "2026-09-07T14:03:10Z",
  "lastOutcome": "accepted",
  "refused": false
}
```

`flavor` is **v0+1 (P-M3, 2026-09-09, additive)**: `now` (deliver or
queue+retry — attempted on every drain) or `hold` (wait to be polled —
never attempted by a drain at all; it leaves only through the
destination's own `aoide/mailPoll`). A `now` entry **omits the key
entirely** and an absent key reads as `now`, so every pre-P-M3 spool file
is byte-identical before and after this field existed; a value that is
neither constant also reads as `now`, because an unrecognised flavor must
fail toward being dialed rather than toward being parked forever. The
flavor is a LOCAL fact of the entry and never a field of the sealed
envelope — the `msgid` covers every byte of the envelope, and the flavor
is the sender's routing intent, not part of the letter.

`session` is **v0+2 (ruling 131, additive)**: the id of the conducted session
that sent an OWN letter (`aoide mail send` with `AOIDE_SESSION_ID` set; never
`--from`), with control characters stripped. It is written only on a letter that
is returned or held, and omitted from every other entry, so a pre-131 spool file
is byte-identical. The session's roster exit drops its letters
(`mail.outbox.dropped`, reason `session-ended`); the drain tick sweep drops
every receipt, whatever its session, and a letter with no session (`pre-131`),
and a letter whose session is off the roster or `done` (`session-gone`).

**Amendment (P-CHARTER): a `poll` destination's entry is `hold`, decided for
the caller.** The design's third transport member name is the ABSENCE of an
inbound transport ("a node's address selects the transport by URL scheme";
`poll` = "it connects out to its mesh's relay, deposits, and polls for its own
letters"), and its rule is a `hold` flavor: "a hub's outbox entry for a `poll`
node is `hold`-flavored. The hub never dials it, and only the node's own
`mailPoll` drains it." Three places enforce it from ONE predicate
(`node_store::Node::never_dialled`, which reads the record's address and
nothing else):

- `aoide_client::mail_wire::spool_entry` holds the entry whatever its caller
  asked for — so no caller has to remember;
- `drain_node` returns without opening a link at all, BEFORE the binding
  exchange — a dial a held-entry filter runs too late to prevent;
- `pollable_nodes` leaves such a node out of a bare `aoide mail poll`: polling
  is a dial, and this address is the one that has none to answer on.

`node add <name> poll` is legal and skips the AgentCard fetch (there is no
inbound transport to fetch from) — reachability is never identity, and
`verified` stays `false` on that path either way.

The envelope is stored VERBATIM — a retry resends the exact signed bytes,
never re-mints (a re-mint would also mint a fresh, different `msgid`,
defeating the far end's dedup in its boxes). `refused` is
set ONLY when a deposit attempt comes back a JSON-RPC REFUSAL (a transport
failure backs the LINK off AND records the attempt on the entry it hit —
`tries`/`lastTryAt`/`lastOutcome` — so an entry behind a dead link is
never frozen at `tries: 0`, see below): a refused entry stays in the spool forever — no auto-eviction, no
quota, no expiry, the kill-list — but a drain skips it on sight;
`mail outbox rm <msgid>` retires it, and an own letter also leaves when its
sending session does (ruling 131).

**Two locks, two different jobs, never conflated.** Every entry/link-state
read or write goes through this module's own copy of `mail`'s stage-lock
wrapper (a tiny per-module copy, not a reach into `mail`'s own — that one
also runs `mail`'s migrations, unrelated here) — file I/O only, held for
microseconds, released before a caller ever dials anywhere. `.bsy`
(`try_take_link_lock`, `LOCK_EX|LOCK_NB`, ruling 3) is a SEPARATE,
per-node, NON-BLOCKING lock a drain holds ACROSS the whole dial+POST+record
cycle for that one link, so a second, concurrent drain of the SAME link
skips rather than double-driving it — never the reverse: holding the
global stage lock across a network dial would wedge every other `aoide`
command on the box, which is exactly why `.bsy` exists as a second,
cheaper mechanism rather than widening the first one's scope.

**Backoff is per-LINK, never per-entry.** A TRANSPORT failure (no
JSON-RPC response at all — dial/tunnel/HTTP/parse) backs the link off via
`aoide_protocol::dialog::next_spawn_backoff` (ruling 7): the FIRST failure
backs off by `DRAIN_BACKOFF_FLOOR_SECS` (12s, matching `aoide-server::
daemon`'s own ~12s drain cadence — backing off faster than the sweep
itself fires would never actually skip a dial), and only a SECOND
consecutive failure doubles it, mirroring `client::pair_watch`'s own
`SPAWN_BACKOFF_INITIAL`-then-`next_spawn_backoff` sequencing, capped at
`outbox::BACKOFF_CEILING_SECS` (15 minutes) — a ceiling of its own for a
link that is dead for good (a missing `ssh` binary, say), deliberately
separate from the process-respawn `SPAWN_BACKOFF_MAX`, so the link is
re-probed on a schedule instead of doubling forever. Success —
or a REFUSAL, which is the entry's problem, not the link's — clears the
backoff outright (`link.json` removed, never merely reset), the ordinary
"not held off" state a drain reads as `None`.

A **letter** whose dial comes back verified (`"accepted"` or `"duplicate"` —
either way the far end has it) is removed at once: that answer is its receipt
(ruling 131), and the sender keeps no copy after it. A **receipt** entry is
never dialled (ruling 131): the verified answer that filed its letter was its
confirmation, and the drain tick's pre-131 pass drops one still spooled.
`retire_by_ack` is the older-build path: a receipt from an older build that
deposits back in (`aoide/mailDeposit` on the ORIGIN's own door) retires the one
own `letter` it confirms, and nothing else. The letter is found by its `msgid`
across the spools; it goes only when its `to.node` is the receipt's verified
signer and the receipt is in the letter's mesh, and each retirement writes one
`mail.outbox.retired` line. A transit, charter or receipt entry with that
`msgid` is never retired by it. `Ok(None)` — never an error — covers every way a
receipt matches no own letter: not a receipt at all, a `msgid` no spooled letter
holds, a signer that is not the letter's `to.node`, or another mesh.

Read/resolved by `aoide mail outbox [node]`/`mail outbox rm <msgid>` — a
separate CLI surface from the mailbase's own `mail` family above, touching
`state/outbox/` only. `mail outbox` (no `node`) lists every node with a
non-empty outbox; `mail outbox <node>` narrows to one; each row is
`msgid`/`to`/`tries`/`lastTryAt`/`lastOutcome`/`refused` plus a `delivery`
object — the same read-only projection `mail send --json` returns after its
spool — `status` (`refused` > `delivered` > `accepted` > `retrying` > `queued`;
`failed` only for a local I/O error observed by the reporting command),
`reason`, `reasonScope` (`link` | `entry` | `local`), `nextAttemptAt` (the
earliest allowed attempt from the node's link state, never a promised schedule),
`ackPending`. A `receipt` entry reads `pre-131` whatever its flags. `delivered`
is only ever a destination-signed receipt filed by an older build, never an
entry's absence; the node's link state is read once per listing and joined onto
its rows; an unreadable state reports `queued` with `status unavailable` as the
reason. That fallback is for any entry, own letters included, and for an entry
removed while it is read; an own letter otherwise reads `held`, `returned`,
`pre-131` or `delivered`, never `queued`, in normal operation. `mail outbox rm
<msgid>` is an exact-msgid removal — it walks every node with an outbox and
removes the first match, erroring `not-found` if none held it; NOT the mailbase
`mail rm`'s age-based prune, and neither command ever touches `state/mail/`.
`mail outbox --json` additionally carries `data.summary`, one entry per node
whose outbox is non-empty (omitted for a node with nothing spooled, swept or
named), shaped `{"depth": <count>, "oldestMintedAtAgeSecs": <secs|null>,
"tries": {"<tries>": <count>}, "lastOutcomeCounts": {"<outcome|(none)>":
<count>}, "refused": <count>}` — additive to `rows`, no change to `OutboxEntry`
or `link.json` on disk. See §6's `aoide/mailDeposit` for the wire method that
actually drains this spool; one `drain_node` call attempts at most
`DRAIN_BATCH_CAP` (50) entries, a per-call cost bound, so a deep backlog drains
across drain ticks rather than in one.

### `state/usage.json` — **v0**

Account/usage runtime — lives in the gitignored root-runtime `state/` dir (§2),
NOT inside either stage tree: this is account/global state, not rice-scoped,
rehearsal, or broker-owned registry state. **State-dir resolution** mirrors the
stage-dir seam above: `$AOIDE_STATE_DIR` when set to an **absolute** path, else
`$AOIDE_ROOT/state` (§4's runtime-root note). Written by `aoide usage`
(`aoide.usage.*`, `modules/dendrites/aoided.nix`; opt-in poller service, off by
default).

The `local` block is a rollup computed straight off this machine's own Claude
Code transcripts (`~/.claude/projects/**/*.jsonl`) — no network, no
credentials, an ESTIMATE (approximate pricing) for THIS machine only, never a
billing source of truth.

The `live` block is now a **REAL fetch** (was a stub in the first cut):
`aoide usage` reads the consumer OAuth token from `~/.claude/.credentials.json`
(`.claudeAiOauth.accessToken`) and calls Claude Code's own account-usage
endpoint. **The source is UNOFFICIAL / ToS-gray** (an undocumented endpoint;
personal, read-only, this account only), so the fetch is best-effort and
**degrades to `ok:false` + a short tokenless reason** on ANY failure (no
credentials, an "authorized for Claude Code only" rejection, a transport
error, a non-200, or an unparseable body). The token is never logged, printed,
or written into `state/usage.json` or any error string. Readers must still
tolerate `live.ok == false` and must guard every sub-field: on `ok:true` the
block carries the optional `fiveHour` / `sevenDay` / `sevenDayOpus` /
`sevenDaySonnet` (each `{utilization, resetsAt}`) and `extraUsage`
(`{isEnabled, monthlyLimit, usedCredits}`); on `ok:false` it is just
`{ok:false, error}` (shape-compatible with the original stub).

```json
{
  "schemaVersion": "0",
  "fetchedAt": "2026-08-01T12:00:00Z",
  "live": {
    "ok": true,
    "fiveHour":       { "utilization": 42.5, "resetsAt": "2026-08-01T18:00:00Z" },
    "sevenDay":       { "utilization": 12.0, "resetsAt": "2026-08-07T00:00:00Z" },
    "sevenDayOpus":   { "utilization": 5.0,  "resetsAt": "2026-08-07T00:00:00Z" },
    "sevenDaySonnet": { "utilization": 7.0,  "resetsAt": "2026-08-07T00:00:00Z" },
    "extraUsage":     { "isEnabled": true, "monthlyLimit": 100.0, "usedCredits": 3.5 }
  },
  "local": {
    "note": "local estimate, this machine only",
    "today": { "tokens": 1200000, "costUsd": 4.10 },
    "week":  { "tokens": 8000000, "costUsd": 27.0 }
  }
}
```

When the live fetch fails (the common case off a personal box), the `live`
block degrades to, e.g., `{ "ok": false, "error": "unauthorized (consumer
OAuth restricted to Claude Code)" }` and the widget falls back to `local`.

### `state/sessions/<sessionId>.log` — **v0**

The pty-master transcript of every conduct-owned pty — `aoide conduct
--headless` AND an interactive `aoide conduct` session alike (task #15,
the "everything tees" ruling: no opt-out flag) — raw bytes read off the
pty, mirrored verbatim as they arrive (no framing, no encoding, not
necessarily valid UTF-8). Only the pty's own output crosses this mirror:
typed stdin is never itself written, so a no-echo `sudo` password prompt
never lands in the log even though everything the pty prints back in
response does. Lives in the same gitignored root-runtime `state/` dir as
`usage.json` (state-dir resolution as above), one file per conducted
session, created on first write and opened append-only for the session's
whole lifetime — `0600` on the file and `0700` on its parent
`state/sessions/` directory, both set explicitly rather than left to
umask. Append-only and UNROTATED — a deliberate known gap, not a design
goal: nothing truncates or rolls this file, so a long-running or noisy
session grows its log without bound. A log write that fails degrades
silently (the mirror is simply skipped) rather than interrupting the
session — best-effort, the same posture as every other side-channel write
here. Written by every `aoide conduct`-owned pty, headless and interactive
alike; a hook-only agent session (registered without ever spawning a pty)
never creates one. The session's `sessions.json` record (above) publishes
this file's absolute path as `logPath` the moment it's open.

### `state/session-ledger.jsonl` — **v0** (P-D8, `docs/architecture/AOIDED.md`'s "L5")

The durable session HISTORY that survives `sessions.json` pruning —
`sessions.json` is the live roster (reaping and `session end` both remove a
record from it); this ledger is append-only memory of every session that
has ever LEFT the roster, which `aoide resurrect` reads to find
something to revive. Lives under `state_dir` (`aoide_storage::fs::
state_dir`) alongside `usage.json`/`sessions/<sessionId>.log` — real disk,
never tmpfs, since it must survive a reboot the way those don't need to.

One line per session, appended at the exact moment it leaves the roster —
a clean `aoide session end` and a `session reap` sweep are the only two
producers, both routed through the SAME shared write (never two
independently-written call sites), so a given session contributes exactly
one line, never zero, never two, regardless of which path retired it.
Never truncated, never rewritten in place, and never a lookup key for LIVE
state — a reader wanting "is this session still running" still asks
`sessions.json`, never this file.

```json
{"v":0,"sessionId":"s1","enduringAgentId":null,"project":null,"agent":"claude","harnessSessionId":"claude-uuid-123","cwd":"/home/khoa/Aoide","title":"fix the thing","petname":"brave-otter","startedAt":"2026-08-20T10:00:00Z","endedAt":"2026-08-20T12:00:00Z","resumedFrom":null,"origin":null,"restore":null,"logPath":null}
```

Every field serializes unconditionally (no `skip_serializing_if`,
deliberately unlike the additive-optional fields on `sessions.json`'s live
records above) — a closed historical shape reflects exactly what the
record looked like the instant it exited, not a growing set of optional
fields a future reader has to guess the absence of. A malformed or
unparseable line is skipped on read rather than failing the whole file (the
same read tolerance `pending.json`/`notifications.json` already extend to a
corrupt entry). `origin` (P-P3, decision 7 above) is the one exception to
"always `null` unless resurrection-related" — it is `"node:<name>"` for a
session a paired node's A2A spawn created, projected verbatim off the live
`SessionRecord.origin` at the exact moment `ledger_session_exit` appends
this line, `null` otherwise (including every legacy line written before
this field existed, tolerated on read the same as any other field here).

`restore` (P-C5, durable-sessions plan) is `null` for every non-shell
session and every line predating this field, and otherwise the SAME
`{cwd, idle, argv}` object `sessions.json`'s own `restore` field
carries (see above) — projected verbatim off `SessionRecord.restore` at the
exact instant `ledger_session_exit` appends this line, never re-derived and
never a `/proc` read here: the reap sweep's own ordering
(`state = "done"` BEFORE this call) means the process this line is about may
already be gone by the time it is written, so the record's own
continuously-captured snapshot is the only honest source. A populated
`restore` object's OWN fields also always serialize (never
`skip_serializing_if`, even here) — the SAME `RestoreSnapshot` type backs
both `sessions.json`'s additive-optional field and this always-present one,
so a caller reading a populated `restore` sees the identical complete shape
in either file.

`logPath` (ruling 161) is projected verbatim off `SessionRecord.log_path` at
the same instant as `restore`. It is `null` for every session whose record
had none, and for every line predating the field. Its referent is one of two
things: a conducted terminal's pty transcript under `state/sessions/`, which
is never a journal, or a harness's own journal, which for an
`agent:"eidolon"` session is the journal its `meta.json` names. The file may
be gone by the time anything reads the line. `aoide resurrect` reopens an
Eidolon line from this path (`graph/resurrect.rs`'s `journal_of`), and skips
a line whose path is absent, not absolute or unsafe, under `state/sessions/`,
or not a regular file, with a sentence that names the entry.

### `state/undying.json` — **v0** (durable-sessions plan)

The undying mark: the set of session ids marked DURABLE, so a project's
whole undying set can be resurrected together. Prototyped under the name
"carry" (task #96, `state/carry.json`); shipped under this name at
command-defrag lane U1 (2026-08-27) — same shape and discipline throughout,
only the vocabulary changed. Its command surface moved once more at the
session-surface redesign (command-defrag lane X, 2026-08-28): the scripted
spelling is now `aoide session grant undying on|off`, and the picker is
`aoide session grant undying` bare — both relocated verbatim from `session
undying`/bare `session`, which this absorbs and retires (hard cutover, no
alias). Four writers, none routed through a stage lock
or `daemon_dispatch` (this is not a stage-tree file): `aoide session grant
undying on|off` sets or clears the mark directly; `aoide spawn --undying` adds the
newly spawned id once it registers — including from TWO further internal
call sites, still the SAME writer, not a fifth (U2's own design ruling,
below): `resurrect`'s bare-manifest mode passes the identical `--undying`
flag on both its own internal spawn invocations (the ledger-enrichment
path's spawn and the clean-spawn path's), so a manifest-revived session
gets marked through the exact code `spawn --undying` itself runs, gated
the exact same way (registered, not merely launched); `aoide resurrect`
(flag mode, the ORIGINAL revival path) transfers an undying old id onto
the freshly spawned session that replaces it; `aoide session grant
undying`'s picker (U3, command-defrag lane U; relocated to this spelling at
lane X) writes the SAME store for every LOCAL row a
confirm touches — one `load_undying`, N `set_undying` mutations, one
`save_undying`, the same discipline `session grant undying`'s own single-id
write holds, widened to cover a whole confirm's diff at once. A NODE row the
picker touches never reaches this store at all — the id lives on the node,
so the picker writes a `.aoide/project.json` spec instead (see that file's
own section below). Lives under
`state_dir` (`aoide_storage::fs::state_dir`) alongside
`usage.json`/`session-ledger.jsonl`, NOT inside either stage tree — an
undying mark is durable operator state, never staged rehearsal/registry
state. Distinct from the ledger above: the ledger is an append-only record
of every session that has ever left the roster, while `undying.json` is a
small, freely-mutated SET — marked on, marked off, and its entries
transferred wholesale when an undying session is resurrected under a new
id.

```json
{ "schemaVersion": "0", "undying": [ { "sessionId": "conduct-1234-1756…", "markedAt": "2026-08-26T10:00:00Z" } ] }
```

**Additive / tolerate-missing:** a missing, corrupt, or wrong-shape file
reads as an empty undying set, never an error — a mark on an id that never
produced a ledger line is inert, not an error condition. Written atomically
(`aoide_storage::fs::atomic_write`, not `atomic_write_private`: a session id
is the same class of data `sessions.json`/`nodes.json` already keep at
default mode). An undying id is a plain string, meaningful whether the
session is live, dead-with-a-ledger-line, or dead-without-one. Re-marking
an already-undying id refreshes its `markedAt` rather than duplicating the
entry.

**The one-shot migration.** The first time a process resolves
`load_undying`, it renames a pre-existing `state/carry.json` onto
`state/undying.json` when the new path is absent: a plain `rename`, atomic and
narrated on failure, that never clobbers (both paths share `state_dir`, so this
is always same-filesystem). It is skipped when a fresher `undying.json` already
exists (a process that already migrated is never overwritten), and it narrates
rather than panicking on a failed rename. A process that never had a
`carry.json` (a fresh install, or one that already migrated) pays one cheap
`exists()` check and nothing else — no process-wide guard is needed for a
single small file. A file the migration just renamed but that has not yet been
re-saved through
`save_undying` still holds its pre-rename content (keyed `"carried"`, not
`"undying"`); the read side tolerates that legacy key until the next
`save_undying` normalizes it.

**The resurrect transfer.** When `resurrect` spawns a replacement for
a ledger entry whose old `sessionId` is currently undying, it moves the mark
onto the new id in ONE `save_undying` call — add the new id, then drop the
old, never two separate writes. The old id must not survive the transfer or
an ancestor chain would double-resurrect on the next sweep; conversely, an
old id that was never undying gets no mark on its successor — the transfer
only fires for a pair that started undying, it never grows the undying set
on an ordinary `--all`/`--id` revive. Within the single in-memory vector the
new id is added BEFORE the old one is dropped, so a crash between that edit
and the write leaves the OLD id undying — retryable on the next sweep —
rather than leaving neither undying, which would be silent loss. A spawn
that fails outright transfers nothing, for the same reason: the old id
stays undying so the next sweep retries it.

**Driving selection (P-C4).** `undying.json` is also the fourth reader: bare
`resurrect --project <x>` (no `--all`/`--id`) reads it to resume a
project's WHOLE undying set rather than a single entry — every anchored
ledger entry currently in the set, minus any id already alive in
`sessions.json`, deduped by `sessionId` keeping the newest `endedAt`. See
this file's `resurrect` and `projects.json`/`autoResume` entries
above for the full selection contract and the daemon's boot-sweep
consumer.

### `state/resuming.json` — **v1**

The resume claims: one per ledger session that a launch is reviving under a
fresh id. `resurrect` writes the claim before the spawn, so a second launch
of the same session, or of a session on the same journal, finds it and is
refused. The shape, with one by-journal claim:

```json
{ "v": 1, "claims": [ {
  "sessionId": "ledger-eid", "newId": "resurrect-4242-1792927728",
  "at": "2026-10-25T10:00:00Z", "journal": "/abs/path/to/journal" } ] }
```

- **One claim per `sessionId`.** A new claim for a session replaces the old
  one. A claim that is neither in flight nor live is stale, and the next
  claim drops it.
- **`journal`.** A by-journal launch's claim carries the candidate's journal:
  the file it resolves to, or the path as spelled when it does not resolve.
  An id launch's claim has no `journal` key, and a claim without one loads as
  a claim with none. While a claim is in flight, it blocks a candidate on the
  same journal whichever session it names, and the refusal says the journal is
  shared.
- **Writer and lock.** Only `resurrect` writes it, under the conducting
  stage lock (`aoide_storage::fs::try_stage_lock`). A claim is written before
  the spawn. A failed spawn removes its own claim, while the claim still names
  its `newId`. A successful spawn keeps it. No spawn runs under the lock. A
  dry run reads the file and writes nothing.
- **Mode.** `0600`, written with `aoide_storage::fs::atomic_write_private`. It
  holds no secret.
- **Reading.** A missing file is no claims. A file that cannot be read or
  parsed, has another `v`, or holds a claim whose `at` is not an ISO UTC time
  is an error, and the candidate it would have decided is refused.
- **In flight.** A claim is in flight while its `newId` names a session in
  `sessions.json` that is not `done`, or while `newId` names no session and
  the claim's `at` is under 60 seconds old. The bound is conduct's
  `RESUME_CLAIM_BOUND_SECS`: a spawn's registration budget is 3 seconds, and a
  terminal can take longer than that to register its session. A claim stamped
  more than 5 seconds ahead of the clock is stale and blocks nothing, and the
  next claim drops it; within those 5 seconds its age reads as 0. A clock step
  of more than 5 seconds backward, or more than 60 seconds forward, during a
  launch's registration can let a second launch through.

### `.aoide/project.json` — **v0** (command-defrag lane U1, 2026-08-27;
consumed by `resurrect`'s bare mode at U2, same lane)

A project's own SESSION SPECS — never inside `state_dir` or either stage
tree, but NOT committed either: this file lives INSIDE a project root
(`<project_root>/.aoide/project.json`), self-ignoring (below), so
`resurrect` can find it on the host that conducts the project without a
`projects.json` registration first. Distinct from `state/undying.json`
above in every way that matters except one — both are HOST-LOCAL, neither
syncs via git. `undying.json` marks LIVE session IDS durable on ONE host,
gitignored runtime state, outside any project; `project.json` names the
SHAPE of sessions a project wants — never a session id, never a timestamp,
nothing host-specific except each spec's own `host` field. A project can
hold both at once: an `undying` mark and a `project.json` spec each name
intent that only ever means anything on the host that wrote it.

```json
{
  "version": 0,
  "sessions": [
    { "host": "yomi", "dir": ".", "agent": "claude" },
    { "host": "yomi", "dir": "crates/aoide", "command": "cargo watch -x check" }
  ]
}
```

`dir` is PROJECT-RELATIVE, ALWAYS — never an absolute path: this file is
host-local, but the project directory it sits beside can still move on
that same host (a re-clone elsewhere, a rename), and an absolute `dir`
would silently stop being correct the moment it did.
`aoide_storage::manifest::save_manifest` refuses the WHOLE save before
writing anything if any spec's `dir` is absolute, naming the offending
`host` in a taught error. `command` is optional (`skip_serializing_if`,
absent unless given) — a spec with none just names where an agent should
be conducted, no fixed argv. When given, a clean-spawning `resurrect`
(below) splits it on WHITESPACE ONLY — no shell-quote awareness, no `sh -c`
involved — the same naive tokenizing `spawn.rs`'s own `$AOIDE_TERMINAL`
parser already uses; an argument that itself needs an embedded space
CANNOT be expressed in `command` today. A hand-editor should know this
before reaching for quotes that will not do what they look like they do.
No `sessionId`, no `markedAt`/timestamp of any kind: a manifest is a
durable declaration of intent, not a record of any particular past run.

**Tolerant, both directions.** No `#[serde(deny_unknown_fields)]` anywhere
in `aoide_storage::manifest` — the file persists on disk indefinitely,
host-local, so it must stay readable across an `aoide` upgrade or
downgrade on that same host, not only the exact build that wrote it; an
unrecognized top-level or per-spec field is silently tolerated, not
refused. Reading: `load_manifest(project_root)` returns `None` for a
MISSING file (the ordinary case — most projects declare nothing) with no
narration at all, and ALSO `None` — but narrated to stderr first — for a
present file that is unreadable or fails to parse, so an operator learns
something is wrong without the caller needing a second error type.

**`.aoide/` self-ignores.** The first `save_manifest` into a project root
seeds `.aoide/.gitignore` with `*\n` if one is not already there — the
manifest is a deliberately HOST-LOCAL decision (one focused host owns the
shape it wants for a project), not something meant to sync via git the way
the project's own source does. An existing `.gitignore` there (an operator
customization, or one committed on purpose to override the default) is
NEVER overwritten by a later save.

**Containment (U2).** `aoide_storage::manifest::resolve_spec_dir(project_root,
dir)` is the read-side twin of `save_manifest`'s write-side absolute-`dir`
refusal: joins a spec's `dir` onto `project_root` and normalizes it
LEXICALLY (no filesystem access, so it resolves before the directory
necessarily exists), refusing — never silently clamping — any `..` that
would resolve outside `project_root` after normalization, and any
still-absolute `dir` a hand-edited or newer-build-written file might carry.
`resurrect`'s bare-manifest mode (below) is this guard's first caller, on
every spec before it is ever used as a `--cwd`. **The guard is lexical, so
it is a STRING check on `dir`, not a filesystem-real check on where that
string ends up** — a `dir` with no `..` at all can still name a path that,
at USE time, is (or passes through) a symlink pointing outside the project
root; `resolve_spec_dir` has no opinion about that, and nothing downstream
re-checks it. Accepted, not a gap to close: the manifest's whole trust
model is host-local and operator-authored — the operator who writes a
`.aoide/project.json` spec already controls what's on their own disk,
including any symlinks inside their own project.

**Discovery.** `aoide_storage::manifest::walk_up(start)` walks from `start`
up through every parent directory, git-style, for the NEAREST
`.aoide/project.json` — stopping at the filesystem root, nearest-wins (a
directory further up is never consulted even when the nearest one turns out
unreadable). Pure with respect to everything but the filesystem itself: no
env var, no `state_dir`/`stage_dir` indirection, just the path handed in —
this is the seam bare `resurrect` (task #101, Lane U, U2) calls to work
from a project a given host has a manifest for, with or without any
`state/undying.json` marks of its own. LEXICAL, not realpath: each step is
a bare `Path::parent()`, never a `readlink`/`canonicalize` — a manifest
reached through a symlinked directory component is still found (the
per-level existence check follows it, ordinary `stat` semantics), but the
walk never resumes from the symlink's own target ancestry once past it.

**Bare `resurrect` (U2, command-defrag lane U).** `resurrect` with none of
`--project`/`--all`/`--id` walks up from cwd via `walk_up`; found, it
revives that manifest's specs directly — no `projects.json` registration
needed at all — instead of falling through to the flag-mode selection
above. Not found, the command falls through to the ordinary
`--project`-required check; ITS OWN usage error then names the manifest
miss too (`no .aoide/project.json above <cwd> and no --project/--all/--id
given`) since neither path had anything to go on. Naming BOTH misses is
conditioned on having genuinely tried the walk — an invocation that DID
give one of the three flags (`--id` alone, say, with no `--project`) never
attempts a manifest walk at all and gets the ORIGINAL, accurate
`--project`-missing usage error instead; a U2 fix
closed an earlier bug where that case wrongly got the manifest-miss
wording despite never having looked for one. Each spec resolves
independently (one spec's failure never aborts the rest, same posture
flag-mode's per-candidate loop already holds): a spec whose `host` does
not match this host's own (`aoide_storage::display::local_host_name`) is
SUMMONED through the node door (U4, below), never skipped. A
local spec's `dir` resolves through `resolve_spec_dir` (above); the
**enrichment rule** then decides HOW to bring it up — the NEWEST entry in
THIS HOST's own session ledger whose `cwd`/`agent` match the resolved
`dir`/the spec's `agent` (host is implicit: the ledger is host-local state,
and only same-host specs reach this point at all) is revived through the
exact SAME `resolve_candidate`/`resurrect_one` path `--id` drives — its
harness resume args or terminal restore snapshot, exactly as if the
operator had named that ledger entry directly. No match — a spec this host
has never actually run, the ordinary case straight off a fresh checkout —
clean-spawns instead: windowed (`AOIDE_TERMINAL`), the spec's own `command`
when given, else the agent's registered `AgentProfile::launch` default; an
agent with neither is a taught `failed[]` entry, never a guessed argv. The
manifest DECIDES WHAT exists; the ledger only ever decides HOW. Every row
in the outcome — `revived-from-ledger`, `clean-spawned`, `summoned-remote`,
a bare `skipped` (an unresolved harness with no `restore` snapshot either),
or `failed` — carries a `disposition` key naming which of these it is, so
a consumer filtering the outcome by disposition never silently drops a row
that fell through `resolve_candidate`/`resurrect_one`'s own flag-mode
shapes.

**Text and data.** Each line resurrect writes for a person (its `message`,
each `changed` line, each `reason`, its stderr line) is stripped whole once
formatted (`strip_unsafe`), whatever it names: a ledger or claim id, an
agent, an origin, a project, a manifest's host, dir or root, a far node's
session id or error, a launch's refusal or a stage file's read error. A plan
line is one exception: it keeps its bytes where it is stored and
compared, and is spelled where it is shown (`visible_held`), as each line of
a dry run's `message` is. Every other field of `data` carries its value as
its source holds it (the ledger, `state/resuming.json`, `sessions.json`, the
manifest or the far node's answer), `liveSessionId`, `claimedBy`, `host`,
`dir` and `manifestRoot` included, so a consumer can name it back; a
consumer spells it at display. The other exception is a held call's answer,
the hold's own lines (`hold_whole`), which name the project as its caller
typed it.

**`resurrect --dry-run`.** The flag lists the rows the same invocation would
act on, in the order a launch acts on them, and launches, holds, types and
sends nothing. Flag mode (`--project` with `--all`, `--id`, or neither) lists
what `select_candidates` resolves; bare mode lists one row per manifest spec,
each decided by the helpers its launch uses. `data` carries `candidates` and
`dryRun: true`. A flag-mode row has `sessionId`, `agent`, `project`, `cwd`,
`endedAt`, `restoreText`, `pickedByBare`, `disposition`, and `reason` on a
skip. A bare-mode row has `host`, `dir`, `agent`, `command` and `disposition`,
plus `cwd` (a local spec's resolved directory, once it resolves),
`resumedFrom` and `restoreText` (when a ledger line enriches the spec), `argv`
(a clean spawn), `text` (a summon), and `reason` (a skip or a failure); `data`
also names `manifestRoot`. `disposition` takes the launch's own words:
`revived-from-ledger`, `clean-spawned`, `summoned-remote` (the local pre-wire
check passed; nothing is sent), `skipped` and `failed`. A row the launch would
skip (no resume argv) lists as `skipped`, with its `reason`, as the launch's own
`skipped[]` reports it: the listing is every row the launch acts on, each with
the disposition it reaches. `pickedByBare` is true on exactly the rows the bare
`--project` form would revive: the newest ledger line of each undying id that is
not alive now. A flag-mode `message` is the plan `plan_lines` words, one line
per row; a bare-mode `message` is a header line, `manifest at ...`, then one
line per spec. Each message line is spelled as the pending view spells a held
plan line (`visible_held`); `data` stays raw, but each `reason` is text (Text
and data, above). A dry run is never held or sent,
on any door. From an unattested caller on a door that cannot approve, it gets
what the call would give that caller, minus the launch: in bare mode the bare
call's refusal; with `--id` or `--all` and no `--project`, the usage error the
call gives; with `--project`, the `dry-run-not-held` refusal, since that call
would hold and show the caller nothing. The handler audits a dry run with
status `dry-run` (a refusal the same call would give is audited the same
way), beside the line the door writes for every call: `ok` for a listing,
`usage` for a usage error. A usage error or a stage-file miss gets no handler
line, only the door's. The handler writes two things, and no others: its
audit line (none for a usage error or a stage-file miss); and, on a host that
still holds the legacy file, the one-time `carry.json` rename an undying read
runs. Two writes come with any call,
dry or real, outside the handler: the door's audit line, and the start-up
migration both core binaries run, `aoide_storage::fs::migrate_root_once`. It
locks `state/` owner-only when it exists and renames old peer state files.
When the legacy `~/Aoide` root is not `$AOIDE_ROOT`, it moves that root's state
unless `AOIDE_STATE_DIR` is set, and its log unless `AOIDE_AUDIT_LOG` is set and
not empty.

**Remote summon (U4, command-defrag lane U).** A spec whose `host` names a
DIFFERENT box than this one is summoned through the existing node door, not
skipped: `spec.host` resolves against `state/nodes.json`
(`aoide_storage::node_store::load_nodes`) the exact same way U3's picker WRITES
it — a node NICKNAME, not a literal DNS/OS hostname. Three local refusals,
checked in order, all landing in `failed[]` (never `skipped[]` — the spec was
tried and refused, not given up on) before the wire is ever touched: no node
registered under that name (taught, names `node add`); a registered but
UNVERIFIED node (the same local-only refusal
`aoide-client::commands::handle_node_spawn` already holds toward its CLI callers
— an unsigned request can never satisfy the remote door's `Signature`-rung spawn
gate, PAIRING.md decision 6); or neither a `command` nor a registered default
launch to summon WITH. Past those three,
`aoide-conduct::graph::resurrect::summon_remote` calls
`aoide_client::commands::spawn_on_node` — the identical signed spawn-shaped
`message/send` (`context_id: None`) `aoide node spawn` drives, never a
re-implementation of the wire and never a shell-out to the `aoide` CLI (the
`conduct` → `client` dependency edge, documented in `conduct`'s own
`Cargo.toml`, existed already for the roster core's live node probe (reached via
bare `session`/`--hosts`) and gained this second tenant). No confirm prompt: the
manifest spec IS the operator's own standing declaration, the same posture the
local clean-spawn already takes toward a spec's `command`. Text summoned is the
spec's own `command` verbatim when given, else the agent's registered default
launch joined back into one line; **which AGENT actually runs is the NODE's own
configured `aoide.a2a.spawnAgent`, never chosen here** — the summoned text only
ever becomes that agent's opening turn, which the node holds for a human
(`aoide-server::a2a::do_spawn`, §6's "Spawn holds its opening turn"), so
`spec.agent` is informational on the remote leg, unlike the local leg where it
picks the actual harness. Every remaining refusal — an unreachable node, the
remote door's own spawn-gate refusal — surfaces VERBATIM into `failed[]` as
`spawn_on_node`'s own error text; per-spec isolation holds exactly as every
other row in this loop does. A summoned session is never marked undying on THIS
host: the resurrected id lives on the node, and `state/undying.json` only ever
names ids that live here (the same reasoning U3's picker already holds toward a
node row's own mark).

**The cwd limitation.** The node-spawn wire carries NO working-directory
field at all — `decide_send_action`/`do_spawn` (`aoide-server::a2a`) take
only a prompt and the pre-configured `spawn_agent` executable, nothing
else — so a spec's `dir` cannot be pushed onto the node through this call;
it is not silently dropped so much as never representable on this wire
version. A spec wanting a specific directory on the node must say so
inside its own `command` (`git -C <absolute path on the node> …`), an
honest limitation rather than a guessed `--cwd` the wire has nowhere to
carry. Adding a wire field is a later phase's job — the fleet's doors run
older binaries this phase must stay compatible with, so the wire itself is
never touched here.

**Manifest-revived sessions are marked undying (orchestrator design
ruling, U2) — LOCAL revivals only.** A remote summon (U4,
above) never reaches this: the resurrected id lives on the node, not here.
Both the LOCAL enrichment path (`resurrect_one`) and the LOCAL clean-spawn
path (`clean_spawn_from_spec`) mark their new id once the spawn returns
`Status::Ok`, whether or not the session has registered by then, in
`mark_manifest_revival_undying`. Neither spawn passes `--undying`: the
`aoide spawn --undying` mark waits for registration, and this one does not.
Rationale: the manifest spec IS the durable
declaration of what should exist — marking its revived session undying
means a LATER bare `resurrect --project <name>` (or the daemon's boot
sweep) finds it in the undying set without needing to re-walk or
re-consult the manifest at all, so flag-mode and manifest-mode revival
converge on the SAME durable set instead of tracking two independent
notions of "what this project wants running." This is deliberately
DIFFERENT from flag-mode's own transfer rule immediately above (which only
ever marks a NEW id when the OLD ledger id it replaces was already
undying) — a manifest-mode revival marks on `Status::Ok` alone, because
there is no ordinary-revive case to protect against here: every manifest-mode
spawn already came from an explicit, operator-authored declaration.

**The picker's node writer (U3, command-defrag lane U; fixed
the batch-poisoning defect below, same phase; relocated to `aoide session
grant undying` bare at the session-surface redesign, command-defrag lane X,
2026-08-28 — bare `aoide session` itself now renders the roster instead).**
`aoide session grant undying` bare opens
a tty multi-select over local sessions AND every registered node's CACHED
sessions (`node_store::load_node_cache`, no live pull); a local row's mark
toggles `state/undying.json` (above), but a NODE row's id lives on the
node, so this file is the write target instead — a confirmed mark appends
`{host: <node name>, dir, agent}` (never a `command`) into the CURRENT
project's manifest, an unmark removes EVERY spec matching `{host, dir,
agent}` (`Vec::retain`, not a first-match removal — a hand-duplicated entry
is cleaned up in one unmark, not one per copy) if any are present. "Current
project" is resolved the exact same way `resurrect`'s bare mode resolves
it — `walk_up` from cwd — and NEVER auto-created: no manifest above cwd
means every node mark/unmark in that confirm is reported `skipped[]` with a
taught reason, while any LOCAL rows in the SAME confirm still write
normally. `dir` resolves via a purely lexical `Path::strip_prefix` against
the current project's own root — the node session's cwd relativizes when it
literally starts with that same root string (the real case for a project
checked out at the same path on more than one host); a cwd that does NOT
relativize has no savable spec AT ALL and is REJECTED before it ever
reaches the manifest, `skipped[]` with a taught reason, the same as the
no-manifest case. There is deliberately no raw-cwd fallback: `save_manifest`
refuses the WHOLE batch on any absolute `dir`, so a fallback spec here would
not merely be an inferior write — it would silently sink every OTHER
legitimate node change queued in the same confirm, reporting them all as
`changed` when nothing was actually persisted. This is deliberately
narrower than `resolve_spec_dir`'s own containment guard (above), which
only ever reads a `dir` that already exists — remote summoning across
genuinely different root paths is U4's door path, not guessed here. Dedupe
on write: an identical `{host, dir, agent}` spec already present is a
no-op, reported as such, never a duplicate row. The manifest write itself
is all-or-nothing per confirm: `changed[]` only ever names a `{node, dir}`
pair AFTER `save_manifest` actually persisted it — a failed save (the
validation refusal above would only ever fire on a hand-corrupted manifest
now that the picker itself never produces an absolute `dir`; a plain I/O
error is the realistic case) folds every pending node change for that
confirm into `skipped[]` instead.

### `state/identity/` — **v0** (P-P1, `docs/architecture/PAIRING.md`)

This instance's ed25519 keypair (`aoide-storage::identity`, the pairing
workstream's substrate — the ceremony itself is P-P2, `state/node-pairing-
inbound.json`/`state/node-pairing-outbound.json` below). Two files, NOT one
JSON record — deliberately split so the sensitive half never shares a file
with anything derivable:

- `ed25519.key` — the raw 32-byte private seed, written ONCE at mint into
  `identity/` (locked to `0700` via `aoide_storage::fs::secure_private_dir`
  before anything is written into it) via
  `aoide_storage::fs::atomic_write_private` — the temp file is created
  ALREADY at `0600` and renamed into place, never `0600`'d after the fact
  — and never rewritten after. **Never a JSON value, never inside a
  `Serialize`/`Deserialize` type, never printed, never logged, never on any
  wire** (`PAIRING.md`'s kill-list) — `aoide identity`'s `--json` output
  below is the ONLY externally-visible shape this identity has.
- `created_at` — a plain ISO-8601 UTC string, `0644` (not sensitive),
  written once alongside the key.

Lazy-minted on first need (`aoide identity`, or a future `aoide pair` — both
route through the same `identity::load_or_mint`); every call after the
first is an idempotent read of the same two files.

**Not the same key `aoided` signs a sealed session credential with (LANE
IDENTITY P-ID1, §4's `seal` field above).** This on-disk keypair's role
stays exactly the node wire (`wire_auth.rs`'s signed A2A requests) — the
daemon's seal key is a SEPARATE keypair, minted in-process via
`identity::mint_ephemeral` and held only in memory, deliberately never
written here or anywhere else on disk. See §4's `seal` paragraph for why.

`aoide identity --json`:

```json
{
  "pubkeyHex": "676d9f745100a03b0a9832e9a8ebb36a140d964289b2d65076c71a7f6b9c36a",
  "fingerprint": "67:6d:9f:74:51:00:a0:3b",
  "nodeFingerprint": "SHA256:c983d5dcff529ca92d36347fe4f425c153ffb380cc54f843a54eae707dc91062",
  "createdAt": "2026-08-25T00:00:00Z",
  "nodeLine": "thinkchiyo = { key = \"ed25519:<hex>\", age = '<binding json>' }   # SHA256:<hex>"
}
```

`pubkeyHex` is the full 32-byte public key, hex, no separator.
`fingerprint` is the same key's first 8 bytes, hex, colon-separated — a
short display label, distinct from P-P2's SAS (short authentication
string), which is derived from BOTH sides' keys plus nonces at pairing
time, not from one side's key alone. `nodeFingerprint` (P-CHARTER) is the
DURABLE one: `SHA256:<lowercase hex>` over the raw 32-byte key. That is the
value two operators compare out of band and the value a charter line's
`#` comment carries; the short label above is never compared across machines
and never a trust input. `nodeLine` is the same key in its pasteable form
(`$AOIDE_ROOT/charters/<mesh>.toml`'s `[nodes]` entry) and is ABSENT, with a
`nodeLineError` beside it, when the age binding it publishes could not be
written. Nothing here is authenticated against a node until the pairing
ceremony below runs.

### `state/identity/age.key`, `state/identity/age-binding.json`, `state/identity/age-retired/` — **v0** (P-SEAL, `docs/architecture/HTTPS-MESH-API.md`)

This instance's **age X25519 key** and the self-signed binding that
publishes it (`aoide-storage::seal`, the one module in the tree that
touches the `age` crate). The key is minted independently of the identity
key and is never derived from its seed, in either direction.

- `age.key` — the private key as the stock `AGE-SECRET-KEY-1…` text an
  `age-keygen` produces (trailing newline), `0600`, in the same `0700`
  directory as `ed25519.key` and written through the same
  `fs::secure_private_dir` / `fs::atomic_write_private` pair. Stored as the
  stock text deliberately: a human with this file and the stock tooling can
  open anything sealed to this node even if Aoide is gone, which is the
  recovery property choosing age buys. **Never a JSON value, never inside a
  `Serialize`/`Deserialize` type, never printed, never in an `Outcome`**
  (`PAIRING.md`'s kill-list, held here by the same mechanical test
  `identity.rs` runs on itself).
- `age-binding.json` — the current self-signed binding: version, purpose
  (`mail-sealing`), the age recipient and its fingerprint, the accepted
  suite list, a monotonic `generation`, `rotatedAt` and the validity
  window, and the identity key that signs all of it. Written by
  `seal::publish_binding`, which is idempotent: a valid binding for the
  current key is returned unchanged, so a door read costs one small file
  read and rotates nothing.
- `age-retired/<generation>.key`, `age-retired/<generation>.until` and
  `age-retired/<generation>.recipient` — a superseded private key, the
  deadline it may still open mail until (the binding it belonged to had that
  `not_after`), and the age recipient it answered to. A container addressed
  to it still opens while the deadline is ahead; once it passes, the
  container is refused `key-retired` and the **private key** is deleted by
  the next successful current-key open.
  `.until` and `.recipient` are the **tombstone** and are never deleted: the
  address a retired key stood at has to outlive the key, or the refusal
  degrades to `open-failed` — which `age` returns just as readily for a
  wrong recipient or a tampered `ct`, so an operator could not tell a
  rotation from an attack and the origin's retry loop learned nothing
  actionable. Three files, not one JSON record, for the same reason
  `ed25519.key` is not JSON: no private key in a serializable shape.

  **Rotation has no operator seam in P-SEAL.** `seal::rotate_age_key` mints
  the new key, writes the tombstone and publishes the next-generation
  binding, and is tested — but nothing in the CLI reaches it. That seam is
  P-CHARTER's, where a node's keys are managed; until it lands, no age key
  retires in the field and the grace/tombstone machinery above is reachable
  only from tests.

### `$AOIDE_ROOT/charters/<mesh>.toml` and `<mesh>.toml.sig` — **v0** (P-CHARTER)

One operator's machines, in one file: `mesh`, `version`, `relays`, and a
`[nodes]` line per node carrying its identity key, its self-signed age
binding, its `address` and its `grant` — plus optional `[status]` and
`[gates]` (MAIL.md §Transit's meanings). Public keys and addresses only,
which is what makes the file safe to keep in a Nix repository; `--file`
points `sign` and `accept` at one kept anywhere, and the signature is then
always `<file>.sig` (appended, never a replaced extension).

**`sign` is the last write to the file.** The signature covers the digest of
the file's own bytes, not a canonical re-serialization of their value, so
`sign` writes the next `version` **in place** (`toml_edit`, comments and key
order intact), hashes exactly what came out, and writes the detached
`frame("aoide/charter-sig", [64 sig bytes, 32 digest bytes])` beside it. Any
later rewrite — a formatter, an editor's trailing newline, a checkout that
changes line endings — invalidates the signature, and the answer is to sign
again, never to normalize on read: a touched file is refused
`charter-tampered`, which the digest carried in the `.sig` is what makes
distinguishable from a key that does not verify.

The `age` value is the binding's own JSON inside a TOML **literal** string
(single quotes) — exactly what `aoide identity` / `aoide onboard` print as
the node line. A literal string is legal there because no field of a binding
can contain a single quote, and it needs no escaping, so the line is
pasteable as printed and hand-editable after.

Both `sign` and `accept` validate the whole document before acting on it:
name grammar (mesh and node names, the same `^[a-z0-9][a-z0-9-]*$` a node
nickname takes), `ed25519:<64 lowercase hex>` keys, one key on one line only
(two names for one key is refused), every binding verifying under the key on
its own line, addresses limited to `poll` / `ssh://…` / `https://…`, grants
drawn from `node_store::NODE_CAPABILITIES`, relays that are nodes of the
mesh, and `[status]`/`[gates]` values in their own vocabularies. Unknown keys
are refused by name (`deny_unknown_fields`).

### `state/mesh/<mesh>/` — **v0** (P-CHARTER)

What THIS node holds for one mesh: the charter in force, and its own record
of who signs it and how far it has seen.

- `charter.toml` and `charter.toml.sig` — the last charter this node
  accepted, byte-identical to what arrived, with the `.sig` that verified it.
  Both are written after every accept step passed, in this order: the `.sig`
  first, then `charter.toml`, then `trust.json` — the mark last, because the
  mark is the claim of application. A failure between the writes therefore
  leaves either a `.sig` beside the PREVIOUS charter (the pair does not
  verify, and the next accept of the same version writes both again) or a new
  charter with a valid `.sig` and the mark not advanced (the next delivery
  re-applies it: the same bytes, the same charter in force, no new key
  material). A local failure is refused `local-io`, its own word — the four
  charter refusals answer for the CHARTER, and this one says the charter was
  fine and this node could not finish writing it.
- `.charter.lock` — the mesh's own lock, held (`flock(LOCK_EX)`, blocking)
  across every read and write of the three files above and nothing else. One
  apply per mesh at a time: without it two applies can both read the old mark
  and the OLDER version can win the write, silently un-applying a revocation
  and leaving the mark below a version that has been applied. Two meshes never
  contend, and no other reader in this crate takes a charter lock.
- `trust.json` — `{ "operator": "<64 lowercase hex>", "versions":
  { "<operator hex>": <highest version applied> }, "rekeyed": [ { "node",
  "from", "to", "version", "at" } ] }`. The key **per operator key** is what
  restarts a mesh's high-water mark on a re-root: the new key's first version
  applies from zero while the old key's mark stays where it was. `rekeyed` is
  the durable mark of the last accepted version's identity-key changes (a
  charter applied by an unattended poll has no person reading its output),
  and the fingerprints in it are `SHA256:<hex>` over the raw node key.

A `trust.json` that exists but does not parse is an ERROR, never "no record":
reading it as nothing would silently reset the trusted key and the mark, which
is the one thing this file exists to prevent. A `charter.toml` that does not
parse reads as none, and the next good accept overwrites it.

The operator key is trusted from either the config line or this record
(`[mesh.<name>] operator`), and the two must agree once both exist: a
disagreement refuses every charter for that mesh `operator-mismatch` until a
human resolves it. Which key signs a mesh is therefore never a guess — it is
read in two places and has to say the same thing.

### `state/operator/<mesh>.key` — **v0** (P-CHARTER)

One mesh's operator key, on the operator's machine only: a raw 32-byte
ed25519 seed, `0600` in a `0700` directory (`state/operator/`), written
through the same `fs::secure_private_dir` / `fs::atomic_write_private` pair
every other private key here uses, never in a JSON shape, never printed,
never in an `Outcome`, never in the Nix store. It signs charters (and, later,
board takeovers) and nothing else, and it is never a node's identity key —
not even on the machine that is both.

`aoide mesh charter init <mesh>` mints it (or keeps the one already there) and
records it as this machine's root; `aoide mesh charter reroot <mesh>` DELETES
it and mints a new one, because trust is replaced rather than added. Both
refuse rather than guess: `init` refuses on a machine that already trusts an
operator for that mesh (its config line or its state record) — that machine is
a node of the mesh, not its root — and `reroot` refuses (before minting,
bumping or signing anything) when this machine's config declares the mesh's
operator key or when its config line and state record already disagree. Losing
the key stops only changes, never the mesh: every node keeps the last charter it
verified.

### `state/age-bindings/<node>.json` — **v0** (P-SEAL)

A peer's accepted binding, one file per node name.

A store of its own rather than a field on `nodes.json`'s record: the
binding is one removable file per node, `nodes.json`'s shape stays what
§7 says it is, and a node removed and re-added inherits no trust —
`seal::binding_for` re-verifies the file against the key ON RECORD on every
read, so a file left behind by a removed node simply fails to verify and is
inert.

The file IS the generation high-water mark: `seal::learn_binding` refuses a
binding whose generation is below the stored one (`stale-binding`), and one
whose generation equals it with different bytes (a conflict nothing here can
order), but only while the stored one still verifies under the pinned key. A
stored binding signed by a key this node no longer holds is no predecessor, so
after a re-key any binding signed by the current key is taken, an older
generation included. An equal generation with identical bytes is a replay of
what is already in force and is a no-op. A binding whose signer is not the
key this node has on record for that name is refused `binding-mismatch`, and
**a node with no key on record at all accepts nothing** — an age key is
accepted only inside a binding signed by a key that was itself pinned.

The comparison is against a file that still verifies **under the key now on
record**, because generations are per identity key: a re-pair with a fresh
identity key writes a fresh generation 1, and a file left by the dead key
must not be a predecessor it is measured against. `node remove` deletes the
file, so a node re-added under the same name inherits nothing.

### `state/mail/containers.jsonl` — **v0** (P-SEAL)

The sealed container's own dedup gate, append-only, one JSON object per
admitted **and filed** container: `originKey`, `toNode`, `msgid`, `digest`.
It is a HUB's and a charter's gate only. A destination never reads or writes
it: a container addressed here is opened and deduped against its box. Writes
run under the stage lock and rotate to `containers.jsonl.1` at 4 MiB, and a
lookup reads both generations.

Separate from the box dedup (the `msgid` already filed in a box) because it
answers a different question at a different time. The box dedup is consulted
*after* an envelope is opened and has no way to decide anything before that;
this gate runs
before the open, which is what makes "a previously admitted duplicate
returns `duplicate`" cost no decryption and no recipient key at all.

The lookup key is the authenticated `(originKey, toNode, msgid)` tuple —
never `msgid` alone, since a relay cannot verify the inner hash and one
origin must not be able to reserve another origin's message id. The
comparison within that tuple is `digest`, `sha256` over the frame of
`ctx ‖ ct ‖ sig`: everything `ctx` covers plus the ciphertext and the
origin signature, and nothing hop-mutable. A retry over another route is
therefore a duplicate, and a `msgid` that reappears with different
immutable bytes is a collision and refuses. A container is recorded only
after its outer origin signature verifies AND it is filed — `seal::
record_admitted` is the caller's write, made once `mail::deposit` returns
`Filed` or `Duplicate`, never from inside `seal::deposit_container`. A
malformed or unverified container is never recorded, and neither is one that
refused after the gate: those re-run and re-answer on a retry rather than
turning into a permanent `duplicate`.

### `state/node-pairing-inbound.json` / `state/node-pairing-outbound.json` — **v0** (P-P2, `docs/architecture/PAIRING.md`)

The pairing ceremony's own parked state (`aoide-storage::pairing`) — two
separate files for the two directions a box can be in mid-ceremony,
gitignored root-runtime `state/` (same tier as `state/identity/` above),
each additive/tolerate-missing (an absent file is simply "nothing
pending", never an error). Ids are STABLE 8-hex-char values
(`gen_request_id`), never array-position — unlike `state/stage/pending.json`
(§4 above), a pairing correlation must survive both processes exiting and
an asynchronous `aoide/pairPoll` arriving arbitrarily later (Design A, task
#119 — this used to be an asynchronous `aoide/pairApprove` callback landing
on A's side; now it's A itself polling B's side, whenever it gets around to
it, possibly long after `aoide pair` exited).

`node-pairing-inbound.json` — requests THIS instance has parked as the
approver (`park_inbound`, written by `aoide/pairRequest`'s handler; one live
entry per requester identity — a fresh request from the SAME `pubkeyHex`
SUPERSEDES whatever this identity already had parked, `approved`-but-unpolled
included, rather than either refusing or coexisting — R3, see §6's park-cap
paragraph for the full rule and its threat condition):

```json
{ "schemaVersion": "0", "requests": [
  { "id": "a1b2c3d4", "pubkeyHex": "<requester's 64-hex pubkey>",
    "name": "box-a", "originAddr": "203.0.113.4", "url": "http://box-a:8710/",
    "requesterNonceHex": "<32-hex>", "approverNonceHex": "<32-hex>",
    "requestedAt": "2026-08-25T00:00:00Z", "expiresAt": "2026-08-25T04:00:00Z",
    "approved": false, "tries": 0, "selfVia": "ssh://khoa@box-a" } ] }
```

`approved` (Design A, task #119 — additive, `#[serde(default)]`, absent on
a legacy record loads `false`): flipped `true` by `aoide pair`
(`mark_inbound_approved`) once THIS instance's own operator confirms the SAS
— purely local, no wire call. Never removed on approval — an approved entry
stays parked, exactly so `aoide/pairPoll` (§6's pairing-wire subsection) can
still find and release it whenever the requester gets around to polling; it
is cleaned up only by the ordinary expiry sweep, same as any other entry.
`tries` (task #120 P3 — additive, `#[serde(default)]`, absent loads `0`):
how many wrong pairing codes have been typed against this entry
(`record_inbound_code_try`), cumulative across `aoide pair`
invocations and across the interactive prompt and scripted `--code` paths
alike; the third cumulative mismatch auto-denies (the CLI's own
`take_inbound` removal, audited `auto-deny-on-code-mismatch`), so a
persisted value is always below 3.
`selfVia` (task #131 — additive, `#[serde(default, skip_serializing_if =
"Option::is_none")]`, absent on a legacy record loads `None` and is never
written back when absent) is the wire's own `selfVia` claim, carried
through verbatim from `aoide/pairRequest`'s params with no validation here
(never eagerly parsed — the same "only ever parsed at dial time" stance
every other recorded `via` string already holds). `aoide pair`
reads it at commit time: present, the resulting node record gets `url:
http://127.0.0.1:<port>/` (loopback-as-seen-from-the-far-side — B, reached
only through A's own tunnel, can never dial `entry.url`'s
requester-observed host directly), where `<port>` is A's OWN door port
parsed off `entry.url` (`aoide-client::commands::port_from_url` — A's own
`self_url` already encodes it; falling back to `AOIDE_A2A_PORT`/`8710`
only when that parse fails, never defaulting to it outright — an earlier
pass of this fix wrongly read B's OWN port here, which names nothing
about A), and `via` set to the claim itself;
absent, the record gets `entry.url` verbatim and `via` stays unset — the
same shape this file's commit path always produced before task #131.

`node-pairing-outbound.json` — requests THIS instance sent as the
requester and is still waiting to poll for approval on
(`park_outbound`, written by `aoide pair`; one live entry per APPROVER
identity — `park_outbound` replaces by id OR by the approver's own
`pubkeyHex`, R3's mirror on the requester's own side, so a re-request under
a fresh id still retires this instance's own stale entry for the same far
identity in the same write):

```json
{ "schemaVersion": "0", "requests": [
  { "id": "a1b2c3d4", "url": "http://box-b:8710/", "name": "box-b",
    "pubkeyHex": "<approver's 64-hex pubkey>", "requesterNonceHex": "<32-hex>",
    "requestedAt": "2026-08-25T00:00:00Z", "expiresAt": "2026-08-25T04:00:00Z",
    "tries": 0 } ] }
```

`tries` (the mutual-code redesign, R1 — additive, `#[serde(default)]`,
absent loads `0`): the exact mirror of the inbound file's own `tries`, one
leg over — how many wrong REPLY codes have been typed against this entry
(`record_outbound_code_try`), cumulative the same way; the third
cumulative mismatch auto-aborts (`take_outbound`, audited
`auto-abort-on-code-mismatch`).

Both are read via `list_inbound`/`list_outbound` (lazy-sweep expired
entries on read, no background timer) and consumed exactly once via
`take_inbound`/`take_outbound` — an inbound entry is taken only by approve
(BEFORE approval) or reject, never by `aoide/pairPoll` itself, which only
ever READS it; an outbound entry is taken once its own confirm-then-commit
lands, or by reject. A pubkey mismatch on a poll's release leaves the
outbound entry exactly as it was, never re-parked or destroyed. Neither
file, nor anything derived from it, ever carries a private key — only the
two sides' public keys and nonces, the same public transcript the SAS
above is derived from. `aoide pair watch` (§6's "Pairing events
feed" subsection, P-P5) re-derives its own actionable set from exactly
these two files via `list_inbound`/`list_outbound` — the events feed a
watcher tails is a trigger only, never a second source of truth for
what's parked here.

### Secrets home — NOT under `state/`, contract lives in `crates/secrets/README.md`

Workstream SECRETS's broker (`aoide secrets serve`) keeps `policy.json`,
`backends.json`, and its own append-only `audit.log` in a SECRETS HOME
directory (`aoide-secrets`'s `home::secrets_home()`: `$AOIDE_SECRETS_HOME`
env override, else a placeholder default until P-V4's nix module provisions
`/var/lib/aoide-secrets`). Deliberately absent from this section, on
purpose, not an oversight:

- It is broker-uid-owned, not operator-uid-owned like every file above —
  `state/` is this box's OPERATOR's gitignored runtime tree
  (`aoide_protocol::aoide_home()`-relative); the secrets home belongs to a
  DIFFERENT (eventually separately-provisioned) uid entirely once P-V4
  deploys it, so folding it under `state/` would misstate who owns it.
- Its shapes are still v0 and still change fast (P-V3 added `totp.secret`
  and the replay ledger's `totp-replay.json` persistence; P-V4 fixes the
  real path and permissions) — `crates/secrets/README.md`'s "Named seams"
  section is the living source of truth, updated in the SAME commit as any
  shape change (this crate's own `AGENTS.md`), rather than a second copy
  here that can drift.
- The FILE shapes (`policy.json`/`backends.json`/`totp.secret`/
  `totp-replay.json`) stay `crates/secrets/README.md`'s "Named seams"
  territory, not this document's — they change with the crate, not with
  this document's release cadence, and nothing outside the `aoide-secrets`
  crate reads them directly.

### Secrets backends — `file`/`age` are the only supported implementations (P-G1, task #70)

`aoide`'s own two built-in backends — `file` (plain `0600` files under
`<secrets_home>/store/`) and `age` (age-encrypted `0600` files under
`<secrets_home>/values/`, decrypted with an identity this crate lazily
mints on the first `age`-backed `put`, never on a `get`) — are the ONLY
backend IMPLEMENTATIONS this crate supports (User ruling 2026-08-23).
`pass`/`gopass`/`bw`/`sops` remain DOCUMENTATION-ONLY presets
(`crates/secrets/README.md`'s "Backend presets"): copy the shape into
`backends.json` by hand, but integrating with any of those tools is
unsupported, untested territory this crate makes no promise about —
`backend.rs` carries no per-backend knowledge of any of the four and no
test in this crate exercises them.

`secrets add` with no `--backend` flag records `age` — the DEFAULT since
P-G1 (`file` was the sole implementation, and a hard requirement, before
it); `--backend file` is the explicit fallback. The default only affects a
brand-new `add`; an already-recorded policy's `backend` field is never
touched by it. A `Backend` may also carry an OPTIONAL third template,
`has` (`#[serde(default)]`, task #70) — `has_value` runs it directly (exit
0 = has a value) when present, falling back to the pre-existing
`get`-and-discard probe when absent, so a `backends.json` written before
this phase loads and behaves identically either way.

**Bounded backend shell-outs (task #74).** Every backend `get`/`set`/`has`
template shell-out, and the `age` backend's own `age-keygen` identity
mint, routes through one bound (`backend::run_backend_command`/
`backend::wait_bounded`): `AOIDE_SECRETS_BACKEND_TIMEOUT` (whole seconds,
env-only, default 10s) caps how long a template may run. Past the
deadline, the WHOLE PROCESS GROUP the shell-out spawned is `SIGKILL`ed —
never just the immediate `sh`, so a pipeline the template itself forked
can't survive as an orphan — and reaped, and the caller gets a taught
error naming the backend, the op (`get`/`set`/`has`), and the env knob —
never the template text, which can't carry a secret value in the first
place (a value only ever rides a template's own stdin/stdout, never its
command line).

**Atomic SET + code-owned built-in templates (task #82).** Both built-in
`set` templates write to a `.tmp` (`file`) / `.age.tmp` (`age`) sibling in
the SAME directory first, then `mv` it over the real destination path — a
`set` interrupted at any point (broker killed, disk full, a timed-out
template) leaves either the OLD value completely intact or a harmless
orphaned `.tmp`/`.age.tmp` file, never a torn value at the real path. A
future `get`/`has` never sees a partial file, and a failed `set` can no
longer destroy a good existing value on its way to failing.
**`backends.json`'s `file`/`age` entries are CODE-OWNED, not
operator-editable** — `backend::resolve_backend` is the one seam
`fetch_value`/`has_value`/`store_value` route through: for these two
recognized built-in names, the `get`/`set`/`has` TEXT stored on disk is
ignored in favor of this binary's own current compiled default, so a
template fix or improvement (this task's atomicity change, or a future
one) reaches every already-deployed `backends.json` the moment the broker
restarts, with no migration step. Presence of the name in `backends.json`
is UNCHANGED — still required, still what `seed_default_backends`/
`backfill_missing_backends` guarantee — only the TEXT under those two
names stops being authoritative. Any OTHER backend name (`pass`/`gopass`/
`bw`/`sops`, or an operator-custom entry) is read from `backends.json`
exactly as stored, unaffected.

**`secrets migrate <name> [--backend <target>]` (P-G2, task #72)** moves a
secret's stored value from its policy's current backend to a target one
(default `age`) with a fixed ordering, never reordered: fetch from the
source → (mint the target identity if needed) → store on the TARGET →
flip and durably save `policy.json` → remove the OLD value LAST. A failure
before the policy save leaves everything untouched (old value in place,
policy unflipped); removing the old value only ever happens after the
flip has already saved, and is BEST-EFFORT — a removal failure is
reported honestly in the success message but never rolls back or blocks
the already-successful migration. Old-value removal is
BUILT-IN-SOURCE-ONLY and path-derived, never a guess: it recognizes
exactly `file` and `age` as source backends (the same paths their own
`set` templates write to) and does nothing for any other backend name,
built-in or not — a `pass`/`gopass`/`bw`/`sops` row, or an operator-custom
entry, is never touched or removed by `migrate`. `migrate` is an admin
command (euid-guarded exactly like `add`/`rm`/`grant`, direct-home, no
socket) with NO cross-process lock against a concurrently-running broker
daemon — a `migrate` racing a live `secrets put`/`exec` against the same
secret through the running daemon is an unprotected window, a known
limitation, not fixed here.

### Secrets wire — the machine-consumer contract (P-V4c, parking P-N2)

`secrets status --json` reads policy metadata through the broker's
`{"op":"status"}` request. A successful wire reply contains `ok`, the
broker's `home`, and `secrets` rows with `name`, `backend`, `requireTotp`,
`consumers`, `automation` (`enabled`, `consumers`), `sharedWith`, `remote`,
and `allowRemoteOrigin`. Backend keys, values, templates, and credential
probes are excluded. The CLI adds `broker: "answered"` and the socket path;
a failed request reports an error with `broker: "unreachable"`, never a
successful empty inventory or a local-file fallback. This is the CLI-only
operator read surface, with the same socket access boundary as `pending`;
it changes no grant, custody, or secret availability state.

Promoted out of "living in the crate only" (the promotion criterion this section
states below) because P-V4c makes it explicit: the unix-socket JSON-lines wire
is a FIRST-CLASS API, not merely `secrets exec`'s private implementation detail.
A service (verba voluntia, an aoide-side Melete model) is meant to speak this
wire DIRECTLY — connect the socket, write a request line, read a reply line —
with no LLM and no `aoide` binary in the loop at all; `secrets exec`/`secrets
put` are convenience wrappers over the same two ops for a human or an agent at a
terminal, not the only door onto them. The canonical implementation (and the one
place a wire CHANGE lands first) is still `crates/secrets/src/broker.rs`'s
module doc — this section restates it for a consumer who never reads this repo's
Rust. **The A2A door and its client are the first real machine consumers of this
wire** (`aoide_secrets::client::resolve_bounded`, exported from this crate as a
library function rather than copied into either caller, per the cross-crate "no
copying" discipline `pkgs/aoide/crates/AGENTS.md` holds): the door resolves its
own inbound `Authorization: Bearer` expectation as consumer `a2a-door` (§6's
security posture), and its outbound node client resolves a per-node bearer to
present as consumer `a2a-client` (§7's `Node.bearerSecret`) — both
self-asserted, both subject to the "consumer is self-asserted" honesty note
below, both using `resolve_bounded`'s bounded, `wait:false` shape so neither can
be wedged parked on a misconfigured `requireTotp` secret the way a human at a
terminal might tolerate. **The CONNECT itself is bounded too (rider task,
alongside #75/#81/#82)** — every client-side op in `aoide_secrets::client`
(`resolve`/`resolve_bounded`/`put`/`pending`/ `approve`/`dismiss`) connects
through a hand-rolled 5-second overall bound
(`aoide_protocol::local_socket::connect_bounded`, over `libc`, since `std`'s
`UnixStream` has no `connect_timeout`), not only the reads `resolve_bounded`'s
own `set_read_timeout` already bounded — a machine consumer hitting a broker
with a saturated accept backlog (plausible when many callers legitimately hold a
parked connection for up to `park::park_timeout()`, default 300s) now fails fast
instead of hanging on the connect syscall itself. The mechanism is a BOUNDED
RETRY of the `connect(2)` syscall on `EAGAIN` (what Linux actually returns for a
saturated `AF_UNIX` backlog — immediately, never `EINPROGRESS`, so there is no
fd event to wait on), plus `poll()` on `EINPROGRESS` (a genuine half-open
connection) — not a single poll loop.

**Transport**: connect `$AOIDE_SECRETS_SOCKET` (else the canonical deployed
path `/run/aoide-secrets/secrets.sock`, P-V4d — corrected from an earlier
secrets-home-relative default after the first live deployment found it sent
an env-less client to the wrong path) as a unix stream socket. One JSON
object per line, newline-terminated, on both sides. A request line holds at
most 64 KiB (65536 bytes), newline excluded. A longer line gets one refusal,
`"a request line is over 65536 bytes; ..."`, and the connection closes.

**The events feed (P-G4, task #77) is a sibling FILE beside this socket, not
a second wire op.** A machine consumer that wants a PUSH signal instead of
polling `resolve`/`pending` may instead tail-follow
`$AOIDE_SECRETS_EVENTS` (else `socket_path`'s own parent directory joined
with `events.jsonl` — the default deployed path is
`/run/aoide-secrets/events.jsonl`, next to `secrets.sock`): one JSON object
per line, the exact bare `{"event": "<kind>", ...}` payload shapes
`crates/secrets/README.md`'s "Broker notifications" documents, capped at
1 MiB (a truncate-to-empty in place past the cap, never rotated — a
consumer tailing it must treat any shrink as "reopen and read from the
new start," the same handling `aoide-secrets`'s own `watch::Follower`
gives it). This exists because the deployed broker unit's
`ProtectHome=true` blocks the OTHER mirrored destination below
(`$AOIDE_ROOT/log`) from ever landing — see that crate's `README.md` for the
full incident and mechanism; this paragraph only states the shape for a
consumer that never reads this repo's Rust. `aoide secrets watch` (the
in-crate consumer) surfaces a parked ask through this feed in about a
second; its own `client::pending` poll remains the AUTHORITY, reconciling
once at startup and again on a 30-second safety tick that is a
RECONCILIATION BACKSTOP (a missed line, a truncation, a broker restart),
not the primary delivery path — see that crate's README's "Watching
events" for the full mechanism.

The framing (P-N2c,
FIX 1): write ONE request line, then read **zero or more INTERIM lines
followed by exactly one FINAL reply line** — an interim line is any line
whose object carries `"interim":true`; the first line without it is the
final reply and ends that request. No final line follows an interim line that
did not reach the client whole. Today the only interim line is the park
announcement below; a future op/mode extends the wire by adding a new
interim shape or a new `op`, never by overloading the final-reply shape or
widening `wait` (a bool, see below) into something richer. The connection
may be reused for further request/reply pairs or dropped after one — but a
dropped connection is NOT free of state: a `resolve` that parked (below) IS
per-connection state, held in the broker's in-memory registry until an
`approve`/`dismiss` from another connection, the timeout, or the hang-up
probe resolves it: it is not delivered to a `resolve` reply from any other
connection. Dropping the parked connection frees its ask at the next
hang-up probe, as `hung-up`.

**`resolve`** — read a secret's value:
```text
-> {"op":"resolve","secret":"<name>","consumer":"<consumer>",
    "argv0":"<cmd>"?,"reason":"<text>"?}
<- {"ok":true,"value":"<value>"}
<- {"ok":false,"error":"<message>"}
```
`argv0`/`reason` are optional; a `totp` is refused (a code is approved, never
resolved). `reason` (P3) is free-text,
self-asserted, DISPLAY-ONLY context for why this ask exists — it only ever
matters when the resolve PARKS (below): it rides onto the parked-ask registry
row, the `pending` reply, and the `parked` events-feed line, for a popup/prompt
surface to show. It never gates anything; `secrets exec` derives it
automatically from the wrapped command when `--reason` isn't given
(`crates/secrets/README.md`'s "Secrets wire" section has the full derivation).
Error strings (never containing the secret's value): `"secret not found"`;
`"consumer not authorized for this secret"`; `"requireTotp is set but no TOTP
enrollment exists on this host yet"`; `"requireTotp is set but no totp code was
provided"`; `"malformed totp code"`; `"totp code invalid or expired"`; `"totp
code already used"` (replay); the budget's refusal, which names the spend and
the next step's start and never carries a code (ruling 44, "Invariants held" in
`crates/secrets/README.md`); `"unknown backend `<name>`"`; `"backend `<name>`
exited <status>"` (the backend's own stderr never rides this reply — it is
`eprintln!`'d to the broker's own stderr only).

**Parking: a `requireTotp` resolve WAITS instead of being refused outright.**
A resolve carries no code, so when a policy's `totp_required` is `true` and an
enrollment exists on this host, the broker PARKS the ask (`wait:false` refuses
it at once instead). It registers
`{id, secret, consumer, requestedAt}` in an in-memory registry and holds the
REQUESTING CONNECTION open — never storing or fetching a value at this
point — until an operator completes it from a SEPARATE connection
(`approve`/`dismiss` below) or a timeout elapses. The connection's own
thread blocks on this wait; the broker's accept loop itself never blocks
(thread-per-connection, `crates/secrets/src/broker.rs`'s module doc), so
every OTHER connection — including a totally unrelated `resolve` — is
admitted and served normally while one sits parked. A `resolve` that
carries a `totp` is refused before the gate runs, and nothing parks. An
`automation`-open listed consumer (the gate
above) never parks either, exactly as it never required a code before.

**The park announces itself (P-N2c, FIX 1).** The instant an ask parks, the
broker writes an INTERIM line (this section's Transport paragraph) down the
SAME requesting connection, before ever blocking on the wait:
```text
<- {"interim":true,"parked":true,"id":"<id>",
    "timeoutSecs":<N>,"expiresAt":<unix-seconds>}
```
`expiresAt` is the unix time the park ends, `now` plus `timeoutSecs`. A broker
that predates it sends the line without the field, and a caller treats the
field as optional. Then the final reply (granted/denied/dismissed/timed-out)
comes as described below, and the audit's status words are listed with the
approve reply. An interim line that does not reach the client whole ends the
ask as `unreachable`, and nothing more is written on that connection. Without
this line a caller has no way to learn its own
ask's id short of a separate `pending` call raced against the park — `aoide
secrets exec` prints it to STDERR as `parked as ask <id> — complete with:
aoide secrets approve <id>  (or dismiss <id>); times out in <N>s` so an
interactive caller is never left staring at a silent hang
indistinguishable from a wedged broker. `aoide secrets exec` never asks for a
code (ruling 87): it prints that line and waits, reading nothing from stdin,
until the park is approved from another process or times out, and it sends no
approve op of its own.

**A connection is bounded.** The broker serves at most 128 connections at
once, and one peer uid at most 16 of them. The caps and every timeout are
compiled in, not env knobs. A connection that arrives while 128 are open gets
one refusal line, `"ok":false` with an `error` that names the cap, and is
closed. A connection whose uid already holds 16 gets the same shape of
refusal, its `error` naming the uid's cap, and no other uid is affected. A
connection whose uid cannot be read shares one bucket with the others that
cannot be read, and its `error` says so. A connection that goes 10 s without
sending a byte is closed with no reply. A reply has one 10 s budget across all
of its writes: a connection that does not take the whole reply within it is
closed. A request line must complete within 10 s of its first byte, and blank
lines do not restart that clock, so a client that trickles bytes is closed at
the deadline. A parked `resolve` is not reading, so its park timer ends it, or
the broker's hang-up probe does within 250 ms of its client closing the socket.
The costs are part of the contract: a silent client holds a slot for up to
10 s, so 128 of them refuse other callers for that window; there is no
lifetime cap, so a client that keeps sending complete requests keeps its slot
for as long as it sends, and only the per-uid cap bounds that; and a user
running more than 16 connections at once is refused. A pending reply at the
default park cap can carry up to about 384 KiB of consumer, reason and argv0
(32 parks, 4 KiB each, in three fields), which its reader must take within
10 s: about 39 KiB a second.

A process at the person's own uid that keeps sending complete requests, each
inside the read timeout, is an accepted residual (ruling 111). An idle cap
would be a made-up limit (ruling 72), and it is beaten by sending sooner.
Sixteen of them refuse the person's own `exec`, `pending` and `approve` calls
with `"this uid already holds its 16 connections; close one and retry"` for as
long as they run, approve included. The person finds the holder with `ss -xp`,
which names the process behind each unix socket, and stops it. Same-uid code
can already stop the conductor and the terminal (ruling 29).

**A parked field is bounded.** A consumer, reason or argv0 over 4 KiB or 60
lines is refused at park, and so is one holding a control or invisible
character: the reply names the field and the rule, and nothing parks. The
bound is the approve dialog's cap. The argv0 is kept whole, never clipped.

**Ids are nonce-prefixed (P-N2c, FIX 4), not a bare counter.** An id has the
shape `<4-hex-nonce>-<counter>` (e.g. `3f2a-7`) — the nonce is 2 random
bytes read once per broker process start and shared by every id that
process ever mints; the counter still increments per-ask, unreused, exactly
as before. This exists so a held id can never silently address a DIFFERENT
ask after a broker restart: the counter alone would restart at 1, so a
stale id typed against a freshly-restarted broker could otherwise approve
an unrelated ask that happens to reuse the same small number. An id whose
nonce doesn't match the CURRENT process's — including any pre-P-N2c bare-
counter id — is simply unknown, the same `"unknown pending id"` error a
never-existed id gets; it is never routed to a same-numbered ask under a
different nonce.

**A registry-wide cap bounds how many asks may park at once (P-N2c, FIX
3b)**, default 32, `AOIDE_SECRETS_PARK_CAP` env override (whole number;
same env-only precedent as the timeout knob below). Beyond the cap, a
codeless `resolve` gets the SAME immediate refusal `wait:false` produces
(never a park), with a reason naming the cap and its env knob so a caller
knows to retry inline or wait for an operator to clear a pending ask. This
exists because an unbounded in-memory registry is an unbounded-memory
denial-of-service surface; the cap makes that bound explicit and
operator-tunable instead of implicit.

`resolve` gained one new optional field:
```text
-> {"op":"resolve","secret":"<name>","consumer":"<consumer>","wait":false}
<- {"ok":false,"error":"requireTotp is set but no totp code was provided"}
```
`wait` is optional and defaults to `true` (absent = wait/park, the new
default behavior) — `wait:false` restores the EXACT pre-P-N2 immediate
refusal for a machine caller that has no way to type a code. There is no
CLI flag for this — it is wire-only, reachable only by a direct socket
speaker (this section's own "first-class API" framing above).

On timeout (default 300 seconds, `AOIDE_SECRETS_PARK_TIMEOUT` env override
in whole seconds — no config-file knob exists in the secrets home for this;
env-only, same precedent as `AOIDE_SECRETS_HOME`/`AOIDE_SECRETS_SOCKET`),
the parked connection gets:
```text
<- {"ok":false,"error":"the pending TOTP ask for `<name>` timed out after
    <N>s (AOIDE_SECRETS_PARK_TIMEOUT to change the default) — run it again to
    park a new ask, or approve the next ask before it expires with
    `aoide secrets approve <id>`"}
```
naming the timeout, the env knob, and BOTH completion paths. The ask is
removed from the registry once it times out, and its id is remembered among
the 64 most recent timeouts. A late `approve` against that id gets
`"ask `<id>` timed out before a code was given, so nothing is parked under
it; run the resolve again"`. A late `dismiss` gets `"unknown pending id
`<id>`"`, the error a never-existed id gets.

**`pending`** — list every parked ask (never a value):
```text
-> {"op":"pending"}
<- {"ok":true,"pending":[{"id":"<id>","secret":"<name>","consumer":"<consumer>",
    "requestedAt":<unix-seconds>,"peerUid":<uid-or-null>,
    "reason":<string-or-null>,"argv0":<string-or-null>,
    "origin":{"username":<string-or-null>,"pid":<int-or-null>,
    "comm":<string-or-null>,"hostname":<string-or-null>}},...]}
```
Never errors (an empty queue is `{"ok":true,"pending":[]}`); not audited —
a read of in-memory state only, same precedent `session pending list` already
sets. `peerUid` (task #73) is ADDITIVE over the pre-#73 shape — the
kernel-truth `SO_PEERCRED` uid of the connection that parked this ask
(`null` when it could not be read), alongside the pre-existing
self-asserted `consumer` name; see "Peer identity" below. `reason`/`origin`
(P3) are additive again — `reason` mirrors whatever the parking `resolve`
sent (above); `origin` is best-effort "who/where," captured ONCE at park
time from the SAME `SO_PEERCRED` stamp `peerUid` reads (username/pid/comm)
plus the broker's own hostname — every field UNTRUSTED DISPLAY DATA,
`null` per field when unknown, never an error.

`argv0` (the program the wrapped command names, from `secrets exec`) is
additive too. A park refuses a `reason` or `argv0` that holds a control,
format or invisible character, or one over 4 KiB or 60 lines, so what
`pending` shows is what the requester sent. Both are the requester's own
words. The conductor and `approve` label them as claims. The CLI adds
`originLine` to each ask in `secrets pending --json`: the origin as one
display line, built from the cleaned origin fields. The broker's wire does
not carry it.

**`approve`** — complete a parked ask with a code, releasing the value down
the ORIGINAL parked connection (never this reply):
```text
-> {"op":"approve","id":"<id>","totp":"<code>"}
<- {"ok":true}
<- {"ok":false,"error":"<message>"}
```
Validated with the RFC 6238 verify + single-use replay ledger every code
check uses.
An invalid/expired/already-used code leaves the ask PARKED (never removed)
and the ledger UNBURNED, so a caller can simply retry with the right code,
until the step's wrong-code budget is spent (ruling 44);
only a code that validates resolves the ask one way or another. Errors:
`"unknown pending id `<id>`"`; `"malformed request: `id` is required"`;
`"malformed request: `totp` is required"`; the timed-out refusal above, for
an ask that timed out; plus every `resolve`-shaped TOTP error above, and the
budget's refusal (`"totp code invalid or expired"`,
`"totp code already used"`,
...). This reply NEVER carries a `value` field — the value only ever
reaches the ORIGINAL parked connection's own `resolve` reply. That connection
writes the reply itself and reports how the write went. This reply waits for
that report, holding no lock: at most the reply budget (10 s) after the reply's
write starts. An approve that lands while the parked connection's interim line
is still being written also waits for the rest of that line, at most another
10 s, since each write has its own budget. The reply is `{"ok":true}` only when
every byte was written.
Otherwise it is `"ok":false`, and the audit line's `status` says what the
write did:

- `granted`: every byte was written. The value counts as handed over.
- `undelivered`: no byte was written. The `error` is `"approved, but the reply
  was not written: no byte of it was sent, so the value was not handed over"`.
- `partial`: the write failed or ran out of budget after part of the reply.
  The `error` is `"approved, but the reply was cut after N of M bytes: part
  of the value may have reached the client, so treat it as exposed"`, and
  the line says `N of M bytes`. The value counts as exposed.
- `unconfirmed`: the parked connection ended before it reported how the write
  went, which happens only when it died: its receipt was dropped unsent. The
  `error` is `"approved, but the parked connection ended before it reported how
  the reply went: the value may have reached the client, so treat it as
  exposed"`.

`granted` is the only status with `"granted":true`. The parked resolve's own
audit line carries the same `status` for an approved ask (granted, partial or
undelivered). A park that does not complete writes one of these words instead:

- `timed-out`: its timer ended it.
- `hung-up`: its client closed the socket, and the hang-up probe saw it.
- `unreachable`: its interim line did not reach the client whole, so the ask
  was dropped and no value was released.
- `dismissed`: a `dismiss` ended it.
- `denied`: nothing was released. The ask was refused, or a step failed (a
  policy-file or backend read, or an approve that took the ask and ended
  without answering). The reason says which.

A failed TOTP-secret read ends that approve alone: its approve line says
`denied`, and the ask stays parked.

No completed notice is sent unless the status is `granted`.

On a pipe, `secrets approve` reads the code as one stdin line of at most 256
bytes, newline excluded. A line past 256 bytes is refused,
`the line is longer than 256 bytes, so it is not a code`, and nothing past the
257th byte is read. A code on a pipe is read the same as one typed at a
terminal: a terminal check is fakeable by any process with the person's uid,
so the broker cannot tell the two apart. What that leaves: an agent the person
hands a code to can approve its own park from its own pane. This is ruling
29's residual, and it stays until the phone key.

**`approve` re-runs the FULL authorization gate at release time (P-N2c, FIX
2), not just the TOTP check.** Before this fix, `approve` validated only
the code and then fetched by backend/key — a `secrets revoke` issued WHILE
an ask sat parked did nothing to stop that ask's eventual release, and the
same gap would have silently bypassed a future `remote` gate too. Now,
AFTER the code validates (so it is consumed from the replay ledger either
way — this is deliberate: a burned code beats a reusable one, even on a
path that goes on to deny) and BEFORE any value is fetched, the broker
re-checks the SAME exists + consumer-authorization gate `resolve` itself
runs, against the ask's STORED consumer. A revoked/removed consumer at this
point denies BOTH replies — the approver's own `approve` reply and the
original parked caller's `resolve` reply get the identical
`"consumer not authorized for this secret"` (or `"secret not found"`)
error; the ask is removed from the registry either way, never left
dangling.

**`dismiss`** — refuse a parked ask outright, no code needed, and
**peer-uid-gated (task #73)**:
```text
-> {"op":"dismiss","id":"<id>"}
<- {"ok":true}
<- {"ok":false,"error":"unknown pending id `<id>`"}
<- {"ok":false,"error":"<peer-uid-mismatch refusal, names both uids>"}
```
The parked connection gets `{"ok":false,"error":"the pending TOTP ask was
dismissed before a code was provided"}` on its own `resolve` reply (P-N2c:
no "by an operator" claim — any member of the consumers group that can
reach the socket can dismiss, not only an operator, so the message no
longer asserts who); the dismisser's own reply only confirms the dismissal
happened. **Task #73 narrows who "any member... that can reach the socket"
actually means**: the dismissing connection's own kernel-truth peer uid
(`SO_PEERCRED`, "Peer identity" below) must match the ask's OWN stamped
peer uid (recorded at park time), or the broker's own effective uid — an
unmatched dismiss is refused with a taught error naming both uids, and the
ask is left exactly where it was (never consumed by a failed unauthorized
attempt). An unidentified dismissing connection (peer cred unreadable) is
NEVER authorized, even against an ask whose own peer uid is also
unidentified — fail closed, never open, on a missing kernel fact. `approve`
is UNCHANGED by this — it stays open to any local caller reaching the
socket; the TOTP code is its gate, not identity.

Audit (both destinations, name-only, same discipline as `resolve`/`put`):
park/approve/dismiss/timeout each write one line — the id, the secret name,
the consumer (park only), and the outcome — never a value, never a code.

**The automation gate (P-N1) narrows, never widens, `requireTotp`.** A
policy's `automation` field (`{"enabled":<bool>,"consumers":[<name>,...]}`,
absent on an old `policy.json` means `{enabled:false,consumers:[]}`) can
only ever RELAX the TOTP requirement for the consumers it names — it can
never impose one, and it never touches the `consumers`-authorization gate
above it. Gate order is: exists -> consumer authorized -> remote-origin
(P-ID4, below) -> TOTP required
(`requireTotp AND NOT (automation.enabled AND the requesting consumer is
IN automation.consumers)`) -> fetch. When `requireTotp` is `false`,
automation has nothing to relax and every caller resolves exactly as
before this field existed; when `requireTotp` is `true` and automation is
CLOSED (`enabled:false`) or the requesting consumer isn't LISTED, `totp`
is checked exactly as it always has been. Admin commands: `secrets automate
<name> on|off` flips `enabled`; `secrets automate <name> grant|revoke
<consumer>` edits `consumers` (same name validation as every other
consumer/secret name in this crate). **Honesty note, same shape as
`resolve`'s own `consumer` field above:** `automation.consumers` names are
matched against the SAME self-asserted wire `consumer` field, so an
automation-open secret is effectively code-free for any local socket
caller claiming a listed name — the sealed session credential (§4's
identity section) authenticates the calling SESSION and its origin CLASS,
never this string, so consumer-NAME authentication remains a separate,
unbuilt axis. This is a documented limitation, not a bug, mirroring the
replay-ledger ruling `crates/secrets/AGENTS.md` already carries for the
identical reason.

`policy.json` also gained a `remote` boolean (P-N1, default `false`,
absent on an old file means `false`). **No behavior change today** — no
non-local entry point onto this broker exists yet — but it is a crate
invariant (`crates/secrets/AGENTS.md`): every non-local entry point added
later (mesh replication, a network door) MUST refuse a secret whose
`remote` is `false` before ever touching its backend. `secrets expose
<name> on|off` flips it.

**The origin gate (LANE IDENTITY P-ID4) — `allowRemoteOrigin`, the third
policy axis, and the first real consumer of the sealed session
credential.** `policy.json` gained an `allowRemoteOrigin` boolean (default
`false`, absent on an old file means `false`; `secrets allow-remote-origin
<name> on|off` flips it, same admin family as `expose`). The three axes
are distinct and never conflated: `remote` = may this secret be SERVED
through a non-local entry point (transport); `automation` = may a listed
consumer skip TOTP (code); `allowRemoteOrigin` = may a session that a
REMOTE NODE created resolve this secret LOCALLY (caller provenance). The
broker resolves each connection's caller from kernel facts alone —
`SO_PEERCRED` pid -> real `/proc` ancestry -> sealed session record ->
seal verified against the daemon's LIVE `ping`-fetched public key
(`aoide_storage::attest::attested_caller`, the SAME walk/verify the send
gate uses, fresh-starttime pid-reuse defense included; nothing the wire
asserts ever enters this) — and a caller whose sealed `originClass` is
`node:*` is refused, before the TOTP/park branch, unless the secret's
`allowRemoteOrigin` is on; the refusal names the flag, the session, and
its origin, and audits name-only. **The boundary, exactly:** this gate
NARROWS positively-attested remote-origin sessions; it does not
authenticate local ones. An UNIDENTIFIED caller (no sealed session in its
ancestry, an unreachable daemon, an unreadable roster) is NOT refused by
this gate — same-uid honesty (OQ1-A) means local unidentified callers
were always admitted, and this gate keys ONLY on positive attestation.
The same residual composes through the reseal sweep: a same-uid process
can append an unsealed roster row asserting `origin: local` for its own
pid, and the daemon's sweep signs whatever origin the row asserts —
laundering a forged local class into a POSITIVE attestation, not merely
detaching into unidentified. Both shapes are the one OQ1-A attacker;
neither is closable without OQ1-B or an authenticated registration path.
In the packaged cross-uid deployment (`modules/dendrites/aoide-secrets.nix` runs
the broker as the `aoide-secrets` system user) the operator's daemon
socket (`0600` inside their `0700` `$XDG_RUNTIME_DIR`) and their
`state/stage/sessions.json` are both unreachable from the broker, so
every caller there resolves UNIDENTIFIED today — the gate bites wherever
the broker runs as the operator's own uid (the cargo-only/dev deployment
`crates/secrets/src/home.rs` documents); a cross-uid attestation channel
is a named, deliberately-unbuilt remainder, not an improvised file drop
(a pubkey file next to a same-uid-writable roster is exactly the channel
the identity section above rules out). Consumer-name authentication
remains a separate, unbuilt axis — the seal authenticates the SESSION and
its CLASS, never the self-asserted `consumer` string.

**`put`** — write a secret's value (P-V4c; `overwrite`/`exists`/`replaced`
added P-67, "warn before overwrite"):
```text
-> {"op":"put","secret":"<name>","value":"<value>","overwrite":<bool>?}
<- {"ok":true,"replaced":<bool>}
<- {"ok":false,"exists":true,"error":"<message>"}
<- {"ok":false,"error":"<message>"}
```
`put` is an admin mutation: the broker refuses it unless the peer's uid is
the broker user (the same `admin_gate` as `{"op":"admin"}`; the error reads
`secrets put must run as the broker user …` and the CLI teaches `sudo -u
aoide-secrets aoide secrets put <name> …`). It carries no `consumer` field,
and is NEVER gated by `requireTotp` — `put` is CLI-only/admin-side (never
agent-facing), so there is no separate consumer identity to authorize and no
code check to run (`crates/secrets/src/broker.rs`'s
module doc has the full reasoning). `put` never creates a policy — `secrets
add` owns that — so error strings mirror `resolve`'s policy-side ones:
`"secret not found"`; `"backend `<name>` has no `set` template"`; `"backend
`<name>` exited <status>"`. The granted reply carries no `value` field at
all — nothing to leak, since `put`'s payload flows client-to-broker, never
back.

`overwrite` is OPTIONAL — absent means `false`. When it is false and the
named secret ALREADY has a stored value (probed via the SAME `get` template
`resolve` would run, broker-side only — `crates/secrets/src/backend.rs`'s
`has_value`), the broker refuses with the distinct `{"exists":true}` flag
above rather than silently overwriting; a consumer of this wire must check
`exists`, never string-match the `error` text, to detect this case. Sending
`overwrite:true` stores unconditionally and reports whether it replaced an
existing value (`"replaced":true`) or was a first-ever store
(`"replaced":false`) — `secrets put`'s own `--force` flag is what sets
`overwrite:true` on the wire; without it, a CLI caller on a terminal is
prompted `y/N` and, on yes, retried with `overwrite:true` automatically.
**Wire compatibility**: an OLD client (no `overwrite` field at all) talking
to a NEW broker now gets the `exists` refusal on a second `put` instead of
a silent overwrite — a deliberate tightening, not a bug, since absent has
always meant `false`. A NEW client talking to an OLD broker has its
`overwrite` field silently ignored (old brokers accept and discard unknown
fields) and the put silently overwrites, exactly as every `put` did before
this feature — acceptable during a mixed-version deploy window, not a
regression from before P-67 existed.

**Malformed-request errors** (any op): `"malformed request: not valid
JSON"`; `"malformed request: missing `op`"`; `"unknown op `<name>`"`;
`"malformed request: `secret` and `consumer` are required"` (`resolve`);
`"malformed request: `secret` is required"` (`put`); `"malformed request:
`id` is required"` (`approve`/`dismiss`); `"malformed request: `totp` is
required"` (`approve`).

**The trust model — two gates, not one.** Reaching the socket AT ALL is
gate one: the socket is `0660`, group `aoide-secrets-access` (P-V4's
deployment) — anything that can connect has already proven group
membership, which is a coarse, host-level "this uid may talk to the
broker" boundary. `policy.json`'s per-secret `consumers[]` list is gate
two, finer-grained, keyed on the wire's `consumer` field.

**Honesty note: `consumer` is SELF-ASSERTED.** Nothing on the wire
authenticates it — any process that has already cleared gate one (socket
group membership) can claim to be any consumer name and receive that
name's grants. This is a documented, deliberate limitation, not a bug:
authenticated consumer identity is a separate, not-yet-planned scope
(#51-adjacent — the same honesty note the replay ruling in
`crates/secrets/AGENTS.md` already carries for the identical reason). A
policy's `consumers[]` list is a courtesy label on top of the real
boundary (socket group membership), not a cryptographic one, until that
lands. **Task #73 does not change this** — see "Peer identity" immediately
below for the separate, orthogonal fact it DOES add.

**Peer identity (`SO_PEERCRED`, task #73).** Every accepted connection's
kernel-truth `uid`/`gid`/`pid` is read once, at connection start, via
`SO_PEERCRED` (`crates/ground/src/peercred.rs`) — the connecting
process's REAL uid, verified by the kernel, independent of anything the
wire request itself claims. A read failure is an UNIDENTIFIED connection
(`None`), never a panic, never a fabricated uid; every decision keyed on it
fails CLOSED, never open. This is recorded ALONGSIDE the self-asserted
`consumer` name above, never in place of it — `consumer` is still
unauthenticated; the peer uid is a separate fact. Two places this fact is
used: `pending`'s reply carries each ask's stamped `peerUid`
(additive field, above), and `dismiss` is gated on it (above) — every
resolve/park/approve/dismiss/put audit line also carries the acting
connection's peer uid now, alongside the pre-existing self-asserted name.

**Admin mutations (task #79) — a new op family, built on Peer identity
above.** Every admin CRUD command (`add`/`rm`/`grant`/`revoke`/`set-totp`/
`automate`/`expose`/`migrate`) is now reachable over this SAME socket, as
the daemon's SINGLE-WRITER path — the live broker becomes the one process
serializing every `policy.json`/backend-store mutation, closing the TOCTOU
a concurrent `put`/`exec` and an admin command used to have when both raced a
direct-home write:
```text
-> {"op":"admin","command":"add","name":"<name>","backend":"<backend>","key":"<key>","requireTotp":<bool>?,"consumers":[<name>,...]?}
-> {"op":"admin","command":"rm","name":"<name>"}
-> {"op":"admin","command":"grant"|"revoke","name":"<name>","consumer":"<consumer>"}
-> {"op":"admin","command":"set-totp"|"expose","name":"<name>","state":"on"|"off"}
-> {"op":"admin","command":"automate","name":"<name>","action":"on"|"off"|"grant"|"revoke","consumer":"<consumer>"?}
-> {"op":"admin","command":"migrate","name":"<name>","target":"<backend>"}
<- {"ok":true,"message":"<summary>","changed":["policy:<name>"]}
<- {"ok":false,"error":"<message>"}
```
`changed` is empty on an idempotent no-op, the same discipline every CLI
`Outcome` already holds.

**Gate: ONLY the broker's own effective uid, full stop — stricter than
`dismiss`'s.** Where `dismiss` (above) admits either the ask's own stamped
peer uid or the broker's own uid, `{"op":"admin"}` admits ONLY the
broker's own effective uid — reusing the SAME wording the direct-write
path's admin-identity guard already gives (root explicitly refused, not a
bypass — "plain `sudo` runs as root, and root CAN write here regardless of
file ownership"), so a refusal here teaches the identical fix. An
unidentified connection (peer cred unreadable) is refused outright, the
same fail-closed default `dismiss` holds.

**The CLI tries this socket FIRST; a direct write is the no-daemon
fallback, never a silent downgrade past a live one.** `aoide secrets
<command>` connects and sends the `{"op":"admin"}` request above; only when
the connect itself fails with "nothing is listening" (no socket file, or a
stale one with nothing behind it) does the CLI fall back to writing
`policy.json` directly (the pre-#79 behavior, still euid-guarded the same
way). Any OTHER socket failure — including the broker's own authoritative
`{"ok":false}` denial — is reported as the command's result outright,
never silently downgraded into the fallback; a live-but-sick daemon can
never be bypassed into a direct write racing underneath it. Every admin
command's `Outcome` names which path actually ran (`data: {"path":"broker"}`
or `{"path":"direct"}`).

If a secrets file shape ever needs to be READ by something outside the
`aoide-secrets` crate (a future admin tool, a debugging script), that is the
signal to promote its shape into a numbered subsection here — nothing
about "broker-owned" is permanent, only "not yet a cross-crate contract".

---

## 5. Rice shape — **v3**

A **rice** (rice) is a committed, **host-agnostic** score. The design thesis:
a rice is host-agnostic; ANY host in the fleet performs it by naming it, and
the performance adapts to that host's specifics and its enabled dendrite
set. The **venue (host) decides its instruments; the rice carries the notes
and the choice of who plays each part.**

### Selection — the host module

A host names its rices in its own module, under two `habit.rice` keys. The
constructor reads them in the gate pass, before any module graph exists, and
`lib/rices.nix`'s `hook` answers habit's three rice hooks from them. The
flake exports that file as `lib.rices`, a function of `{ lib, ricesRoot,
discovered }`, where `ricesRoot` defaults to Aoide's own rices and
`discovered` (name to directory, `null` by default) takes rices already found:
the merge's registry, or a consumer's `riceDirs`. A consumer takes its hook:
`(lib.rices { inherit lib; ricesRoot = dir; }).hook { registry }`. The earlier
exports `selectionModule`, `check` and `riceModules` are gone with no
compatibility shim.

A host whose rices come from SEVERAL directories — Aoide's and its own — takes
them as one: `lib.rices.merge { inherit lib pkgs; books = [ aoide.ricesRoot
./rices ]; }` returns `{ registry, dir }` and `lib.rices`'s record over the
merge. `registry` maps each rice name to its directory inside the book that
defines it; `dir` is the merged directory as a store path, built from that same
registry. One call answers both, so the record's rices, the registry they resolve
through and `dir` cannot disagree. Merge runs before borrow resolution: a rice may
borrow a slot from a rice in another book. A rice name that two books define
throws, naming the rice and every book that defines it
(`'<n>' is in <book> and <book>`); rename one, or drop it from a book.

The record discovers through the registry, so the rice hook, borrow resolution
and the built-in set read the input books and never the merged derivation: a
merged host evaluates under `allow-import-from-derivation = false`. Only the strillix
lane's paint rices consumes `dir`'s contents, and it takes the registry too.

```
hosts/<host>/default.nix                      lib/rices.nix  hook { registry }
─────────────────────────────                 ───────────────────────────────────
habit.rice.declared = "sonata";   ──┬──────►  aggregations.<rice> = rices/<rice>/rice.nix
habit.rice.available = [ ];       ──┼──────►  built-in set (declared ∪ available, closed under borrows)
                                  ──┴──────►  habit.aggregation.<declared>.enable   (host only)
                                  ──────────►  extraModulesFor: checks, then
                                               rice/borrow/ricesRoot/riceDirs,
                                               strillix.rice, strillix.rices.{builtIn,greeter}
```

- **`declared`** is the rice this host PERFORMS. It becomes the platform fact
  `strillix.rice` and selects that rice's body as an aggregation on the host: the
  `system` half, and the `home` half for every Home Manager user with
  `home.enable = true` (habit v0.5.0: a host-selected group's home half reaches
  each such user, as if it had selected the group). On a host with more than one
  such user, every one of them performs the home half unless it opts out; that
  is the v0.5.0 reach, not a per-user choice this rice makes. Only the declared
  rice's body is ever imported. A user who should not perform it opts out per
  aggregation: `habit.users.<u>.aggregation.<rice>.enable = false;`.
- **`available`** is what the host builds in but does not perform: staged live
  without a rebuild, theme not active. Its folder ships (widgets, templates,
  packages, `builtin.json`), its body is never read.
- **`rices/<rice>/`** is a rice only if it holds a `rice.nix`. A folder
  without one is discovered (the manifest is right to see a rice being
  written) and can never be selected.

The hook's checks run before the module list is assembled, and each names what
it was given:

| Check | Refusal |
|---|---|
| an unknown name in `declared` or `available` | `'<n>' is not in the rices; discovered: …` |
| a selected rice with no `rice.nix` | `rice <n> has no rice.nix` |
| a second rice's aggregation enabled by hand (exclusivity) | `rice aggregation <n> is enabled, but habit.rice.declared = …` |
| a rice folder named like an aggregation (name collision) | `… share a name with an aggregation` |

A host that names no rice performs none: `strillix.rice` is null, no body is
imported, and no paint lane is selected by a rice. The platform asserts that
a built-in rice is painted by the strillix runtime
(`modules/nucleus/assertions.nix`), so a host that overrides the providers
away is refused by name.

`sonata` is the shipped standard, the guaranteed-present baseline every fleet
member can opt into by name.

### The body

`rices/<name>/rice.nix` is an ATTRSET, never a function: habit reads it
as data and imports only what it selects. Its shape:

```nix
# rices/<name>/rice.nix
{
  system = {
    providers = {                 # WHO fills each component slot (habit's provider sets)
      bar = "strillix";
      launcher = "strillix";
      powermenu = "strillix";
      notifications = "strillix";
      wallpaper = "strillix";
      dock = "strillix";
      calendar = "strillix";
      switcher = "strillix";
      lock = "strillix";
      greeter = "strillix";
    };
    module = { lib, rice, borrow, ... }: {   # WHAT the paint is: theme, layout
      config = lib.mkDefault {
        strillix.theme.palette = { bg = "…"; fg = "…"; accent = "…"; urgent = "…"; };
      };
    };
  };
}
```

- A body takes only `description`, `system` and `home`. A half takes only
  `members`, `providers` and `module` (habit's `readBody` refuses anything
  else, naming the file). `providers` implies the member it names is selected.
- `module` is a module: its arguments are the module system's, plus `rice` and
  `borrow` (below). Name only what the module uses and keep the `...`.
- **Every value a rice module sets is under `lib.mkDefault`**, once for the
  whole module: `config = lib.mkDefault { … };`. The module system pushes that
  priority down through option sets to each option, so a rice is a default: a
  host's plain value outranks it, and the order the group's modules land in
  decides nothing. `strillix.theme` and its `palette`, `bar`, `notif`, `window`,
  `geometry` and `fonts` tiers are plain option sets, so a host's plain value
  outranks only the value it names. A venue's colours go through `override` (§1,
  the tier the venue authors); the stage twin takes the rice's colours from its
  `theme.json`, so a direct host colour write reaches the bake alone. Three
  theme values are whole units, where a host value replaces the rice's whole
  one: `base16` (a host scheme must name all sixteen slots; one slot is
  `override.base16`'s job), `fonts.monospace` (a face) and `override` (the
  host's own tier). `strillix.layout` is a single option, so a host value
  anywhere in it replaces the rice's whole layout. Any
  `wayland.windowManager.hyprland.*` key is refused in a rice outright, whatever
  its priority: a rice sets no Hyprland keys.
- **Who wins**, strongest first:
  1. the host's plain values;
  2. a user's opt-out (`habit.users.<u>.aggregation.<rice>.enable = false`);
  3. the rice's `mkDefault` values;
  4. group and dendrite values. The lint reads only the rice, so a plain group
     or dendrite write outranks it, and rank 3 holds over 4 only where that
     value is `mkDefault` too. No `modules/` file plain-writes `strillix.theme` or
     `strillix.layout` today.
- The **ten component slots** are `bar`, `launcher`, `powermenu`,
  `notifications`, `wallpaper`, `dock`, `calendar`, `switcher`, `lock` and
  `greeter`. Each is filled by its `strillix` provider: the Quickshell component
  on Aoide's bridges, which brings the strillix runtime by path
  (`modules/dendrites/strillix/README.md`). The greeter's is the one exception: it
  runs before any session, as the greeter user under cage in its own process,
  so it brings no runtime (`modules/dendrites/greeter.nix`). A consumer names another provider for
  a slot in its own selection (a plain write outranks the body's default,
  `habit.dendrites.wallpaper.provider = "skwd-wall"`).
- **Providers say WHO; `strillix.layout` says WHAT.** A body's layout
  declares the surface and widget types it brings into existence; its
  providers choose the implementation of each slot. The two never overlap.

### The rices is versioned score, not runtime

`checks.rice-runtime-untracked` (§4) fails if a `rice/` **runtime** dir
(`stage/` · `auditions/` · `declared/`) exists in the source tree at eval. It
deliberately does **not** list `rices/`: committed rices there are
versioned score, legitimately read at eval. Reading the rices never trips
the check.

**No archive.** Git history is the archive, so nothing copies over an
uncommitted rice. `strx rice declare <rice>` (the copy into the checkout's
`rices/<rice>/`) refuses while `git status --porcelain` shows anything
under that folder, tracked edits and untracked files alike, and names the
folder. It also refuses when `git` is not on `PATH` or the checkout is not a
git repository, each with a taught reason. `strx rice declare <rice> --host`
never refuses for git: it declares, and adds a `warning` field and an
`uncommitted` list when the folder is dirty, since the rebuild builds the
committed rices.

**Old shape, no copy.** The copy also refuses when the staged `rice.nix` is
not a body: a body is a plain attrset, so its first code character is `{`
and that brace closes the file. A `{ lib, config, … }:` function header (the
old shape, which `checks.rice-shape` rejects as "not an attrset") is refused
with `reason: old-rice-shape`, naming the file. The fix is
`strx rice refresh <rice>`, which brings the repo's `rice.nix` in when the
machine never edited it; otherwise the file is rewritten as a body. `--host`
does not read the body.

### Enforcement

`checks.rice-shape` asserts seven things about every discovered rice:

- it carries its body (`rice.nix`) and its `theme.json`, and no `hyprland.conf`;
- the body has the shape above: only `description`, `system` and `home`, and a
  half takes only `members`, `providers` and `module`;
- no `.nix` outside `rice.nix` and its `_widgets/` shelf (`strayNixFiles`),
  which would join the module merge silently and could set arbitrary host
  options;
- no `.nix` carries a `../` path literal in its text (`escapingNixFiles`);
- every value a body's `system` or `home` module sets is at priority 1000
  (`lib.mkDefault`), and no module writes any `wayland.windowManager.hyprland.*`
  key. The check calls each module with the
  arguments a rice is handed and reads each value's priority from its override
  wrapper. It refuses a module that declares `imports` or `options`, so the walk
  sees every value the module can set;
- a declared `strillix.theme.wallpaper` is the rice's own
  `wallpaper/<rice>-desktop.<ext>` (§4): the activation seed publishes the
  declared path and `rice stage` finds the picture by that name, so a picture
  under any other name would show after a rebuild and vanish on a stage;
- no file a rice runs (`.qml`, `.js`, `.nix`, `.json`, outside any `design/`
  folder: `runFiles`) spells a name it shares with the shell and the
  compositor the old way (`oldApiFiles`): `appid: "aoide"`, an `aoide:<name>`
  shortcut, an `aoide-` layer namespace where a surface sets it,
  `AOIDE_WALLPAPER` or `AOIDE_RIG_*`. They
  are `strillix`, `strillix:<name>`, `strillix-<slot>`, `STRILLIX_WALLPAPER`
  and `STRILLIX_RIG_*`; an old spelling matches nothing and fails without an
  error. An old type name (`AoideWallpaper`) is not scanned, since QML refuses
  it when the widget loads.

The **full** "only sets `strillix.theme`" invariant is a documented convention:
the priority half above is checked, the option set is not. Per-module
option-diffing is disproportionate, so `tests/rice-shape/run.sh` (fixtures that
fail without the check) and `tests/selection` back the rest.

`checks.bar-ricemode` asserts the bar's half of the rice-mode control (see
"Per-rice flavor widgets"): the literal `slot: "ricemode"` is in the body of
every distinct bar the rices manifest names — a borrowed bar once, under its
owner; a rice with no bar of its own renders sonata's — and sonata carries the
`ricemode` record every bar's slot falls back to. It reads only the committed
rices, so a rice that exists only in the runtime rices is judged when
`rice declare` copies it into the checkout. That the bodies keep the gestures is
a documented convention backed by code review.

**Migration to v1:** `rices/update-playbook.md` ("Rice bodies (v0 to
v1)") is the step list: rewrite each `rice.nix` as a body and drop the
self-gate.

**Migration to v2:** `rices/update-playbook.md` ("Rice shape v1 to v2")
has the steps: rename each shared name, then run `checks.rice-shape`. A
machine copy is renamed the same way, then staged again.

**Migration to v3:** `rices/update-playbook.md` ("Rice shape v2 to v3")
has the steps: delete the rice's `hyprland.conf` and its body's `home` half,
then run `checks.rice-shape`.

### The lock picture

A rice MAY ship one file, `lockscreen.{webp,png,jpg,jpeg}` at the root of its
folder: `rices/<name>/lockscreen.<ext>`, the first extension in that
order that exists. It is the rice's whole lock-screen opinion: no tier, no
field, nothing in `rice.nix`. Only a rice that ships it dresses the lock
screen, with the picture and colours from tiers it already authors
(`/stage/hyprlock.conf`, §4); a rice that ships none leaves the lock as the
venue has it, and deleting the file takes the opinion away with no trace. The
name is the render surface's, `strillix.surfaces.lockscreen`. The declared rice's
dress is rendered at build time (`/declared/hyprlock.conf`, §4). The
picture dresses hyprlock only: a rice that also ships a `widgets/lockscreen.qml`
face is locked by the shell's session-lock host instead (`strx lock`;
`pkgs/strillix-shell/qml/slots.md`), and hyprlock wears the picture only when the
shell cannot take the lock.

The picture is authored at 16:9 and keeps its subject, the tile and the mark,
inside the central ±20% of its height. The password field then sits at 26% of
the output height below centre and the account name at 21%, one constant each
in the emitter. An output wider than 16:9 crops the picture by width, and
there the field overlaps the tile's lower edge.

### Per-rice flavor widgets

Beyond `strillix.theme` notes, a rice MAY also carry its own QML for a fixed
set of "flavor" surfaces — committed files, not nix options:

- **Convention:** `rices/<name>/widgets/<slot>.qml`. ANY `.qml` file
  a rice drops under its `widgets/` dir becomes a slot named for its
  basename — not a fixed enum. A rice omits files for slots it doesn't
  dress. Authoring a slot file alone does not put it on screen: nothing
  renders until a host surface actually embeds a `WidgetSlot` anchor for
  that slot name. The **wired-slot catalog** — which slots a real anchor
  resolves today, which host embeds each, and each slot's extras/fallback —
  lives in `pkgs/strillix-shell/qml/slots.md`, documented there only
  once an anchor is actually wired (same "what IS built" discipline as this
  section).
- **Build:** the strillix lane's derivation
  (`modules/dendrites/strillix/runtime.nix`) walks every committed rice's
  `widgets/*.qml` files to `$out/qml/rices/<name>/<slot>.qml`, plus a
  generated `$out/qml/rices/manifest.json` recording which rices authored
  which slots — ALL rices' bodies land on disk at once (home-manager
  installs the tree recursively), which is what makes cross-rice live
  staging possible. The manifest shape is unchanged (still
  `{ "<rice>": ["<slot>", …] }`) by generalizing the walk from a fixed slot
  enum to "every file under `widgets/`" — additive, no contract-version
  bump.
- **Runtime resolution:** `ThemeState.qml`'s `riceName` property (above)
  names the active rice; the staging engine (`StagingEngine.qml`) reads the manifest and answers
  "does `<rice>` dress `<slot>`"; `WidgetSlot.qml` is the fixed per-slot
  anchor a host surface embeds — it loads the rice's file when authored, else
  falls back to shared chrome (or renders nothing, when no fallback exists).
  `strx rice stage <name>` (§4) drives this live, no rebuild: it stages
  `rice` into `theme.json`, `ThemeState`'s `riceName` updates, and every
  `WidgetSlot` re-resolves. **Additive (2026-08-15) — widget bodies ride the
  same call:** `rice stage` also syncs the rice's whole
  `widgets/` tree into `run/qml/rices/<name>/` (`crate::widgets` in
  `crates/strillix-rice/`, byte-compared so an unchanged file is never rewritten —
  avoids flicker/reload of every widget on a palette-only stage) and
  regenerates that rice's `run/qml/rices/manifest.json` entry, so an edit
  to an EXISTING widget file reaches Quickshell's own file-watcher live too.
  A brand-new slot file still needs a service restart to be discovered
  (the manifest is only read at startup) — **may no longer require a
  restart** now that `strx reload` (§3 — the mode-aware iteration command
  that absorbed `quickshell reload`'s IPC hot-reload trigger) rebuilds the
  whole scene fresh from `shell.qml`, which should also re-read
  `manifest.json`; unconfirmed against a live instance, don't rely on this
  until verified.
- **Fixed injected-prop contract:** a loaded widget receives `theme`
  (`ThemeState`) and `bridge` (`ShellBridge`) always, plus whatever
  slot-specific extras the anchor declares (e.g. the bar slot's `shared`)
  — **never** nix `config.*`. This does not loosen the rice-shape rule above:
  a rice's body still sets **ONLY** `strillix.theme` and `strillix.layout` in
  its `module` — widgets are
  committed QML files carried by the build, not nix options, and a widget is
  structurally incapable of reaching host/lane options through this surface.
- **The rice-mode control is one slot, and every bar embeds it.** A bar body
  embeds `WidgetSlot { slot: "ricemode" … }`, spelled exactly `slot: "ricemode"`.
  The slot resolves through the baseline chain, so a rice with no
  `widgets/ricemode.qml` is dressed by sonata's, which is the floor. A rice MAY
  author its own body to put the control in its own grammar; every body keeps
  the same bridge calls (`riceMenu`, `riceMode`, `riceDraft`) and the same
  gesture: any click opens the one menu — the runtime rices's rices, one
  back-to-declarative row, then the draft rows (a body may leave the drafts
  out when its rice offers them on another surface of its own, as barcarolle's
  Start menu does) — and nothing switches until a row is chosen. A borrowed bar brings its lender's body with
  it (a rice that borrows `ricemode` and `bar` from another rice wears both with it).
- **Playbook:** `rices/update-playbook.md`.

**Additive (2026-08-14) — baseline-fallback resolution:**
`StagingEngine.resolveRice(rice, slot)` resolves a slot through a floor, not
just the one rice: the active rice's own file if it authored the slot, else
**sonata**'s (the shipped standard rice — the baseline every rice can fall
back to, a fixed constant independent of `strillix.rice`'s own default, which
is null), else `""` (the anchor's own lane-side
`fallback` Component, when it has one, or nothing). `WidgetSlot.resolvedSource`
keys off the RESOLVED rice, not a bool, so a live rice-switch between two
rices that both provide a slot re-triggers correctly instead of silently
sticking to whichever rice loaded first.

**Additive (2026-08-14) — `SurfaceSlot`, for slots that own their own
window:** `WidgetSlot` is an `Item` — it can't host a widget whose root IS a
`PanelWindow` (its own layer, namespace, keyboard focus, `GlobalShortcut`; a
`PanelWindow` can't be parented into a layout the way an `Item` can).
`SurfaceSlot.qml` is the non-visual `QtObject` anchor for these slots: the
same `resolveRice` → `Qt.createComponent` → `Component.createObject(null,
props)` mechanism `WidgetSlot` uses, exposing the live instance as `.item`
for the host to call directly (e.g. the bar's clef calling
`.item.toggle()`). Its floor is the same chain's: sonata's body, else an
optional lane-side `fallback` Component. Only `switcher` gives one, the plain
`StrillixSwitcher.qml`, so the lane's one `strillix:switcher` shortcut toggles a
rice's `widgets/switcher.qml` when the rice ships it and the plain switcher in
every other rice. A shortcut that toggles a slot is registered once, by the
lane, never also by the body it toggles: two registrations of one name
collide. A slot's catalog entry in `slots.md` documents which
anchor kind hosts it — a slot that roots a `PanelWindow` also documents its
WlrLayershell namespace there, since the compositor lane's glass
layer rules match on it; that contract travels with the slot.

**Additive (2026-08-14) — helper files:** a widget needing its own helper
components (e.g. the bar's `WorkspaceRow.qml`) drops them alongside it under
the same rice's `widgets/` dir, with an UPPERCASE filename — QML's own
type-file convention (only an uppercase-first name is a valid QML type)
marks these as helpers, never independently a slot. The build now copies
the WHOLE `widgets/` dir per rice (not file-by-file), but still only
manifests top-level LOWERCASE-KEBAB `.qml` files as slots; `.gitkeep` is
always skipped. Manifest shape unchanged.

None of this loosens the fixed injected-prop rule above: every extra these
additions introduce (`shared`, the powermenu slot's `.item` handle,
`clipboard`, `ledger`) is a runtime QML object handle, same as
`notification` before it — never nix `config.*`.

**Additive (2026-08-17) — declared widget-type registry:** everything above
this paragraph is the **anchored** catalog — a slot name a host surface
already wired a `WidgetSlot`/`SurfaceSlot` for. `strillix.layout.widgets`
(`modules/nucleus/options.nix`, house rule 5's other half of the closed
`strillix.theme` + `strillix.layout` pair) is a second, independent
mechanism: it lets a rice **register a brand-new slot** via nix, apart from
the fixed catalog above, instead of only dressing a name the lane already
anchored. `layout` carries the rice's STRUCTURE (which widget/surface
TYPES it brings into existence) where `theme` carries its DRESS — different
questions, hence a separate option tree, but still the same two-namespace
whitelist rule 5 already closes off; a third namespace would need the same
explicit amendment.

An entry is `attrsOf widgetType`, keyed by slot name (the attribute name IS
the slot name), with one required field, `kind`:

- **`kind = "surface"`** — owns its own `PanelWindow`/layer-shell surface
  (powermenu/launcher-style overlays). Extra fields: `namespace` (nullOr
  str; derives `strillix-<slot>` when null, since a plain nix default can't see
  its own attribute key), `layer` (`overlay` | `top`, default `overlay`),
  `shortcut` (nullOr str — a `GlobalShortcut` name a venue's compositor
  config may bind; naming one is not binding it, keeping the rice/venue
  split intact), `blur` (bool, default true).
- **`kind = "dock"`** — mounts as an `Item` into the dock surface's existing
  gadget column, alongside the shipped Conductor/Terminals/Meters/Power/
  Usage gadgets and `notifications-center`. Extra field: `order` (nullOr int) — the
  only sort key among multiple declared `dock` entries, because the
  registry is serialized through `serde_json::Value`/`BTreeMap` (no
  `preserve_order` feature enabled), so a rice's declared widget keys do
  NOT preserve authored order between the build-time nix walk and the
  native hot-sync. Consumers sort `(order ?? 0, slot-name)` ascending.

The two kinds' extra fields are mutually exclusive — a `namespace`/`layer`/
`shortcut`/`blur` on a `dock` entry, or an `order` on a `surface` entry, is
rejected. Nix option types can't easily express "field X only valid when
kind==Y", so this is enforced natively, not at the nix layer: `rice lint`
(`pkgs/aoide/crates/strillix-rice/src/theme/schema.rs`) is the authoritative,
closed/strict validator — every field the wrong kind carries is a named
rejection, every unknown key inside an entry is rejected, same closed-set
discipline as the palette/base16/component tiers above. The rice's own QML
body for a declared slot still lives at
`rices/<name>/widgets/<slot>.qml`, same convention as any other
slot — declaring a slot's TYPE and authoring its body remain two separate
acts.

**Physical storage:** unchanged by the layout/theme option-tree split
— a rice's declarations live in that rice's `theme.json` under a flat
top-level `.widgets` key, sibling to `.palette`/`.base16`/`.bar`
(`theme.json`'s fields are flat-per-concern, never nested under a
`"theme"` key; precedent: `theme.json` already carries a top-level `rice`
key with no `strillix.theme.rice` option). No separate file: `theme.json` is
the one stage/draft-routed twin file (`rice mode draft` symlinks it), so
splitting a second file off would have to duplicate that same routing and
keep two files atomically consistent across every flip — a cost the option
tree split doesn't need to pay, since that split is a NIX NAMESPACE decision
about what paint lanes may read, not a file-layout decision.

**`registry.json`:** a build-time artifact parallel to `manifest.json` but
serving a different purpose — NOT merged into it. `manifest.json` answers
"which slot **bodies** exist" (any `.qml` file a rice drops under
`widgets/`); `registry.json` answers "which slots did a rice **register as
a widget-TYPE declaration**" (a rarer, smaller set — most rices declare
none). The strillix lane's build
(`modules/dendrites/strillix/runtime.nix`) walks every committed rice's
`theme.json` `.widgets // {}` into `$out/qml/rices/registry.json`, shaped
`{ "<rice>": { "<slot>": {…declaration…} } }` — every committed rice gets an
entry, `{}` when absent, never an error, never a skipped rice. `rice
stage` hot-syncs one rice's entry live, no rebuild
(`sync_rice_registry`, `pkgs/aoide/crates/strillix-rice/src/widgets.rs`), mirroring
`sync_rice_widgets`'s existing `manifest.json` hot-sync. The compositor
look (`modules/dendrites/compositor/hyprland/default.nix`) reads `strillix.layout.widgets`
(the nix option, active rice only) to generate one layer rule per
`kind = "surface"` entry — filtered to `surface` first, since a `dock` entry
has no layer surface of its own and must never generate a namespace/glass
rule.

**Runtime hosts:** two, one per kind, both reading
`stagingEngine.declaredWidgets(rice)` (`StagingEngine.qml`, the
`registry.json` FileView) and both keeping the fixed injected-prop contract
(`theme` + `bridge` only — no `shared`, deliberately, so a declared widget
gets no wider surface than any other slot body):

- **`RiceSurfaces.qml`** — non-visual host for `kind = "surface"` entries.
  An `Instantiator` of `SurfaceSlot`s (the same anchor a fixed window-owning
  slot like `powermenu` uses), one per declared entry, plus one
  `GlobalShortcut` per entry that names a non-null `shortcut`.
- **`RiceGadgets.qml`** — visual host for `kind = "dock"` entries. A
  `Repeater` of `WidgetSlot`s (the same anchor `notifications-center` uses),
  mounted as the last children of the dock surface's gadget column, sorted by
  `order`.

Both reuse the SAME `resolveRice` → `Qt.createComponent` →
`Component.createObject` mechanism and baseline-fallback chain the anchored
catalog above already defines — a declared slot is not a fourth rendering
mechanism, just a new way to name a slot that resolves through the existing
two primitives. A declared slot with no actual `widgets/<slot>.qml` body
(neither the active rice nor sonata) resolves through the same
`resolvedRice === ""` signal the anchored catalog already computes and warns
(`[strillix/surfaceslot]` / `[strillix/ricegadgets]`) instead of throwing —
declaring a TYPE with no body is inert, not an error.

`rices/nocturne/` is the worked, real example: its body declares one
`kind = "dock"` entry (`vigil`), proving the whole pipeline —
nix option → build-time `registry.json` walk → `rice lint` → `rice
stage` hot-sync → `RiceGadgets.qml` render — end to end. No committed rice
declares a `kind = "surface"` entry today; a surface is declared in any rice's
own `rice.nix` the same way and hosted by `RiceSurfaces.qml`.

### Expected paint — `run/qml/rices/surfaces.json`

`strillix.layout.surfaces` (`modules/nucleus/options.nix`, the same
`layout` namespace as `widgets` above — deliberately NOT a fourth
top-level `aoide.*` name, and not `strillix.surfaces`, which is the separate
lane ownership registry Stylix reads) declares which painted surfaces a
rice **expects to be mapped**. It is `attrsOf` one-flag entries, keyed by
slot name, `perMonitor` (bool, default `false`): `true` = one mapped layer
surface per enabled output, `false` = exactly one, wherever it lands. A
declaration is an **expectation** and instantiates nothing — the surfaces it
names are lane-owned windows (`shell.qml`'s bar/wallpaper `Variants`
delegates, `SurfaceSlot { slot: "dock" }`), never `layout.widgets`
entries, which would stand up a second copy of each.

Only **persistently mapped** surfaces belong in it. A surface summoned on
demand — a launcher, an OSD, a lock screen, a `*Preview` surface, or any
declared flavor widget — must NOT be declared, or a consumer would read a
closed surface as a lost one and act on a healthy desktop. A surface whose
owner is not this shell at all (a host where waybar owns the bar) is
likewise declared by nobody, which is the point: the expectation is the
rice's statement, not a hardcoded list.

**The generated artifact:** the strillix lane's build
(`modules/dendrites/strillix/runtime.nix`) emits
`$out/qml/rices/surfaces.json`, deployed with the rest of the tree to
`run/qml/rices/surfaces.json`. It is deliberately NOT keyed by rice, unlike
`manifest.json`/`registry.json` beside it: those describe the whole
rices because `strx rice stage` can switch rices at runtime, whereas an
expectation is about what the **active rice** should have mapped right now —
and the option it comes from already is that, since the active rice is the
one body the host selected. So one object, whose keys are the
**resolved layer-shell namespaces** (`strillix-<slot>`, the same derivation
`widgetType.namespace` applies when null), so a consumer compares them
directly against the compositor's layer list and derives nothing of its own:

```json
{ "rice": "sonata",
  "surfaces": { "strillix-bar": { "perMonitor": true },
                "strillix-wallpaper": { "perMonitor": true },
                "strillix-dock": { "perMonitor": false } } }
```

`rice` is `config.strillix.rice`. The file is published on every host, so a
rice that declares none ships an empty `surfaces` object — emitted rather
than omitted, and read exactly as an absent file (below).

**Readers:** `strx quickshell healthcheck`
(`pkgs/aoide/crates/strillix-rice/src/health.rs`). With the file present it asserts
every declared namespace against `hyprctl layers -j` — on every enabled
output for a `perMonitor` entry, at least once otherwise — and a shortfall
is the bad state the journal gate then classifies. A total count of painted
surfaces cannot see a PARTIAL loss (the wallpaper mapped while the bar and
dock are not), which is why the declaration exists. An **absent, unreadable,
or empty declaration means "no expectation declared"**, and the reader falls
back to its previous behaviour — zero `strillix-*` surfaces anywhere — rather
than inventing one, the same tolerate-missing stance `registry.json` and the
stage files hold. The empty case is the common one, since every
non-declaring rice publishes it: a check with nothing to assert would read a
blank desktop as healthy on precisely the hosts that never opted in.
A declared namespace is asserted only when its slot is a selected component
(`run/qml/components.json`, §4): the shell never instantiates an unselected
component, so a rice's `dock` on a host without the dock component is not a
loss. A declaration that intersection empties asserts nothing, rather than
falling back to the total count.
This is a build-time statement of intent, not stage state: nothing writes it
at runtime, and it is not a `strx rice stage` hot-sync target
(`manifest.json`/`registry.json` are).

### Elements

A rice may also carry non-QML rice targets — waybar, dunst, a compositor,
anything with a config file — the same EDIT/SAVE/DRAFT loop the QML
widgets above already get. The design authority is
`docs/architecture/ELEMENTS.md` (task #121); this subsection pins the
descriptor's on-disk contract and `run/elements/`'s runtime shape.
`crates/strillix-rice/src/elements.rs` is the one parser/render pipeline every
consumer (`element seed`, and later `rice stage`/the elements lane) calls
through — never a second implementation.

**The descriptor:** one `rices/<rice>/elements/<element>/element.json`
per element, v0:

```json
{
  "v": 0,
  "element": "waybar",
  "files": [
    { "src": "config.jsonc", "dest": "config", "template": false },
    { "src": "style.css", "template": true }
  ],
  "surfaces": ["bar"],
  "run": { "exec": "waybar -c {run}/config -s {run}/style.css", "via": "unit" },
  "reload": "pkill -SIGUSR2 -x waybar"
}
```

Field rules, all enforced natively (`elements::parse_descriptor`), taught
on refusal:

- `v` — descriptor version. `0` is the only version this parser knows;
  any other value refuses.
- `element` — must match `^[a-z0-9][a-z0-9-]*$` (the same shape
  `compose::valid_rice_name` enforces on rice names — one function, not a
  second regex) AND must equal the directory it was read from; a mismatch
  refuses.
- `files` — the ordered manifest, at least one entry. `src` is relative to
  the element dir; `dest` is relative to `run/elements/<element>/` and
  defaults to `src`. Both are validated against traversal: every path
  component must be an ordinary segment — no `..`, no leading `/`, no bare
  `.` — or the descriptor refuses. `template` defaults to `false`
  (verbatim byte copy, no UTF-8 requirement); `true` renders the file
  through `theme::emit::file::render` (`{{group.key}}`, group ∈
  palette|base16|bar|notif|window) against the resolved theme — an
  unknown or malformed placeholder is a structured error, never a silent
  no-op.
- `surfaces` — optional list of surface names the element claims; folded
  into `strillix.surfaces` with `owner = "<element>"` once the elements lane
  (L-E3) lands. Not consumed by the cargo pipeline itself.
- `run.exec` — the full command line; the literal token `{run}` is
  substituted with the absolute `run/elements/<element>` path at
  generation time (`elements::substitute_run_token`) — never re-expanded
  at runtime.
- `run.via` — exactly `"unit"` or `"exec-once"`; anything else refuses.
- `reload` / `restart` — optional command overrides for the lane's
  restart derivation (L-E2/L-E3); not read by the cargo render pipeline.

**Render pipeline:** for each element, every declared file is rendered
into memory FIRST — verbatim copy or template render — and only written
(atomically, `aoide_storage::fs::atomic_write_bytes`) once every file for
that element rendered without error. A render error therefore fails only
that one element and leaves its existing `run/elements/<element>/`
completely untouched, never partially overwritten; every other element in
the same call still renders. `_`-prefixed element directories are skipped
(the same shelving convention `_widgets/` gets everywhere else).

**`run/elements/`:** `$STRILLIX_ROOT/run/elements/<element>/`
(`strillix_rice::paths::run_elements_dir`) — a sibling of `run/qml`, resolving
off the same strillix root; `$AOIDE_STAGE_DIR` never relocates it.
The ONLY place a running element reads its config from; nothing under
`~/.config` is ever managed or symlinked. `element seed <rice>` (strillix-only,
`crates/strillix`) is the shell-reachable bridge that renders one rice's whole
`elements/` tree into it, against that rice's own committed `theme.json`.

**Landed vs. designed (L-E1 only):** the descriptor parser, the render
pipeline, `run_elements_dir()`, and `element seed` are implemented and
tested. `rice stage` does not yet render elements as part of the stage
loop, and no nix lane yet reads `elements/` at eval or generates a
systemd unit / exec-once line / `strillix.surfaces` claim — those are L-E2
and L-E3, later phases in the same lane, not yet built.

---

## 6. A2A door — **v0**

A2A (Agent2Agent, Linux Foundation) is the third door onto aoide, alongside
the CLI and MCP façade — it exposes an aoide session as a **discoverable
remote agent** other A2A-speaking agents can address, and (client side) lets
aoide fold an *external* A2A agent into its own session DAG. A2A is the
**successor to** ACP (Agent Communication Protocol, BeeAI/IBM) — ACP archived
Aug 2025 and folded into A2A, so aoide builds against A2A directly rather than
a retired spec.

**Version.** This section targets A2A over the **JSON-RPC 2.0 / HTTP binding**;
the method and state names below use that binding's transport spelling
(`message/send`, `tasks/get`, lowercase-kebab states like `input-required`).
The server implements the **v0.3.x JSON-RPC binding** explicitly: the
AgentCard advertises `"protocolVersion": "0.3.0"`, keeps the flat `"url"`
shape (valid and consumable under 0.3.x), and serves `message/send` /
`tasks/get` with lowercase-kebab states. A2A's current release is **v1.0.0**,
whose gRPC/proto binding spells the same surface differently (`SendMessage`,
`GetTask`, `TASK_STATE_*`) and whose JSON-RPC/HTTP AgentCard form moved to a
top-level `interfaces` array plus a top-level `id`; that v1.0 card shape is an
**additive follow-on** — a later phase can advertise it alongside (or instead
of) the 0.3.x form without a contract break here.

### The mapping (aoide's vocabulary already has an A2A shape)

| A2A concept | aoide equivalent |
| --- | --- |
| AgentCard @ `/.well-known/agent-card.json` | discovery derived from the command registry (`aoide schema --json`) — one schema, same as the MCP tool list |
| Task (one unit of work) | a *turn* — what `send` injects into a session |
| `contextId` (conversation) | a `SessionRecord` (the long-lived session) |
| TaskState `WORKING` | canonical_state `working` |
| TaskState `COMPLETED` | canonical_state `stopped` (the *turn* ended; the session/context lives on) — **also** produced by canonical_state `done` (MVP simplification: both collapse onto `completed` today, even though `done` conceptually ends the whole context, not just a turn — see below) |
| TaskState `INPUT_REQUIRED` | canonical_state `awaiting` |
| TaskState `AUTH_REQUIRED` | the `needsSudo` signal (`SessionRecord.needs_sudo`) |
| TaskState `SUBMITTED` | canonical_state `idle` (aoide's at-rest/cold state — acknowledged but not actively processing; this is the honest A2A state for it, NOT `WORKING`) |
| TaskState `FAILED` | **read-time only**: `is_session_dead` (`aoide-conduct`'s reap predicate — the reaper's sole liveness authority) resolving true for the session at the moment `tasks/get` is asked, regardless of its last WRITTEN canonical_state — a session that died between two polls is not still `SUBMITTED`/`WORKING` just because nothing has swept a `done` over it yet. The reaper stays the ONLY writer of session state; this changes what a read reports, never what is stored. Applies to every resolved session, spawned or not, and is not vetoed by `exempt`/`undying` (those veto REAPING, not truth-telling) |
| `message/stream` (initial SSE) / `tasks/resubscribe` (reconnect) | the hooks + transcript tail already driving `say`/`activity`/`model` |
| transport (JSON-RPC 2.0/HTTP + SSE) | a new `aoide a2a serve` door |

Because a **Task is a turn** and a **`contextId` is a session**, a `COMPLETED`
Task maps to `stopped` (the turn ended, the agent is back at the prompt), NOT
`done` — aoide's `done` means the *session/context* ended, which terminates
**every** Task under that `contextId` (the five-state vocabulary lives at
`graph/model.rs::canonical_state`, not §4).

`AUTH_REQUIRED` is a **narrowing**: A2A's auth-required covers any
client-supplied credential, of which `needsSudo` is aoide's only instance
today. `needsSudo` is a signal carried *alongside* `state`, not a state — so a
session that is both `awaiting` **and** `needsSudo` surfaces as `AUTH_REQUIRED`
(**auth-required takes precedence over `INPUT_REQUIRED`**).

`TaskState`'s `CANCELED`, `REJECTED` (and 0.3.x's `unknown`) have no
canonical_state counterpart yet — aoide's five-state vocabulary has no
cancellation or rejection notion and predates this mapping; a later phase either
extends the canonical vocabulary or folds them at the edge. Not resolved in v0.
(`SUBMITTED` and `FAILED` are not in this unresolved set. canonical_state `idle`
produces `SUBMITTED`, per the table above, and `FAILED` comes from the read-time
`is_session_dead` override, above, without touching the canonical_state
vocabulary at all.)

### Transport and MVP surface

Transport is JSON-RPC 2.0 over HTTP, same as upstream A2A; streaming rides
Server-Sent Events. The MVP door serves exactly:

- **AgentCard** at `/.well-known/agent-card.json` — **derived from** `aoide
  schema --json` (the same one-schema discipline the MCP tool list follows,
  concepts/Agent-Interface — no second command inventory to drift), **plus**
  static card metadata the schema does not carry (card `url`, `version`,
  `capabilities`, input/output modes). Only **implemented** commands become
  advertised skills: The `schema --json` command entries carry an `implemented`
  boolean (§3) and a `doors` list (§3), and the card filters on both: a skill
  is a command that is implemented and declares `a2a`, so stub commands and
  commands closed to A2A are never advertised. No command declares `a2a`: A2A
  runs no registry command, and `message/send` routes straight to the gated
  send and spawn paths. So the card lists those two by hand, described rather
  than opened, and a path that starts running a registry command from A2A is
  a tripwire failure (`a2a_runs_no_registry_command`).

- **`message/send`** — invoke; returns a Task. Execution is described under
  "Execution: `message/send`" below.

- **`tasks/get`** — poll a Task's status by id.

- **`message/stream`** / **`tasks/resubscribe`** — Streaming is described under
  "Streaming: SSE" below.

`tasks/cancel` remains an **additive** follow-on — v0 does not require it, and
adding it later is not a version bump to this contract (same additive
discipline as §1/§4's optional tiers).

**`TaskStatus.message`.** A `TaskStatus` MAY carry
`message` — A2A's own optional field, and typed as this binding has it: a
`Message` OBJECT (`role` + `parts`, with a minted `messageId`: the binding
marks that field required, so an outbound status message carries one —
`aoide_protocol::wire::gen_message_id`, the same generator the client's
`message/send` bodies use), never a string, so a strict A2A client
parses `tasks/get` unchanged. aoide's use is one `agent` message whose single
text part reads `opening turn: <verdict>` (the vocabulary is §4's
`openingTurn`), so a remote peer whose opening turn has not run yet — or never
will — reads that instead of assuming `submitted` meant the turn ran. Absent
(and skipped on the wire) for every task whose record carries no
`openingTurn`, so those responses stay byte-identical.

### Streaming: SSE

`message/stream` and `tasks/resubscribe` are served over **Server-Sent
Events** (`a2a.rs::stream_task`). The response is a single long-lived
`text/event-stream` (`Cache-Control: no-cache`, `Connection: close`), and each
frame is a `data: <json>\n\n` line whose JSON is a JSON-RPC result envelope
carrying a task-status update. The server emits **on change**: the first
observation, then only when `status.state` changes. The **terminal** event is
marked `final: true` and shaped as A2A's `TaskStatusUpdateEvent` (`{ taskId,
contextId, status, final:true, kind:"status-update" }`); the client stops on
it. A resolution error (a failed send, or an unknown `tasks/resubscribe` id →
`-32001`) is delivered as a single `data:` event carrying the JSON-RPC error,
then the stream closes.

- **`message/stream`** *sends then streams*: it FIRST runs the same
  inject/spawn `decide_send_action` execution as `message/send`, then streams
  the resulting task's status to completion.
- **`tasks/resubscribe`** *streams an existing task* named by `params.id`.

The stream polls the stage every ~750 ms and is **bounded to 10 minutes**
(`MAX_STREAM`): a never-terminal session (an idle agent) emits a final event
and closes at the cap rather than holding a handler thread — and thus a
`MAX_CONN` connection slot — forever. Concurrent streams are already bounded by
the `MAX_CONN`/`ConnGuard` cap, since a stream runs inside the same guarded
handler thread as any other connection. A client disconnect (write failure) is
detected best-effort and closes the stream. The AgentCard advertises
`capabilities.streaming: true` accordingly.

### Execution: `message/send`

`message/send` does **both** inject and spawn, decided purely from the
request (`a2a.rs::decide_send_action`, unit-tested for every branch):

- **Inject** into an existing session when the request's `contextId` names a
  KNOWN, conductable(+socketed) session (`SessionRecord.conductable` +
  `.socket`) — and the client did not explicitly ask to spawn. The send goes
  through [`crate::graph::session_send`] (the same gated door `send` uses),
  which on this door always parks it. Nothing reaches the session's socket (see
  "This door parks every send", below).

- **Spawn** a NEW conducted agent when there is no `contextId`, OR the client
  explicitly asks to spawn via `metadata["aoide/spawn"] == true` (checked on the
  `message` object first, then top-level `params` — **this key is
  aoide-specific**, not part of upstream A2A). The prompt becomes the spawned
  session's opening turn, held for a human rather than typed (see "Spawn holds
  its opening turn", below).

- A `contextId` naming a known but NOT conductable session, or naming
  nothing, is a structured JSON-RPC error (`-32004`/`-32001` respectively) —
  never a silent fallback to spawning.

**This door parks every send.** The A2A door cannot approve a gated send:
`Door::can_approve` is false for `Door::A2a`, and the taught line is
`DOOR_CANNOT_APPROVE` (§3, approval doors). So every inject this door takes is
queued in `state/stage/pending.json` for a human to approve or deny at a
terminal or through the conductor. The entry's source is `node:<name>` when the
caller proved the node, and `addr:<address>` otherwise. Nothing is written to
the session's socket, whatever the origin, token or signature. No approval route
opens here: not `--yes` (`do_inject` never sets it), not
`AOIDE_CONDUCT_AUTOGATE`, not the parent-of-target or sibling rules, and not an
identity-based rule: the attested rules the MCP door earns (§3) need a sealed
ancestor to walk to, and this door runs inside aoided with none. Loopback earns
nothing by its address. A tunnel that
terminates on loopback is indistinguishable from a local caller, so a loopback
caller parks like any other.

The rungs decide admission to the queue, never delivery. With no door-wide token
configured, every inject reaches the queue. Once one is configured, an inject is
admitted when its caller presents that token or proves a node identity: a
`verified` node's own `tokenFile` bearer (`NodeRung::Token`), or a verified
signature whose grant in the mesh it signed for holds `message`
(`NodeRung::Signature`). An unverified node's bearer, a signature without
`message` in its mesh and an address match (`NodeRung::Addr`) prove no identity
this box takes messages from, and admit nothing. A caller that is not admitted
gets the uniform answer (see "Uniform answer to an unauthenticated send",
below), and nothing queues.

Admission and the entry's source are separate questions, and the door answers
the second from what the caller proved. A caller that proved a node (a verified
signature, or a `verified` node's own bearer) is recorded as `node:<name>`.
Every other caller is recorded as `addr:<address>`: an address-rung match, an
unverified node's bearer, a door-token holder, a caller that resolved to
nothing. `loopback` and `unknown` are one source each, and an IPv4 peer on a
dual-stack socket is one source, not two. An address match names a node's URL,
not the caller behind it, so it never borrows the node's name: an approver is
not shown a node that did not send the entry, and the entry does not count
against that node's bucket. The source is not a gate.

An admitted inject still counts against the queue's per-source cap (§3,
`pending.json`), keyed on that source. An address-only caller can fill only
`addr:<its address>`, and the node's bucket stays the node's. Past the cap, a
caller that proved a node identity is refused `-32000` (`QUEUE_FULL_CODE`, the
same code a full pairing park answers), and any other caller gets the uniform
answer, so a caller that proved nothing learns nothing from the queue's state.
Either way nothing is queued, nothing already queued is touched, and the refusal
is audited. A full file (§3, `pending-file-full`) is the same refusal. A prompt
over the per-entry byte cap (`pending-too-large`) is refused `-32602` (invalid
params) for every caller. Its size is the caller's own text, not queue state, so
the answer reveals nothing about the queue and needs no uniform form.

The synchronous answer is the submitted Task (`submitted_task`). `do_inject`
takes no delivery flag. `tasks/get` and the SSE stream report the session's real
state once a human approves the entry.

**Spawn holds its opening turn.** The spawn itself launches under the spawn gate
(see "Spawn and attribution", under Security posture). The spawned session's
opening turn is held, not typed. `opening_turn_worker` records the verdict
`held-pending` and queues the prompt in `pending.json` for a human, attributed
`node:<name>`. An empty opening turn is recorded as `skipped-empty` and queues
nothing. A worker whose node already holds the queue's per-source cap records
`queue-full`, and one whose queue write fails, or whose prompt is over the
per-entry byte cap, records `hold-failed`. The ack
path records `busy` when the opening-turn pool is saturated, and `no-worker`
when no thread can start. In both cases nothing is queued, so `busy` means ask
again and `no-worker` means the turn will not be held. While the worker runs,
the record reads `pending`. The verdict is stamped on the record as
`openingTurn` (§4) and reported by `tasks/get` as the task's status message. The
A2A door types nothing into a session. The conductor's own `spawn --prompt`
(`Door::Cli`) still types its opening turn, and is unaffected.

**`metadata["aoide/from"]` — the caller's own session id.** A spawn- or
inject-shaped `message/send` MAY name the calling session under
`message.metadata["aoide/from"]` (`aoide_protocol::wire::FROM_SESSION_KEY`;
CONTRACTS.md §4's `remote-children.json` and the `remoteParent` record field
are its two sides). Only `message.metadata` counts — never the top-level
`params.metadata` fallback `aoide/spawn` also accepts — because this is a
claim about WHO is calling, and the client's outbound builder
(`aoide_client::wire::build_message_send_body`) writes it in the one place.
The value is a session id, `1..=128` bytes of `[A-Za-z0-9._:-]` with no `/`
(`aoide_storage::remote_children::valid_claimed_session_id` — ONE predicate
read by BOTH sides: the caller holds its own winning id to it in
`resolve_remote_parent_from` and refuses locally, before anything is signed,
and the door holds an incoming claim to it again); it rides INSIDE the signed
body, so the claim is covered by the body digest along with the prompt. Absent
means "claims no parent" — an empty or non-string value is not a third state.

**The claim is honoured on the SIGNATURE rung only, and the door stamps what it
can prove.** `message_send` turns the claim into the spawned child's
`remoteParent` (above, §4) through two pure functions. `claimable_caller` is the
whole rung table: it hands over the verified caller — the `SignedCaller`
`verify_signed_request` proved, carrying the resolved record's `name` AND the
stored `key` that verified the signature — for the `NodeRung::Signature`
resolution, and for no other. `claimed_remote_parent` then sees exactly two
things: that caller and the claim string. A request this door did not verify
against a `verified` node's stored pubkey — unsigned, bearer-token, or a bare
address match — ignores the claim entirely and writes one audit line
(`a2a.message/send`/`status:"ignored-unsigned-from"`), rather than a refusal: an
unauthenticated caller has no claim to make, and a distinct error there would be
a new oracle where the answer is silence. A claim from a genuinely signed caller
is validated with `valid_claimed_session_id`, and a malformed one is an error
the CALLER applies — `-32602`, on the SPAWN side only: the claim rode inside the
body that caller signed, so a bad one is a client bug worth surfacing. The
Inject arm never reads the claim, so an inject carrying a malformed one proceeds
as if it carried none. The value passed to `do_spawn` is built from that
verified caller: the `name` and the `key` that actually verified THIS request,
threaded out of `verify_signed_request` rather than re-found by name — with the
claim as `sessionId` alone, no name or key from a header or the body ever
reaches the stamp, so a paired node can only ever name parents inside its own
namespace. The child itself gets no such value in its environment — the door
stamps the record, exactly as it does for `node:*` `origin`.

A malformed claim needs no handling on the Inject side, because that arm never
reads the claim, and no claim changes whether an inject parks. The `-32602`
stays on the spawn side, where the value is built. The caller need not refuse
one either. The claim `send --to` resolves is the same kernel-attested id `node
spawn` reads (`resolve_remote_parent`). An unruly one is dropped: the send goes
out with no claim and one warning line (`not claiming parent: <reason>`),
because the door answers that send the same way either way. `node spawn` still
refuses the call outright, its caller having named a parentage.

**A signed reader reads ANY session's output: `tasks/get` carries the watch
frame.** `tasks/get` accepts `params.metadata["aoide/frame"]`
(`aoide_protocol::wire::FRAME_KEY`), whose optional `tail` is the output-line
window, and answers with the SAME status read plus the session's watch frame as
one `data` artifact (`artifactId: "frame"`, the frame under the part's `data`).
It is the frame `aoide session watch` renders — conduct's `watch_frame` is the
existing `gather` with `raw = false`, one definition, so the wire frame and the
rendered one cannot drift. `Task.artifacts`/`Task.history` are the envelope's
two optional fields (A2A's own names), both omitted when absent, so a request
without the frame key is answered byte-identically to before. The frame leaves
this host through `Frame::for_wire`, which nulls `logPath`, `instructionsPath`,
`socket` and `suggested` — paths and a command that name THIS box — and the door
bounds what it sends: `tail` clamped to `1..=200`, each letter's body to 40
lines, and the frame to 256 KiB, shedding the OLDEST mail letter first and then
the OLDEST output line, with `truncated: true` whenever that byte cap cut
anything. The instruction block is never shed — it is the text the frame exists
to show — and is bound only by its own block caps, so a frame may exceed 256 KiB
by that block alone.

**The output-read gate is `output_read_admitted`: `read_ok` (the door's read
gate, `read_admitted`, which every read arm already carries) AND a caller
resolved through the SIGNATURE rung AND that node record `verified` with `read`
in its `allows` (`node_may_read`, [`node_may_spawn`]'s twin one capability
over).** The remote-parent key match is deliberately NOT required to read: a
signed, verified node holding `read` reads any session's frame on this node,
while steering a child through its remote parent (above) and the ping-back
history (`aoide/linesAfter`) still need the remote-parent key. Unsigned,
bearer-token and bare-address rungs are refused — `-32011`, this arm's OWN code,
ONE text for every refusal and the same text whether the named session exists or
not, so the gate reveals no more about the roster than the status read it shares
the method with. `-32011` is minted here and nowhere else: `-32007` stays
[`verify_signed_request`]'s own incomplete-headers/signature-mismatch family,
decided before the frame arm runs at all. Every capability-gated arm mints its
own code for this reason — Spawn's `-32006`, `mailDeposit`'s `-32010`, and this
one, so the code alone names the arm that refused, without matching prose. A
frame read audits under its own label, `a2a.tasks/get.frame`, so an operator can
tell which `tasks/get` calls read output from which were status polls. A session
that has no frame to read — an unknown id, a `sub:` card, a record that keeps no
conduct-owned PTY — answers with `session watch`'s own taught refusal under
`-32001`, after the gate.

**The ping-back history is `tasks/get` with `aoide/linesAfter`, and it is the
one output read the key match still gates.** The request carries
`params.metadata["aoide/linesAfter"]` (`aoide_protocol::wire::LINES_AFTER_KEY`)
— the `seq` the caller has already seen, a number — and the answer is the SAME
status read plus the ring's events after it as ONE `data` message under
`Task.history` (`messageId: "pingback"`, the whole read under the part's
`data`: `{events: [{seq, event}], gap, last}`). Both the ring's cap (16) and
the wire's come from the same number, so a pull never asks for more than a
ring can hold; `gap: true` says the ring rolled past the caller's cursor and
something was dropped between it and the oldest event returned, and `last` is
the newest `seq` the child ever pushed — the cursor a caller that saw a `gap`
with no event to advance past can move to. A `seq` beyond the end is the
quiet empty answer, never an error, and a key whose value is not a number
reads as `0` (the same tolerant reading `aoide/frame`'s `tail` takes: a wrong
cursor costs duplicates the caller can see in `seq`, while refusing it would
cost a parent its child's history over one integer type).

**It is gated by `output_read_admitted` AND the parent's own key — read off the
RING first, the record second.** The child's record carries `remoteParent.key`
(the key this door stamped when it admitted the spawn that created it) and its
ring entry carries the same key as its own `key` (CONTRACTS.md §4); history is
served only to a caller whose signature verified against one of them. This is
the one output read the remote-parent key still gates: a signed, `read`-holding
node may watch any session's frame, but what a child published for its parent
belongs to that parent. The ring is consulted FIRST because it outlives the
record: a gate that could only read `sessions.json` would refuse a parent the
child's every remaining event the moment the record was pruned, which is exactly
the read the ring exists to serve. The stored `node` label is never consulted (a
name follows a rename, a key is the identity), an empty stored key matches
nobody, and an unsigned, bearer-token or bare-address caller is refused by the
output gate before the key is even compared. The refusal is `-32011` — an output
read this caller is not admitted to. It carries its own text, because the reason
differs from the frame gate's and an operator deserves to read which it was.
Like every refusal in this arm it says nothing about the sessions it is not
yours to read, and the gate runs before the status read, so it is no existence
oracle either. A read audits under its own label, `a2a.tasks/get.history` (which
wins the tie when a request asks for both output keys).

**A ring whose child's record is gone is still served, and an id this node
holds at all is still not an oracle.** When the record has been pruned
(any unrelated reap can prune it) and the ring remains, the history read is
answered from the ring itself: the SAME status envelope, with the ring's own
tail deciding the one field that must be derived — an `exited` last event
means `completed`, anything else `working` — and no `artifacts` (a frame needs
a record, and there is none). An id this node holds **neither** a record nor a
ring is not a refusal at all: it answers `-32001` (`TASK_NOT_FOUND_CODE`), the
same "task not found" every other `tasks/get` arm answers an unknown id with,
which the pulling parent reads as the permanent answer it is — the child is
gone for good and its ledger row is latched rather than retried forever.

**Asking for history decides the whole request.** A request carrying BOTH
`aoide/frame` and `aoide/linesAfter` is judged by the stricter of the two
gates: the frame alone needs `output_read_admitted` (and a `read`-granted
caller with a FOREIGN key still gets its frame when it asks for one), but a
request that also asks for history is answered — or refused — as a history
read. The alternative is a response carrying a frame and a silently missing
ring, and this door never answers a question it did not understand with
silence.

**The command a spawn runs is `aoide.a2a.spawnAgent`** — a nix option, off
(`""`) by default, resolved once at `a2a serve` launch (`--spawn-agent` flag →
`AOIDE_A2A_SPAWN_AGENT` env, set by the `aoide-a2a` systemd unit → the option's
default). **The A2A client supplies the message/prompt only, never the command**
— this is the load-bearing invariant that bounds what an external A2A caller can
do to aoide: task the operator's own already-configured agent, or queue a
message for a session already running under aoide's conductor, which a human
approves before anything is typed. It never executes an arbitrary binary. If
`spawnAgent` is empty, the spawn path returns `{"code": -32004,
"message": "A2A spawn not configured"}` rather than silently doing nothing. The
configured command is **default-denied**: it runs only when the launcher walk
proves it is a registered harness, `aoide_conduct::graph::wrapped_harness` (the
walked program must be a profile's own launch token). Two refusals, both
`-32004`, both in `do_spawn`'s own prologue and before any process starts. A
**shell** (`aoide_conduct::graph::program_is_a_shell`: `bash`, `bash -lc
claude`, `env bash`, `env -S claude`) is audited
`a2a.message/send`/`status:"shell-spawn-agent"`, because an approved opening
turn would be typed into a shell's stdin, and a shell's stdin is a command line.
**Anything else the walk does not prove** is audited
`status:"unverified-spawn-agent"`: a wrapper script, a launcher the walk does
not model (`taskset -c 0 claude`), or a name with no profile. The proven harness
is the name readiness, the submit key and the spawned wrap's `--agent` label
use, so the wrap's own record passes the same proof every reader applies; `env
claude` runs as `claude`. Its cost is stated: a harness reached through a
wrapper the walk does not model is refused, never typed into.

**Security model.** The spawn command is admitted at rebuild time, not per
request: setting `aoide.a2a.spawnAgent` to a non-empty command is the user's
admission (house policy — "the rebuild is user-gated"), same as any other nix
option. The spawn target is fixed at rebuild time and never client-chosen. A
JSON-RPC request cannot block mid-flight on a human, so the spawn itself is
gated by the caller's identity and grant (see "Spawn and attribution", under
Security posture), and the opening turn it starts is held for a human (above).
The door is loopback/user-scoped by default, like the rest of §6's security
posture. Every inject, spawn and error is audited through `Door::A2a`, the same
single audit log every other door writes.

**A spawn is a managed run when the caller names a task.** `message/send` may
carry `metadata["aoide/task"]`
(`aoide_protocol::wire::TASK_KEY`) — a task slug, read on the same two spots
`aoide/spawn` is (`message.metadata` first, then top-level `params.metadata`,
unlike `aoide/from`'s identity claim, because this one is a directive about
what to do, not about who is calling). The door turns it into the wrapper's own
`--task <slug>`; with it, the remote child IS a managed task run — the task
mailbox, `session watch`'s task view, the exit report and the retained record
all come from the same flag a local `aoide spawn --task` passes. Without it,
the spawn is a plain headless conducted session: watchable through its log,
with no mailbox and no report. Anything the caller sends into it parks for a
human (§6, the approval doors).

The slug is held to the one predicate every task slug and mailbox name already
takes — `^[a-z0-9][a-z0-9-]*$`, `node_store::valid_node_name`, the validator
`spawn --task` applies to its own flag, since the slug IS the mailbox name — and
an illegal one is refused `-32602` with a taught message that quotes the value,
states the shape and names the way out (a legal slug, or no key). Like S3's
malformed `aoide/from`, that refusal is applied **spawn-side only**: an Inject
request that happens to carry the key builds nothing out of it and is answered
the same as one without the key. The check runs before an id is minted or
`current_exe()` resolves, so an illegal slug costs one RPC and no process. The
quoted value is CLEANED first (`aoide_conduct::graph::clean_line`, the one
sanitizer every surface that shows a peer's bytes uses) and that same call caps
it: an illegal slug is illegal precisely because it may hold a newline, an
escape or a bidi override, and this string is printed by a caller's own UI.

**A slug a live run holds is refused, through the wrapper's own admission
step.** `-32602` again — nothing is wrong with the caller's authority; the
request collides with state this node already holds — and the message is
`aoide-conduct`'s ONE refusal sentence (`live_run_for`/`live_run_refusal`,
shared with local `spawn --task` rather than reworded here), naming the holding
session and its start instant. Without it the door would be the one spawn path
that never asks, and a peer's child could deny the operator their own task name
for as long as the peer chose, since this door imposes no deadline. It is a
courtesy, not a lock: two concurrent spawns of one slug can still both pass it,
and no code claims slug uniqueness.

**The task namespace is flat, and the caller picks a roster label.** No name is
reserved: `conductor` (the report role fallback), a registered node's name, a
project name and a name a live run holds are all either acceptable or refused
by the one predicate above and the live-run check alone. The slug also becomes
the run's own session NAME (`conduct`'s task registration), so it is what the
roster, the graph and `session watch` show — a paired peer choosing it is the
same power a local `spawn --task` has always had, handed one door over. That is
stated rather than reserved away: an operator's own habits are the namespace's
only convention, and a reserved list would be a second, undocumented rule.

**A finished door-summoned run is retained only until its report is filed.**
Retention is per-provenance (`prune_done_scoped`): a task-carrying record whose
`origin` is a `node:*` value — the shape only this door writes — is kept while
the report lane is still owed a filing, exactly as an unfiled local run is, and
is swept by the automatic sweep and by `session prune` alike once that filing is
made. Otherwise a peer could mint permanent records one request at a time, which
no unpairing would ever collect. Local runs are unaffected: they stay retained
as §4 states.

**The report of a door-summoned run does not leave its node, and it is not a
letter.** A remote spawn passes neither `--parent` nor `--report-to`, and this
door clears `AOIDE_SESSION_ID` on the child, so the run has no report mailbox
at all: it is reported WITHOUT a letter — the `no_mailbox` rail of the exit
report lane, audited as `unmailed` — while its outcome rides the report cursor
entry (`taskreport.json`), the record's own end facts and the audit line, all
on the child's node. Nothing is mailed cross-node, and no `self/<slug>` letter
appears for a remote caller: what a remote parent hears is the ping-back, over
`tasks/get` (`aoide/linesAfter`), never mail (Q5).

Three things a managed spawn is NOT: `--parent` (the door never writes the
LOCAL `parentSessionId` — the remote parent is the `remoteParent` RECORD field
`stamp_spawn_provenance` stamps), `--instructions-path` (a remote caller names
no sidecar; the prompt is held as the opening turn), and `--timeout` (the
door has no deadline to impose, and a default one would kill a long remote run
mid-flight).

**The child is always headless, and its argv is the local one.** `do_spawn`
builds its argv through `aoide_conduct::graph::build_conduct_args` — the ONE
builder a local `spawn` uses, never a second copy of it kept in step by hand —
with `headless = true` unconditionally: this door has no terminal to hand a
child (its stdio is nulled and it is `setsid`'d), so the log is the sink, the
pty gets the conventional fallback geometry, and `conduct` reads no stdin. The
door's environment for the child is unchanged by either flag — the three entries
(`AOIDE_AUDIT_LOG` set, `AOIDE_SESSION_ORIGIN` and `AOIDE_SESSION_ID` removed) —
because both travel by ARGV: `AOIDE_TASK`/`AOIDE_TASK_INSTRUCTIONS` are exported
by the child's own `conduct` to the AGENT it wraps, never by this door.

**Spawn acks only once the wrapper proves it's alive.**
`do_spawn` launches the configured agent via a detached `aoide conduct`
wrapper process; a successful `cmd.spawn()` there only proves that WRAPPER
started — it says nothing about whether the wrapper's own exec of the
configured agent succeeded, since a missing `spawnAgent` binary fails
inside that separate process (synchronously, from `aoide-conduct`'s own
"spawn FIRST" ordering — no session ever registers for that failure), not
visibly to this door. Before acking, `do_spawn` gives the wrapper a short
bounded window (400ms, `Child::try_wait()` polled) to prove it's still
running; a wrapper that exits inside that window gets a taught JSON-RPC
error (`-32603`, naming the configured program, never the full command
line or any env) instead of a `submitted` Task naming a session that will
never appear in `sessions.json`. Every legitimate spawn pays this as fixed
RPC latency and never notices it.

**MVP simplification:** taskId == contextId == sessionId for both inject and
spawn (a fresh spawn's Task/contextId/sessionId are all the newly-minted
`a2a-<pid>-<secs>-<n>` id — a process-local monotonic counter behind pid and
second, because pid+second alone collides for two spawns inside one second and
two children sharing an id share one `sessions.json` record's `remoteParent`,
leaving it to whichever stamp lands last). Splitting a Task from its session for
real multi-turn tracking (so a session with several in-flight or completed turns
exposes each as its own addressable Task) remains future work, same as the
`TaskState` gaps noted above.

### Security posture

The A2A door is **off by default** (house policy), identical to the MCP
façade — `aoide.a2a.enable` defaults to `false`. When enabled it binds
**loopback/user-scoped** (`aoide.a2a.bindAddress` defaults to `127.0.0.1`);
exposing it to the network is a deliberate, explicit per-host choice, never
the default.

**Security invariant: never expose this door via `ssh -R` (or any other
tunnel/proxy) terminating on loopback.** `classify_origin` (below) resolves
solely from the TCP connection's own `peer_addr()`. It cannot see past a
loopback-terminated forward to whoever is really calling on the far end, so
every such caller is classified as `ConnOrigin::Loopback`. Origin feeds only the
address rung, which proves nothing, and the `addr:<address>` source of a caller
that proved nothing, so every tunneled caller shares `addr:loopback` and cannot
be told apart by its address. The gates that decide what a caller may do are the
bearer and the signature. Both are checked on the request itself, so they
survive a tunnel, and origin does not. A same-box caller that is genuinely
non-local (another process, another agent's harness reaching in over the network
rather than through this box's own loopback) is bound correctly only by giving
the door a real LAN or tailnet IP (`aoide.a2a.bindAddress`), never by tunneling
a remote caller back onto `127.0.0.1`. (A caller that dials THROUGH an ssh
forward this instance itself opens outbound — `node.via`/`--via`, §7 below — is
the opposite direction and unaffected: the far END of that tunnel is this
instance's own node client, not an inbound caller trying to look local.)

A forwarded A2A message — whether inbound (someone else's agent calling
aoide's door) or outbound (aoide relaying to a registered external agent) —
is **untrusted data** crossing aoided's boundary, exactly like an MCP call:
it is never executed, only routed through the same dispatcher, gate, and
audit log every other door uses. The A2A door adds no new trust tier.

### Bearer tokens

Two things authenticate an unsigned caller on this door: the server-wide token
and a node's own `tokenFile`. The server-wide token gates the reads and admits
an inject to the queue, and it never resolves a node identity. A `verified`
node's own `tokenFile` bearer proves that node's identity, which admits an
inject to the queue and attributes it.

- **Server-wide token.** `aoide.a2a.tokenFile` (a nix option; `--token-file`
  flag, then `AOIDE_A2A_TOKEN_FILE` env, the same precedence as
  `resolve_spawn_agent`) names a file holding the token. The file is read once
  at launch (`resolve_token_file`, `read_expected_token`).
  `aoide.a2a.bearerSecret` (`--bearer-secret` flag, then
  `AOIDE_A2A_BEARER_SECRET` env) names a secret instead. It is resolved through
  the local secrets broker's unix-socket wire (the "Secrets wire" subsection,
  consumer `a2a-door`, via `aoide_secrets::client::resolve_bounded`), and it
  takes precedence over `tokenFile` when set. It is resolved fresh on every
  connection, never once and cached (`a2a.rs::resolve_inbound_bearer`). Revoking
  the secret (`secrets rm`, a policy edit) therefore takes effect on the next
  request, with no daemon restart. That is the one deliberate difference between
  the two sources.

- **Fails closed.** A broker resolve that is unreachable, denied, or past its
  bounded ~2s socket-read timeout fails closed. The wire's own `wait:false`
  keeps a misconfigured `requireTotp` secret from parking this door's
  connection, which a human-facing `secrets exec` might tolerate. A resolved
  value that is empty or only whitespace also fails closed, and so does a
  configured `tokenFile` that is missing, unreadable or empty (`launch_token`).
  Failing closed means every bearer check on that connection denies, with the
  same `-32005` or stripped-card shape a wrong token gets. It never falls back
  to the file or to the open behaviour.

- **Off-path.** With neither source configured, which is the default, every
  decision in this section is a no-op and the behaviour is byte-identical to a
  door with no token. Pinned by
  `uniform_response_guard_is_a_no_op_when_no_token_is_configured` and
  `token_authorized_always_allows_when_no_token_is_configured` (`a2a.rs` tests).

- **Presentation and comparison.** The caller presents `Authorization: Bearer
  <token>` (`parse_http_request` captures it, `extract_bearer` parses the
  scheme). The comparison is a length-independent byte loop
  (`aoide_storage::node_store::token_bytes_eq`), not `==`, so a secret
  comparison never takes the crudest timing shortcut. It adds no crate, per the
  house zero-new-deps rule.

- **No standing for loopback.** Once a token is configured, a loopback caller
  answers to the same rule as any other: an inject from a caller that presents
  neither the valid token nor a node identity gets the uniform answer. There is
  deliberately no separate `trustLoopback` boolean. A single switch cannot be
  misconfigured into "a token is required, but a tunneled caller that looks
  loopback is still admitted." A caller that presents the valid token is
  admitted, and its send still parks.

- **Per-node token.** `Node.tokenFile` (in `state/nodes.json`, set by `node add
  --token-file <path>`) is a separate per-node secret, so a token can say which
  registered node is calling, which an address cannot do behind a proxy.
  `aoide_storage::node_store::resolve_node` matches it as the `Token` rung. On a
  `verified` node it is a node identity that admits an inject to the queue and
  names the entry `node:<name>`. On an unverified node it proves nothing: the
  inject is recorded as `addr:<address>`, and admitted not at all once a
  door-wide token is configured. A node with no `tokenFile` that does not sign
  is named by address alone, which likewise is recorded as `addr:<address>` and
  admits nothing. The server-wide token answers a different question, whether
  the caller is authenticated as the operator at all. The read gates and the
  uniform-response guard need that answer, and it works whether or not any node
  has a `tokenFile`.

- Every outcome, including a `-32005` rejection, audits through the same
  `Door::A2a` log every other §6 outcome uses.

### Read and card gating

Once a token is configured, the read commands are gated too: `tasks/get`,
`aoide/graphSummary`, and the SSE pair `message/stream` and `tasks/resubscribe`.
The predicate is `token_authorized`, one predicate for every gate here, since
the question is the same: does the caller hold a valid token when one is
required? A read is admitted when the caller presents a valid bearer, or when
its signature verifies and its `read` grant in the mesh the request names admits
it (`read_admitted`, through `caller_grant`). The gate runs before the read, so
a real session id returns `-32005` and never its state.

- `handle_jsonrpc` computes the gate once. It short-circuits `tasks/get` and
  `aoide/graphSummary` to `-32005` (the shared `unauthorized()` value) when a
  token is configured and the caller holds neither a valid bearer nor a signed
  `read` grant. The graph is host-wide, not scoped to a mesh, so `read` in any
  mesh a signed caller names reads this host's whole graph.

- The bearer gates unsigned callers only. A signed caller is governed by its
  grants: a verified signature whose `read` grant admits it needs no bearer. A
  signed caller without `read`, and an unsigned caller without the bearer, are
  refused with `-32005`. The bearer exists because a tunnel or proxy makes
  unrelated callers look local, and an unsigned caller proves nothing more than
  a loopback address. A signed request is the stronger credential.

- `stream_task` gates both SSE reads before `message_send` runs, so an
  unauthenticated `message/stream` neither injects nor spawns. The `-32005`
  arrives as the stream's single SSE error event. Only `tasks/resubscribe`, a
  read, also admits a signed caller holding `read`. `message/stream` injects or
  spawns, so it stays bearer-gated, and `message_send` applies its own grant
  gates.

- The AgentCard GET keeps the bearer-only choice between the full card and the
  stripped one, below.

- `message/send` is not re-gated in the dispatcher. It runs its own
  `classify_token` for the uniform-response guard.

- With no token configured, which is the default, the read commands stay open
  and byte-identical to before. Pinned by
  `read_commands_stay_open_when_no_token_is_configured`, the gate by
  `read_commands_are_token_gated_when_a_token_is_configured`, and the
  signed-read rule by
  `a_signed_caller_holding_read_reads_through_a_bearer_gated_door` and its
  siblings.

### The AgentCard for an unauthenticated caller

`GET /.well-known/agent-card.json` answers with a card, never a JSON-RPC
envelope, so there is no error code to return, only a choice of which card.
`stripped_card(full)` picks exactly three fields, `name`, `protocolVersion` and
`url`, off the full `Value` that `agent_card_from_commands` builds, so the
stripped shape cannot drift from the real card's field names. `route`'s card arm
uses the same `token_authorized` and `classify_token` machinery as every other
gate. When a token is configured and the presented bearer does not classify
`Valid`, the response is `stripped_card(&full)`. Otherwise it is the full card.
The HTTP status is `200` and the audit label is `a2a.agent-card` in both arms.

The stripped card withholds the skills inventory (the full command surface),
`version`, `capabilities`, `description`, `defaultInputModes` and
`defaultOutputModes`. All of it requires a valid bearer once a token is
configured. With no token configured, the served card is pinned field-for-field
against `agent_card_from_commands`.

Accepted consequence: `aoide node add` against a token-protected remote only
checks that the fetched card is well-formed JSON, and never parses individual
fields. A stripped card therefore passes that check and registration succeeds.
Outbound clients send no `Authorization` bearer when they fetch a node's card,
so a protected node always shows them the stripped shape.

### Uniform answer to an unauthenticated send

A context-id lookup must not be an existence oracle, and a hard `-32005` would
be the wrong fix. Enrolled nodes authenticate this call with their own per-node
token, never the server-wide one. aoide's outbound clients send no bearer by
default; a per-node `Node.bearerSecret` (set with `node add --bearer-secret
<name>`, resolved fresh through the secrets broker at request time) is the
opt-in exception. A hard gate would refuse correctly enrolled nodes along with
the attackers.

So `a2a.rs::message_send` answers uniformly. Before `decide_send_action` runs,
when a token is configured, the presented bearer does not classify `Valid`, and
the caller proves no node identity (no `verified` node on the `Token` rung, no
signature holding `message` in its mesh on the `Signature` rung), a context-id
send (`context_id.is_some() && !spawn_asked`, the exact negation of
`decide_send_action`'s spawn-or-lookup split, so the two can never classify one
request differently) short-circuits to a synthetic `submitted` Task keyed on the
presented `contextId`. The Task is built by `submitted_task`, the same helper a
held inject uses, so the two cannot drift. `session_ref_lookup` never runs,
`do_inject` never runs, and `pending.json` is never touched.

Real, bogus and known-but-not-conductable ids are therefore byte-identical from
outside. An unauthenticated remote cannot feed the operator's approval queue
once a token is set. A caller that presents the valid server-wide token, a
verified node's own `tokenFile` bearer or a verified signature holding `message`
in its mesh falls through to the normal inject path, which parks the send like
every other send on this door. An address match alone does not, since it proves
no identity. The Spawn arm is unaffected: it never sees a context-id send, and
its refusals are `-32006`. With no token configured the guard is a no-op by
construction, since `token_configured` is checked first.

### Spawn and attribution

The door-wide bearer is not consulted for spawn. The gate is the Signature rung:
`spawn_admitted` accepts only a `NodeRung::Signature` resolution, to a node that
is both `verified` and holds `spawn` in its grants for the mesh the request
signed. A spawn asked through `message/stream` is bearer-gated as a whole before
`message_send` runs ("Read and card gating", above), and that `-32005` is the
stream's, not the spawn gate's. The `Addr` and `Token` rungs never reach
`do_spawn`: a bare source-address match carries no possession proof, and a bare
token is a replayable shared secret rather than a signature. `resolve_node`
never produces `Signature`, since it has no access to the raw request a
signature needs. Only `verify_signed_request` yields it. When a request is
signed, resolution uses that name alone, with no fallback to the address or
token ladder, even on a registry miss.

Every spawn refusal is `-32006`, and the message depends on the shape. A paired
node resolved through the token rung is told that its aoide is too old to sign
requests, or is failing to sign them, and to upgrade the caller. It is not told
to re-pair, because pairing already succeeded and the only gap is the signature.
A signature-resolved node whose grants lack `spawn` is told the exact `node
allow <name> spawn on` fix. Every other shape, the address rung, no resolution,
or an unverified token match, is told to pair first, then allow, and that spawn
requires a signature. The code stays `-32006` in every shape, because existing
callers match on it.

Attribution is separate from admission. A held inject from a caller that proved
a node carries `"from": "node:<name>"` in its `pending.json` entry, and one from
any other caller carries `"from": "addr:<address>"` (above). The field is the
one `send --from` fills on the CLI door, but a door a caller can reach without
being trusted derives the value itself and reads nothing the caller sent. A
session spawned on behalf of a node records that node as well, and the door
stamps it, not the child's environment. `a2a.rs::spawn_child_command` removes
`AOIDE_SESSION_ORIGIN` from the child. Once the child registers,
`stamp_spawn_provenance` stamps `SessionRecord.origin = node:<name>` from the
door's own authenticated resolution (`stamp_origin`, change-once, like
`headless`). `session_conduct` refuses a `node:*` value in
`AOIDE_SESSION_ORIGIN` and stamps nothing from it. See §4's `origin` field and
§7's "`state/nodes.json`" subsection.

### Signed wire authentication

A verified node's outbound A2A POSTs are bound, per request, to a detached
ed25519 signature over that request's method, path, timestamp, nonce and body.
The signature is unforgeable and non-replayable, unlike the token rung's bare
shared-secret comparison. The canonical-string and sign/verify logic lives in
`aoide_storage::wire_auth`. `aoide-client::commands::sign_headers_for_node` is
the signer, and `aoide-server::a2a::verify_signed_request` is the verifier.
Neither `aoide-client` nor `aoide-server` touches `ed25519_dalek` directly. The
design is `docs/architecture/PAIRING.md`'s "Wire authentication (paired nodes)"
section.

**Headers.** Four headers on any node POST to the door's `/` path,
present together or not at all, plus one optional header:

| Header | Carries |
| --- | --- |
| `X-Aoide-Node` | The signer's claimed SELF name (`aoide_storage::display::local_host_name()`) — `node_store::valid_node_name`-shaped, display/attribution ONLY. Identity is never resolved from it: the caller is the node record whose stored `pubkey` verifies the signature, and a claimed-vs-resolved mismatch is audited as attribution drift with the resolved name winning everywhere downstream. Its one remaining role beyond attribution is the exact-name tiebreak among multiple verified records that share the verifying pubkey (see "Inbound verification" below). |
| `X-Aoide-Timestamp` | ISO-8601 UTC, the moment the signer minted this request. |
| `X-Aoide-Nonce` | A fresh random hex value per request (`aoide_storage::pairing::random_hex(16)`, the same mint the pairing ceremony already uses). |
| `X-Aoide-Signature` | The ed25519 signature over the canonical string below, hex-encoded (128 hex chars). |
| `X-Aoide-Mesh` | Optional. The mesh the request acts in (P-CHARTER). When present it is a sixth canonical field; see the mesh rule under `aoide/mailDeposit`. |

A request presenting SOME but not all four headers is a malformed signed
request — refused outright (`-32007`), never silently downgraded to the
unsigned/token/addr ladder.

**Canonical string** (`aoide_storage::wire_auth::canonical_string`) — the
exact bytes the signature covers, following P-P2's `derive_sas`/
`derive_commit` field-hashing style verbatim (no reason found to diverge):
five fields — `method`, `path`, `timestamp`, `nonce`, and the request
body's SHA-256 digest (hex) — and a sixth, the mesh (`X-Aoide-Mesh`, P-CHARTER),
when the request names one. Each field is trimmed and lowercased and
NUL-separated (`\x00`) after EVERY field including the last:

```
canonical = lower(trim(method))    || 0x00
         || lower(trim(path))      || 0x00
         || lower(trim(timestamp)) || 0x00
         || lower(trim(nonce))     || 0x00
         || lower(hex(SHA256(body))) || 0x00
         || [ lower(trim(mesh)) || 0x00 ]     (present when the request names a mesh)
```

A request whose method is not `POST` is never verified: the door refuses it
`-32007` first (`verify_signed_request`), so no method spelling reaches this
string.

The signature itself is `ed25519_dalek::Signer::sign` over these bytes
directly (EdDSA hashes its own message internally via SHA-512 — wrapping
the canonical string in a second SHA-256 first, the way `transcript_digest`
does for the SAS, would add nothing here and would only obscure the pinned
vectors). `path` is `aoide_storage::node_store::url_path(&node.url)` on the
signer's side and the HTTP request's own parsed path on the verifier's side
— both derive it the same way a bare loopback/tunnel/reverse-proxy `POST /`
already does, so the two must and do agree byte-for-byte.

When the request names a mesh, `X-Aoide-Mesh` is appended as a sixth field,
NUL-terminated like the others. The pairing poll's own signature names no mesh,
so its canonical string has five fields.

**Pinned stability vectors**
(`aoide-storage::wire_auth::tests::canonical_string_stability_vectors_never_drift`;
a future change to the field order, the separator, the case-folding, or the
digest algorithm must move this table in the same commit):

```
canonical_string("POST", "/", "2026-08-25T00:00:00Z", "abcd1234", b"{}", None)
  == "post\x00/\x002026-08-25t00:00:00z\x00abcd1234\x00\
      44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a\x00"
```
(`sha256("{}") ==
44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a`, independently
verifiable.) Case and surrounding whitespace on method/path/timestamp/nonce
never change the canonical string; a different body, or a different path, always
does (via the digest, and directly).

**Signed answers (relay-proof).** A door's answer is signed with its own
P-P1 identity key, so a client can check it against the key on file for the
node it dialled. The signed string is `aoide_storage::wire_auth::
answer_string(request_signature, request_nonce, status, body)`, built on
`canonical_string` with the method field set to `ANSWER` and the status in
the timestamp field:

```
answer = "answer"                   || 0x00
      || lower(hex(request X-Aoide-Signature)) || 0x00
      || status (decimal)           || 0x00
      || lower(request X-Aoide-Nonce) || 0x00
      || lower(hex(SHA256(body)))   || 0x00
```

The signature (`ed25519` over `answer`, hex, 128 chars) rides one response
header, `X-Aoide-Answer-Signature`. No request signs the word `answer`: a signed
request is a `POST`, and every other method is refused before its signature is
checked. An answer's status sits where a request's ISO timestamp sits, so
neither form verifies as the other. Freshness is inherited from the request:
its signature already covers the request's timestamp, and its nonce is
single-use at the door in any letter case. The replay cache keys the nonce as
the signature folds it (trimmed and lowercased), so a captured request whose
nonce is upper-cased is a replay. Pinned by
`aoide-storage::wire_auth::tests::answer_string_stability_vector_never_drifts`
for the request signature `"ab" * 64`, nonce `abcd1234`, status `200`, body
`{}`:

```
answer_string("ab"*64, "abcd1234", 200, b"{}")
  == "answer\x00" + "ab"*64 + "\x00200\x00abcd1234\x00\
      44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a\x00"
```

**Which answers the door signs.** The door signs an answer only when the
request's own signature verified, and only for a JSON-RPC `POST /` (`a2a.rs`,
`answer_headers`). Everything else is unsigned, and each write site says why in
a comment there: an unparsed or unsigned request, every GET (the card included,
even one carrying a valid signature), every refusal (`-32007`, `-32008`,
`-32009`, `-32012` and `-32013`), the `config-invalid` answer, the busy 503s,
and the SSE stream. The `config-invalid` answer is checked only against the raw
charter file in force, never under a charter this node governs:
`charter::governing` reads the operator line of the same `config.toml` whose
failure produces `config-invalid`, so while that answer is given the node
governs nothing to sign under. A door whose identity key is not on disk, or will
not load, answers unsigned and audits `a2a.answer-unsigned`, and never mints a
key to answer. A client refuses an unsigned answer.

**A signature does not make an answer's words safe to print.** A relay or a
destination can be hostile and hold its own key, so the client strips every
control and invisible character from any word of an answer before it is kept,
returned or logged, and clips it: to 200 characters when the answer verified,
and to 120 when it did not. A clock refusal (`-32008`) keeps up to 400
characters after the escape, plus the quotes, which is the door's own claim,
and every printed line is clipped to 200, so a long clock refusal prints
without its closing words. The words are
quoted, `it said: "…"; not acted on`, and a refusal sentence quotes the far
words it carries the same way (a refused container's `msgid` and `detail`).
The quote's `\`, `"`, U+201C, U+201D and U+FF02 are escaped. The cleaning
happens where the word is read out of the answer, so the entry's `lastOutcome`,
the link record, a poll's error, its own refusal, its `refused` and `withheld`
lines and every `mail.answer.*` and `mail.poll.*` audit line are inert for
every reader. That includes an error that quotes the answer, such as the parse
error of a binding. `aoide mail outbox` and a send's delivery line also clean a
stored `lastOutcome` or link record as they print it, because a build before
this rule stored those words as they came. A word the client acts on (`down`,
`config-invalid`) is judged on the raw string before it is cleaned.

**Identity IS the key; the name is a label (#63 P-ID5).** The resolved
`Node` is the one whose stored `pubkey` verifies the signature — the
signature proves possession of a key, and the record is found BY that key,
never by the `X-Aoide-Node` name. Nothing on the signed path trusts a name:
the claimed name is stamped into audit lines (and, on a claimed-vs-resolved
mismatch, an `attribution-drift` audit line naming both), while the
RESOLVED name feeds every downstream consumer — the `allows` lookup and the
`node:<name>` origin stamp. Renaming a node record locally
therefore never breaks inbound signed requests from it, and two nodes
colliding on a claimed name cannot cross-resolve.

**Inbound verification** (`aoide-server::a2a::verify_signed_request`, then
`admit_verified`, called once per connection in `handle_connection`, strictly
before EITHER the streaming or the plain-JSON-RPC dispatch path) — checks run
cheapest-first, never spending a signature verification on a request already
disqualified for a cheaper reason. Steps 1 to 6 verify the frame; steps 7 and
8 admit it, and only step 8 records anything:

1. All four headers present, else `-32007`.
2. `X-Aoide-Node` is a well-formed name, else `-32007` — wire-format
   validity only; the VALUE never selects a record.
3. `X-Aoide-Timestamp` parses as ISO-8601, else `-32007`.
4. **Replay guard, timestamp half**: the timestamp is at most
   `aoide_storage::wire_auth::signature_skew_secs()` behind this instance's own
   "now" (120s default, `AOIDE_SIGNATURE_SKEW_SECS` overrides) and at most 5
   seconds ahead of it (fixed, not a knob) — else `-32008`, a taught error
   naming BOTH timestamps (the request's claimed time and this instance's own
   "now"). A frame more than 5 seconds ahead names that bound and says the
   caller's clock is fast. **Start check**, same step and same code: a timestamp
   at or before this process's start plus 5 seconds is `-32008` too, a taught
   error naming both times. `serve` and `serve_mail` record the start once,
   before they bind. Both times are whole seconds. The nonce sets (step 8) are
   process-local and a restart clears them; the start check is what stops a
   frame an earlier process accepted from being accepted again. The 5 seconds
   ahead is what makes that enough: a frame an earlier process accepted was
   accepted no later than the restart, and stamped at most 5 seconds past its
   accept time, so it is stamped at most 5 seconds past the restart. The bound
   holds while the door's clock does not step back across a restart. If it
   does, such a frame can pass the start check and be accepted again until its
   stamp plus 120 seconds. No clock floor is persisted, because ruling 136 keeps
   no replay memory on disk.
5. **By-key resolution**: the signature — over the canonical string rebuilt
   from the VERIFIER's own parsed request (never trusting a wire-carried
   canonical string) — is tried against every `verified` node's stored
   `pubkey` in `state/nodes.json` (operator-curated small N; one ed25519
   verify is microseconds; an unverified or keyless record never enters the
   trial set, so an unverified node can never be resolved by signature). No
   key verifies → `-32007` "signature verification failed" — ONE code path
   and ONE message whether the signing key is unknown, the node is
   unverified/keyless, or a known node's signature is simply bad: the
   refusal is never an existence oracle over the registry. **For
   `aoide/mailDeposit` and `aoide/mailPoll` there is one narrow exception**:
   where the declaration set will not load AND the signature
   verifies against the key the node the request itself names holds on the
   mesh's charter IN FORCE, the door answers the refused `config-invalid`
   result — fixed text, never the load error (that goes to the audit line) —
   audited under the method's own label. A request whose signature does not
   verify, or whose named node that charter does not carry, still reads
   `-32007`. That answer runs the step 4 clock checks, then steps 7 and 8 keyed
   as they are (the signer's key hex plus the nonce). So the same bytes,
   replayed to this listener once the config returns, are refused by its nonce
   set; the other listener is bounded as **What `to` stops** (b) says.
6. **Collision semantics**: exactly one record's key verifies → that record
   IS the caller. Multiple verified records sharing the verifying pubkey
   (possible — `upsert_paired_node` matches by name only, so one remote
   instance paired under two names yields two records with one key): the
   record whose name exactly matches the claimed `X-Aoide-Node` wins (both
   candidates hold the same PROVEN key, so the tiebreak picks among
   equally-AUTHENTICATED records — it never elevates a name to identity);
   no exact-name match → `-32007` "ambiguous signer", a taught refusal —
   the records' grants may differ, so guessing is never
   allowed. AuthZ consequence, stated plainly: the key's holder can claim
   whichever twin's name it likes, so a key's effective grant set IN A MESH
   is the UNION across every record sharing it — `aoide-server::a2a::
   paired_grant` computes exactly that, taking the union of every verified
   record whose stored pubkey equals the caller's over the mesh the request
   named. Revoking a capability from a
   key means revoking it on EVERY such record, or `node remove`-ing the
   duplicates.
7. **Audience** (`admit_verified`, once, after step 6 and before the nonce, in
   the same order for both listeners and for the unloadable-declaration arm): a
   `params.to`, when present, must be this door's own identity key, lowercase
   hex, compared trimmed and lowercased. The key is read with
   `identity::load_existing`, never minted, so a door with no key refuses every
   `to`. A present `to` that does not match is refused `-32012` `wrong-audience`
   for every method. An absent `to` is admitted only for `aoide/mailDeposit`,
   `aoide/mailPoll`, `aoide/binding` and `aoide/charterFetch`
   (`UNTAGGED_METHODS`, the old-client allow-list), audited with status
   `untagged` and the method's name. Any other signed method without `to` is
   refused `-32012` with a line that names the method, says it needs `to`, and
   tells the caller to upgrade.
   The allow-list is closed: a new signed method is refused until it is listed.
   A body that is not a JSON object naming a `method` is refused here too,
   before any nonce is taken: `-32700` for bytes that do not parse, `-32600` on
   the A2A door and `-32601` on the mail adapter for the rest. Nothing runs, and
   no element of a batch reaches a method.
8. **Replay guard, nonce half** (`admit_verified`, after step 7): `(verifying
   pubkey, nonce)` is checked against that key's own nonce set (**Nonce sets**,
   below). Already present inside its window is `-32009`; a set already holding
   its cap of unexpired nonces is `-32013` busy, and the nonce is not recorded.
   Keyed on the PUBKEY, not any name: `X-Aoide-Node` is outside the canonical
   string, so a captured request replayed under a shared-key twin's name still
   lands on the same set. The nonce is recorded only after steps 1 to 7 pass, so
   a frame refused for its signature or its audience takes no set entry, and a
   forged or garbage nonce never does. The mail declaration path
   (`config-invalid`) takes the same two steps, in the same order, before its
   answer. Every refusal in steps 7 and 8 is written unsigned: the door signs
   nothing for a frame it did not admit.

A request that fails ANY of these fails CLOSED — no fallthrough to the
addr/token resolution ladder for a request that claims to be a paired
node's signed request and isn't one; `handle_connection` returns the
refusal directly rather than continuing to `route`/`stream_task`. A request
carrying NONE of the four headers is untouched by any of this — the
existing token/addr resolution ladder and the door-wide bearer path (read
arms, `tasks/get`, the AgentCard GET) apply unchanged,
for every caller that never signs.

**What `to` stops, and what it leaves open.** A hostile paired node holds every
signed request it was sent. A request carrying `to` cannot be used at a third
door: that door's key is not the one it names, so step 7 refuses it. What `to`
does not stop: (a) an untagged request to one of the four old-client methods,
which is admitted without `to` and so is not audience-bound while the old-client
arm stands. Its replay at another door inside the window is not refused by
step 7. At the listener that took the first copy, a replay inside the window is
refused `-32009` by the nonce set (step 8, server `a2a.rs:5902`). Past that
point the method's own check bounds a replay at each door it reaches. A deposit
is filed once while its line stays in the box, and the second copy
is answered `duplicate` (the check at `mail.rs:2072-2077`, the answer at
`a2a.rs:3017`). A compaction (`docs/architecture/MAIL.md:424-425`) or a prune
that drops the line lets a re-offer file the letter again. A poll retires only
the msgids its signed body names as acknowledged (`a2a.rs:3337`, `3396-3401`),
so a replayed poll hands over only what is still unacknowledged. A binding goes
to `learn_binding` (`a2a.rs:3824`), which refuses a generation below the stored
one only while the stored binding still verifies under the pinned key (storage
`seal.rs:613`, `639`, `671-677`). After a re-key the stored binding was signed
by the dead key, so it is no predecessor: any binding signed by the current key
is taken, an older generation included, until a newer one replaces it. An equal
generation is a no-op when its bytes match and a refusal when they differ. A
charterFetch changes no charter, key or grant. It audits a caller refused for
not being on the LAN (`a2a.rs:4085`) and each answer it serves
(`a2a.rs:4103-4110`); its other refusals write no line. (b) Each listener
process keeps its own nonce
sets, so a frame one listener admitted is not in the other's set. The same
deposit replayed at the other listener is answered `duplicate` by the msgid
check, as in (a); that is the bound the per-listener sets rest on. (c) A process
running as this box's uid, which can sign as the box, because the key is on this
box's disk. The switch is the planned end of the old-client arm: it refuses
untagged requests on every method, and it lands once every host and launch
carries `to`.

**What the nonce sets and the start check stop.** A paired node holds every
signed request it was sent, and these two checks stop it reusing one. After a
restart, a frame the earlier process accepted is refused by the start check,
since the sets were cleared, while the door's clock does not step back across
the restart (step 4). Across keys, one key's flood fills only its own set, and
no unexpired entry is ever evicted, so it cannot make another key's recorded
nonce replayable. Each listener process keeps its own sets, so a frame one
listener admitted is not in the other's set; **What `to` stops** says what that
leaves open. What remains is the signer's own cap: a signer that sends more than
`AOIDE_NONCE_CAP` requests (default 512) inside one skew window, about 4 a
second sustained under the defaults, gets `-32013` for the excess until entries
expire, which costs that signer throughput at that door. Untagged frames add a
cross-door fill: a node holding a signer's untagged frames from the last 120
seconds can replay them at another door that pairs the same signer. Each replay
fills that signer's set there, and once the set holds the cap, the signer's own
frames at that door are refused `-32013` until they expire. PAIRPOLL is outside
the sets. It records no nonce and has no start check, so its only bound is the
skew window, 120 seconds behind and 5 ahead (server `a2a.rs:4480`). A replay
inside that window re-releases this node's own pubkey and binding
(`a2a.rs:4495-4513`), a public read. The pairing slice decides it. A process
running as this box's uid can still sign as the box; that is out of scope here.

**Nonce sets** (`aoide-server::a2a::NONCE_SETS`) — a bounded, in-memory,
PER-LISTENER-PROCESS map from each verifying pubkey to its own set of `nonce
-> expiry`: `aoide a2a serve` and `aoide mail serve` each keep one. An entry
expires at its frame's own timestamp plus `signature_skew_secs()`. A key's
expired entries are dropped when that key is next checked, and an unexpired
entry is never evicted. A key whose set already holds `AOIDE_NONCE_CAP`
unexpired entries (default 512; unset, blank, non-numeric or zero all give the
default) is refused `-32013` busy, answered over HTTP 503 and unsigned, and the
nonce is not recorded. No file sits behind the sets, unlike everything else this
door's node and pairing state persists: an `a2a serve` restart clears every
set, and the start check (step 4) is what makes that safe. Memory is bounded by
the signers that have been admitted, times the cap. Only a frame that passed
steps 7 and 8 reaches a set, and a set is never left empty in the map, because
the check that empties one records its own nonce into it. The cost of the start
check: for the first 5 seconds after each start, signed calls are refused
`-32008`, and a caller whose clock runs more than 5 seconds fast is refused the
same way. Its message names both times, and a fast caller's retry goes through
once the door's clock is past the bound and its own clock is within 5 seconds of
it. A caller whose clock runs L seconds slow is refused the same way until the
door's clock passes S + 5 + L, where S is the door's start: five seconds plus
its lag.

**Error codes**: `-32007` (signature verification failed — covers the
malformed-header and ambiguous-signer shapes above, plus the single
no-key-verifies refusal that unknown-key/unverified-node/keyless-
record/bad-signature all collapse into), `-32008` (clock skew beyond the window
or 5 seconds ahead, or a frame stamped at or before this door's start plus 5
seconds), `-32009` (nonce replay), `-32012` (audience: a `to` that is not this
door's key, or no `to` on a method outside the old-client allow-list; always
unsigned), `-32013` (busy: this key's nonce set holds its cap of unexpired
nonces; HTTP 503, always unsigned, nothing recorded: the link backs off,
doubling per consecutive failure up to a 900-second ceiling, and its letter
stays live).

**Outbound (client side)** — `aoide-client::commands::sign_headers_for_node` is
the ONE production call site that ever builds these headers: for a
`node.verified == true` target it loads this instance's own P-P1 identity
(`aoide_storage::identity::load_or_mint`), mints a nonce, stamps "now," signs
the canonical string, and returns the four header pairs; for an
unverified/unpaired node it returns an empty header list, leaving that call's
transport byte-identical to an unsigned POST. It also refuses (an `Err` with a
taught line) to sign a body whose `params.to` is missing or names a key other
than the record's `pubkey`, and refuses a verified record that holds no key (an
`Err` naming it), so no caller can forget `to` or send unsigned. Every signed
body is built through `commands::with_to`, which sets `params.to` from that
record's key: the mail calls (`mail_wire::post_signed`), the graph-summary reads
(`pull_one_node`, `pull_node_live`), `message/send` (`send_message_to_node`, and
spawn through `spawn_on_node_via`), and the `tasks/get` frame and history reads
(`task_get_on_node`, `task_history_on_node`). The pairing
ceremony's own wire calls never pass through this function.
`aoide/pairRequest`/`aoide/pairReveal` stay fully unauthenticated by design (see
"Pairing wire" above) and always pass an empty header slice; `aoide/pairPoll`
(see "Pairing wire", below) carries a signature too, but a SEPARATE
self-contained one (`aoide_storage::wire_auth::canonical_string`/`sign_hex`
called directly, never through `sign_headers_for_node`) — no `Node` record
exists yet at poll time for that function's `node.verified` check to key off.
`post_json`'s new `extra_headers` parameter rides as plain `-H "<name>:
<value>"` curl argv literals — unlike the bearer token's stdin-hiding trick,
nothing in a signature header is a secret worth hiding from
`/proc/<pid>/cmdline`.

**Private key discipline unchanged.** No new `Serialize`/`Deserialize`
type was added anywhere signing touches; `identity.rs`'s own mechanical
`no_private_material_in_any_serialize_type` gate (P-P1) stays green
untouched. Signing happens in-process, in `aoide-client`, via
`aoide_storage::identity::Keypair::sign` — the raw signing key never
crosses a socket, an `Outcome`, or a log; only the resulting signature
(public, verifiable material) rides the wire.

**Method honesty, and `node spawn`.** Two closes:

- **Method honesty.** `canonical_string`'s `method` field is the request's real
  method on both sides. The verifier reads the HTTP request's own observed
  method (`&req.method`, parsed by `parse_http_request`), not a literal. The
  signer reads the single named constant `aoide-client::commands::HTTP_METHOD`,
  which also drives `post_json`'s own `-X` argument, so the two cannot drift
  apart. Every real request is a POST, so no canonical string changes, and
  the pinned vectors above are unchanged.

- **`node spawn <name> [--yes] -- <text…>`**
  (`aoide-client::commands::handle_node_spawn`, §3 above) is the one caller that
  signs a spawn-shaped POST. It builds the body `do_spawn` consumes with
  `aoide_client::wire::build_message_send_body(text, messageId, None)`, with
  `contextId` omitted. That is the shape `decide_send_action` reads as a spawn,
  whatever the `aoide/spawn` metadata flag says. The body is signed through
  `sign_headers_for_node`. Every other real caller (`pull_one_node`,
  `pull_node_live`, `send_message_to_node`) sends a read or an inject, and
  always carries a `contextId`. The client gates locally on one question only:
  is `name` a registered, `verified` node at all. An unknown or unpaired name is
  refused with a taught error naming `aoide pair`, since an unsigned request
  could never satisfy the remote's signature-only requirement. It gates on
  nothing else. A node whose grants lack `spawn`, an unsigned-but-paired caller,
  and clock skew are the remote door's own call. `handle_node_spawn` surfaces
  that refusal verbatim, and never re-derives or translates it. `--yes` skips
  only a purely local `y`/`N` confirmation (`pair`'s own idiom) and has no
  bearing on the remote gate.

### Legacy escapes

Four rungs answer "who is this caller." They are not interchangeable, and each
one's reach is fixed:

- The **door-wide bearer** (`aoide.a2a.tokenFile`/`bearerSecret`) and a node's
  own **`tokenFile`** are legacy escapes for an UNPAIRED caller
  (`docs/architecture/PAIRING.md` decision 2). The door-wide bearer
  authenticates the read arms (`tasks/get`, the AgentCard GET,
  `aoide/graphSummary`) and admits an inject to the queue, and it never resolves
  a node identity. A `verified` node's own `tokenFile` proves that node's
  identity, which admits an inject to the queue and attributes it. Neither has
  ever been enough for Spawn.

- **`addr`** (`NodeRung::Addr`, a bare TCP-source-IP-vs-registered-`url` match)
  resolves a node by its registered URL and proves nothing. An inject from it is
  recorded as `addr:<address>`, never as the node. Once a door-wide token is
  configured it admits nothing, and it is never enough for Spawn, since it
  carries no possession proof. Anyone who reaches the door from that address, or
  sits behind the same NAT or proxy as the real node, matches it, and that is
  why it cannot borrow the node's name or its bucket.

- **Signature** (`NodeRung::Signature`, the per-request ed25519 binding under
  "Signed wire authentication") is the one rung a PAIRED node earns by
  completing the ceremony (`aoide pair`) and signing every request with the
  identity that ceremony verified. It is strictly stronger than `token_file`'s
  replayable shared secret, and it is the only rung Spawn accepts
  (`a2a.rs::spawn_admitted`). It is also the only rung on which a
  `metadata["aoide/from"]` parent claim is honoured, as the `remoteParent` stamp
  on a spawn. An inject never reads the claim.

A verified signature whose grant in the signed mesh holds `message` admits an
inject and attributes it, and never changes where the send goes: a signed
inject parks like every other, whatever address it arrived from.

In short: an entry is named `node:<name>` only for the signature rung and a
verified node's own `tokenFile`; every other caller is recorded by address. The
read arms accept the door-wide bearer and, except the AgentCard GET, a signature
holding `read`. Spawn accepts the signature alone. Once a door-wide token is
set, queue admission accepts that token, a verified node's own `tokenFile` or a
signature holding `message`. No rung delivers an inject. §7's
"`state/nodes.json`" subsection has the full mechanical detail: which field
backs which rung, `resolve_node`'s ladder, and the tie-break order.

### Status

The option surface
(`aoide.a2a.enable`/`bindAddress`/`port`/`spawnAgent`/`tokenFile`) and the `a2a
serve` command are real: the AgentCard, `tasks/get`, and `message/send` all run.
The CLIENT side of this door is the `node` family (§7). A registered node folds
into the session DAG as a `kind:"node"` node, and `node spawn`/`send --to
<node>/<query>` drive `message/send` against it.

### Remote reach (P-D5, `docs/architecture/AOIDED.md`'s L3)

`aoided` — the resident daemon (P-D2/P-D4) — grows **no network listener of
its own, ever**: `bin/aoided.rs` runs only `aoide_server::daemon::run_loop`,
whose `bind_socket` (`daemon.rs`) is a plain `std::os::unix::net::
UnixListener` on a local socket path, nothing else. Verified directly against
`crates/server/src/`: the only `TcpListener::bind` anywhere in that source
tree belongs to `a2a.rs`'s `a2a serve` — a SEPARATE, existing, already-gated
door (`aoide.a2a.enable`, above) a session opts into explicitly, not
something the resident daemon ever stands up on its own.

Composed, an operator's remote reach into the mesh from claude.ai runs
entirely over doors this contract and root `AGENTS.md` already name, in one
fixed order, with no new transport at any hop:

```
claude.ai
  │  Tier-3 Aoide MCP connector (tailnet/funnel, user-enabled ONLY —
  │  root AGENTS.md Tier 3 — never enabled by an agent)
  ▼
some mesh host's aoided-adjacent session
  │  aoide session --hosts / node registry (node_store::NodeRegistry) enumerates
  │  the mesh — no second inventory (§7)
  ▼
send --to node/<query>  (aoide_storage::addr::resolve)
  ▼
message/send over THIS door (§6 above), bearer-authenticated
  (token_authorized / Node.tokenFile / Node.bearerSecret) — tunneled to
  whichever registered nodes are themselves enabled, one A2A hop per node
```

The hub (`Node.hub`, P-D5 — `node_store::set_hub`/`clear_hub`, driven by `aoide
node hub <name> [--clear]`) is the last-resort address-resolution preference
this route composes with when a `--to` query names nothing else reachable:
`aoide_storage::addr::resolve_with_hub` wraps `resolve` and substitutes a
designated hub node only on that function's own `NotFound` — every earlier
precedence tier (exact id, tail4, petname, host/role compound, `node/<rest>`) is
untouched (`addr.rs`'s own grammar doc). `resolve_with_hub` is a tested library
function in `aoide-storage`. The live `--to` path in `send`
(`aoide-conduct::graph::send`) still calls plain `resolve`, so the hub is not
yet reached from that path. The function never adds a network hop, never opens a
port, and is pure preference: a mesh with no hub set resolves exactly as it
would without the field.

### Pairing wire (P-P2, `docs/architecture/PAIRING.md`)

Three new methods on the SAME existing A2A JSON-RPC/HTTP door (§6) — no new
transport, no new server, no new port. All three are **deliberately
unauthenticated** (`read_ok`/bearer gating never applies to any of them):
the ceremony's whole point is establishing a credential where none exists
yet, so gating it on one would be circular. A parked or revealed request
grants nothing at all — only a fully APPROVED request commits a node
record, and that record's own `verified: true` plus its
`grants[<the ceremony's mesh>]` (stamped by `upsert_paired_node` from
`[pairing] defaultGrant` or the commit's own `--allow`, the moment the node
first becomes verified, and NEVER on a re-pairing of an already-verified
record) is the entire grant this ceremony makes; the
wire methods themselves flip no OTHER gate and change no spawn/bearer
behavior beyond that one stamp — narrowing or widening the grant afterward
is `node allow`'s job (§3 above), never re-run by re-pairing. **The commit's
own outcome data names both halves**: `grantRequested` is the capability set
that invocation asked for (the `--allow` as typed, else the resolved
default), and `grantStamped` says whether it landed (`false` on a
re-pairing, where the on-disk grant is deliberately untouched) — the field
is `grantRequested` and not `grant` so no consumer, script or report can read
a request as a live grant. Unknown
methods still get the standard `-32601`;
malformed params get `-32602` before anything is parked, persisted, or
committed; a park-queue-full refusal is the distinct `-32000` (the park cap
below); a reveal's commitment mismatch is the distinct `-32002`.

The ceremony is a standard **commit-then-reveal** handshake (the Bluetooth
SSP idiom) rather than a single round trip carrying both sides' pubkeys and
nonces in the clear: only the first mover (A, the requester) commits to its
own nonce before revealing it, closing the active-MITM gap a single-round-
trip design leaves open (an on-path attacker who sees both real values in
one message controls four of the SAS's six transcript-shaping fields and
can brute-force a 6-digit code against fast SHA-256). B, the approver, may
reveal its own nonce immediately in its synchronous response — a
counterpart choosing its own values only AFTER seeing that response still
cannot force a chosen SAS to match, because A's nonce is fixed by A's
commitment and unknown to anyone until A's own reveal lands.

**`aoide/pairRequest`** — the REQUESTER's box (A) POSTs this to the
APPROVER's box (B)'s A2A door:

```json
{ "jsonrpc": "2.0", "id": 1, "method": "aoide/pairRequest",
  "params": { "pubkeyHex": "<64 lowercase hex>", "name": "box-a",
              "commitHex": "<64 lowercase hex>", "url": "http://box-a:8710/",
              "selfVia": "ssh://khoa@box-a", "mesh": "home" } }
```

`pubkeyHex` is A's own ed25519 public key (P-P1's `identity::load_or_mint`,
minted on first use if absent); `name` is A's claimed nickname for B's own
registry entry — validated server-side against the same `valid_node_name` `node
add`/`node remove` already enforce, since `pair` reuses it verbatim with no
separate override; `url` is A's own advertised A2A door URL, recorded on B's
resulting node record for B's future non-ceremony calls (the ceremony's own
completion never dials this URL: nothing "callback"-shaped exists on this wire).
`commitHex` is `SHA256(pubkeyHex || 0x00 || nonceHex || 0x00)`, hex-encoded
(`aoide_storage::pairing::derive_commit`, the same canonical
lowercased/trimmed/NUL-separated field style `derive_sas` already used) — A's
own nonce itself is chosen locally and does NOT ride this message.

`selfVia` (OPTIONAL) is A's own self-asserted reach-back hop
claim — `ssh://[user@]host`, the LOGIN half defaulting to
`$USER`/`$LOGNAME` and the HOST half defaulting to the LOCAL OUTBOUND
ADDRESS the kernel routes toward the node being dialed
(`aoide-client::commands::outbound_ip_toward` — a `UdpSocket::connect`
that sends no packet, only resolves a route; falls back to the claimed OS
hostname only if that lookup itself fails), overridable via `--self-via`
on `pair`, either arm. The HOST half is deliberately NOT a
claimed hostname by default — a live LAN check found hostnames resolving
only through the router's DHCP-DNS, and two boxes on the same network
coming back as IPv6/link-local mixes: resolution by luck, exactly the
fragility `default_via`'s own "never a claimed host" stance (this
document, `Node.via` section) exists to avoid; every live `via` row is
IP-based for the same reason. It exists because a request that reaches B
over A's own ssh tunnel arrives, as far as B can observe, from loopback: B
has no way to derive a working `via` for A from the connection itself.
`selfVia` is A's own claim of that hop — the same trust class as `url`
(self-asserted DATA, a transport marker only; trust stays in pubkeys +
SAS, never this field). Absent when A has no such claim, or when A
predates this field; B never refuses a request over its absence.

`mesh` (OPTIONAL, P-CHARTER) is the mesh this pairing's grant lands in, ON BOTH
SIDES — `pair --mesh <m>` on either arm, else absent. It makes a pair symmetric:
without it, each end resolves the mesh alone (`--mesh` on that side, else the
target's known meshes, else `[pairing] homeMesh`), and two operators naming
different meshes would land an asymmetric pair whose grant the other end could
never read. B validates it as a mesh NAME (`valid_node_name`, the grammar
`--mesh` and `[mesh.<name>]` take) and refuses `-32602` by name otherwise — it
names a trust scope, not a transport marker — then records it on the parked
entry (`pairing::park_inbound_with_mesh`, the mesh written in the park's OWN
write, because a second best-effort write could silently leave a meshless entry
and the approver would then resolve the mesh locally — the asymmetry the field
exists to prevent; the plain `park_inbound` is for a requester that named none),
because a meshless park is the legal pre-charter shape every old requester
sends). `pair <id>` on either leg commits it ABOVE every local source, so both
ends write the same mesh. Same trust class as `url`/`selfVia` (self-asserted
DATA; trust stays in pubkeys + the typed code), shown to the operator beside the
code so the human gate covers it. Absent when A named none, or when A predates
this field; B then resolves locally, exactly as it did before.

B parks the request whole, `selfVia` included
(`aoide_storage::pairing::park_inbound`, disk-persisted under
`state/node-pairing-inbound.json`, STABLE non-array-position ids —
correlation must survive both processes exiting and an async callback
arriving arbitrarily later, unlike `state/stage/pending.json`'s idiom, and
capped — see below) and answers SYNCHRONOUSLY with its own public identity
and a fresh nonce of its own:

```json
{ "jsonrpc": "2.0", "id": 1,
  "result": { "id": "<8 hex chars>", "pubkeyHex": "<B's 64-hex pubkey>",
              "nonceHex": "<B's 32-hex nonce>", "expiresAt": "<ISO-8601>" } }
```

Expiry is generous by design (hours, not minutes — a human has to relay a
code out-of-band): `AOIDE_PAIRING_TIMEOUT` in seconds, else a 4-hour
default (`aoide_storage::pairing::DEFAULT_PAIRING_TIMEOUT_SECS`). Expired
entries are swept lazily on the next `list`/`take` call, never a background
timer. Nothing about parking ever appears in `state/nodes.json` until an
explicit approval and confirm (below).

**`aoide/pairReveal`** — A's SECOND POST, sent to the SAME door immediately
after the response above, inside the SAME `pair` invocation
(two sequential POSTs, then the CLI prints the SAS):

```json
{ "jsonrpc": "2.0", "id": 1, "method": "aoide/pairReveal",
  "params": { "id": "<the id aoide/pairRequest returned>",
              "nonceHex": "<A's 32-hex nonce>" } }
```

B recomputes `SHA256(pubkeyHex || 0x00 || nonceHex || 0x00)` against the
parked entry's own `commitHex` (`aoide_storage::pairing::reveal_inbound`).
On a match, B stores A's nonce on the entry and answers:

```json
{ "jsonrpc": "2.0", "id": 1, "result": { "ok": true } }
```

On a mismatch B DROPS the parked entry outright (unlike a released
`aoide/pairPoll` pubkey's own mismatch handling below, a false commitment is
not a recoverable data hiccup — it's the exact shape an active attacker's
forced retry would take) and answers `-32002`. The reveal is
unauthenticated like the rest of the bootstrap, so a third party who
obtains a live pending id can destroy that one ceremony attempt with a
bogus reveal — an accepted denial-of-one-attempt (never an
impersonation); the operators re-run the ceremony. An unknown/expired id
is `-32001`. An inbound entry that has not yet been revealed shows in bare
`pair` with no SAS (`"revealed": false`); `pair`
against it refuses outright with a taught "awaiting reveal" error — there
is nothing to confirm until A's nonce is known, since the SAS transcript
needs it.

**`aoide/pairPoll`** — B never dials out. A requester whose own door binds
loopback-only (the house policy every door follows) could never receive a
callback, so the ceremony has no reverse leg. Instead, B's `aoide pair <id>` is
**purely local**: it commits B's own node record for A, then marks B's parked
inbound entry's `approved` field `true`
(`aoide_storage::pairing::mark_inbound_approved`,
`state/node-pairing-inbound.json`, §4) and leaves the entry PARKED, never taken,
so A can find it. A's own `aoide pair <id>` POLLS for that release, over the
same forward dial its `aoide/pairRequest` and `aoide/pairReveal` already use:

```json
{ "jsonrpc": "2.0", "id": 1, "method": "aoide/pairPoll",
  "params": { "id": "<the id aoide/pairRequest returned>",
              "timestampIso": "<ISO-8601, when this poll was signed>",
              "nonceHex": "<a fresh 32-hex nonce>",
              "signatureHex": "<A's own signature over the canonical string below>" } }
```

The poll carries its OWN self-contained signature — never the header-based
scheme of signed wire authentication, which needs a VERIFIED node record to
check against, and none exists on B's side until the very id this poll asks
about is approved (a bootstrapping problem the header scheme cannot solve here).
A signs `aoide_storage::wire_auth::canonical_string("PAIRPOLL", id,
timestampIso, nonceHex, &[], None)` (the canonical-string primitive of signed
wire authentication, reused with an empty body) with A's OWN identity — the SAME
key whose `pubkeyHex` rode A's original `aoide/pairRequest`, so B verifies the
signature directly against the parked entry's own stored `pubkeyHex`
(`state/node-pairing-inbound.json` §4 above) — the requester's own pubkey,
captured at request time, with no node-record lookup involved at all.

**Existence-oracle discipline (mirrors the uniform answer to an unauthenticated
send, above): an unauthenticated or wrongly-signed poller learns nothing an
authenticated one couldn't.** Three cases — the id doesn't exist (never parked,
already expired), the signature doesn't verify against the entry's own stored
pubkey, or the entry exists and verifies but isn't approved yet — all answer
with the IDENTICAL:

```json
{ "jsonrpc": "2.0", "id": 1, "result": { "status": "pending" } }
```

The uniformity is byte-level, not timing-level (an unknown id refuses before
the signature verify; a known one pays it), and the signed `nonceHex` is NOT
replay-checked — a captured poll replays inside the skew window, accepted
deliberately: the response is idempotent and releases only B's own pubkey,
which `aoide/pairRequest` already hands to any caller.

Only a poll that BOTH verifies AND finds the entry already approved gets the
release — B's own identity, re-derived fresh (never stored on the parked
entry):

```json
{ "jsonrpc": "2.0", "id": 1, "result": { "status": "approved", "pubkeyHex": "<B's 64-hex pubkey>" } }
```

A then checks that `pubkeyHex` against the value B's OWN synchronous
`aoide/pairRequest` answer already gave it — the SAS/transcript binding, the
gate against a substituted reveal — a mismatch leaves the outbound entry
untouched (still `awaiting-approval`, never re-parked, never dropped — a
legitimate retry after a transient data hiccup is not permanently broken)
and refuses locally (`aoide_storage::pairing::mark_outbound_awaiting_confirm`'s
own `ConfirmMarkError::Mismatch`, unchanged from before — only its trigger
moved from a server-side callback handler to this client-side poll
consumer). On a match, A transitions its outbound entry to
`awaiting-confirm` the SAME way it always did.

**The commit asymmetry is deliberate (decision 4's mutual confirmation). BOTH
legs gate on a TYPED code, over two DISTINCT derivations.** B commits its OWN
node record for A when B's operator runs `aoide pair <id>`, with no wire call at
all, (`aoide-client::commands::approve_inbound`'s own doc). B's confirmation is
the TYPED pairing code (`derive_sas`): B's operator types the code as read off
A's screen, out-of-band, and it is compared against B's own locally derived SAS
— the approve prompt never echoes that SAS (printing the expected value beside
the input would collapse the comparison into a copy exercise; bare `pair` shows
NO code at all either — the threat model is the comparison, and a listing either
operator could glance at defeats it the same way an echoed prompt would). A
wrong code counts one try, persisted on the parked entry across invocations
(`--code NNN-NNN` is the scripted spelling, one try per wrong invocation); the
third cumulative mismatch auto-denies — the same clean removal `aoide pair
reject` performs, nothing committed, audited as `auto-deny-on-code-mismatch`. A
commits its OWN record only later, once A's own operator runs `aoide pair <id>`
a SECOND time — polling first, then (once approved) gating on a SECOND,
DIFFERENT typed code (`derive_reply_sas`, below): B's own reply code, read off
B's screen and relayed back out-of-band, never the code A's own screen already
printed at request time (typing that back at itself would prove nothing ). The
SAME try/auto-resolve discipline applies on this leg too
(`record_outbound_code_try`, `auto-abort-on-code-mismatch`). Both humans still
engage a typed code before either side calls the pairing done on their own end —
two DIFFERENT codes, one per direction. A never-confirmed A leaves B holding a
`verified: true` node that simply answers nothing until A confirms; the fix is a
visible, expiring outbound entry (bare `pair`) and an ordinary re-pair, not a
special recovery path. `aoide pair reject <id>` against an outbound entry aborts
it at ANY stage (`awaiting-approval` or `awaiting-confirm`) — no wire call, no
node record — doubling as the ceremony's own missing abort command.

**Park cap.** `park_inbound` refuses beyond
`AOIDE_PAIRING_PARK_CAP` concurrently parked inbound requests (default 32,
`aoide_storage::pairing::DEFAULT_PAIRING_PARK_CAP`), checked under ONE lock
acquisition immediately before insert — the same check-then-insert
discipline `aoide-secrets::park::park_if_room` already holds, closing the
same unauthenticated-and-unbounded-queue shape that function was built to
close. The refusal is the distinct `-32000`, a taught error naming the cap
and its override env var. Outbound entries are operator-created (one `aoide
pair` invocation each, never wire-driven) and carry no cap.

**One live parked request per requester identity: supersede, not refuse.** A
fresh `aoide/pairRequest` whose `pubkeyHex` matches an entry this approver
already has parked — matched case-insensitively, the same canonicalization
`transcript_digest` already applies to every field before hashing, so two
hex-case variants of the same key already commit and reveal identically and must
supersede as one requester, never two — EVICTS that entry — under the SAME lock
acquisition `park_inbound` already takes, before the cap check runs, so a retry
never burns cap headroom — rather than either coexisting with it or refusing
outright. An `approved`-but-unpolled entry is superseded too: the superseding
request comes from the SAME keyholder, i.e. the requester abandoning its own
ceremony, so protecting the approved flag from its own requester's retry would
buy nothing. The evicted id rides the AUDIT log (`a2a.pairRequest`'s status
becomes `parked (superseding <old-id>)`) but never the WIRE response, which
stays the ordinary fresh-id shape either way (`aoide/pairRequest`'s own result
shape, above — the requester's own `park_outbound` replace-by-pubkey already
retires its local stale entry without wire help). **Discarded:
refuse-the-second.** The honest case is an operator re-running `aoide pair`
after a timeout; refusing locks them out until the 4-hour expiry or teaches a
reject-first dance. **Accepted eviction threat, the same class the bogus-reveal
denial-of-one-attempt above already holds, never an impersonation:** supersede
widens who can evict a pending request from "on-path" to "knows the pubkey" — a
value this ceremony hands out freely by design. **This holds only because the
A2A door binds loopback by default** (this document's "Security posture"
subsection above, `aoide.a2a.bindAddress` defaulting to `127.0.0.1`): reaching
`pairRequest` at all already requires a shell on the box or an ssh tunnel into
it, and that same reach already grants a direct read of
`state/node-pairing-inbound.json` — holding the pending id, pubkey, claimed
name, and commitment outright — so the eviction discloses nothing that access
does not already hand over. **Bound routably instead, refuse-the-second becomes
the safer default.** Widening `bindAddress` must re-open this paragraph, not
silently outrun it. `park_outbound` mirrors the rule on the requester's own side
(above): one live outbound entry per approver identity, replacing by id OR by
the approver's `pubkeyHex`, the same case-insensitive match. A cross-direction
pair — an inbound entry FROM X alongside an outbound entry TO X — is a
legitimate simultaneous mutual pairing and is left alone; the two park files
never reference each other.

**SAS derivation.** A standard numeric-comparison Short Authentication String
(Bluetooth-SSP-style), no invented cryptography, still SHA-256
(`aoide_storage::pairing::derive_sas`, the sanctioned `sha2` dependency,
PAIRING.md decision 1) over the same four public transcript values, each
lowercased/trimmed and NUL-separated ; the two nonces reach each side through
commit-then-reveal, and the hash, the field order and the truncation are fixed:

```
digest = SHA256(requesterPubkeyHex || 0x00 || approverPubkeyHex || 0x00
              || requesterNonceHex  || 0x00 || approverNonceHex  || 0x00)
sas    = (be_u32(digest[0..4]) mod 1_000_000) formatted "%03d-%03d"
```

Both sides compute this independently from values they already hold (never
trusting a wire-carried SAS) — A from its own request plus B's
`aoide/pairRequest` answer, B from the parked-and-revealed inbound entry
plus its own identity. Pinned stability test vectors
(`aoide-storage::pairing::tests::derive_sas_stability_vectors_never_drift`):
`derive_sas("a"*64, "b"*64, "c"*16, "d"*16) == "740-729"`; swapping
requester/approver roles on the same four values yields a DIFFERENT code
(`"847-405"`) — the transcript is order-sensitive, not a set.

**`derive_reply_sas` is a second derivation, so A's own leg never re-shows the
same code.** Identical four-field transcript, identical canonicalization, PLUS a
leading domain-separation tag prepended as a FIFTH field so the two codes can
never coincide even over an identical transcript:

```
digest = SHA256("aoide-pair-reply" || 0x00
              || requesterPubkeyHex || 0x00 || approverPubkeyHex || 0x00
              || requesterNonceHex  || 0x00 || approverNonceHex  || 0x00)
sas    = (be_u32(digest[0..4]) mod 1_000_000) formatted "%03d-%03d"
```

B computes this once approved (`approve_inbound`'s idempotent Ok arm) and relays
it to A's operator out-of-band; A computes it independently from the SAME values
`derive_sas` already used (`commit_outbound`) and gates its own second `aoide
pair <id>` invocation on it matching. Pinned stability test vectors
(`aoide-storage::pairing::tests::derive_reply_sas_stability_vectors_never_drift`):
`derive_reply_sas("a"*64, "b"*64, "c"*16, "d"*16) == "027-564"`; swapping
requester/approver roles on the same four values yields `"699-857"` — the
transcript stays order-sensitive here too, and neither vector collides with
`derive_sas`'s own pair above.

The park files, `state/node-pairing-inbound.json` and `-outbound.json` (§4,
gitignored root-runtime state that reads as empty when missing), carry
`commitHex` and `requesterNonceHex` on the inbound side, both absent until
revealed, and `approverNonceHex` and `state` on the outbound side. Readers
tolerate records that predate these fields.

### Pairing events feed

`aoide/pairRequest` and `aoide/pairReveal` (above) each append a ceremony
milestone to `aoided`'s own events feed, so a watcher learns of it without
polling bare `pair`. `a2a serve`'s `emit_pairing_event` (`aoide-server::a2a`)
appends one best-effort record, never `?` and never panicking, onto the SAME
`$XDG_RUNTIME_DIR/aoide/events.jsonl` (`aoide_server::daemon::events_path`) that
`aoided` writes through, via `aoide_protocol::feed::FeedWriter`. It fires from
the Ok arm of each of these methods, never from a mismatch or unknown-id arm:

```json
{ "v": 0, "ts": 1735000000, "class": "gate", "kind": "pair-parked",
  "source": "a2a-door",
  "payload": { "id": "abc12345", "name": "box-a", "originAddr": "10.0.0.5",
               "url": "http://box-a:8710/", "direction": "inbound" } }
```

Two `kind`s: `pair-parked` (`pairRequest`'s Ok arm), `pair-revealed`
(`pairReveal`'s Ok arm) — `class: "gate"` (the existing `EventClass::Gate`,
`aoide-protocol` §3's registry-adjacent audit module, its first emitter),
`source: "a2a-door"`. `payload` carries fields BY NAME ONLY —
`id`/`name`/`originAddr`/`url`/`direction` — **NEVER a SAS, pubkey,
nonce, or commitment.** A watcher (`aoide pair watch`, below) re-
derives the SAS locally from its own identity plus
`aoide_storage::pairing::list_inbound`/`list_outbound` — the feed line is
only ever a TRIGGER to re-check them, never itself trusted data, the
same "tail is a trigger, the storage-backed list is the authority"
stance `aoide-secrets`' own events feed already holds for its notify
mirror.

There are two kinds, not three. A `pair-awaiting-confirm` kind is never emitted:
the approver never calls back to the requester's door, so nothing lands there to
announce. `aoide/pairPoll` (above) emits nothing on the APPROVER's side either.
A poll that arrives and is answered is not a state change worth surfacing, since
the approver already knows it approved, having done so itself, locally. The
requester's `OutboundState::AwaitingConfirm` is reached only synchronously,
inside `aoide pair`'s own poll-then-mark call. A consequence, stated plainly:
`aoide pair watch --popup`'s outbound-completion auto-detection (below) has no
live trigger. An outbound entry never becomes `actionable`
(`aoide-client::pair_watch::actionable`) on its own, so the operator runs `aoide
pair <id>` to poll and complete it. The plain CLI path is unaffected. Active
polling on the watch loop's own 30s tick would close this gap, and it is not
built.

**Two writers, one file (an accepted, named race).** `a2a serve` and
`aoided` are separate processes; both open their own `FeedWriter` onto
the identical path, capped at `EVENTS_CAP_BYTES` (1 MiB) and
truncated-in-place past that cap rather than rotated. A cap-truncate race
at the exact boundary can lose a line from either writer — accepted,
because this feed is ephemeral cues, never the durable record (the
single audit log, written at every call site regardless, is that
record) and because the watcher's own reconcile tick (30s, or on-demand
before any action) re-derives the truth from `aoide_storage::pairing`
directly rather than trusting the feed's own completeness.

**`aoide pair watch [--popup] [--json]`** (`aoide-client:: pair_watch`) is the
foreground follow: tails this feed, narrates each recognized line (or emits it
verbatim under `--json`), and re-derives the actionable set (an inbound entry
once revealed and only while still unapproved, an outbound entry once
`awaiting-confirm` — see the outbound-leg paragraph above) on a 30s safety tick
so a missed or malformed line never strands a request. **The inbound gate reads
`InboundPairingRequest::approved`, not the SAS alone.** An approved inbound
entry stays parked (§ "Pairing files" above — the requester's own
`aoide/pairPoll` still has to find it) and keeps its derivable SAS forever, so a
SAS-only gate re-raises the typed-code dialog on every tick for a request the
operator already answered. `--popup` swaps that narration for a dialog: ONE
shape on BOTH directions — `strx pair ask`
(`crates/strillix/src/commands/dialog_qml.rs`'s shared quickshell surface) when
`AOIDE_DIALOG_CMD` names a provider (`aoide_client::pair_watch` reads it through
`aoide_protocol::dialog::dialog_provider`, the same read `aoide_secrets::watch`
makes), else `zenity
--entry`, falling back to zenity on a provider spawn/infra failure for that one
attempt. **A TYPED-CODE entry dialog on EITHER leg, never a bare yes/no.** `strillix
pair ask` — the SAME six-boxes-plus-dash surface `strx secrets ask` renders — or
`zenity --entry`. Exit 0 hands back the TYPED code, gated through
`commit_approval` — `CodeGate::Code(<typed>)`, inbound against `derive_sas`,
outbound against `derive_reply_sas` — the SAME SAS comparison and
three-cumulative-mismatch auto-resolve machinery the CLI tty/`--code` paths
already hold, byte-identical on either leg — and the dialog NEVER shows the code
(showing it would collapse the out-of-band comparison into a copy exercise). The
outbound leg takes the same typed-code gate as the inbound one, because retyping
a value this instance had just displayed to itself proves nothing. The reply
code is the APPROVER's own code, arriving from a different screen, so typed
entry means something there. After an inbound commit the watcher spawns the
stay-open reply-code display (`strx pair show`, `zenity --info` fallback) — code
shown large with a Copy control and a Done control, no reject, closed only by a
button or the watcher's own exit — and, independently and first, a `notify-send`
toast carrying the same code, best-effort so a popup-infra failure still leaves
the code somewhere durable. Both directions share the dialog's own `"Reject
request"` extra button/dismiss control (a distinct label from `aoide-secrets`'
own `"Dismiss ask"` — two ceremonies, two labels, one shared reader), which
rejects; a bare Cancel/Escape ignores the request for the rest of that session
only; a spawn/infra failure on BOTH binaries backs off the retry cadence and is
NEVER treated as a dismissal. `--popup` is refused up front when NEITHER `strillix`
nor `zenity` resolves; `--popup`+`--json` together is a usage error. Deployed as
the graphical-session USER unit `aoide-pair-watch.service`
(`modules/dendrites/aoided.nix`), gated on `aoide.a2a.enable &&
aoide.a2a.pairingPopup` — the last of those DEFAULT FALSE (modules' own "flags
default off" house rule): the unit exists whenever a2a is on, but the popup
itself is opt-in on top of that, never assumed just because a2a is on.

### Discovery advertisement (`docs/architecture/PAIRING.md`'s "Discovery (advertise-but-locked)" section)

**No new transport, no new door.** A UDP broadcast advertisement — Aoide's own,
never mDNS — the IPv4 limited-broadcast address and a fixed port both ends of
the feature agree on without any handshake, since there is nothing to negotiate:
one JSON line per advertisement, fire-and-forget, never a connection. Broadcast,
not multicast: a multicast group does not cross a home router, and broadcast
needs no group membership, no interface pinning, and no capability probing; the
listener is a plain `0.0.0.0` bind on the fixed port, which hears broadcast and
unicast datagrams alike.

**Discovery grants NOTHING.** A heard advertisement feeds `node
discover`'s printed table, `pair`'s hostname arm's target resolution,
and `node list`'s advertising marks and `◆` pair-candidate rows (§7's CLI
surface) ONLY —
the pairing ceremony above
(`aoide/pairRequest`/`aoide/pairReveal`/`aoide/pairPoll`) is the ONLY
thing that ever writes `state/nodes.json`; nothing on this subsection's
own wire ever does. **Discovery is rendezvous, not authentication**: the
wire carries a name and an ssh hop claim and nothing else — no
credential, no public key, no fingerprint (a key on a discovery wire
invites treating discovery as trust; pairing's mutual SAS confirmation
stays the one trust gate), and never a door URL (doors are
loopback-bound; ssh is the only cross-box transport). Hearing an
advertisement proves nothing by itself, exactly the way an AgentCard GET
(§6 above) proves nothing until a caller is actually paired.

**Pinned constants** (`aoide_storage::advertise`, the one crate both the
advertiser and the listener depend on — see that module's own doc for the
full reasoning):

```
dest = 255.255.255.255    (IPv4 limited broadcast — link-local by
                           definition, never crosses a router)
port = 8711               (UDP; one past a2a serve's own TCP 8710 — a
                           mnemonic pairing, not a forced availability;
                           grepped clean against every other bound port
                           in pkgs/aoide — nothing else in this tree binds
                           a UDP port or TCP 8711 at all)
version (v) = 2           (v1 was the multicast-era {v, name, fpr, url}
                           shape — a v1 line is dropped as wrong-version,
                           never half-parsed)
max line = 512 bytes      (checked on the RAW bytes, before any JSON
                           parse, on BOTH ends — aoide_storage::
                           advertise::MAX_LINE_BYTES)
```

**Wire shape** — one JSON line, no envelope, no framing beyond UDP's own
datagram boundary:

```json
{ "v": 2, "name": "yomi-strix", "host": "yomi-strix", "user": "khoa" }
```

`name` is the advertiser's own instance name (`aoide-server::a2a::
resolve_node_name`'s same value — the identical name `aoide/graphSummary`'s
`instance.name` already carries, §7 below). `host`/`user` are its ssh hop
claim — the makings of a `--via ssh://user@host` transport marker: `host`
the advertiser's own hostname (`aoide_storage::display::local_host_name`),
`user` the login its `a2a serve` process runs as (`$USER` → `$LOGNAME`).
Both are CLAIMS kept for display and for the operator who wants a name
instead of a DHCP lease; the address a consumer actually uses is the
packet's OBSERVED source (below).

**Advertise (off by default).** `a2a serve` — the process that owns the
door, never a separate daemon — always starts the advertise thread, but a
tick only SENDS when the switch is on: `aoide node advertise on|off`
flips `state/advertise.json`
(`aoide_storage::advertise::enabled`/`set_enabled` — idempotent, reports
what changed, absent file = OFF), read fresh by the thread every tick so
a toggle lands within one cadence with no restart; `aoide.a2a.
discoveryAdvertise`/`AOIDE_DISCOVERY_ADVERTISE` (env, truthy
`1`/`true`/`yes`/`all` — the same vocabulary `AOIDE_CONDUCT_AUTOGATE`
already established) or the `--discovery-advertise` flag
(`aoide-server::a2a::resolve_discovery_advertise`, mirroring
`resolve_bind_port`/`resolve_spawn_agent`'s own
flag-then-env-then-default precedence) FORCE it on for that process's
lifetime, OR'd with the switch — the nix-declarative path. A sending tick
(~30s, jittered up to +10s so a LAN full of advertisers doesn't key up in
lockstep) binds a fresh ephemeral UDP socket with `SO_BROADCAST`, sends
exactly one advertisement line to the fixed destination, and drops the
socket — fire-and-forget, no connection state held between ticks. No
identity file is touched to advertise — the wire carries no fingerprint.
**No resident listener exists anywhere** — hearing an advertisement is
always an on-demand sweep, never something `a2a serve` itself does. **The
receiving host's own firewall must admit inbound UDP on this port** — a
default-deny firewall drops the advertisement before any Aoide socket
ever sees it (`docs/architecture/PAIRING.md`'s "Discovery" section has
the diagnosis); the nix module opens this port automatically alongside
`discoveryAdvertise`.

**Discover** — `aoide node discover [--secs N]` binds the fixed port,
listens `N` seconds (default ~4), and validates every line heard
(`aoide_storage::advertise::parse_and_validate`) BEFORE it is ever
displayed (house rule 4 — an advertisement is untrusted network data):
the size cap first (on the raw bytes), then the JSON parse, then
`v == 2`, `name` (`aoide_storage::node_store::valid_node_name`), `host`
(bounded hostname/dotted-quad shape, no metacharacters), and `user`
(bounded POSIX login shape). An advertisement failing any one check is
dropped and counted — never echoed, never partially rendered. Survivors
are deduped by (`name`, source address), keeping the freshest sighting's
fields (a restarted advertiser's new claim wins over a stale one) in a
BOUNDED in-memory fold (`aoide-client::discover::MAX_HEARD`, 64 distinct
entries — a hostile flood past the cap is counted dropped, never grown);
the printed table carries
name/host/user/**srcAddr**/first-heard/last-heard/count, the heard-set a
later phase's `node list` consumes. `srcAddr` is the UDP packet's own
source IP — captured by the listening socket itself, never sent by the
advertiser — kept on the client's local, unpinned `Heard` record, never
on the wire-shape `Advertisement` above. `host`/`user` are what the
advertiser CLAIMS; `srcAddr` is what was actually OBSERVED, and the
address anything downstream dials. This command NEVER writes
`state/nodes.json`.

**`pair`'s hostname arm** — `aoide pair <target> [--secs N] [--yes]`, when
`<target>` does not read as a URL, the hostname arm is sugar over the ceremony,
nothing more: it runs its OWN discover sweep (default 45s, not `node discover`'s
own ~4s), resolves `<target>` against what was heard (exactly one source
claiming that name → proceed; zero or more than one → a taught error listing
every name actually heard), composes its dial target from that advertisement's
OBSERVED `srcAddr` on the house door port (`AOIDE_A2A_PORT` or `8710` — the wire
deliberately carries no door URL to read a port off; a far end on a non-default
port takes the explicit URL-target arm, `pair <url>`), and on a single match
runs the EXACT SAME `run_pair_request` core the url arm calls — a shared
function, not a copy — against that composed target, recording a `via` derived
from `srcAddr` plus the claimed `user` for the resulting node's future calls.
Before dialing, it refuses when the resolved target is this instance's OWN
advertisement: the heard name matching this instance's own, or the datagram
having come from loopback — either one a taught refusal (a broadcast always
loops back to its own sender, so a box that advertises hears itself every
sweep). Known gap: a serve advertising under a custom `--node-name` flag escapes
the name arm (this arm derives its own name from env/hostname only) and the
self-heard broadcast arrives on the physical interface, missing the loopback arm
— such a pair dials this box's own door and parks a self-pairing request;
confusion, not compromise, since both SAS codes land in front of the same
operator. `--yes` skips only the local proceed-confirm; the ceremony's own
mutual SAS confirmation (both operators, both ends, decision 4) is untouched and
still the sole authority.

**Bare `aoide pair`** is the friendly, interactive entry
onto the same rails: CLI-door + real-tty only (the same
`pick::interactive` gate `aoide session grant undying` bare holds — a
non-tty, non-CLI, or `--json` invocation gets the JSON-friendly pending
listing instead, never a hang), it lists pending requests alongside a
bounded ~2s discovery sweep, filters out this box's own advertisement,
and opens a select menu over both — each heard-advertiser row the
already-validated name plus claimed ssh hop and OBSERVED source, claim
and observation side by side. Picking a pending row approves or resumes
it; picking a heard-advertiser row IS the proceed-confirmation and
drives the EXACT SAME shared tail `pair`'s hostname arm uses
(`pair_with_heard` → `run_pair_request` — one function, never a copy), so
the SAS then prints with the approve step for both ends. Hearing nothing
and nothing pending teaches `node advertise on` (the other box) and the
manual `pair <url> [--via …]` path instead of failing.

**Spoofed advertisements are phishing, and the ceremony catches them** —
an attacker advertising a victim's name can lure a pair attempt, but the
SAS confirmation is mutual: the code on the requester's terminal must
match the code on the REAL counterpart's terminal, and that counterpart's
own operator must approve. An advertisement can misdirect a request; it
cannot survive the code comparison. (With two sources claiming one name
in the same sweep, the hostname arm refuses as ambiguous before dialing
either.)

This subsection introduces no new door and no new field on any existing
wire shape (§4's node-pairing files are untouched by this feature) — an
advertisement is transient, UDP, never-persisted network traffic, gone
the instant a sweep's deadline passes; its one piece of state is the
advertise switch file above, tolerated when missing.

### `aoide/mailDeposit` (P-M2, `docs/architecture/MAIL.md`)

**P-SEAL (`docs/architecture/HTTPS-MESH-API.md`, §4's
`state/identity/age.key`) adds a sealed arm to this same method.** `params`
carries either the plaintext `envelope` above — which P-SEAL keeps exactly
as it is, for the one remaining plaintext path, the direct SSH lane to a
destination that has published no binding — or a `container`, the outer
object of `seal::Container`. The two are mutually exclusive and the
container is preferred when both are present; admission (the `-32010`
ladder above) is identical for either, and it runs BEFORE the params are
parsed: an unauthorized caller gets the one `mail deposit refused` whatever
its `envelope` or `container` holds, never a parse-level `-32602`. (A
charter-purpose container is admitted on a verified signature alone, so the
purpose is read from the raw params for that one decision.)

**The answer is verified before it is read.** A client takes this method's
answer only when the door's `X-Aoide-Answer-Signature` verifies under the key
on file for that node, over the exact body bytes and bound to the request's
own signature and nonce (`wire_auth::answer_string`). Anything else (no
signature, two of them, another key's, another request's) is
`unauthenticated`: the client records the attempt, parks nothing, settles
nothing and backs off the link. Only a verified `accepted` or `duplicate`
retires a `charter` letter or a `transit` container. For a letter the
sender dialled live, a verified `accepted` or `duplicate` is final: it delivers
the letter, nothing is kept, and no receipt is awaited (MAIL.md §Transit).
A verified refusal of any word is final for such a letter too: the letter comes
back to its sender at once, with that word, and nothing is re-dialled after a
verified answer. A verified JSON-RPC `error` parks a drained entry, an unsigned
one never does. On the drain, a verified `refused` with
`reason: "box-full"` defers the
entry alone: it stays live, waits its own window, and the link is not backed
off (MAIL.md §Outbox).

Every signed mail call dials with the same transport cap: 5 s to connect
(`--connect-timeout 5`) and 15 s for the whole call (`--max-time 15`). That
covers `aoide/mailDeposit`, `aoide/mailPoll` and `aoide/binding`, because all
three share the answered POST's argument list (`post_json_args`). A dial that
fails the cap is an unanswered call, and an unanswered letter gets one re-dial
before it is returned.

A container takes a longer path than an envelope, and every step of it is
still a REFUSED RESULT rather than a JSON-RPC error, because what became of
a well-formed container is the same kind of answer as what became of a
well-formed envelope. In order: `ctx` is recomputed from the outer fields;
`purpose` and the `board`/`epoch` fields must agree (`purpose-mismatch`);
`suite` must be one this build implements (`unsupported-suite`) and `v` must
be a container version this build knows (`unsupported-container-version`, its
own word so an operator debugging a v2 container is not sent hunting a
board/epoch bug); the outer
origin signature is verified under the key on record for `origin.node`
(`unverified-origin`); a HOP is deduped against `state/mail/containers.jsonl`
(§4) — a duplicate answers `"duplicate"` WITHOUT opening anything, and a
same-`msgid` collision with different immutable bytes answers
`context-mismatch`; a container addressed here is not gated, and `ct` is
opened. Past the open, the
inner `ctx` must equal the recomputed outer one (`context-mismatch`), the inner
`msgid` must recompute to the container's (`bad-msgid`), the inner addressing
must agree with the outer (`addressing-mismatch`), the inner envelope signature
must verify (`unverified-origin`), and the full hop chain must walk from `msgid`
to this node with entry 1 named by and signed under `origin.key`
(`broken-chain`) — each hop's key read in the mesh THAT HOP signed, and the zone
clause (MAIL.md §Wire step 3) answering `zone-violation` for a crossing no
declared gate signed or a last hop that signed a zone this deposit is not made
in. A ciphertext that opens under no identity this node holds is `open-failed`;
one addressed to a retired key past its grace window is `key-retired`. A
container addressed to a node that is not this one is not this receiver's to
open at all: it is a HOP, answered
`{"status":"accepted","transit":{"next":…,"mesh":…,"held":…}}` after the
container is filed as a `transit` entry and spooled toward `next` — no reader
rung, nothing filed as correspondence, and no receipt minted, because the
letter is not here.

A container that passes all of it is handed to the SAME
`aoide_storage::mail::deposit` an envelope is, so filing, the box dedup and
the older-build receipt rule have one implementation. `aoide/mailPoll`'s answer
becomes two lists, `containers` and `envelopes`: a sealed entry hands over
its container and NO plaintext, and only an entry spooled before the
destination published a binding appears in `envelopes`.

A plaintext envelope posted to the **mail adapter** (`aoide mail serve`,
below) is refused with the taught word `sealed-required` — a REFUSED RESULT,
the same kind of answer every step above gives, plus one audit line under
`a2a.aoide/mailDeposit`. The receiver that keeps accepting a plaintext
envelope from an admitted peer deliberately, for the per-peer upgrade, is
the SSH direct lane's (HTTPS-MESH-API.md's "No plaintext fallback" ruling):
no relay, hub or HTTPS hop ever carries plaintext.

**The mesh rule (P-CHARTER).** Every signed request names the mesh it acts
in, inside its per-request signature (`X-Aoide-Mesh`, a sixth field of
`wire_auth::canonical_string`), and the caller's grant is read in that mesh
and no other. The container's own `mesh` field is NOT an admission input: it
is hop-mutable by design, so a spooling relay or a TLS edge could otherwise
turn an accepted deposit into a permanent refusal by flipping one unsigned
byte. What decides where a letter may be deposited is the hop chain's zone
clause (`seal::walk_chain_with`, MAIL.md §Wire step 3): each element is
verified in the mesh THAT HOP signed (a charter line for a charter mesh, a
paired record for a pair mesh), a mesh change between two elements must be
signed by the node the previous mesh declares as its gate into the new one,
the last element must be signed in the mesh the deposit is made in, and the
ORIGIN's two signatures are verified in `ctx.originMesh` — the mesh the
origin signed — through that mesh's declaration. A crossing no gate signed,
or a last hop whose signed zone is not the one offered, is `zone-violation`.
A request
that names no mesh (a pre-charter peer) is evaluated in `[pairing]
homeMesh` **by that mesh's rules** — its governing charter first, its paired
records only where no charter is shaped for it (the row below).

**Mixed versions: the wire is one-way, and that is the design.** The sixth
field makes an old request readable by a new door and — because a verifier
compares bytes, not prefixes — a NEW request unreadable by an old one. Which
operations cross which way is a rule of the wire, not of any command:

| | `>= 0.0.26` → `< 0.0.26` | `< 0.0.26` → `>= 0.0.26` |
| --- | --- | --- |
| the pairing ceremony (`pairRequest`, `pairReveal`, `pairPoll`) | **works** — its own signatures carry no mesh (`wire_auth::canonical_string("PAIRPOLL", …, None)`, byte-identical on both sides) | **works** |
| every signed command (`node pull`, `send` to `node/<q>`, `node spawn`, `tasks get`/`history` on a node, `aoide/mailDeposit`, `aoide/mailPoll`, `aoide/binding`) | **refused `-32007` "signature verification failed"** — the sixth field is not in the bytes the older verifier rebuilds | **works**, judged in `[pairing] homeMesh`, so a grant that lives only in a NAMED mesh is still refused |
| the `to` audience tag (`params.to`, carried by every signed call this build makes) | **works**: an old door ignores `params.to` and verifies the same bytes, but it does not check the audience, so the tag protects only upgraded doors | **works** for `aoide/mailDeposit`, `aoide/mailPoll`, `aoide/binding` and `aoide/charterFetch` (audited `untagged` until the switch in **What `to` stops**); every other signed command is **refused `-32012`**, with a line naming the upgrade |

So a pair across the versions succeeds and looks healthy in `node list` while
being **one-way**: the older node reaches the newer one and the newer node
reaches nothing on the older one. The refusal is the intended direction — no
fallback, no double encoding, no version probe. Accepting both encodings for one
release would need the SENDER to fall back on a refusal, and whoever can produce
that refusal (a relay, an on-path attacker, or the receiving peer itself) could
then have the mesh stripped from the signed bytes and the request judged in the
receiving box's home mesh — precisely the re-aiming the sixth field exists to
stop. **The remedy is upgrading every node**; the `aoide-storage` pin for it is
`wire_auth::tests::wire_encoding_skew_the_five_and_six_field_signatures_never_interchange`.

The `to` row is the one place the wire is two-way on purpose, and only for four
methods: an old client's `aoide/mailDeposit`, `aoide/mailPoll`, `aoide/binding`
and `aoide/charterFetch` reach an upgraded door without `to`, because the door
admits them untagged. Until the planned switch named under **What `to`
stops** lands, those four are the old-client arm, and every other old signed
command is refused.

**The answer signature is a second boundary, named by its header, not by a
version.** A door that sends `X-Aoide-Answer-Signature` on its answers to
verified requests ("Signed answers", above) and a door that does not both
report `0.0.26`: the release version moves only in a completed phase's
landing commit ("Versioning", "Release version"), so the header names this
line. Every door without it answers unsigned. One before `0.0.26` refuses the
new request `-32007`; a `0.0.26` door without the header answers `200` with
an ordinary body. A client that checks answers treats the two alike:

- **New client to a door without the header: an unsigned answer retires
  nothing.** Every mail answer is `unauthenticated` (`no answer signature …
  upgrade aoide on <node>`). Charter letters and transit containers stay spooled
  and live: nothing is parked or retired, the link backs off, and the drain asks
  again. The drain never dials a letter: `dialable_entries` skips it. Its send
  dials it again after an unsigned answer (`deliver_now`). A second unsigned
  answer returns it with the `unauthenticated:` word, and `handle_mail_send`
  keeps it on disk as `returned` under its session, and the letter is dropped
  when that session ends: at its roster exit, or else by the drain tick's
  `session-gone` pass, which waits while the roster or the list of letter-bound
  sessions cannot be read; sent outside a session, it comes back `returned` and
  nothing is written. The send writes no link state. Only `aoide mail outbox
  retry <msgid>` and `aoide mail outbox retry --refused` dial a returned letter
  again (`resend_returned_letter`). A receipt is never dialled: the drain tick
  drops it. A poll files and clears nothing, so the far side keeps what it holds
  and the record of what this box filed survives to the next poll. A binding
  exchange learns nothing. `aoide mail outbox` reads `retrying` with the
  `unauthenticated:` reason, and `aoide mail poll <node>` reports the node
  unreachable with the same reason. When the far end's own word is
  `config-invalid`, which a door in that state never signs, the reason says its
  config is invalid (`fix the config on <node>`), not that it needs an upgrade.
- **Old client to a door with the header: works.** The header is one more
  response line, and an older client never reads it.
- **A `refused` key crosses the versions as `filed` does.** An older hub reads
  only `node`, `filed` and `deferred` from a poll and ignores the rest, so a
  newer poller's `refused` is ignored, and a held letter it refuses is ended or
  offered again as `filed` decides, as it is today. An older poller sends no
  `refused`, which a newer hub reads as an empty list.

A node's client and door upgrade together, so the rule is a door before the
clients that dial it, in this order:

1. Charter-mesh relays and their mail adapters (`aoide mail serve`). Whatever
   fronts an adapter (a TLS edge, a reverse proxy) must pass the response
   header through: a front that strips it fails closed, exactly like an old
   door. One upgraded member's `aoide mail poll <relay>` reading `polled`
   proves a relay and its front together.
2. The other charter-mesh members, poll-only ones first. Nothing dials a
   poll-only member, so only its client changes; a member the relays dial is
   held by them until it follows.
3. Pair-mesh peers, in one window: the first peer upgraded holds its mail to
   the others until they follow.
4. A node that sits in both kinds of mesh follows its relay role: with step 1
   when it relays a charter mesh, otherwise with its pair-mesh peers.
5. Then pair every keyless record (`aoide pair <node>`), or give its charter
   line a key. A record with no key on file (a `node add`, a declaration that
   names none) is never dialled by a client that checks answers.

Nothing needs re-sending. A held link's next drain comes within the back-off
ceiling (`outbox::BACKOFF_CEILING_SECS`, 900 s) of the last peer's upgrade; a
poll is never held off, so `aoide mail poll <node>` confirms an upgraded door
at once.

**`aoide/charterFetch` (P-CHARTER) — the LAN join's one read.** `params` is
`{ "mesh": "<name>" }`; the result is
`{ "mesh", "version", "operator": "<bare hex>", "charter": "<base64>", "sig":
"<base64>" }` — the operator PUBLIC key and the charter in force, both public
material, so the method carries no bearer and no signature, exactly like
`aoide/pairRequest`'s bootstrap answer. **Its access rule is the portable
local-network guard**: the observed peer address must be private (`10/8`,
`172.16/12`, `192.168/16`, `fc00::/7`) or link-local (`169.254/16`,
`fe80::/10`), and loopback is REFUSED — a relayed forward and an ssh tunnel
both arrive as loopback here, so admitting loopback would admit every relay.
A refused peer is `-32007` with a taught message naming the non-LAN paths
(`mesh join <mesh> --operator <key>`, `mesh charter accept <file>`); a mesh
this machine has no charter for is its own refusal. The rule is a property of
the ADDRESS alone (`charter::is_local_network`) — no interface table, no
route lookup, no `/proc`, no per-OS branch — so the same peer is admitted or
refused identically on every platform this crate builds on. An IPv4-mapped
IPv6 address (`::ffff:a.b.c.d`, what a dual-stack `--bind [::]` door sees
every v4 caller as) is unwrapped first and classified by the v4 it maps to:
`::ffff:192.168.1.5` is admitted, `::ffff:127.0.0.1` and `::ffff:8.8.8.8` stay
refused.

**Where the grant COMES FROM (P-CHARTER).** `a2a::grant_in_mesh` has two
sources and picks one at one place:

| the request | is the RESOLVED mesh charter-SHAPED here? | the caller's grant |
|---|---|---|
| names no mesh | judged as `effective_mesh(None)` — `[pairing] homeMesh` | exactly the row below for that mesh: charter first, paired records only where no charter is shaped for it |
| names a mesh | no | that mesh's paired records, unioned by key |
| names a mesh | yes, and the charter governs | the charter LINE for the caller's identity key, minus this box's local refusals |
| names a mesh | yes, key not listed on the line | nothing — a paired record in a charter mesh is inert |
| names a mesh | yes, but the operator key is UNDECIDABLE | **nothing** — every request in that mesh is refused |

**The first row is a resolution, not a carve-out.** `grant_in_mesh` resolves the
mesh with `effective_mesh` BEFORE any of the three reads, so a request that
names nothing is judged by the home mesh's rules and nothing else — the same
governing lookup, the same shaped test, the same paired fallback. Where home is
a pair mesh, a pre-charter peer's migrated grant is read exactly as it always
was; where home has a CHARTER, the charter is the only trust, so that peer is
refused unless its key is on the line, whatever its stale `grants[home]` holds.
An unnamed request that skipped the charter would let a removed or never-listed
key come back in by omitting one header.

`aoide_storage::charter::charter_shaped` decides "is the mesh charter-shaped"
(a charter was accepted for it — a document on disk, or a trust record naming
an operator — and it reads STATE ONLY, never `config.toml`, so a config that
cannot be read leaves the mesh shaped rather than silently resolving to "no
charter here"). `charter::governing` decides "and can we honour it", and is
`None` while the mesh's operator key cannot be decided (§7's
`operator-mismatch`).

**A shaped mesh whose operator key is undecidable fails CLOSED.** The mesh's
trust is a charter's, and a charter that cannot be honoured right now grants
nothing — never the pre-charter paired records, which is the door a revoked or
unlisted key would otherwise come back through. The same split applies at the
three other sites that ask "does a charter govern": `aoide node allow … on
--mesh` keeps answering `WidensCharter` in a shaped mesh whatever the key's
state (`Node::narrowed` still takes the `off`), and
`mail_wire::revoked_by_charter` treats a shaped-but-undecidable mesh as not
routable. `mesh --json` reports such a mesh as a charter row with `trusted:
false` and `inForce` saying whether a document is readable, rather than going
quiet or claiming the paired records are live.

**Local narrowing only.** `aoide node allow <name> <cap> off --mesh <m>`
narrows a charter grant and wins over it. In a charter mesh that call writes
`Node::narrowed[<m>]` (the per-mesh set of capabilities THIS door refuses for
that key, whatever the charter grants) rather than editing `grants`, and the
door subtracts it from the line; `on` clears a refusal, and is refused
`widens-charter` when the line does not grant the capability at all —
nothing local widens a charter grant. In a pair mesh neither applies and
`grants` stays what it always was. A REMOVED charter line is revocation and
refuses on the first request after the new version is received, whatever
paired record the key also has.

**Home is READ, never guessed, at the grant lookup.** `config::home_mesh`
answers the built-in default when `config.toml` is unreadable, so a box whose
real `[pairing] homeMesh` is a charter mesh would otherwise be judged by the
DEFAULT mesh's (pair) rules — the rule stepped around by one unreadable file.
The grant lookup resolves home through `config::home_mesh_fallible`:
`effective_mesh` returns the `Err` to `grant_in_mesh`, which answers
`Grant::none()` — there is no mesh whose rules could grant. The arms that owe
the caller a reason build it from that same `Err` (`mesh_or_refusal`), so a
gated refusal names the FILE and the parse error instead of naming a mesh the
operator never chose; `spawn`/`mailDeposit`/`mailPoll`/`binding` all answer
`-32010` that way, the same family as the undecidable-operator arm. A MISSING
config is not an error (`config::load` answers the defaults, and `present:
false`), so the fence is about a config that exists and will not read.

**Scoped to exactly that failure.** A request that NAMED its mesh is judged by
that name's rules with or without a readable config — the name is the answer,
and no config line decides a pair mesh's rules; a charter-shaped named mesh
already failed closed through the undecidable-operator arm above (a
`trusted_operator` read that hits the same unreadable config). Callers that
never consult a grant are unaffected: an inject parks without reading a mesh or
a grant, and an ordinary `tasks/get` reads no mesh and no grant at all. A
readable config with no mesh named is judged by home's rules: charter first,
paired records only where none is shaped.

### `aoide/binding` (P-SEAL, `docs/architecture/HTTPS-MESH-API.md`)

`params` may carry the caller's own signed age binding; the result always
carries this node's. `{ "binding": <Binding> }` either way:

```json
{ "jsonrpc": "2.0", "id": 1, "method": "aoide/binding",
  "params": { "binding": { "v": 1, "purpose": "mail-sealing", "...": "..." } } }
```

A signed read of the node's own current binding, and — when the caller
includes its own — the moment this node stores the caller's. One
authenticated round trip upgrades both ends, which is what a direct lane
wants and what the per-peer upgrade needs before the first sealed letter
can go anywhere. Admission is `mailDeposit`'s own question (a verified
caller holding `message`): the binding is what a peer needs before it can
seal anything TO this node, so refusing it to a node that may already
deposit mail would gate two halves of one exchange differently.

A caller's binding that is not accepted as current is an ERROR, not a
result — the caller has to know before it starts sealing:
`stale-binding` (below the stored generation, or equal to it with different
bytes) or `binding-mismatch` (its signer is not the key on record for the
caller). Audits under `a2a.aoide/binding`, unconditionally, in the door's
audit-name whitelist.

A caller reads this answer only once its signature verifies (the signed-answer
rule); an unsigned or unverified binding is never learned.

The rest of this section describes the plaintext arm, unchanged:

The method rides the same A2A JSON-RPC/HTTP door (§6), with no new transport,
server or port. It is capability-gated on `message`, not on `spawn`. A
registered node's own outbox drain (`state/outbox/`, §4) POSTs this to deposit
one signed letter or charter into the target's mailbase:

```json
{ "jsonrpc": "2.0", "id": 1, "method": "aoide/mailDeposit",
  "params": { "envelope": { "header": { "...": "the Envelope, exactly
              as aoide_storage::mail::Envelope serializes" },
              "text": "...", "sig": "<hex ed25519>",
              "msgid": "<hex sha256>" } } }
```

**Admission is signature-only. There is no Addr or Token fallback rung.** The
caller must resolve via `verify_signed_request`'s KEY-RESOLVED `signed_caller`
(the identical per-request signature scheme the Spawn arm's gate uses, security
posture above) to a node that is both `verified` and carries `"message"` in
`grants[<the request's mesh>]`. A refusal is `-32010` — a NEW code: never
`-32006` (Spawn's own) and never `-32007` (`verify_signed_request`'s own
incomplete-headers/ signature-mismatch refusal) — in one of THREE shapes, the
P-CHARTER one preempting the other two: the mesh is charter-shaped with an
undecidable operator key (the refusal names the mesh, gives `trusted_operator`'s
REASON word — `operator-mismatch` or an unreadable config — and points at `aoide
mesh charter show <mesh>`; `mail_deposit` is not token-gated and not
LAN-guarded, so the `trusted_operator` DETAIL, which names both operator keys,
goes to the host's own audit line and never to the caller), paired but missing
`message` (told the exact `node allow <name> message on` fix), or anything else
at all (told to pair, then allow).

**Two P-CHARTER qualifications, both narrow.** (1) `verify_signed_request` has a
CHARTER rung below the registry: a request whose signature verifies under a key
the TRUSTED, IN-FORCE charter for the mesh the request SIGNED (never
`container.mesh`) names resolves to THAT LINE's node name — identity only, with
the grant still read by `grant_in_mesh` from the line. It is what makes a later
charter version deliverable to a machine that holds no `nodes.json` record for
its operator. No unverified, superseded or undecidable charter resolves
anybody. (2) A **`charter`-purpose container is admitted on a verified
signature and NO grant at all**: its authority travels inside it (the operator
signature `seal::deposit_container` verifies before judging the carrier, then
the origin must be a node the accepted charter lists), so gating it on
`message` would make the bootstrap — a machine taking its first charter by
letter from an origin it did not yet know — impossible. Every other purpose
needs the grant exactly as written above.

Past admission, the envelope's own content is entirely
`aoide_storage::mail::deposit`'s policy chain (spec item 4's order):
recompute `msgid` from `(header, text, sig)`; verify the ORIGIN
signature — the two-lookup identity model, hop via the already-
KEY-RESOLVED caller, origin via the one key on record for
`header.from.node`; refuse an envelope whose `type` this lane cannot
file (`charter` — P-CHARTER); dedup against the boxes;
file. A mismatched `msgid`, an unverified origin, or a kind that is
applied rather than filed answers a REFUSED RESULT,
never a JSON-RPC error: MAIL.md §Wire's admission/outcome split makes
step 1 above (admission, `-32010`) the only error this method ever
returns, because whether the caller may speak to the method at all is a
different question from what became of a well-formed envelope. The zone
check MAIL.md's step 3 describes belongs to the TRANSIT lane, which this
plaintext lane never rides — its envelope carries no `mesh` at all — so the
check is skipped by SHAPE, not by omission: `header.originMesh` stays `""`
(§4), and a SEALED charter container has a
zone check of its own, against the charter it applies (below). A
successful deposit answers:

```json
{ "result": { "status": "accepted", "msgid": "<hex sha256>" } }
```

`"duplicate"` replaces `"accepted"` when `msgid` was already in
the box — the far end's earlier attempt evidently landed. A duplicate of a
filed **letter** is answered `"duplicate"` and nothing more: no receipt is sent
back (ruling 131). A rejected envelope answers instead:

```json
{ "result": { "status": "refused", "reason": "bad-msgid",
              "detail": "envelope msgid does not match the recomputed value" } }
```

— `"unverified-origin"` replacing `"bad-msgid"` when no key on record verifies
the origin signature, and `"not-correspondence"` when the envelope's `type` is
neither `letter` nor `receipt` (a `charter` is applied from a sealed container's
own payload, never filed as correspondence). A letter to a name with no box on
this node answers `"unknown-box"`, with a fixed detail that names no box; the
sender's letter comes back with that word (MAIL.md §Addressing), and a hub that
handed the container over releases its custody of it (MAIL.md §Wire).
`reason` is exactly the token MAIL.md §Transit names for each of these among
its `refused` reasons; the rest
of that list — `no-route`, `down`, `unknown-mesh`, `zone-violation` — belongs to the transit
lane and to a sealed charter container's own zone check, below, not to this one.
**Two of those words are LINK states on the sender's side — `down` and
`config-invalid` — and never park anything**: the entry stays live and retries
on the link's own back-off, so it flows once the peer's declaration loads or
stops calling the node `down` (`aoide mail outbox retry --refused` is for the
words that are verdicts on the letter). `detail` carries the specifics (which
field mismatched, which node's key was missing) for a human reading `mail
outbox`, never for a caller to match on.

**A sealed deposit's `"accepted"` covers an APPLIED CHARTER too**
(P-CHARTER). The vocabulary stays the three words a sender is taught:
the container path answers `{"status": "accepted", "msgid": "<hex>",
"charter": {"mesh": "<name>", "version": <n>, "rekeyed": [...]}}` —
the charter's own detail in `data`, and never as the status itself,
because a sender's classifier reads an unrecognised status as a
REFUSAL and would park a charter that had already landed. An applied
charter files nothing and owes nothing back; its container is recorded in
`state/mail/containers.jsonl` once it is in force, so a re-offer is
answered `"duplicate"`.

**This method self-audits UNCONDITIONALLY, under its own
`a2a.aoide/mailDeposit` label, at both the admission refusal and the
deposit outcome** — mirroring `aoide/pairRequest`'s "audit every call"
shape above, deliberately not `message/send`'s narrower "only the notable
branches" one: a deposit never passes through `cli/src/dispatch.rs`'s own
per-command audit, so this is the only place a flood becomes visible, and
volume must show whether every one of those deposits landed accepted,
refused, or malformed.

A filed **letter** mints nothing and spools nothing: the filing is its own
answer (ruling 131). A filed **receipt** (from an older build) instead retires
only the LOCAL own `letter` it confirms (§4's `retire_by_ack`): a forged or
stale receipt matches no such letter and retires nothing; every
`state/outbox/` call here runs strictly AFTER `mail::deposit` has already
released its own lock, never nested inside it (`mail`'s and `outbox`'s stage
locks are the identical non-reentrant primitive).

### `aoide/mailPoll` (P-M3, `docs/architecture/MAIL.md`)

The second mail method on the SAME existing door, and the relay-first half
of the model: a member with no inbound address asks a node it can reach
for everything that node spooled toward it. No new transport, no new
server, no new port, no new file — a poll is a READ.

```json
{ "jsonrpc": "2.0", "id": 1, "method": "aoide/mailPoll",
  "params": { "node": "yomi-strix" } }
```

`node` is required; a missing or empty one is `-32602` — for a caller that
passed admission: **authorization precedes shape**, so an unauthorized caller
gets the `-32010` refusal below whatever its params say. **Admission** resolves
the caller exactly as `mailDeposit` does — a verified per-request signature,
key-resolved — and then requires BOTH `node_may_message` (paired, `verified`,
`"message"` in the caller's grant for this mesh) AND `params.node` equal to the
caller's own resolved name: MAIL.md §Wire's "the caller's verified identity must
BE `node` (no polling on another's behalf)". A refusal is `-32010`, the SAME
code the deposit arm mints (never `-32006`/`-32007`), and it comes off the SAME
helper the deposit arm uses (`charter_refusal`) so the two arms can never teach
different fixes for one state: when the mesh is charter-SHAPED that refusal
preempts the rest — an undecidable operator key (the deposit arm's N5 shape: the
reason word to the caller, the detail naming both operator keys to the host's
own audit line), or a charter IN FORCE whose line for the caller carries no
`message`, which nothing local can fix (`aoide node allow … on --mesh <m>`
answers `widens-charter` there; re-listing the key is the charter's OPERATOR
signing a version that carries it, and `aoide mesh charter show <mesh>` reads
what is in force). Only in a mesh no charter governs do the remaining shapes
speak: the claim is not the signer (told both names), paired but `message`
missing from the grant (told the exact `aoide node allow <name> message on
--mesh <m>` fix, which runs on the POLLED host), or no verified signature
resolution at all (told to pair first).

**`down` is enforced at this door, read from the declaration set the request
itself loaded.** The two mail methods read `config.toml` and the charters in
force once per request (`mail_declarations`) and refuse a caller their mesh
declares `down` with that word as a RESULT — before anything is retired, filed
or hopped, and audited — while a set that will not load refuses BOTH methods
with `config-invalid` and leaves every other method untouched (the
`aoide/mailDeposit` and `aoide/mailPoll` sections above; MAIL.md §Status).
`aoide node allow <node> message off` is still the per-request quarantine that
lands on the `message` half, which is the half a grant can express.

A successful poll answers

```json
{ "result": { "envelopes": [ { "...": "an Envelope, as mailDeposit takes it" } ] } }
```

— every entry this box spooled toward `node` that `node` itself may take,
oldest first, **at most `aoide_storage::outbox::POLL_BATCH_CAP` (50) of
them**: all `hold`-flavored ones, and `now` ones whose own attempts
have been failing (`tries > 0` with a last outcome that did not reach the
peer; parked/`refused` entries included, never-attempted ones excluded —
the drain owns those, and offering one here would double-drive it from two
callers). An own letter is offered only while it is held: a returned one is
its sender's to resend (ruling 131). Nothing else rides the answer: no
flavor, no tries, no route, and
no marker that a batch was ever handed over.

**A poll writes only the caller's own word.** The
request may carry `filed` — the msgids the poller filed out of its previous poll
of this node — and the hub retires its own `transit` custody, and any held own
`letter` it holds for this poller, of exactly those
(`outbox::retire_acknowledged`) BEFORE it offers, which is why an entry whose
response was lost is offered again rather than retired into silence. The request
may also carry `refused` — `{msgid, word}` for each letter the poller
refused, keep-list words included, each with the word that refused it. The
hub returns a held letter of its own that is named there, before it offers
(`outbox::return_refused`): the letter is marked `refused` with the word
(cleaned, and clipped to 120 characters), keeps its session, and one
`mail.outbox.returned` line is written. A msgid named in both `filed` and
`refused` is returned, not retired. A transit entry is never returned, so a
`refused` name changes nothing for it. On a poll a held own letter returns on
any word, the keep list decides `filed` for containers alone, and `deferred`
serves the hub's transit custody. The list is capped at fifty
(`REFUSED_LIST_CAP`, the poll's own batch): the poller stores no more than
that many and sends its oldest first, and the hub reads at most that many
well-formed msgids, each once with the first word named for it. The poller
reads at most fifty containers and fifty envelopes from one answer.
The request
may also carry `deferred` — the msgids it was handed and did not settle — and
each of the caller's own entries it names takes a `tries` stamp and a
`deferred:` outcome, which holds it out of the next offers for its window
(`outbox::defer_named`). Nothing else is written: no `last_polled_at`, no
"already handed over" bookmark — which is exactly why a re-poll before the ack
hands the same envelopes over again (unless it deferred them), and why a held
`letter` leaves the spool only when the poller names its msgid in `filed`, when
an older build's receipt from its destination retires it
(`outbox::retire_by_ack`), when its session ends, or through
`aoide mail outbox rm <msgid>` (a `letter` filed by the poller mints nothing,
since ruling 131: the filing is its own answer). A held `letter`
the poller names in
`filed` ends the sender's copy on its word alone, as a relay's verified
`accepted` does (MAIL.md, §Transit). For a relayed letter the poller is
the hop it was spooled toward, not the destination. The
receiving side is the SAME receive path a pushed deposit takes —
`aoide_client::mail_wire::poll_node` runs `mail::deposit`'s whole chain
(recompute `msgid`, verify the ORIGIN against `header.from.node`'s own key,
dedup against the boxes, file) with the hop set to the node it polled, then
the shared outcome dispatch (`settle_deposit`, the one implementation the door
reaches through `aoide_conduct::mail_bridge`) — so the poller's `msgid` dedup,
not any bookmark here, is what makes a re-poll harmless.

**This method self-audits UNCONDITIONALLY under its own
`a2a.aoide/mailPoll` label** — at the admission refusal and again with the
handed-over count — and the connection handler's audit-name whitelist
carries the name beside `aoide/mailDeposit`'s so a poll never logs as bare
`a2a.rpc`. The count is the pull direction's flood signal: a relay
answering one node with hundreds of letters is visible at the node that
spooled them.

`aoide/mailPoll` is driven from `aoide_client::mail_wire::poll_node`. It has
two triggers, and they are the same call:

- **`aoide mail poll [<node>]`** — the explicit ask. With a `<node>` it dials
  that node alone, and the node's relay is resolved BEFORE any dial
  (`mail_wire::poll_target`): a stored record answers first, exactly as
  before; a registered but unverified record is refused `unpaired-node` before
  any dial, as before. With no record at all, the charter in force gives the
  relay its key and its `https://` address (`charter_relay`, the same
  `send_mesh` and `dial_node` resolution a send and a drain use). A name with
  neither is refused, taught (`what`, `why`, and a `fix` naming `aoide pair
  <node>`, or a charter that declares it); a `poll` address, an `ssh://`
  address, a `down` declaration and a pair mesh are refused the same way. Before any letter moves, the relay must prove the
  charter key with its own signed `aoide/binding`; a relay that answers as any
  other key is refused and audited (`mail.poll.relay-key-mismatch`), and no
  unsigned poll follows. With no argument it asks every node
  `mail_wire::pollable_nodes` returns: a verified record that carries
  `message` in THIS box's own per-mesh `grants` for it (the same gate a letter
  has to clear to be spooled there, so "a node this box sends to" and "a node
  this box asks" stay one set), plus every relay a charter in force names for
  this box and has NO record here. Per node the answer reports
  `polled`/`filed` or `unreachable`/`reason`, and the text prints each node's
  line, its reason included, whenever several were asked or one was
  unreachable; one node's failure never stops the sweep, and the command's
  own status reports that the ASK was made (write-is-the-report), never the
  far end's outcome. This is the receive
  trigger a node with nothing to send needs: an empty outbox never dials, so
  poll-on-contact alone can never reach it, and an OS timer driving this command is a separate scope. A charter line's `address` IS a dial target
  (`dial_node`, §4's charter carriage), so a charter node this box holds no
  record for is dialled at the address its mesh gives it — and a caller that
  reports the attempt
  (`client::charter::drain_spooled`) must say `no-record` rather than claim a
  drain. `mesh charter sign` spools each charter letter toward the hop the four
  steps pick (a `poll` node's copy toward its relay), and that report says
  `held at <relay> for <node>'s ask` or `handed to <relay>`, never `drained now`
  for a node it did not dial.
- **poll-on-contact** — the end of any drain pass that actually reached a
  node (see MAIL.md §Outbox). The drain's dial policy is unchanged by the
  command above: a pass with nothing attemptable still dials nothing.

The offer is bounded at `aoide_storage::outbox::POLL_BATCH_CAP` (50), the
drain's own batch size, applied after the offer filter and handed over
oldest-first. Bounding is safe here *because* retirement is by ack —
the poller acks what it files, those entries retire, and the next poll
answers with the next batch — and it is necessary because the answer is one
JSON array of whole envelopes: a hub holding more than the client's
`MAX_RESPONSE_BYTES` (20 MiB) of held mail for one node would otherwise
answer with a body the poller refuses outright, a head-of-line stall no
retry could clear.

### `aoide mail serve` — the mail adapter (`docs/architecture/HTTPS-MESH-API.md`)

A SECOND listener, and not a second door: its own process, its own loopback
port (`8712`; `--port` → `AOIDE_MAIL_ADAPTER_PORT`), built so that a
TLS-terminating front — a Cloudflare Tunnel, a VPS with public 443, a tailnet
— can be pointed at something whose method set is mail and nothing else.

```json
{ "jsonrpc": "2.0", "id": 1, "method": "aoide/mailPoll", "params": { "node": "laptop" } }
```

- **Binds `127.0.0.1` absolutely.** There is no `--bind`, no bind env var, no
  option: a routable bind is not a configuration of this listener, it is the
  removal of the boundary that makes it one. (Contrast `aoide.a2a.bindAddress`,
  which is a deliberate user choice.)
- **Serves exactly four things**: `aoide/mailDeposit`, `aoide/mailPoll`,
  `aoide/binding`, and `GET /.well-known/agent-card.json`. Every other method
  name is `-32601`, and is *unreachable* rather than refused —
  `message/send`, `tasks/get`, `message/stream`, `tasks/resubscribe`,
  `aoide/graphSummary`, the `pair*` ceremony and the SSE takeover are not
  compiled into this listener's path at all.
- **Sealed only, in both directions.** A plaintext (`envelope`) deposit here
  is refused as a result carrying `sealed-required`, with one audit line: an
  HTTPS hop never carries plaintext, and the receiver that still accepts one
  from an admitted peer — deliberately, for the per-peer upgrade — is the SSH
  direct lane's. A sealed `container` is the only shape this listener files.
  The PULL direction is held to it too: an entry spooled toward a poller that
  held no binding when it was written is **withheld** rather than handed over
  as a plaintext envelope — it stays spooled, the answer names it in a
  `withheld` list (`{msgid, reason: "sealed-required", detail}`), and the
  audit line counts it. A relayed entry is withheld the same way unless this
  box can seal it to its destination (a learnt binding that matches the
  declaration, else the declared one): the poller is the hop, not the
  destination, and a relay carries sealed containers only. The door's own poll,
  which is not an HTTPS hop, still hands a direct entry over unchanged; it
  withholds a relayed one the same way.
- **The card is the stripped three-key shape unconditionally** — `name`,
  `protocolVersion`, `url`. The door strips it only for an unauthorized caller;
  the mail profile has no door-wide token concept, so there is no caller to
  hand the full card to, and the relay's skills inventory stays off the open
  internet.
- **Shares the door's transport**: `MAX_CONN`/`MAX_BODY`/`MAX_LINE`/
  `MAX_HEADERS`/`MAX_REQUEST`, per-request signature verification with the same
  per-key nonce sets, start check and the same clock window
  (`AOIDE_SIGNATURE_SKEW_SECS` behind, 5 seconds ahead), `write_http_response`,
  and the single audit log (house rule 6). Refusals are the door's own: `-32007`
  signature, `-32008` skew, `-32009` nonce replay, `-32010` admission, `-32013`
  busy. It carries no bearer and no spawn configuration.
- **The same admission, never a copy.** The three methods ARE the door's
  (`mail_rpc` is one function, called from both dispatch tables), so
  everything the door reads to admit a caller is read here unchanged: the
  charter rung of `verify_signed_request` (a key listed on an in-force
  charter's line resolves with no paired record), the grant read by that key
  in the mesh the request SIGNED (`grant_in_mesh`), an unnamed request judged
  by `[pairing] homeMesh`'s own rules, and a charter-shaped mesh whose
  operator key is undecidable failing CLOSED. A revoked key is therefore
  refused through the adapter exactly as it is at the door — the difference
  between the two listeners is the method table, the bind, and sealing — and
  nothing else on the admission path.
- **Signs its answers with its own `AOIDE_ROOT` identity.** Every signed answer
  (see §6 "Signed answers") is made with the identity key under this
  process's `AOIDE_ROOT`, the key the charter line names for this node. The
  adapter must therefore run under the `AOIDE_ROOT` whose identity its mesh's
  charter carries, since that is the key a client checks its answers against.
- **The Host header is never consulted.** Through a tunnel it is the front's
  own hostname, which names nothing this process decides.
- **Audit**: the door's own labels (`a2a.aoide/mailDeposit`,
  `a2a.aoide/mailPoll`, `a2a.aoide/binding`, `a2a.agent-card`) under
  `Door::A2a`, with a detail that names the listener and the connection's
  origin (`HTTP 200 from loopback via mail-adapter`) — a front dials from
  loopback, so the origin alone cannot separate tunnel traffic from door
  traffic.
- **Deployment (nix)**: `aoide.mail.adapter.enable` (default `false`) runs
  this command as the `aoide-mail-adapter` user unit beside `aoided`;
  `aoide.mail.adapter.port` (default `8712`) becomes `AOIDE_MAIL_ADAPTER_PORT`.
  The unit is ordered and restarted like `aoide-a2a`. There is no bind option,
  as above. Without nix the same unit is `docs/INSTALL.md`'s third user unit.
  The front's ingress targets this port; the door's port (`8710`) is never an
  ingress target.

---

## 7. Node federation door — **v0**

Aoide-to-aoide federation: one aoide instance registers ANOTHER aoide instance
as a **node** by URL and pulls its resolved session graph into its own, folded
in as a subtree. It rides §6's A2A door: one JSON-RPC method
(`aoide/graphSummary`), a client-side node registry and per-node pull cache, and
a fold in `build_graph` (`graph/doc.rs`).

**Melete-optional**: this federation works standalone. Nothing in it references
or requires Melete. A Melete-side consumer (a Rune polling skill, first-class
`graph_view` rendering) is separate, independently owned work, not part of this
contract.

**Topology-blind by design**: a node is addressed by a plain URL. The protocol
carries no notion of "same LAN", "tailnet" or "the internet". The house runs
Tailscale, so nodes are addressed by tailnet MagicDNS hostname in practice, but
nothing here is tailnet-specific: any reachable URL works the same way. WAN,
NAT-traversal and relay reachability for nodes that are not on the same network
are out of scope for v0. They are not designed or assumed here.

### `state/nodes.json` — **v0**

The node registry: OTHER aoide instances this one has registered by URL (`aoide
node add <name> <url>`). It lives in the gitignored root-runtime `state/` dir
(§2, state-dir resolution as in §4's `state/usage.json` entry), **not**
`/stage/`: a node roster is account-global external-registry state, not
rice-scoped rehearsal state. Writes are atomic (`aoide_storage::node_store`). An
absent file means no nodes are registered, never an error. Readers tolerate
fields they do not know; a rewrite does not keep them.

```json
{
  "schemaVersion": "0",
  "nodes": [
    { "name": "yomi-strix", "url": "http://yomi-strix:8710/", "addedAt": "2026-08-14T00:00:00Z" },
    { "name": "watching-node", "url": "http://watching-node:8710/", "addedAt": "2026-08-24T00:00:00Z", "pubkey": "a1b2…", "verified": true, "grants": { "home": ["read", "spawn"] } }
  ]
}
```

`pubkey` (string, optional, hex) and `verified` (bool, default `false`) are set
**only** by the pairing ceremony below
(`aoide_storage::node_store::upsert_paired_node`), never by `node add`. A record
without these fields loads with `pubkey: null` and `verified: false`. A node
entered via `node add` (no key, `verified: false`) and one entered via `aoide
pair` (`verified: true`) are the same registry, reached by two paths. `node add`
is the hand-set-URL escape hatch. `aoide pair` is the one ceremony that verifies
a public key on both ends.

Re-pairing an EXISTING node name replaces only `pubkey`, `verified` and `url`.
It never touches `tokenFile`, `bearerSecret`, `hub` or `grants`, and it happens
only after a fresh SAS confirmation. That gate is typed on both sides: the
approver's own code first, then the requester's own, different reply code.
Nothing is silent. `aoide pair watch` (§6's "Pairing events feed" subsection)
surfaces a ceremony that has reached this commit point, without polling bare
`pair` by hand. It never reads or writes this file directly. It reads only
`aoide_storage::pairing`'s own parked-request state, the same source
`upsert_paired_node` commits from.

`grants` (object of mesh to array of strings, omitted from the wire when empty)
is a node's capability set **per mesh**. A mesh is a trust scope, so a grant is
given in one mesh and holds only there. The same record carries every mesh's
grant, because identity is not per mesh: one node, one identity key, in every
mesh. The values come from a closed set,
`aoide_storage::node_store::NODE_CAPABILITIES` = `"read"`, `"spawn"`,
`"message"`. An EMPTY list is never stored, because "granted nothing here" and
"not in this mesh" are the same grant. `aoide-server::a2a::grant_in_mesh(mesh,
caller_key)` is the one lookup the door reads it through. The key is the stored
pubkey that the request's signature verified, and the mesh is the one the
request named. An unnamed request (one without `X-Aoide-Mesh`) acts in the home
mesh (`[pairing] homeMesh`, default `home`).

**The migration is one-way.** A `nodes.json` still carrying the legacy `allows`
array loads with every record's `allows` folded into `grants[<home>]`, unchanged
and in order (`aoide_storage::node_store::migrate_grants`). The migration is
one-shot and idempotent: the legacy key's presence is the "not yet migrated"
test, and the fold removes it. The first `save_nodes` after that writes `grants`
and no `allows`, so an older binary reading the file sees no capability set for
any record and refuses every gated request. There is no compatibility write and
no downgrade path. A fail-closed refusal is the intended direction, and a second
on-disk copy of the same grants would be a drifting duplicate.

**An older binary also WRITES that way.** `save_nodes` serializes the whole
registry from its own model (`NodeRegistry`/`Node`). A binary older than 0.0.26
has no `grants` or `narrowed` fields, so its first write of this file (a `node
allow`, a pairing commit, a `node remove`) DELETES every per-mesh grant and
every local narrowing, silently and with no refusal. A grant that must survive
such a write needs the newer binary to do the write. Otherwise the fleet
re-grants from the charter (`docs/architecture/HTTPS-MESH-API.md` "Trust per
mesh").

`resolve_node(nodes, addr, presented_token)` (`aoide_storage::node_store`,
`docs/architecture/PAIRING.md` decision 6) is the caller-identity ladder for the
TWO unsigned rungs. A presented bearer is matched against ANY registered node's
own `tokenFile` first (`NodeRung::Token` on a hit). The connection's origin
address is matched against a node's `url` second (`NodeRung::Addr` on a hit). It
returns which rung matched alongside the `Node`. It checks every registered
node. The three rungs of `NodeRung` are NOT interchangeable in strength:

- `Addr` is a bare TCP-source-IP-vs-`url` match. Anyone who can reach the door
  from that address, or who sits behind the same NAT or reverse proxy as the
  real node, matches it, so it proves no identity. A hostname `url` is resolved
  through the live system resolver, so the matched address set is whatever DNS
  answers at that moment, and a failed resolution is no match. An
  IPv4-mapped/unmapped mismatch is a non-match, and an IPv6-literal `url`
  (`[::1]`, bare `2001:db8::1`) never matches at all.

- `Token` is possession of that node's own `tokenFile` secret. It is unforgeable
  by mere network position, but it is a bare shared secret: replayable and
  identical across every request.

- `Signature` is the strongest rung (§6's "Signed wire authentication").
  `resolve_node` never produces it. Only `a2a.rs`'s `verify_signed_request`
  does, since it needs the raw HTTP request that a bearer or address resolve
  never sees.

`Addr` and `Token` both resolve a node, and so does `Signature`, but an inject's
`from` field takes the node's name only when the rung proves it. A `Signature`,
and a `Token` match on a `verified` node, are recorded as `node:<name>`. `Addr`,
and a `Token` match on an unverified node, are recorded as `addr:<address>`. A
`Token` match on a `verified` node, and a `Signature` whose grant in the signed
mesh holds `message`, also admit an inject to the queue once a door-wide token
is configured. `Addr` admits nothing, and neither does a `Token` match on an
unverified node. Spawn requires `Signature` specifically. Ties resolve
deterministically: `node add` refuses only a duplicate NAME, never a duplicate
`url` host or `tokenFile` content, so two nodes CAN share either. `resolve_node`
then answers with whichever matches FIRST in registry (array) order. It is never
the last match, and never random.

A `nodes.json` that still carries an `autogate` key on a record loads, and the
key is ignored and not written back.

`tokenFile` (string, optional; set via `node add --token-file <path>`) is a path
to a file holding THIS node's own shared secret. It is how a node is identified
by a presented `Authorization: Bearer <token>`, instead of or alongside its
address, since an address alone is dead behind any proxy or tunnel and proves no
identity. Absent by default. A node with neither a `tokenFile` nor a signature
is named by address only, which resolves its record and proves nothing.

`bearerSecret` (string, optional; set via `node add --bearer-secret <name>`) is
the mirror-image field, for the OTHER direction. It names a secret THIS instance
resolves through the local secrets broker's unix-socket wire (§4's "Secrets
wire" subsection, self-asserted consumer `a2a-client`). The resolved value is
presented as `Authorization: Bearer <value>` on every OUTBOUND call to this
node's own A2A door: `node pull`, `send --to`, and the roster core's live
presence probe (bare `session`/`--hosts`), through
`aoide-client::commands::resolve_node_bearer` and `post_json`. It is resolved
fresh on every request and never cached. A resolve failure (broker unreachable,
denied, or a bounded ~2s timeout) fails the outbound call outright, with a
message naming the secret and the broker socket. It never falls back to sending
unauthenticated. The resolved value goes to curl via `-H @-`, read from this
process's own stdin, never as an argv literal, so it never appears in the curl
child's `/proc/<pid>/cmdline`. In that case the JSON-RPC body rides a
short-lived scratch file instead of stdin. Absent by default: an unmarked node's
outbound requests carry no `Authorization` header at all. `bearerSecret` and
`tokenFile` answer different questions and are independent. `tokenFile` is what
THIS node must present TO us. `bearerSecret` is what we present TO it.

`via` (string, optional; set via `node add --via`, `pair [--via]`, or `node
spawn --via`) is an `ssh://[user@]host[:port]` transport marker
(`aoide_storage::tunnel::parse_via`'s shape). Absent by default, every outbound
call to this node dials `url` directly, with no rewrite. That covers every
signed POST, and also `node add`'s own unsigned AgentCard GET, its one
verification call. When present, `aoide-client`'s dial resolution opens (or
reuses) an internal ssh forward to `via`'s host and dials
`http://127.0.0.1:<local port>` through it. It rewrites only the URL's
authority. The PATH is preserved verbatim (`aoide_storage::tunnel::dial_url`),
so the signature, which covers the path and never the host, still verifies on
the far end unchanged. The AgentCard GET carries no signature to preserve, but
it dials the same rewritten target. That GET is exactly the case `--via` exists
for: a loopback-bound door reachable only through the tunnel. `node add` would
fail verification before registering such a node if that one call bypassed the
funnel. Either way `node add` registers the node under its LOGICAL `url`, never
the rewritten one.

**A record carrying an `https://` url AND a `via` is refused.** The check sits
at all three call sites: `node add --via` (refused before its verification
fetch, so nothing is dialled or registered), `set_node_via` (refused before the
field is touched, so a refused call writes nothing), and the dial seam every
outbound URL resolves through (`aoide_client::commands::resolve_dial_url`, which
is how a hand-edited `state/nodes.json` reaches it). The pairing ceremony's own
commit calls `set_node_via`, and there the url may be the peer's self-asserted
`https://…` rather than one this box chose. The taught message is the one
`aoide_storage::node_store::transport_conflict` builds. The two fields name two
transports at once, and together they would dial `https://127.0.0.1:<forward
port>`: a TLS handshake into the far box's plain listener, on a port picked for
https's conventional 443 rather than the door's. An `https://` record is dialled
directly, with no `via`. A `via` belongs to an `http://` url on the ssh lane.

`set_node_via` is the only writer, a sibling to `upsert_paired_node` rather than
a parameter on it. A caller passing `None` means "nothing to record", never
"clear a previously-set marker". A plain `aoide pair` re-pair with no `--via`
leaves an existing `via` untouched, including one an earlier hostname-arm pair
recorded. A `--via` flag on the command always beats a node's own recorded
`via`. `pair`'s hostname arm and bare `pair` also derive a default `via` from
the discovery advertisement's OBSERVED source address plus its claimed ssh login
(never a claimed host), and record it on the resulting node at pairing-approval
commit time. The ceremony's own dial uses that same derived default, unless the
advertisement carried no ssh claim at all, in which case the dial stays direct.

The APPROVER side gets its own `via` a different way. `aoide/pairRequest`'s
OPTIONAL `selfVia` param (§6's "Pairing wire" subsection) is the requester's own
self-asserted reach-back hop claim. It travels with the parked inbound entry to
`pair`'s commit. When present, the resulting node's `via` becomes the claim
itself, and its `url` becomes `http://127.0.0.1:<port>/`, with `<port>` parsed
off the requester's OWN `url` param. That is never a claimed hostname reaching
back onto the requester-observed host, which the approver could never dial
directly through the very tunnel that delivered this request. It is never the
approver's own `AOIDE_A2A_PORT` either, since that names nothing about the
requester's door. When absent, the approver's commit leaves `via` unset.
Reaching a node's own A2A door stays loopback-bound either way. The tunnel is a
TRANSPORT hop, never a relay, and the signed `X-Aoide-Node` identity crosses it
end to end. See `docs/architecture/PAIRING.md`'s Transport section for the full
design. A verified signature identifies the caller whatever address the tunnel
gives it, and every inject parks either way, so this transport is safe to use
against a real node.

`aoide node add <name> <url>` verifies the node FIRST. It fetches
`/.well-known/agent-card.json` and registers only on success, so a node that
fails the fetch is never added. `--no-verify` skips that fetch entirely, for a
node that serves no AgentCard at all (a plain A2A client endpoint, e.g. an
inbound-only harness). The node is recorded exactly as the verified path records
it, with `verified: false` either way. A card fetch is reachability, never
identity. Identity only ever comes from `node pair`, so skipping the fetch
changes only whether the GET runs first. **A duplicate `name` is rejected
cleanly.** A second `add` never upserts and replaces, since a node's local
nickname should never be silently repointed at a different URL. `aoide node
remove <name>` deregisters. A **missing name is an error**, not an idempotent
silent success, following `rice draft drop <name>`'s precedent (§4).

`aoide node status --json` enumerates the registry. Its `data.nodes` carries
every registered node's full row: name, url, tokenFile, bearerSecret,
hub, pubkey, verified, addedAt, plus **`grants`** (the per-mesh capability map)
and **`narrowed`** (the per-mesh refusals a local `node allow … off --mesh`
recorded, present only when non-empty). `data` also carries `homeMesh`, the mesh
an unnamed request resolves to. Each row is layered with that node's last-pull
outcome (below). It is THE deep per-node registry view. The human-readable `node
status` line stays a terse count, and names and URLs live in `--json`. `aoide
node list` is a different projection, never a registry re-dump: the one-glance
mesh roster, defined under the CLI surface below.

### `state/node-cache/<name>.json` — **v0**

One node's last-PULLED `aoide/graphSummary` response, written by `aoide node
pull [<name>]`. It is a sibling of `state/nodes.json` (same dir family, same
state-dir resolution). A missing file means "never pulled".

```json
{
  "schemaVersion": "0",
  "name": "yomi-strix",
  "instance": { "name": "yomi-strix", "url": "http://yomi-strix:8710/", "emittedAt": "2026-08-14T00:05:00Z" },
  "graph": { "schemaVersion": "0", "nodes": [], "edges": [] },
  "fetchedAt": "2026-08-14T00:05:03Z",
  "stale": false,
  "lastError": null
}
```

`instance`, `graph` and `fetchedAt` are the node's own response from its LAST
SUCCESSFUL pull, verbatim. `graph` is that node's own resolved `graph.json` v0
document (§4's shape, unmodified). A FAILED pull (unreachable, timeout, non-200,
malformed body) never deletes this file or clears these fields. It sets `stale:
true` and `lastError` to a short reason, preserving the last-known-good
`instance` and `graph`. One node being down never blanks it out of the fold. A
`node pull` over several nodes never lets one failure abort the others: each
node's outcome is independent. `aoide node status` reports each node's `fresh`,
`stale` or `never-pulled` classification (below), plus `fetchedAt` and
`lastError`.

**Freshness TTL**: a named constant,
`aoide_storage::node_store::NODE_CACHE_TTL_SECS` (5 minutes), not a magic number
re-typed at each call site. A cache entry is `fresh` when `stale == false` AND
`fetchedAt` is within the TTL of now. Otherwise it is `stale`. That covers both
an explicit failure mark and a plain TTL expiry. `node status` and the graph
fold use the identical classification, so they can never disagree.

### `aoide/graphSummary` — A2A JSON-RPC method (§6 door)

One method on the EXISTING A2A JSON-RPC/HTTP door (§6): no new transport and no
new server. It takes no params. Unknown methods still get the standard `-32601`,
because this method joins the existing dispatch table in
`a2a.rs::handle_jsonrpc`.

```json
{ "schemaVersion": "0",
  "instance": { "name": "yomi-strix", "url": "http://yomi-strix:8710/", "emittedAt": "2026-08-14T00:05:00Z" },
  "graph": { "schemaVersion": "0", "nodes": [ /* … */ ], "edges": [ /* … */ ] } }
```

`instance.name` resolves: the `--node-name` flag, then `AOIDE_A2A_NODE_NAME`,
then the OS hostname, then the literal `"aoide"`. This mirrors
`resolve_bind_port`/`resolve_spawn_agent`'s precedence exactly
(`a2a::resolve_node_name`, with the `--node-name` flag on `a2a serve`).
`instance.url` is this instance's own advertised URL (`http://<bind>:<port>/`),
the same string the AgentCard's own `url` field carries. `graph` is EXACTLY what
`aoide graph --json` resolves (`aoide_conduct::graph::resolve_graph_document`,
the SAME function that command and this method call). No second graph vocabulary
is invented for the wire.

### The `node:*` node-id convention (graph fold)

`build_graph` (`aoide-conduct::graph::doc`) adds each registered node as a root
node: `{ id: "node:<name>", kind: "node", name, url, state, children? }`.

- A **fresh** cache (see the TTL rule above) contributes `state: "fresh"` plus
  `children: { nodes, graph's edges }`. That is the node's OWN already-resolved
  subtree, nested VERBATIM and never flattened into this document's own
  top-level `nodes`/`edges`. A node's ids can therefore never collide with a
  local id or another node's.

- A **stale or never-pulled** node still surfaces immediately, visible from the
  moment `node add` runs, before any pull succeeds. It carries `state: "stale"`
  and NO `children`. `error` carries the last pull failure's reason when
  present. It is never a crash and never a silently dropped node.

Local graph commands (`session prune`/`session reap`/`graph link`), the local
read `session show <id>` that the desktop's focus jump calls, and the jump itself
(strillix's `focus_session`/`focus_window`, desktop-socket-driven) keep ignoring
`node:*` ids. The test
`conduct::graph::manage::tests::local_only_commands_ignore_node_ids` pins this.
None of those commands reads `node_store`. They operate purely on
`sessions.json`'s `SessionRecord`s, so a `node:*` id is never a session id they
could match.

### CLI surface

`aoide node add <name> <url> [--no-verify] [--token-file <path>]
[--bearer-secret <name>]` / `remove <name>` / `pull [<name>]` / `status` form
their own command group, directly after `a2a serve` in `schema --json`'s order.
`node pull` with no name pulls EVERY registered node. With a name, it pulls just
that one.

`node status --json` is this group's list-the-registry command. Its `data.nodes`
carries every registered node's full row (name, url, tokenFile,
bearerSecret, hub, pubkey, verified, addedAt, `grants` and `narrowed`, see the
registry-view paragraph above), alongside that node's last-pull outcome. It is
the deep per-node detail view, which `node list` never duplicates.

`aoide node list [--json]` is the one-glance MESH roster. It is registered at
the end of `schema --json`'s order, from `aoide-conduct`, because `aoide-client`
cannot depend on `aoide-conduct`. The roster folds in the roster core's own
probe (`who.rs`, reached via bare `session`/`--hosts`). The standalone `who`
command does not exist. The roster has one row per known node: this host first
(`this host`, the same as bare `session --hosts`), then every registered node,
then every advertising instance heard on the LAN. Each row lists that node's
running sessions (agent, state, petname or short id), indented beneath it.

Marks: `●` paired or local and online. `○` paired but offline (`last seen
<fetchedAt>` off the pull cache, or `never pulled`). `◆` advertising. The `◆` is
appended to a paired row (`●◆`/`○◆`) when a sweep hears its name. It stands
alone for an unpaired pair-candidate row, which shows the OBSERVED source
address. An online paired row's addr is its `via` ssh marker when set, else its
registered `url`. Doors are loopback-bound, so a tunneled node's `url` is
`127.0.0.1`, and the hop is what distinguishes it. An offline row's addr is `—`.

Presence and sessions come from the roster core's own
live-probe-with-cache-fallback core (`aoide-conduct::graph`: one bounded ~2s
probe per node, in parallel, never a second prober). Advertising comes from ONE
bounded discovery sweep (`aoide-client::discover::run_sweep`, ~2s, run
concurrently with the probes). An offline node's last-known sessions render
labeled `as of <fetchedAt>`. An empty sweep is normal, because of firewall
asymmetry (§6's discovery subsection). Even a sweep that cannot listen only
annotates the roster (`data.sweep.error`) and never fails it. Heard fields stay
untrusted display data behind the validation gate in §6's "Discovery
advertisement" subsection. The roster writes nothing: not `state/nodes.json`,
not `state/node-cache/`. `--json` emits the same roster structured: `nodes[]`,
each `{mark, name, isLocal, paired, verified, advertising, presence, addr,
lastSeen, sessions[]}`, plus `sweep` (`{heard, dropped}` or `{error}`).

`aoide node list --mesh [--json]` is the widget-shaped sibling of the same
command, not a second command path. It skips the discovery sweep entirely, so a
`◆` candidate is absent by construction, not filtered out afterward. In its
place it atomically stages a `nodes[]` document to `state/stage/mesh.json` (§4).
That document adds a node-scoped session `id` alongside the bare `sessionId`,
and per-row and document-level `liveSessions`/`cachedSessions` tallies. Bare
`node list` (no `--mesh`) writes nothing. See `state/stage/mesh.json`'s own §4
entry for the full schema.

`aoide pair [<name|url|id>] [--name <n>] [--self-url <url>] [--self-via
<ssh-target>] [--via <ssh-target>] [--secs N] [--wait SECS] [--allow read,spawn]
[--yes]` / `aoide pair reject <id|name>` / `aoide pair watch [--popup|--json]`.
This is the pairing ceremony's ENTIRE CLI face, one smart command. §6's "Pairing
wire" subsection has the exact wire shapes and the SAS derivation. The old `node
pair`, `request`, `pending`, `approve`, `reject` and `invite` forms have no
aliases.

Bare `pair` is the pending listing: an interactive menu over pending requests
plus heard advertisers on a real CLI tty. Off a tty, with `--json`, or on a
non-CLI door, it is the JSON-friendly listing. It NEVER shows the SAS or
confirmation code. The code is read off the requester's own screen and typed on
the approver's, out-of-band, and a listing either operator could glance at would
defeat that comparison.

A target argument dispatches by match. An exact pending-request id wins over a
name match. A pending INBOUND request from the target is approved. A pending
OUTBOUND one is resumed. A target matching nothing pending starts a NEW request.
A URL-shaped target (containing `"://"`) dials directly. Anything else resolves
through a discovery beacon sweep (`--secs`, default 45s). Starting a new request
sends `aoide/pairRequest` (`--self-via` overrides its default reach-back hop
claim), parks the answer (`state/node-pairing-outbound.json`, §4), and prints
the derived SAS next to the pending id. The id is the secondary identifier, for
disambiguating multiple pending requests.

**`pair` then BLOCKS through the rest of the ceremony.** It re-polls the
approver's door every 5s for up to `--wait` seconds (default 600). On release it
runs the same confirm-and-commit an id-targeted `pair <id>` would, so one
command completes the whole exchange. Only a `pending` answer is retried. An
unreachable door or a refused reveal returns on the first tick. A timeout is NOT
a failed pair: the request stays parked, `pair <id>` still finishes it, and that
is also what makes Ctrl-C safe. `--wait 0` parks and returns, for scripted
callers. `--allow` beside `--wait 0` is REFUSED, not dropped, because nothing
commits on that path and a grant is never persisted on a parked entry. It is
retyped on the `pair <id>` that does commit. On a resume, `--wait 0` polls
exactly once. The wait's deadline is MONOTONIC, so an NTP step or a suspend or
resume mid-wait cannot defeat it. `--yes` skips THIS side's own LOCAL, non-code
confirmations (the sweep proceed prompt, an already-paired re-pair confirm). The
final typed-code gate is NEVER skipped by `--yes` on either leg. Scripted use
without `--code` hits a taught refusal, never a silent bypass.

Approving an inbound request re-derives the SAS from this instance's own
identity, never trusting a wire-carried code. A target NAMES the request to act
on. Bare `pair` never approves, whatever the queue holds. With no target it
lists, or on a tty it offers a menu whose pick is the explicit act. A scripted
approval therefore always carries the id or the name. The gate is the TYPED
pairing code: typed at a terminal prompt that never echoes the expected code, or
`--code NNN-NNN` scripted. Wrong codes count cumulatively against persisted
tries, and the third mismatch auto-denies the request. `--yes` never bypasses
this. A match commits a `pubkey`/`verified` node record purely locally, with no
wire call at all, and marks the entry approved for later release. `--allow`
applies on first verification only. A re-pair never changes a live grant, and
`node allow` does.

Resuming an outbound request POLLS `aoide/pairPoll` first, over the SAME forward
dial the request already used. Once approved, it gates on the approver's own
DIFFERENT reply code (`derive_reply_sas`, typed at a terminal prompt or `--code
NNN-NNN` scripted, under the identical try and auto-abort discipline the inbound
leg holds) before committing. Re-pairing an already-verified node (a target that
resolves to a node already `verified: true`) confirms before re-running the
ceremony and replacing its key material. `--yes` scripts that confirm. The
explicit URL arm stays ungated.

`aoide pair reject <id|name>` is a clean local refusal: no wire call, no node
record, and the matching entry is simply removed. By name it matches exactly one
pending request, or refuses as ambiguous. `pair reject` and `pair watch` are
SUBCOMMANDS of `pair`. They WIN over a hostname positional of the same literal
spelling (the registry's own greedy longest-prefix match). A box literally named
`reject` or `watch` cannot be paired by bare hostname, and needs the explicit
URL form instead.

**Old subcommand spellings collide with the target.** `pair` takes exactly ONE
positional. A `node pair request <url>` typed by muscle memory lands `request`
and `<url>` as `pair`'s own two args, past its single declared target. That is
refused outright as a usage error that names the fold. It is never read as the
first token alone, which would burn a full sweep window hunting a host named
"request" while quietly discarding the url.

`aoide node address <name> <https://…|ssh://…|poll>` points an existing node
record at another address (`node_store::set_node_address`, over
`charter::dial_of`'s grammar). `https://` and `poll` are the record's `url`, and
clear its `via`. `ssh://` sets its `via`. Key, grants and trust are untouched.
An address already in place is a no-op. An unknown node and an address outside
the grammar are refused (`unknown-node`, `invalid-address`) and write nothing.
`--json` carries `{name, address, url, via, changed}`.

`aoide node allow <name> <cap> on|off [--mesh <m>]` flips one capability in a
node's grant set, for one mesh (`docs/architecture/PAIRING.md` decision 5). The
gate reasoning is in §6's "Spawn and attribution". `--mesh` names the mesh. When
it is omitted, the node's sole granted mesh is used, else the home mesh
(`aoide_storage::node_store::resolve_mesh`). The flip is idempotent: `on` on an
already-granted capability and `off` on an already-revoked one both report a
no-op, never an error. An unknown node name or an unknown capability string is
refused, each with a distinct taught error. The capability check runs first.

`aoide node spawn <name> [--yes] -- <text…>` (`docs/architecture/PAIRING.md`;
§6's "Signed wire authentication" has the body-shape and gating reasoning) POSTs
a signed, spawn-shaped `message/send` (`contextId` omitted) to a PAIRED node's
own A2A door. `<text…>` is the prompt the newly spawned session holds as its opening turn until a human approves it. It is never a remote-chosen executable: the NODE's own configured
`aoide.a2a.spawnAgent` is what actually runs. It refuses an unknown or unpaired
(`verified: false`) `name` LOCALLY, with a taught error naming `aoide pair`.
Every OTHER refusal (`grants` lacking `spawn`, an unsigned-but-paired caller,
clock skew) is the remote door's own call. It is surfaced verbatim and never
re-derived here. `--yes` skips only the LOCAL `y`/`N` confirmation (`pair`'s
idiom). It has no bearing on the remote gate, which is the sole security
authority.

### Status

What runs today: the registry, the cache, `aoide/graphSummary`, the CLI commands
(`node list`'s mesh roster included), and the graph fold. The pairing ceremony
is real too: `pubkey`/`verified` on `Node`, `aoide pair`, `pair reject`, `pair
watch`, and the `aoide/pairRequest`, `aoide/pairReveal` and `aoide/pairPoll` A2A
methods (§6's "Pairing wire" subsection), end to end. The per-mesh `grants`,
`node allow`, and the A2A door's spawn gate are real too. A paired node's
`grants` gate the spawn arm, and only when that node resolved via a per-request
ed25519 SIGNATURE (`NodeRung::Signature`). Neither the address rung nor a bare
token match admits spawn. Signed wire authentication is real end to end as well:
outbound signing (`aoide-client::commands::sign_headers_for_node`), inbound
verification with replay and skew guards
(`aoide-server::a2a::verify_signed_request`), and the pinned canonical-string
vectors (§6's "Signed wire authentication"). `node spawn` is the CLI path that
exercises the spawn gate. Every other client-to-node call sends a read or an
Inject, so without it the gate could only be reached by a hand-crafted signed
request.

**Out of scope for v0** (explicitly, not an oversight): WAN, NAT-traversal and
relay reachability for nodes not on the same network; Melete-side consumption (a
polling Rune skill, first-class `graph_view` rendering), which is later,
separately directed work.

---

## 8. Screen capture sidecar + pointer synthesis — **v0**

The `strx screen` family (`pkgs/aoide/crates/screen/src/`) writes a
JSON sidecar (`<capture>.json`, same stem as the image) next to every
`screen shot`/`screen diff` capture. `screen point` has nine commands, six of
which synthesize real pointer input against a native Wayland backend
(`idle`/`save` are read-only queries, `restore` warps via `hyprctl` instead
of synthesizing). This section is the sidecar field contract, the
image↔screen scale contract, and the
`*-*` reason-code vocabulary every `screen` command's structured error draws
from. See `concepts/orchestration/Screen-Control` in the wiki for the
command-by-command usage this contract backs.

### The sidecar — `<capture>.json`

Fields below describe a capture written today, current `schemaVersion`
`"0"`. Reading an older sidecar back is fine — an absent field simply
means it postdates that capture — but this table isn't a version history,
so it doesn't track which field arrived when.

| Field | Type | Present when |
| --- | --- | --- |
| `schemaVersion` | string | always — `"0"` |
| `capturedAt` | string, ISO-8601 UTC | always |
| `origin` | `{x, y}`, logical (Hyprland) px | always — the captured rect's top-left |
| `size` | `{w, h}`, DEVICE px (post-`scale`) | always — what the image file actually contains |
| `scale` | float | always — `1.0` unless `--scale`/`--fit` was given |
| `region` | `{x, y, w, h}`, logical px | always — the exact requested rect verbatim (never recomputed) |
| `format` | string, `"png"` \| `"jpeg"` | always |
| `quality` | integer 0-100 | always (ignored for png) |
| `monitor` | string | only when captured via `--output` |
| `session` | string | only when captured via `--session` |
| `window` | string | only when captured via `--window` or `--session` |
| `class` | string | only when captured via `--window` or `--session` |
| `title` | string | only when captured via `--window` or `--session` |
| `comment` | string | only when `--comment` was given |
| `cursorDrawn` | bool | `Some(true)` only when `--cursor` was given, omitted otherwise — never `Some(false)` |
| `desktop` | `{cursor, clients, layers}` | omitted only when the hyprctl snapshot call itself failed at capture time — a degraded field, never a failed capture |
| `ocr` | object \| null | always present — `null` until `screen ocr` populates `{text, words}` |
| `diff` | object \| null | always present — `null` until `screen diff` writes its result; written into the AFTER-capture's own sidecar only, never the before-capture's |

### The scale contract

`scale` promises **`1.0` always means 1:1** between image pixels and screen
(logical/Hyprland) pixels — grim's own `-s` is forced explicitly on every
capture so a monitor's compositor-level DPI scale can never silently leak
into this field. The two directions: `screen = origin + image_px / scale`
(image → screen, `--from-shot`'s and `screen ocr`'s transform, via
`transform_point`) and `image_px = (screen - origin) * scale` (screen →
image — the same forward relation `expected_image_size` applies to a
region's `w`/`h` extent, applied here to a point). Both round to the
nearest pixel (`f64::round`), never
truncate. `region` exists specifically to prevent a lossy-inverse hazard:
recovering the original capture rect by dividing `size` back through `scale`
can drift by roughly 1px on either axis for about 1-in-`scale` widths/heights,
so `region` records the exact logical rect once, at write time, rather than
ever reconstructing it.

### The `*-*` reason-code vocabulary

Every `screen` command's structured error carries a backend-agnostic
`data.reason`. For most families the caller never learns which underlying
tool (grim, tesseract, the pointer backend) did the work from the code
alone, only from the free-text detail string if it wants to — those three
are interchangeable and stay anonymous by design. `hyprctl-*` is the
deliberate exception: `hyprctl` isn't a swappable backend, it IS the
compositor being queried or dispatched against, so its two reason codes
name it outright.

- **`pointer-*`** — `unavailable`, `failed`, `drift`, `refused`,
  `not-idle`, `out-of-bounds`, `nothing-saved`, `state-corrupt`,
  `save-failed`
- **`sidecar-*`** — `missing`, `corrupt`, `write-failed`
- **`from-shot-*`** — `out-of-bounds`, `bad-scale`
- **`text-*`** — `no-ocr`, `not-found`, `ambiguous`
- **`diff-*`** — `decode-failed`, `size-mismatch`
- **`capture-*`** — `unavailable`, `failed`, `not-found`
- **`ocr-*`** — `unavailable`, `failed`
- **`hyprctl-*`** — `unavailable`, `failed` — `HyprError::reason()`, reached
  through `hypr_error_outcome` at 28 call sites across the `screen` module
- **misc** — `dest-dir-unwritable`, `no-monitors`, `pick-cancelled`,
  `pick-failed`, `session-not-found`, `session-no-window`,
  `session-store-unreadable`, `window-not-found`

`screen send` sits outside this vocabulary rather than in it: its envelope
carries a `data.sidecarStatus` tag (`"ok"` / `"missing"` / `"corrupt"`,
from `SidecarRead::tag()`) alongside the underlying door's whole response
nested at `data.inner` — a failed send's real reason lives at
`data.inner.reason` (e.g. `"unknown-agent"`), not at the envelope's own
top level.

### The pointer backend

`zwlr_virtual_pointer_v1` is spoken natively, in-process, by
`screen::synth` — no shell-out. Every `screen point` command assembles a `Seq`
of motion/button/wheel steps and hands it to one `synthesize()` call, which
opens a Wayland connection, walks the `Seq`, and tears down. A press and its
release always share a SINGLE `synthesize()` call (`drag`'s press-move-release
is one atomic `Seq`, never two calls) — the stuck-button invariant only
tracks held buttons for the duration of one call, so splitting press and
release across two calls would leave a window where a crash or a killed
process abandons a physically-held button. On every exit path out of that
call, success or failure alike, `synthesize()` issues a release for every
held code and flushes with `WouldBlock` retry; a flush that ultimately
fails surfaces as `pointer-failed`.

**Live-proven** against Hyprland (2026-08-17): `create_virtual_pointer`
accepted with `seat = None`; `point move` lands pixel-exact (readback
matched request); a synthesized click focuses the window under it;
double-click delivers as one gesture; one scroll notch is one physical
wheel detent (3 notches moved kitty exactly 15 lines at its
default×5 multiplier — `WHEEL_VALUE = 15.0` is settled); drag's atomic
press-move-release paints a text selection; hover enter/motion reaches
layer surfaces (bar cell repainted its hover state under the pointer);
a post-run pointer sweep left no selection trail, so every release was
delivered. With that proof landed, the `wlrctl` fallback package is
retired from `modules/dendrites/vision.nix` — `screen::point`'s commands
all cross the pointer-synthesis boundary through `screen::synth`
in-process, and nothing else speaks for the pointer.

**Confirmed at the protocol level** the same day, with a `wl_pointer`
event logger (`wev`) as the receiving client — the events an app actually
gets, not pixels inferred from them:

| Command | What the client received |
|---|---|
| `move` | `enter` + a `motion` stream; surface coords matched the requested screen point exactly |
| `click` | `button` press (state 1) then release (state 0) on the right code, same millisecond |
| `click --count 2` | two press/release pairs 60 ms apart — inside any double-click threshold, with distinct `time`s |
| `scroll <n>` | n separate frames, each `axis` ±15.0 + `axis_value120` ±120 — 120 is `wl_pointer`'s own "one full detent", so one notch is exactly one detent |
| `scroll 0 <n>` | `axis: 1 (horizontal)`, same ±120 per notch — horizontal delivery is real; terminals just ignore the axis |
| `drag` | press, 21 interpolated `motion` events, release 240 ms later — a real drag, not a teleport |
| `hover` | `enter`/`motion` into the app, which repaints its hover state (see the `appeared[]` caveat below) |

**The stuck-button recovery is live-verified** (2026-08-17), by
manufacturing the hazard: a throwaway client pressed a button and called
`_exit(0)` still holding it. Findings, all measured:

- **Hyprland does NOT auto-release on client death.** The press stays
  down after the pressing client is gone — the invariant guards a real
  failure, not a theoretical one.
- **A held button holds an implicit grab.** While stuck, every pointer
  event goes to the grab-owning surface no matter where the cursor is
  (motion arrived at surface coords `-900,280`, far outside that
  window), and no other app receives anything. That grab surviving its
  own presser is what makes a stuck button so damaging.
- **One full `strx screen point click <button>` clears it.** Only the
  RELEASE reaches the client: the compositor tracks button state per
  code, so the recovery click's press is absorbed as a duplicate and the
  release matches the held state and ends the grab.
- **The button code must match.** Clicking a different button while one
  is stuck changes nothing (measured: middle-click left a stuck left
  button stuck) — recover the exact code that is held.
- **A force-cleared grab sends no `leave`.** The client is simply cut
  off, still believing the pointer is inside it. Compositor behavior,
  noted so nobody reads a missing `leave` as a failed recovery.

---

## Versioning

- A contract version is a single integer, tracked in this file's section
  heading (`— v0`).
- The note schema version (§1) is stamped on every rice's `theme.json`
  (`schemaVersion`) and in `strx rice lint` output. The stage format version
  is a separate integer: `stage/theme.json` carries it as `schemaVersion`, and
  `aoide schema --json` reports it as `stageNotesVersion`. The two move
  independently.
- Bumping any version requires: (1) update this file, (2) add a playbook
  migration, (3) update the corresponding `checks` so the new contract is
  asserted.

### Release version (distinct from a contract version above)

Aoide itself carries a release version — `pkgs/aoide/Cargo.toml`'s
`[workspace.package].version`, the single source every crate inherits via
`version.workspace = true` and `pkgs/aoide/default.nix` READS with
`builtins.fromTOML` rather than copying (a literal there would drift on the
first bump that forgot it). This is NOT a contract version: bumping it never
implies a §1–§6 contract broke, and a contract bump never requires a release
bump either — they move independently.

- **Prebeta is `0.0.X`.** Every release today is `0.0.X`; `0.1.0` is beta,
  out of scope until the User calls it.
- **The patch number (`X`) bumps by one at the end of each completed major
  phase** — one edit, in the workspace manifest, in that phase's own landing
  commit. Never per commit and never mid-phase.
- **`aoide schema --json`'s `"aoide"` field is the runtime-readable
  version** (`aoide_protocol::registry::AOIDE_VERSION`, itself
  `env!("CARGO_PKG_VERSION")` off the workspace version above) — the doc
  example a few sections up in this file tracks it and must be bumped in
  the same commit as any release bump.

