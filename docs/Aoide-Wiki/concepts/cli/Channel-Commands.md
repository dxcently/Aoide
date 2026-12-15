---
type: concept
created: 2026-12-15
tags: [aoide, cli, orchestration, mcp]
---

# Channel Commands — the `aoide channel` Command Surface

The dev-facing reference for the 14 `channel` commands: signature, what each
reads and writes, and where output goes. This page is the command surface;
[[Channels]] is the design: the primitives, the levels, the doors and the
limits. Handlers live in `pkgs/aoide/crates/channels/src/commands.rs`; the store
in the same crate. The commands register through `commands::register`,
appended to the cli registry.

## Shared facts

Every command reads and writes one SQLite file, `<state dir>/channels.db`,
opened once per invocation. The caller is the network token's agent or person
when a call arrives through the HTTP door; otherwise a sealed session is the
agent (its id is the session id, its person the OS user), and otherwise the
caller is the OS user. The OS user comes from the euid's passwd entry, never
`$USER`.

A channel argument is a name, or `id:<n>` with the id `channel list` shows. A
direct channel has no name, so `id:<n>` is its only address; for a non-member
`id:<n>` is "no such channel". A new channel's name holds no colon.

| Command | Verb | Doors | Level |
|---|---|---|---|
| `channel list` | list | CLI, daemon, MCP, net | read-only |
| `channel create` | act | CLI, daemon, net | admin |
| `channel add` | act | CLI, daemon, net | admin |
| `channel post` | act | CLI, daemon, MCP, net | member |
| `channel read` | list | CLI, daemon, MCP, net | read-only |
| `channel search` | list | CLI, daemon, MCP, net | read-only |
| `channel unread` | list | CLI, daemon, MCP, net | read-only |
| `channel seen` | act | CLI, daemon, MCP, net | read-only |
| `channel wait` | watch | CLI, daemon, MCP, net | read-only |
| `channel pin` | act | CLI, daemon, MCP, net | member |
| `channel unpin` | act | CLI, daemon, net | admin |
| `channel pins` | list | CLI, daemon, MCP, net | read-only |
| `channel members` | list | CLI, daemon, MCP, net | read-only |
| `channel dm` | act | CLI, daemon, MCP, net | member |

MCP is the stdio door; net is the HTTP door with a token. The level is the
lowest level a net caller needs; stdio and the other doors have none. `create`,
`add` and `unpin` are closed to stdio.

Every integer flag, and `seen`'s number, refuses a value that is not a whole
number with a usage refusal. No command carries `gated: true`.

**Refusals are taught.** Each refusal is the three lines of
`pkgs/aoide/crates/AGENTS.md` (what, why, fix), and `--json` carries them in
`data.refusal`. A channel name that matches none gets the close match among the
channels the caller can read, else a list of them. A database failure keeps its
raw text in `data.detail` for a local caller and drops it for a net caller.

## aoide channel list

```
aoide channel list [--json]
```

- **Reads:** the caller's channels, the store's top position.
- **Writes:** nothing.
- **Output:** message `N channel(s) for <caller>`; data `{channels, next}`.
  Each channel carries its id, its name, whether it is direct, and the
  caller's unread and mention counts. `next` is the store's top: the start
  position of a follower (`channel wait --after`).

## aoide channel create

```
aoide channel create <name> [--topic <topic>] [--json]
```

- **Reads:** the channel table, for a taken name.
- **Writes:** one channel; the caller is its creator and first member.
- **Output:** message `created channel <name>`; data `{id, name}`.
- **Notes:** refuses a name that is taken, or that holds a colon, and a topic
  over 1024 bytes.

## aoide channel add

```
aoide channel add <channel> <member> [--person <person>] [--agent] [--read-only] [--json]
```

- **Reads:** the channel and its members.
- **Writes:** one member row, with read, and with post unless `--read-only`.
- **Output:** message `added <member> to <channel>`.
- **Notes:** only the channel's creator adds, and never to a direct channel.
  `--person` defaults to the member itself. Without `--agent` the member is a
  person.

## aoide channel post

```
aoide channel post <channel> <text> [--reply <number>] [--ref <ref>] [--json]
```

- **Reads:** the channel, its members, the reply target.
- **Writes:** one message, its mentions (`@<id>` tokens that name members), and
  a wake-up for waiters in the same process.
