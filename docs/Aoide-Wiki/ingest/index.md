---
type: index
updated: 2026-09-27
---

# Aoide — Index

## Concepts

- [[Full-Architecture]] — the whole-body map: how the subsystems wire together, their inputs/outputs, where each lives in the tree, and system status
- [[Plugin-Architecture]] — the design philosophy behind every contract: capabilities enter by existing at a conventional path; bridges first, QML second
- [[Codebase]] — repo composition: flake outputs, `lib/` walker + overlay, option contract, systemd map, socket/stage contracts, build-and-verify, real vs stubbed
- [[Widget-Maker]] — why Aoide is a declarative widget maker: the coding agent writes new integrations as nix + QML + adapter; the make-a-widget loop
- [[Widget-Bridge-Contract]] — widgets as pure views of the bridge: the `sessions.json` field contract, the hook→state machine, and the rules a widget obeys
- [[Feature-Set]] — what ships in the box (Melete + Mneme integrated) and the exemplar features: messaging bridge, fleet management, scheduled-jobs widget
- [[Terminal-Commander]] — the agent-session terminal widget: tracks which window runs which agent, jumps by click or keybind
- [[Session-Graph]] — the project/session DAG: nodes, anchors, spawned edges, the `aoide graph` commands, the graph.json contracts, and today's render paths
- [[Gadget-Dock]] — the rice's `dock.qml` left-edge dock: hot-edge hover, SUPER+G, four core gadgets plus an opt-in Usage stele, theme-only colour
- [[Widget-Preview]] — `strx preview`: the isolated design canvas for a song widget — any size, anchor, viewport and fixture, a stub bridge, never the live desktop
- [[Lexicon]] — the whole vocabulary: the three Muses, the frozen/performed split, the machinery words, and why each word family was chosen
- [[Snowflake-Anatomy]] — the flake's structural layers (nucleus / dendrites / aggregations / overrides) and how the catalogue registers modules
- [[Clone-and-Run]] — installing Aoide: the `aoide`/`aoided` binaries by cargo (no nix), then clone + `aoide onboard`; the shared-history model for upstream updates and optional contributions
- [[Self-Ricing]] — the rice lifecycle (compose → stage → lint → draft → declare), the rices write-back, and the three-way `rice mode` gate
- [[Rice-Anatomy]] — what every `rices/` folder and `stage/` file under `$STRILLIX_ROOT` is for, committed score vs gitignored runtime, who writes each, and the stage files
- [[Agent-Interface]] — the `aoide` command surface, MCP as a generated façade, the guide tiers, and per-command ergonomics
- [[A2A-Door]] — the bidirectional Agent2Agent door: `a2a serve` agent, the `node` group as the outbound client, concept mapping, rebuild-time admission, pairing-gated spawn with signed requests
- [[Node-Federation]] — folding another instance's session graph in as a subtree: `state/nodes.json`, the node-cache TTL, the `node` CLI group; direct dial by default
- [[Pairing-Ceremony|Pairing Ceremony]] — the one verification between two instances: commit-then-reveal over the A2A door, a locally-derived SAS both humans confirm, the three-command `aoide pair` family, the gate-classed events feed
- [[Node-Transport|Node Transport]] — reaching a loopback-bound door from another box: the `Node.via` marker, dial resolution through a session-scoped ssh tunnel, signed Inject verdicts (held at the door)
- [[Secrets-Broker]] — the `aoide secrets` door: socket-only broker, TOTP-gated parked resolves, `secrets watch`/`--popup`, age default backend
- [[Desktop-Architecture]] — how aoided, shellbridge, Quickshell, and the compositor compose into the live desktop; each component's responsibility
- [[Content-Pipeline]] — the pipeline stages (discover → propose → approve → ingest → lint → query), the approve gate, Mneme integration
- [[Governance]] — who may trigger a rebuild, where the audit log lives, and mutation policy by radial distance from the nucleus
- [[Rebuild-Gate]] — propose-then-human-`switch` by default; the opt-in passwordless-narrow `aoide.rebuild` polkit capability and why it beats a sudo password
- [[Wiki-Protocol]] — the Mneme/Melete-owned protocol giving each project a standalone wiki in one shared shape; mint and convert
- [[Ricing-Protocol|Ricing Protocol]] — the creation/application split (deriving base16 vs Stylix fan-out), the light/dark vision-check, per-song design memory
- [[Conductor-Channel|Conductor Channel]] — commanding a wrapped agent session: PTY control socket, the gated `send` injection door, parent-autogate
- [[Loop-Protocol|Loop Protocol]] — harness-agnostic multi-role agent loops: per-role fresh contexts, the R1/R2 degradation ladder, review integrity
- [[Conductor-3D-DAG|Conductor 3D DAG]] — the ratatui 3D-wireframe DAG view for `aoide conductor`. Status: specified, not implemented
- [[Package-Layout]] — the landed pi-style single-charter crate split of `pkgs/aoide`, the per-crate charters, and the two-binary split (`aoide`/`aoided` vs `strillix`)
- [[Agent-Hooking]] — how any harness registers on the conductor: hook payloads through the `AgentProfile` seam, the `session` commands, the conduct wrapper
- [[Conductor-TUI]] — the `aoide conductor` interactive terminal frontend: ten panels, keys, what each dispatches
- [[Channels]] — the channel server: the store's primitives, the three token levels and how an agent's is the lowest of its grant, its person's ceiling and clearance, the HTTP door, the limits, the page, the residuals
- [[Channel-Commands]] — the `aoide channel` commands: signature, reads, writes and output of the 14 commands, with the doors and the level of each
- [[Secrets-Commands]] — the `aoide secrets` credential door's commands: direct-home admin, over-the-socket operator, and the daemon itself
- [[Controls]] — the day-to-day surface: rebuild aliases, compositor keybinds, the bar's click/scroll/hover interactions, shell aliases
- [[Rice-Vocabulary]] — the naming thesis: architecture is frozen music, and each rice term maps to a literal path in the performed half
- [[Managed-Task-Wrapper]] — a tracked subagent run: `aoide conduct --task <slug>` and its detached twin `spawn --task`, with the roster entry, the inbox and the reported end
- [[Content-and-Hooks]] — the `content` group, `notifications push` and `hooks install`: per-command signature, reads, writes and output
- [[Doors-and-Nodes]] — the MCP doors, the `daemon`/`events tail`/`adapter melete` skeleton, the `node` federation commands and `strx shellbridge`: per-command reference
- [[Graph-and-Conduct]] — the bare `graph` render, `graph link`, the `session`/`project` families and `send`/`spawn`/`resurrect`/`conduct`: per-command reference
- [[Meta-and-Upkeep]] — the meta commands (`guide`, `schema`), the stubs (`make`, `update`) and the upkeep commands: per-command reference
- [[Rice-and-Theme]] — the `rice`, `wallpaper` and `theme` command groups of `strillix`: per-command reference
- [[Screen-Commands]] — the `screen` command group: query, capture, OCR, point, diff and send: per-command reference
- [[Apps-Commands]] — the `strx apps` group: installed desktop apps with their icons resolved to files, and `/stage/apps.json` for the launcher
- [[Clipboard-Commands]] — the `strx clipboard` group: remove one clipboard-history entry by id, or all of them
- [[Screen-Control]] — `strx screen`, Strillix's computer-use surface: look, ground, act, verify — fourteen commands behind one CLI group

