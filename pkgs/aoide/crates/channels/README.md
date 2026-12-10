# aoide-channels

Aoide's channels: an ordered, append-only stream of messages per channel,
with members, read cursors and pins. A DM is a channel of exactly two
members. This crate is the store and its operations only. It has no socket,
no CLI and no MCP; those are layers that call it.

## Seams

The one public type is `Store`. Its methods are the whole API:

- Channels: `create_channel`, `dm`, `add_member`, `remove_member`,
  `channels`.
- Messages: `post`, `read`, `seen`, `unread`, `wait`, `remove_message`.
- Pins: `pin`, `unpin`, `pins`.

The data types are `Who`, `Kind`, `ChannelInfo`, `Message` and `Error`. Each
derives `Serialize`, so a caller can emit them as JSON without this crate
knowing the wire.

## Composition

Everything lives in one SQLite file, opened with `Store::open` (WAL mode) or
`Store::open_in_memory`. A `Store` holds one connection behind a `Mutex`, and
a `Condvar` that `post` signals after each commit; `wait` blocks on that
condvar. One process owns the file. Cursors, unread counts and mentions are
plain queries over the message, member and mention tables, so no state is
kept outside the file.
