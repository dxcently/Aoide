# Rices Learnings

Cross-cutting observations that apply across rices, not any one rice's
`design/` folder. The agent reads this before every ricing iteration and
appends after declare/reject decisions (the write-back that is the "self" in
Self-Ricing). Sparse today — this is the first entry.

## `default` (retired 2026-08-14) — the Windows-7/Aero aesthetic

The shipped standard rice was originally named `default`, not `sonata`.
Retired outright when `sonata` became the shipped baseline; its files are
git-recoverable (last present at `rices/default/`), not preserved
in the tree.

What it recorded, distilled from its `design/intent.md` Iteration Log:

- **Palette:** Catppuccin Mocha (base16) — chosen for wide ecosystem
  support (Stylix consumes it natively), legible bg/fg contrast, and being
  well-represented in agent training corpora (so an agent composing a new
  rice `--from default` could reason about transpositions by name).
- **Component tier:** left fully null — every surface fell back to the
  palette, a deliberately clean baseline to compose from.
- **Aesthetic:** a Windows-7-sidebar homage — the gadget dock's right-edge
  column of gadgets (TERMINALS/DAG/CLOCK/METERS) in ASCII/box-drawing chrome
  (`╔═[ TITLE ]═╗`, tree-limb rules, `[▓▓▓░░░]` gauges), realized as what
  later became the Gadget-Dock. This is the aesthetic the user declared and
  the agent was meant to inherit across generations.
- **Design grammar:** `default` also owned the cross-cutting Pantheon
  wireframe-depth + glyph grammar (hollow 3D outline stacks, neon leaders, a
  vanishing point) layered over the Aero-glass base — relocated, not
  deleted, to `docs/Aoide-Wiki/references/pantheon/pantheon-grammar.md` as
  historical reference. `sonata` draws its own, deliberately divergent
  grammar instead (`rices/sonata/design/greek-grammar.md`).

Full history — every dated log line, the actual `rice.nix`/`theme.json` — is
in git; `git log --follow -- rices/default/` finds it.

## `cadenza` staged live (2026-09-26)

- **`rice stage <rice>` reads the RUNTIME rices**
  (`$AOIDE_ROOT/rices/<rice>/widgets`), not the checkout. A rice
  written straight into a checkout stages its stale compose scaffold until
  the runtime copy is refreshed from the committed tree. The slot owner map
  (`manifest.json`) comes from `nix eval` of `AOIDE_FLAKE_ROOT`, so it only
  sees committed files.
- **`rice stage <rice>` does not survive a `RICE` toggle.** The bar's RICE
  cell runs `rice mode declarative` then `rice mode stage`, and the latter
  re-stages the rice recorded in `stage/mode.json`, which `rice stage`
  left on the previous rice. Pin with `rice mode stage <rice>` instead.
- **Staging swaps every slot a rice provides at once.** "One surface at a
  time" is a checking order, not a staging order.
- **The preview canvas cannot catch edge clipping.** A pane whose title is
  cut into its top rule at y=0 loses the glyph tops at the window edge; the
  canvas shot looks the same, so it passed review. Give a surface root a
  half-cell top inset.
- **Measured at rest, live:** quickshell 1.4% CPU over 10s and 266 MB RSS
  with tier-0 glow on, under a 99%-busy machine (noisy). Glow stays on.
- **Derived ties are empty on a normal desktop.** Deriving jack links from
  `graph.json` + `sessions.json` `windowAddress` works, but most spawned
  children are windowless subagents, so no edge joins two jacks. The
  switchboard stays bare live until an agent spawns a windowed session on
  another workspace or core publishes `ties`; prove the derivation with
  edges added in the preview root, and say so.
- **A wallpaper is a wallpaper until rice wallpaper slots are hosted.**
  Generate it with a helper in the preview (fixed seed, exact viewport
  size), commit the PNG, and `strx wallpaper set` the runtime rices's copy.
- **An inner glow lit from the resting rule colour is invisible.** At
  0.10 alpha of `dim` on CRT black the edge rose by ~6/255. Light the glow
  from `title` and let alpha, not colour, carry rest vs focus.
- **Staging reaps preview canvases.** `rice mode stage` kills stray
  quickshell processes, so an open preview canvas goes with them. Don't
  restage while anyone is shooting in a canvas.
