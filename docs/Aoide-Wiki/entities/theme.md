---
type: entity
created: 2026-07-26
updated: 2026-08-25
tags: [aoide, theme, theming, base16]
---

# theme — the design tokens, and the engine that stamps them

`theme` is Aoide's **design-token layer**: one name for both the values and
the act of stamping them. The same word names the native engine that
validates, resolves, and emits the tokens. A rice authors `strillix.theme.*`;
the paint lanes read `strillix.theme` and nothing else; the runtime seam is
`stage/theme.json`. Naming rationale lives in [[Lexicon]].

The theme merge (THEME-MERGE.md) ported the standalone Node engine into
native Rust inside `crates/strillix-rice/src/theme/`, taking the name **theme**
across the option namespace, rices data files, and the live stage
contract in one pass (the previous option namespace kept evaluating via a
`mkRenamedOptionModule` alias until Phase 4 closed the transition window).

## The seam between score and performance

theme is where the frozen nix layer and the live desktop meet: values
frozen into the crystal, sounded at runtime. The container stays W3C
design-tokens format; theme is Aoide's name for what fills it.

Every paint lane consumes theme and nothing else. No module reads another
module. The coupling discipline is contractual, not polite.

## Two fan-outs, one source

```
theme (single source)
    ├── stage/theme.json  →  Quickshell + hyprctl + kitty socket  (rehearsal / live)
    └── rice.nix → Stylix   →  every nix-manageable app             (recording / adopted)
```

[[Stylix]] is the baked fan-out. `rice.nix` feeds one base16 scheme into
Stylix (plus fonts, cursor, wallpaper) and Stylix themes every nix-manageable
target — GTK/Qt, terminal, editors, browser, boot. The engine keeps only the
live side.

