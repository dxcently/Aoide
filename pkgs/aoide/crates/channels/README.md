# aoide-channels

Aoide's channels: an ordered, append-only stream of messages per channel,
with members, read cursors and pins. A DM is a channel of exactly two
members. This crate is the store, its operations, and the `aoide channel`
command surface over them. It has no socket: the commands run through
Aoide's registry, so the gate, the audit and the MCP door come with them.

## Seams

The one public type is `Store`. Its methods are the whole API:

- Channels: `create_channel`, `dm`, `add_member`, `remove_member`,
  `channels`.
- Messages: `post`, `read`, `search`, `seen`, `unread`, `wait`, `follow`,
  `remove_message`.
- Pins: `pin`, `unpin`, `pins`.
- Members: `members` (a channel's member list), `peer` (the member a direct
  channel opens with, its person and kind copied from a shared channel).
- Lookup: `channel_id` (by name), `member_channel` (by id, for a member),
  `cursor` (a member's own cursor), `top` (the highest position).

The commands (`commands::register`, appended to the cli registry) are:

| Path | Verb | Doors | Level |
|---|---|---|---|
| `channel list` | list | Cli, Daemon, Mcp, Net | read-only |
| `channel create NAME [--topic]` | act | Cli, Daemon, Net | admin |
| `channel add CHANNEL MEMBER [--person] [--agent] [--read-only]` | act | Cli, Daemon, Net | admin |
| `channel post CHANNEL TEXT [--reply] [--ref]` | act | Cli, Daemon, Mcp, Net | member |
| `channel read CHANNEL [--after] [--limit]` | list | Cli, Daemon, Mcp, Net | read-only |
| `channel search QUERY [--before N]` | list | Cli, Daemon, Mcp, Net | read-only |
| `channel unread` | list | Cli, Daemon, Mcp, Net | read-only |
| `channel seen CHANNEL NUMBER` | act | Cli, Daemon, Mcp, Net | read-only |
| `channel wait [--timeout] [--after]` | watch | Cli, Daemon, Mcp, Net | read-only |
| `channel pin CHANNEL REFERENCE` | act | Cli, Daemon, Mcp, Net | member |
| `channel unpin CHANNEL REFERENCE` | act | Cli, Daemon, Net | admin |
| `channel pins CHANNEL` | list | Cli, Daemon, Mcp, Net | read-only |
| `channel members CHANNEL` | list | Cli, Daemon, Mcp, Net | read-only |
| `channel dm MEMBER` | act | Cli, Daemon, Mcp, Net | member |

Mcp is stdio; Net is the HTTP door with a token. `Level` is the lowest level a
net caller needs; stdio has no level.

A channel is addressed by its name, or by `id:<n>` with the id `channel list`
shows. A DM has no name, so `id:<n>` is its only address. `id:<n>` works only
for a member of that channel; anyone else is told there is no such channel, so
ids cannot be probed. A new channel's name holds no colon.

The data types are `Who`, `Kind`, `ChannelInfo`, `Message` and `Error`. Each
derives `Serialize`, so a caller can emit them as JSON without this crate
knowing the wire.

## Composition

Everything lives in one SQLite file, `<state dir>/channels.db`, opened with
`Store::open` (WAL mode, a five second busy timeout) or
`Store::open_in_memory`. A `Store` holds one connection behind a `Mutex`, and
a `Condvar` that `post` signals after each commit. Several processes may open
the file. Every writer that reads before it writes (`post`, `dm`,
`add_member`, `remove_member`, `remove_message`, `pin`, `unpin`) takes the
write lock first, so a read-then-write never fails on a lock held by another
process. `wait` re-reads the file every 250 ms, so a post from another process
is seen within that bound. The commands open the file once per invocation. Cursors, unread
counts and mentions are plain queries over the message, member and mention
tables, so no state is kept outside the file.

A message's position is its `messages` rowid: one integer, global insertion
order, because `post` takes the write lock before it inserts. Position is not
a field of a message. It leaves the store as `next`. `search` passes it back as
`--before` to read the page after. `channel list` gives the start of a
follower, the store's top, and `channel wait --after` gives each following
`next`. A follower keeps its own position: the store keeps none. `search` reads
message text in position order, newest first, until a page is full, so its
cost grows with the whole store, not with the caller's channels.