- **`run/qml/rices/<rice>/` keeps deleted helpers.** The stage sync copies
  and overwrites but never removes, so a helper deleted from the rice stays
  in the generated copy. It's harmless while nothing imports it; don't read
  it as proof the file is still in use.
- **Raw OSC writes race the program on the pty.** Pushing colours by
  writing escapes to `/dev/pts/N` can interleave with the program's own
  output and get eaten. Use the terminal's control socket (`kitty @`)
  instead.
- **Check before toggling a surface to screenshot it.** `aoide:dock` is a
  toggle; firing it to "open" the board closed the one the user already had
  open. Read the state (or ask) first.

## Rice widget costs: Canvas threads and the notifications clock (2026-10-07)

- **Heavy Canvas work never runs on the GUI thread.** A Context2D
  `shadowBlur` of 34 costs 3.9 s per paint at 330x200 and 12 s at the dock's
  562x1043 frame (12 ms with no blur), and a default Canvas paints on the GUI
  thread. Cadenza's Pane glows froze the whole shell for tens of seconds per
  scene build: the bar clock, the notifications sweep, queued shortcuts and the
  `rice stage` reload IPC all waited. `renderStrategy: Canvas.Threaded` gives
  byte-identical pixels; the paint moves to the engine's render thread, so the
  result lands late.
- **A hidden Canvas still paints.** `visible: false` cost the same CPU as a
  visible one: 4.0 s of user time at 330x200 either way. Cadenza's
  `innerGlow: false` therefore instantiates no canvas (a `Loader` with
  `active`), and the property now saves the paint it names.
- **Threaded canvases share one render thread.** Every `Canvas.Threaded` in an
  engine paints on the same thread, one paint at a time, and repeated
  `requestPaint()` calls are not coalesced: ten height changes of one 330x200
  glow queued eleven 4 s paints (the last done 46 s in), and every other
  Threaded canvas, WallpaperPcb's included, waited behind them. A resize also
  repaints a canvas by itself, so the debounce is a single-shot `settle`
  Timer plus `if (settle.running) return` in `onPaint`: the same burst costs
  two paints (the last done 8.6 s in), and the skipped paints leave the last
  texture on screen, stretched. WallpaperPcb takes the same debounce on its worker
  request: three size changes 200 ms apart queued three boards, and the last
  landed 6.7 s after the final size; one request now lands 3.3 s after it.
- **Seconds of JS belong in a WorkerScript, and so does the canvas that
  strokes the result.** WallpaperPcb generated its board in `onPaint`: 3.3 s per
  output. It now answers from `WallpaperPcbWorker.js` with an identical board;
  stroking the board is another ~110-150 ms, so that canvas is Threaded too.
  Measuring only the generator (17 ms) hides that second cost. The worker is
  `.js`, not `.mjs`: a WorkerScript runs an `.mjs` as a strict ES module,
  while `design/trace.test.js` lifts the same block through `new Function`
  (sloppy), so `.js` keeps the test and the shell on the same semantics. A
  WorkerScript prints one `QObject::connect(QJSEngine, QtObject): invalid
  nullptr parameter` warning; it is Qt's own and harmless.
- **A transient toast's clock anchors to its own arrival.** `now + timeoutMs`
  at first sight replays the stored ledger as fresh toasts on every QML
  reload, which is every rice switch that writes bodies. The deadline is
  `Date.parse(receivedAt) + timeoutMs` (first sight only when it does not
  parse), and a record already past it lapses inside `ingest`, because the
  500 ms sweep starts only after something shows. Sonata, fugue (quodlibet
  borrows it) and cadenza carry the same clock. Fixture toasts carry
  `timeoutMs: 0` for the same reason: their dates are fixed and long past.
- **Measure GUI-thread stalls offscreen, with the shell's own binary.**
  quickshell with `QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software`, a
  scratch `XDG_RUNTIME_DIR` and `AOIDE_ROOT`, `WAYLAND_DISPLAY` unset, and a
  10 ms Timer logging every gap over 60 ms. The floor of a bare window is
  15 ms. The gap does not see the render thread: also log `onPainted` per
  canvas (count, and time to the last one), where a queued backlog shows. A
  `PanelWindow` root cannot load there (no layer-shell backend): swap it for
  a `FloatingWindow` in a scratch copy and the clock logic runs
  unchanged. The software backend says nothing about the GPU path, so
  `Canvas.Threaded` on the live shell stays unmeasured until a live pass.