The `wallpaper` note is the rice's own DEFAULT wallpaper, and the layer that draws
it is the `wallpaper` capability's business rather than this engine's: a host
chooses a PROVIDER (`quickshell`, the shell's own layer, by default; an external
engine's provider otherwise), and the choice reaches the runtime as the word in
`/stage/wallpaper-provider`. The engine's own part is the pick in
`stage/wallpaper.json` (CONTRACTS.md §4) — the user's choice, which carries the rice
it was made for and is painted by whichever provider the host named; an external
one paints it and the shell's layer stands down, the shell's own layer paints it
otherwise. The engine never derives the provider a second way: the stage word is
the answer.

Because both fan-outs derive from the same theme values, staged state and
adopted state cannot diverge. This is the "zero drift" guarantee. Beyond
`rice stage`/`wallpaper set` writing `stage/theme.json` live (while `rice mode
staging` allows it — see [[Self-Ricing#Staging vs Declarative Mode]]), the strillix
lane's `home.activation.strillixSeedStage` reasserts it from the active rice's
committed `rices/<rice>/theme.json` on every activation (see
[[Codebase#Runtime contracts (socket + stage files)]]), through
`lib/theme.nix`'s `stagePatch` — the same `strillix.theme.override` venue
recolour the Stylix/compositor fan-outs apply through `resolve`, with the
host's `strillix.theme.geometry` laid over the document's — so a
freshly booted host carries a correctly recoloured stage twin even before
`rice stage` ever runs. That seed is declared truth: when `stage/mode.json`
names a staged or drafted rice, `strx reload` — run by the lane's
`strillix-rice-reload` unit at every login and after every switch — re-stages it
over the seed. The same script also publishes the DECLARED twin,
`/declared/theme.json` (CONTRACTS.md §4) — those same bytes under their
own name, its `"rice"` field naming the rice the venue declared — and the
venue's own part as data, `/declared/venue.json`: `lib/theme.nix`'s
`venueDelta`, the slots and geometry fields `stagePatch` changes in the
committed document, `{}` with neither (`checks.theme-fanout` guards it beside the other two). The
runtime writers (`rice stage`, `rice mode stage`, `reload`'s staging arm)
derive every rice from the runtime rices, where a rice is edited; for the
declared rice — the twin's `"rice"` field is the whole scope — they lay
`venue.json` over it, so the venue wins on the slots it recolours and the
geometry it sets, and an edit
shows everywhere else, while the recolour law stays in nix. `rice mode
declarative`'s re-pin restores declared truth instead, and reads the twin.
`stage/theme.json` is canonical; the legacy-mirror write and the fallback
reads were dropped when Phase 4 closed the transition window
(THEME-MERGE.md).

## Tier structure

| Tier | Status | Detail |
|---|---|---|
| Palette (base16) | Settled | [[Stylix]] consumes natively; no open questions |
| Semantic tier | Open (v1 design-system work) | Names meanings, survives transposition |
| Component tier | Open (v1 design-system work) | Maps semantics to specific surfaces |
| Geometry tier | Settled, nix + CLI only | `strillix.theme.geometry` — see below |
| Font tier | Settled, nix only | `strillix.theme.fonts` — see below |
| Polarity | Settled, baked only | `strillix.theme.polarity` (beside palette) — see below |

The open schema question is scoped to the semantic and component tiers only.
The palette tier is closed.

## The geometry tier

`strillix.theme.geometry` (`modules/nucleus/options.nix`) carries the
compositor's shape values: `gapsOut`, `gapsIn`, `borderSize`, `rounding`,
`blurEnabled`, `blurSize`, `blurPasses`, plus `terminalOpacity` — the one field
whose fallback owner is the kitty dendrite rather than the compositor. Every
field is `nullOr`, so a rice that sets none of them yields the same
`hyprland.lua` as one that omits the block entirely. The compositor lane
(`modules/dendrites/compositor/hyprland/default.nix`)
reads the tier directly and falls back field-by-field to its own opinionated
defaults (`8`/`6`/`2`/`0`/`true`/`8`/`3`) for anything unset. The tier is
carried through `stage/theme.json` alongside the palette/component values for
`aoide`'s own live-apply seam (below); the staged schema version stays `"0"`,
the same additive-optional posture as the base16 block. `theme lint` checks
exactly one field of it — `terminalOpacity`, which must be a plain number in
[0, 1] or `null`, since it is written into a kitty config line; the rest of the
tier is outside the engine's schema and reaches Hyprland through
`live::geometry_options`, which types each field itself.

Staging applies geometry and the window-border colours to the running
compositor directly: `strx rice stage` first runs `hyprctl reload
config-only`, which puts the host's baked config back, then sets the rice's
options over it in one `hyprctl eval` of `hl.config`, in a fixed order (gaps →
border size → border colours → rounding → blur, then the hyprglass pair,
guarded on the plugin being loaded), setting an option only for a field that
actually resolves — an unset geometry field sets nothing, so a rice with no
opinion shows the host's bake, whatever the previous rice or an out-of-band
tweak left (the bake takes the same two hyprglass keys from the same
`blurEnabled`, so a booted desktop and a staged one agree). `terminalOpacity`,
not a Hyprland option at all, rides
`/stage/terminal-colors.conf` as a `background_opacity` line written only
for a rice that has a value (§4). With none, kitty falls through to
`/declared/terminal-opacity.conf` — the activation seed writes the
DECLARED rice's own line there, host settings included, and deletes the file
when the field is null — and then to kitty.conf's own `background_opacity`,
the host's bake (0.86 on the kitty dendrite). The dendrite includes the
declared fragment first and the stage file last, so a host that has never
staged anything opens its terminal at the rice's opacity and a live stage
with an opinion overrides it. Open windows follow by `kitty @ --to
unix:<sock> load-config` per `kitty-<pid>` socket: kitty re-reads kitty.conf
and its includes, so an open window ends where a new one opens, and its font
zoom resets. The `hyprctl` call is a no-op off
Hyprland (guarded on `HYPRLAND_INSTANCE_SIGNATURE`) and never fails the
staging outcome. The reload is the reset: it re-reads the baked
`hyprland.lua` from disk, discarding whatever else the compositor was
carrying live, so a staged rice is the host's bake plus what the rice says.

## The font tier

`strillix.theme.fonts` (`modules/nucleus/options.nix`) carries the face a rice
wears, keyed by [[Stylix]] font role: `fonts.monospace = { package, name } |
null` — the terminal, where agents live, and the one role a rice uses today.
The role's shape is Stylix's own, so the lane passes the value through
untranslated; `package` is a literal nix value, the `wallpaper` note's
precedent. The remaining roles (`sansSerif`, `serif`, `emoji`, `sizes`) stay
the lane's, and `null` means "the lane's own face" — Linux Libertine Mono O —
so a rice that sets no face bakes the theme it baked before.

This tier is BAKED ONLY, the wallpaper note's posture rather than geometry's: it
has no `stage/theme.json` twin and no engine schema entry, because nothing at
runtime reads a face and a terminal cannot be re-faced mid-session — and no
`rice lint` rule makes that so. The theme schema closes `palette`, `base16`,
each component group and each widget record, but it never walks a document's
top-level keys, so a stray `fonts` key in a rice's `theme.json` passes lint
and rides the activation seed into the stage file unread; the tier lives in
`rice.nix` alone by convention. A face change lands on the user-gated rebuild,
and staging another rice does not re-face the terminal. A live face would be a
new emitter (OSC 50 against the terminal), not a change to this tier.

`cadenza` sets it to a CRT console face — its terminal is the key's own
voice, not the desktop's default serif. Widget faces are the rice's own
business (`rices/<rice>/widgets/Kit.js`) and do not move with this
tier.

## Polarity — the register, beside the palette

`strillix.theme.polarity` (`modules/nucleus/options.nix`) is one scalar beside
`palette`: `"light"` or `"dark"` (option default `"light"`, so a rice that says
nothing keeps the ground it always had). A palette brings its polarity — the
register its base16 ramp reads as — and the stylix lane hands it straight to
`stylix.polarity`, which themes every Stylix-managed target from it
([[Stylix]]). It is the one theme field outside the colour tiers that is a
VALIDATED key: a document carrying it must spell one of the two, and `rice
lint` refuses anything else by name — a misspelling, a number, a `{ $value }`
note object — where the font tier's fields are a convention the lint does not
enforce.

It is BAKED, not staged. No emitter carries it: `theme resolve` and every
`emit stage`/`hyprctl`/`osc`/`file`/`kitty`/`hyprlock` are byte-identical with and
without it (the `theme_goldens` polarity fixture pins that), and `rice stage` applies
nothing for it, because GTK/Qt and every Stylix target read the register when
their theme is built. A polarity change lands on the user-gated rebuild, like a
face change. A rice nevertheless declares it in both halves —
`strillix.theme.polarity` in `rice.nix` (the option the lane reads) and the same
value in its `theme.json` beside `palette`, which the activation seed carries
into `stage/theme.json` as data nothing reads today.

## Prior art — the Node engine that was folded in

The engine began as a standalone Node package wrapping
Style Dictionary. The theme merge ported
it into `crates/strillix-rice/src/theme/` as native Rust and deleted the package —
no new crate, no Node toolchain. What moved, in place:

- `schema.rs` — the authoritative v0 schema validator (ported from
  `schema.js`, exact error strings preserved).
- `resolve.rs` — the flat resolver: single-level `{group.key}` alias deref
  (cycle-guarded, replacing Style Dictionary's `exportPlatform`) + the
  component `null → palette` fallback.
- `emit/{stage,hyprctl,osc,file,kitty,hyprlock}.rs` — six pure emitters behind one
  `Emitter` trait + registry; a new backend is one file + one registry line.
  `file` (arbitrary config-file template, `{{palette.bg}}` placeholders) is
  the generalization proof; `gtk`/`gsettings` host-mutating apply stays
  deferred to the `management` seam.

The resolver is the same fallback the nix paint lanes apply independently for the
baked side ([[Stylix]], compositor) — identical rules, so both fan-outs agree
and staged and adopted state cannot diverge. Pure emit vs. host apply stays
split: the emitters only produce bytes; `live::apply_live` /
`shellbridge::atomic_write` are the effectful half.

## Commands

The engine's surface is the `strx theme` command group, native inside the
CLI's `Invocation`/`Outcome` shell:

- **`strx theme lint [<rice>|<path>]`** — validate a theme file
  against the authoritative v0 schema. The nix option type in
  `modules/nucleus/options.nix` is a permissive gate; *this* is the real
  validator. It enforces the closed palette tier
  (`bg/fg/accent/urgent`, unknown keys rejected) and the optional component
  tier (`bar.*` / `notif.*` / `window.*`, each field `nullOr` hex), accepting
  both bare hex strings and W3C `{ $value, $type }` token objects, and treating
  `{group.name}` alias references as valid pending resolution. Beyond the
  colour tiers it validates the two top-level fields that are not groups:
  `polarity` — exactly `"light"` or `"dark"` when present, `null`/absent for
  "no opinion" — and `geometry.terminalOpacity` (a plain number in [0, 1] or
  null). `strx rice
  lint` runs this engine natively — no binary locate, no shell-out.
- **`strx theme resolve [<rice>|<path>]`** — print the fully-resolved,
  flattened theme set.
- **`strx theme emit <target> [<rice>|<path>]`** — run one of the six
  emitters (`stage` · `hyprctl` · `osc` · `file` · `kitty` · `hyprlock`);
  `--out PATH` writes atomically, `--template` supplies the file backend's
  template, `--rice-dir DIR` the folder the hyprlock backend searches for the
  rice's lock picture.

No argument defaults to the staged theme. Exit codes align with the CLI
convention: `0` ok · `2` usage · `1` error. [[Rice-and-Theme]] carries each
command's full I/O — reads, writes, output shape. The three commands ship inside
[[strillix]], the paint binary that hosts every command this page's engine
backs.

## The emitters

All six consume the *same* fully-resolved theme set (from `resolve.rs`), so
the live targets can never disagree:

1. **`stage`** → `/stage/theme.json` for [[Quickshell]]. With `--out PATH` it
   writes atomically (write to a temp file in the same dir, then rename over the
   target) so a Quickshell hot-reload never reads a torn file (the `CONTRACTS.md`
   §4 discipline). Component fallbacks are already applied, so the stage file
   carries concrete colours — Quickshell never reads `null`.
2. **`hyprctl`** → one shell-ready `hyprctl eval` line that sets the window
   border colours through `hl.config` (`general.col.active_border` /
   `general.col.inactive_border`), each as the Lua string `"rgb(rrggbb)"`.
3. **`osc`** → terminal OSC colour sequences (OSC 10/11/12 for fg/bg/cursor plus
   OSC 4 palette slots), mapping the v0 palette onto conventional ANSI slots.
4. **`file`** → a caller-supplied template rendered through
   `{{group.key}}` placeholders (e.g. `{{palette.bg}}`, `{{window.border}}`);
   an unknown placeholder is a structured error, never a panic.
5. **`kitty`** → `/stage/terminal-colors.conf`, kitty's own colour syntax:
   the tinted-kitty base16 template Stylix bakes, key for key. A note with no
   base16 tier gets the scheme the stylix lane synthesises from its palette,
   so every slot is written either way (CONTRACTS.md §4).
6. **`hyprlock`** → `/stage/hyprlock.conf`, the lock screen's dress as
   hyprlang variables. Only a rice that ships a `lockscreen.<ext>` writes any:
   ten variables, its picture and ground (`palette.bg`), the password field's
   colours (`window.border`, `notif.bg`, `notif.fg`, `palette.accent`,
   `notif.urgent`) and the field's and the account name's positions. A rice
   with none writes comments alone and the venue's own look stands. A file of
   variables can never add a widget or an `onclick`, which is what keeps the
   lock from failing open (CONTRACTS.md §4).

## The theme schema v0

The schema (`theme/schema.rs`, `SCHEMA_VERSION = "0"`) sits inside the W3C
design-tokens container: palette is base16-closed; the component tier is the
`bar/notif/window` groups with the fallback map declared in one place
(`COMPONENT_FALLBACK`) and shared by the resolver and validator. The engine
smoke-tests all four operations (`lint`, `resolve`, `emit stage`, `emit
hyprctl`, `emit osc`) against a v0 fixture in the crate tests.

The provisional v0 stands until the design-system v1 lands: palette (`bg`,
`fg`, `accent`, `urgent`) plus component overrides (`bar.*`, `notif.*`,
`window.*`). The update playbook migrates rices modules from v0 to v1 when
v1 supersedes. The namespace and file name are `theme`; the shape is v1
unchanged.

## Stylix overlap resolution

The [[Quickshell]] lane declares the surfaces it owns; [[Stylix]] disables
derivation for those surfaces from that declaration. The flake's `checks`
assert that no surface has two owners. They fail eval if any module reads
`rice/` runtime paths at build time — `stage/` can never become load-bearing
for the nix build.

## Related

- [[Self-Ricing]]
- [[Rice-Vocabulary]]
- [[Snowflake-Anatomy]]
- [[aoide-cli]]
- [[Quickshell]]
- [[Stylix]]
- [[Codebase]]