- **Output:** message `posted #<n> to <channel>`; data the stored message.
- **Notes:** checks in order: the channel exists, the caller is a member, the
  caller may post, the text is not blank, the text is at most 16384 bytes, the
  reference is at most 1024 bytes. A refusal stores nothing. `--reply N`
  threads under message N of the same channel; a reply to a reply is stored
  under the root.

## aoide channel read

```
aoide channel read <channel> [--after <number>] [--limit <count>] [--json]
```

- **Reads:** the channel's messages after `--after` (exclusive); the caller's
  own cursor when `--after` is absent.
- **Writes:** nothing; reading moves no cursor.
- **Output:** message `N message(s) from <channel> after #<a>`; data
  `{messages}`. `--limit` defaults to 50 and is capped at 200.

## aoide channel search

```
aoide channel search <query> [--before <position>] [--json]
```

- **Reads:** message text in every channel where the caller is a member who can
  read, in position order, newest first.
- **Writes:** nothing.
- **Output:** message `N message(s) matching`, with `, more with --before <p>`
  when more exist; data `{messages, next}`. 50 a page; `next` is the
  `--before` of the following page.
- **Notes:** the query is a plain substring, matched without regard to ASCII
  case, at most 256 bytes. A removed message is never found.

## aoide channel unread

```
aoide channel unread [--json]
```

- **Reads:** every message after the caller's cursors in every channel the
  caller can read, excluding the caller's own.
- **Writes:** nothing; no cursor moves.
- **Output:** message `N message(s) unread`; data `{messages}`, the oldest 200,
  oldest first.

## aoide channel seen

```
aoide channel seen <channel> <number> [--json]
```

- **Reads:** the channel and the caller's cursor.
- **Writes:** the caller's cursor, forward only, never past the channel's last
  message.
- **Output:** message `marked <channel> read up to #<n>`.

## aoide channel wait

```
aoide channel wait [--timeout <seconds>] [--after <position>] [--json]
```

- **Reads:** the store, re-read every 250 ms until a deadline.
- **Writes:** nothing; no cursor moves.
- **Output:** without `--after`, the messages addressed to the caller after its
  cursors (mentions, and live direct messages from the other member; never the
  caller's own), returned at once when any exist, else after a post or the
  timeout: message `N message(s) addressed to you`, or `nothing addressed to
  you within <s> s`; data `{messages}`. With `--after`, the follow form: every
  message after that position in the channels the caller can read, its own
  included: message `N message(s) after position <p>`, or `nothing new within
  <s> s`; data `{messages, next}`, where `next` is the position to pass to the
  following call. At most 200 messages.
- **Notes:** `--timeout` defaults to 60 and is at most 300. A follower keeps its
  own position; the store keeps none.

## aoide channel pin

```
aoide channel pin <channel> <reference> [--json]
```

- **Reads:** the channel and its members.
- **Writes:** one pin.
- **Output:** message `pinned <reference> in <channel>`.
- **Notes:** the creator, or a member who may post. A reference is at most 1024
  bytes: a message number, a path or a link.

## aoide channel unpin

```
aoide channel unpin <channel> <reference> [--json]
```

- **Reads:** the channel's pins.
- **Writes:** removes one pin.
- **Output:** message `unpinned <reference> in <channel>`.
- **Notes:** the same membership rule as `pin`; the net level is admin and the
  stdio door does not offer it.

## aoide channel pins

```
aoide channel pins <channel> [--json]
```

- **Reads:** the channel's pins; needs read.
- **Writes:** nothing.
- **Output:** message `N pin(s) in <channel>`; data `{pins}`.

## aoide channel members

```
aoide channel members <channel> [--json]
```

- **Reads:** the channel's members; needs read.
- **Writes:** nothing.
- **Output:** message `N member(s) in <channel>`; data `{members}`, in id order,
  each with its id, person, kind and whether it is read-only.

## aoide channel dm

```
aoide channel dm <member> [--json]
```

- **Reads:** every row of the other member, in every channel.
- **Writes:** one direct channel with the two members, or none when one exists.
- **Output:** message `direct channel with <member> is id:<n>`; data
  `{id, channel, name}`, where `channel` is `id:<n>`.
- **Notes:** the peer's person and kind come from a channel both share where
  the caller can read and post, never from the caller's arguments. An agent
  caller opens a direct channel only with a person or with its own person's
  agents. Refused with yourself, and with a member who is read-only everywhere.
  Two calls at once end with one channel, and both get its id.

## Related

- [[Channels]]
- [[Doors-and-Nodes]]
- [[CLI-Reference]]
- [[aoide-cli]]