- **A built-in rice's runtime copy is read-only.** `~/.aoide/rices/
  sonata` is seeded from the nix store at 0444/0555. `chmod u+w` the one file
  and write it in place (a temp-and-rename needs the directory); `strx rice
  declare` then carried it into the checkout like any other rice.
- **`strx rice declare` copies; it does not delete.** A file renamed in the
  runtime tree arrives under its new name, and the old name stays in the
  checkout until it is removed there (`WallpaperPcbWorker.mjs` to `.js`).

## Rice widget costs, second pass: the paint in flight (2026-10-07)

- **Correction:** the debounce entry above says the settled burst's last glow
  was done 8.6 s in; its commit measured 8.7 s.
- **A debounce spaces paints; it does not bound the backlog.** `settle` makes
  one request per pause, but a 4 s glow paint outlasts any pause: ten height
  changes 300 ms apart (each pause just over the 250 ms) still queued eleven
  paints, the last done 48.1 s in. The gate is the paint in flight: a flag set
  when a draw starts and cleared in `onPainted`, with `stale` recording a size
  that settles meanwhile and `onPainted` requesting one more paint. The same
  burst draws twice (the last done 8.6 s in), and thirty changes over 9 s
  draw four times. A skipped `onPaint` emits no `painted`, so the flag is
  never cleared by one. Offscreen, software backend.
- **A paint that does not draw leaves the last texture, stretched; a paint
  that draws a stale model draws it at its old coordinates.** WallpaperPcb's
  `settle` repainted the old board on the resized canvas, cropped with a bare
  margin, for the ~3 s the new board took. It now paints only when it posted
  no request or has no board; while a request is out the canvas keeps its
  texture, stretched to the new size, and the arriving board paints. The
  rendered PNG and the board checksums are unchanged at both orientations.
- **A pane built closed must not queue its glow.** The canvas `Loader` keyed
  on `innerGlow` alone, so every pane built closed (the launcher, power and
  board bodies bind `open` to a shown flag) queued its 4 s paint at scene
  build. `innerGlow` now follows a latch the first open sets: closed from
  birth, no paint; opened at 3 s, the glow lands 4 s later; close and reopen
  paint nothing. The trade is a glow that lands late at the first reveal. The
  GPU path stays unmeasured.

## A number inside a fill glyph (barcarolle's battery, 2026-11-03)

- **Draw the number twice, each copy clipped to its side of the fill edge.**
  Ink over the fill and the rice's text colour past it, at the same position,
  with the fill's width a whole number of pixels so the clip edge and the fill
  edge agree. One copy in one colour fails on either the fill or the empty
  case.
- **On a dark case a digit the edge crosses splits in two colours.** It reads
  as a fleck at 1x and a seam at 3x. A light track avoids it with one ink copy;
  the User chose the smoked case for its look, seam and all.
- **Keep the charging mark off the number.** A bolt over the body covers the
  digits. Beside the nub it costs width once, and the cell keeps that width
  unplugged too, so nothing in the tray moves when the charger goes in.
- **Colour by the number shown.** The level colours compare the rounded
  percentage, so a cell that reads 50 is never yellow.

## A tray cell only some machines have (barcarolle's battery, 2026-11-03)

- **Offsets measured on one layout miss a cell that appears on another.**
  `Kit.tray` holds the balloon tails' targets for a bar with no battery, so on
  a laptop they pointed at the battery cell. The bar publishes the battery
  cell's width in `Kit.hub.batteryShift`, and the balloon adds it, re-read on
  its tick.

## Provider icons load on the main thread (barcarolle's icons, 2026-11-03)

- **An `Image` that may show a Quickshell provider URL is synchronous.** The
  providers are `image://icon/`, `image://qspixmap/` and `image://qsimage/`:
  theme icons, the tray's pixmaps, and images such as menu icons.
  Asynchronous, Qt runs the provider on its image reader thread, and all five
  Quickshell crash reports on record, from two machines, happened there: three
  `std::bad_alloc` in `IconImageProvider::requestPixmap` on a laptop after
  sleep or unlock, and two segfaults on a desktop, in the same provider and in
  the tray's `TrayImageHandle::requestPixmap`. The suspected cause is state
  the GUI thread changes: the theme provider reads Qt's theme icon lookup, and
  the pixmap and image providers read Quickshell's map of live image handles,
  which has no lock. The crash was not reproduced. Quickshell's own
  `IconImage` is synchronous by default.