## Entities

- [[aoide-cli]] — the `aoide` binary: the self-registering command registry behind `dispatch()`/`schema --json`/MCP, exit codes 0/1/2/64, and the `aoided` daemon
- [[strillix]] — the Strillix paint binary: its own registry, its own schema, the nix boundary core never crosses
- [[theme]] — the theme schema and tiers, the two-fan-out (stage/theme.json + Stylix), the native `strx theme` engine and its four emitters
- [[aoided]] — the orchestrator daemon: event stream, policy, lint, audit log, gated rebuild; per-agent adapters; the notification-text security boundary
- [[shellbridge]] — daemon↔desktop: JSON state files out, socket commands in, Hyprland IPC; the stage files and the `AOIDE_STAGE_DIR` seam
- [[Quickshell]] — the QML shell surfaces (nine declared, five live), theme hot-reload, the rice's `dock.qml` dock, and the QML deploy path
- [[Hyprland]] — the compositor's role: Aoide's only multiplexer, live hyprctl rendering, shellbridge IPC consumer
- [[skwd-wall]] — the external wallpaper engine that paints a user's picks on its own layer-shell surfaces, and how it sits beside a rice's own wallpaper
- [[Stylix]] — base16 whole-system theming; surface ownership between Stylix and Quickshell; GTK/Qt preview limitations
- [[dxflake]] — the dendritic auto-discovery walker (listFilesRecursive, `/_` shelving), flags-only hosts; Aoide's adoption target
- [[Melete]] — the integrated coding harness: daemon + MCP surface, coding dispatch, shell/fleet, skills; Aoide's widget-making engine
- [[Mneme]] — the integrated knowledge server: the vault API behind the content pipeline and the wiki protocol

## References

- [[references/mneme-shared-memory-and-aoide|Shared Mneme memory and Aoide integration]] — proposal for an authoritative knowledge store, replica vaults, distinct agent profiles and memories, selected skills, and task-specific context
- [[references/AOIDE-HANDOFF|AOIDE-HANDOFF]] — the original design contract: what Aoide is (the primary source for this wiki)
- [[references/Glass-Stretch-on-a-Rotated-Monitor|Glass-Stretch-on-a-Rotated-Monitor]] — why three layer surfaces smeared on the portrait monitor: the hyprglass layer-mask frame mismatch, the two wrong diagnoses, and why a rebuild alone does not load the fix
- [[DEV]] — the development agent’s operating manual, a self-contained set under `protocol/dev/`: preferences and prime loop, then what to build ([[PRINCIPLES]]), tiers and routing ([[ORCHESTRATION]]), repo and commits ([[CRAFT]]), gates and proofs ([[VERIFICATION]])
- [[CLI-Reference]] — the per-command dev reference: signature, files read/written, output targets; hub page plus eleven group pages