- **`Quickshell.iconPath` returns an `image://icon/` URL, not a file path.**
  Its `check` argument only tests that the theme has the icon, so an app icon
  from `iconPath` is a provider load like a tray icon.
- **Don't make `asynchronous` follow the source.** When `src` changes, the
  `source` and `asynchronous` bindings both re-evaluate, and the load starts
  with whatever `asynchronous` holds then. On Qt 6.11 the binding declared
  first runs first, an order Qt leaves unspecified: with `source` above it,
  `asynchronous: src.indexOf("image://icon/") !== 0` loaded every change from
  an empty source, a file or a pixmap into a theme icon on the reader thread.
- **A synchronous load is paid on the GUI thread.** About a millisecond for
  each 32px SVG file not yet in Qt's pixmap cache on warm runs (measured
  offscreen; a cold first run took about five), and a theme icon adds the
  theme lookup, which was not timed. A long list pays it as new rows come in.
  And `onStatusChanged` runs inside the `source` write: a fallback chain that
  advances there on `Error` re-enters its own binding, so with two failing
  candidates in a row it stops on the second, with a binding-loop warning.

## The staged mark follows the screen (the RICE menu, 2026-11-04)

- **A rice row is marked staged only while the stage shows it.** `answer.rice`
  is what `stage/mode.json` names and `theme.riceName` is what
  `stage/theme.json` shows. They part when the reload that brings the staged
  rice back after a login or a switch fails: the activation has laid the
  declared rice down while `stage/mode.json` still names the staged one. A
  mark that read `answer.rice` alone marked the staged rice, and a marked
  row's click only closes the menu, so the staged rice's own row could not
  even try the stage again (chiyo, 2026-11-03: a leftover user drop-in on
  the reload unit overrode its `STRILLIX_TEMPLATES` with an old template
  tree). Nothing on screen says the reload failed, and a stage that fails
  still fails when its row is clicked.

## A window's workspace is the object, not its id (barcarolle's drawers, 2026-12-01)

- **Match a toplevel to its workspace by the workspace itself.** Hyprland
  0.57 sends an `id` over IPC only for a numbered workspace, and Quickshell
  (9b0f339) gives every other workspace, each special one included, the
  id -1. The bar matched windows to workspaces by id, so every scratchpad
  drawer listed every scratchpad window. Quickshell resolves a toplevel's
  workspace by name to the same object `Hyprland.workspaces` holds, so
  `t.workspace !== w` picks the right one. `w.id < 0` still tells a drawer
  from a numbered row, but every drawer has the same id.

## Dispatch text is a Lua call (barcarolle's drawers and jumps, 2026-12-04)

- **Hand `Hyprland.dispatch` an `hl.dsp` call, never a dispatcher line.**
  Hyprland 0.57 runs the text as `return hl.dispatch(<text>)`, so
  `togglespecialworkspace scratch` or `workspace 4` is a Lua syntax error:
  the click does nothing, and the only trace is Quickshell's warning in the
  journal. The calls the bar and the dock make are
  `hl.dsp.workspace.toggle_special(name)` with the bare name (Hyprland
  adds `special:` itself), `hl.dsp.focus({ monitor = name })` and
  `hl.dsp.focus({ workspace = n })`. A name goes into the text through
  `JSON.stringify`, the quoting nixpkgs' `toLua` gives each string it
  writes into the generated `hyprland.lua`. `ws.activate()` needs none of
  this: Quickshell writes the Lua itself. A window is focused through the
  bridge's `focusWindow`, which checks that the window is still there
  before it dispatches.

## The desktop is desktop.json (the rices' widgets, 2026-12-08)

- **Read the desktop from `desktop.json` and click through the bridge.**
  The 2026-12-01 and 2026-12-04 entries above describe barcarolle while it
  still read Quickshell's `Hyprland` singleton. The rices that show the
  desktop now take its workspaces, windows and monitors from Strillix's
  `$STRILLIX_ROOT/stage/desktop.json`, where a window names its workspace
  by the workspace's `key`, and click through the bridge (`focusWorkspace`,
  `toggleSpecial`, `focusMonitor`), which writes the dispatch Lua itself.
  The `compositor-reads` flake check fails a rice that names the singleton,
  `HyprlandToplevel`, `ToplevelManager` or `hyprctl` outside the two reads
  its scan allows: barcarolle's peek capture handle and its launcher's key
  list.
