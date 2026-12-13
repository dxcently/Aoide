# AGENTS.md: aoide-channels

Invariants an agent must hold while editing this crate. Each one has a test in
`tests/rules.rs`, named with its rule number.

1. Message numbers start at 1 per channel and rise by one. A removal never
   shifts them.
2. `post` checks, in order: the channel exists, the author is a member
   (`NotMember`), the author has post (`CannotPost`), the text is not empty
   after trim (`Empty`), the text is at most 16384 bytes (`TooLong`), and the
   reference, when given, is at most 1024 bytes (`TooLong`). `pin` checks its
   reference's length the same way, before anything else. `create_channel`
   refuses a topic over 1024 bytes (`TooLong`). A refusal stores nothing. The
   stored `person` is the one on the author's members row.
3. A mention is an `@<id>` token, with `<id>` made of ASCII letters, digits,
   `-` and `_`. Only ids that are members of the channel count. Each id is
   stored once, in order of first appearance.
4. `reply_to` names a message in the same channel (`NoMessage` otherwise). A
   reply to a reply stores the root, so threads are one level deep.
5. `read` and `pins` need read: a non-member gets `NotMember`, a member
   without read gets `CannotRead`. `after` is exclusive. `limit` is capped at
   200.
6. A cursor starts at 0 on join. `seen` only moves it forward, and never past
   the channel's last message. `seen` needs read.
7. `ChannelInfo.unread` counts messages after the cursor that the member did
   not write. `mentions` counts those that name the member. In a DM, every
   live message from the other member is a mention. A DM is named by the other
   member's id.
8. `unread` spans every channel the member can read, oldest first, and answers
   at most 200 of them: the oldest. It moves no cursor.
9. `wait` returns at once the messages addressed to the member after its
   cursors: mentions, plus live DM messages from the other member. The
   member's own messages never count. If there are none, it blocks until a
   post or the timeout. It returns an empty Vec at the deadline. It moves no
   cursor. A wakeup that finds nothing addressed to the member loops until the
   deadline. It answers at most 200, the oldest. `wait --after` selects the
   follow mode of rule 17 and leaves this rule as it is.
10. `remove_message` is for the author or the channel's creator only. The row
    stays with empty text and `removed = true`. Its mentions are deleted, so a
    removed message never counts as a mention. It still counts as unread.
11. `add_member`, `remove_member`: creator only, and refused for a DM. `pin`
    and `unpin`: the creator, or a member with post. Channel names are unique,
    and a name holds no colon. A DM has no stored name. `dm(a, a)` is refused. Rule 15 has the rest of the
    DM rules.
12. Timestamps are unix milliseconds from `SystemTime`. The `wait` deadline
    uses `Instant`, which is monotonic, so a clock change cannot cut the wait
    short.
13. A channel is addressed by its name, or by `id:<n>` with `n` one or more
    ASCII digits. The same rule holds for a DM and a named channel:
    - `id:<n>` addresses the channel with id `n` for a member of it
      (`member_channel`). For a non-member, or an absent id, it is `NoChannel`,
      never `NotMember`, so ids cannot be probed.
    - `id:` followed by anything else (a sign, a space, nothing, an overflow)
      is a name, looked up as one.
    - `create_channel` refuses a name with a colon (`BadName`). A stored name
      with a colon still resolves by name. A stored name of the exact form
      `id:<digits>` is shadowed by the id, and stays reachable as
      `id:<its own id>`.

    The command half (the parse, and the refusal texts) is tested in the
    `commands` module.
14. `members` needs read, as `read` and `pins` do: a non-member gets
    `NotMember`, a member without read gets `CannotRead`. It lists every
    member in id order, each with its person, its kind and `read_only`, which
    is true when the member has no post.
15. `dm` takes its peer from `peer`, never from the caller's arguments. `peer`
    reads every row of the other member, in every channel. The person and kind
    are copied from a channel that both members share, where the caller can
    read AND post; an agent row is preferred. Only the exact kind `person` is a
    person, and any other kind is an agent. An agent caller is refused
    (`NotAllowed`) when any row of the other member is an agent of another
    person. A member who is read-only everywhere opens no direct channel
    (`NoMember`). No direct channel with yourself (`NotAllowed`). `dm` checks
    only that the two differ. `dm` takes the write lock before it looks, so two
    calls at once end with one channel and both get its id.

16. `search` finds messages whose text holds the query as a plain substring,
    matched without regard to ASCII case (SQLite `LIKE`). The query's `\`,
    `%` and `_` are escaped and the pattern is bound as a parameter, so they
    match themselves. Only messages in channels where the caller is a member
    with read are searched, and a removed message is never found. Results are
    newest first, 50 a page. `next` is the position of the last message of a
    full page when more exist, else none. A page takes `before`, the position
    to read below.
17. A message's position is its `messages.rowid`. No message row is ever
    deleted while position is the rowid: a removal blanks the row (rule 10).
    Nothing runs `VACUUM`, which may renumber rowids of a table without an
    integer primary key.
    - `follow` (`wait --after`) returns every message after a position `after`
      in the channels the member can read, its own included, oldest first, at
      most 200. A removed message is returned with its blanked text, as rule 10
      keeps it. `next` is the position of the last message returned, or, when
      nothing came back, the position the pass reached: the store's top, or
      `after` when that is above the top. A negative `after` reads as 0.
    - A pass takes the top, then reads only the messages at or below it. A pass
      that returns nothing moves its floor to the top, so the next pass never
      rescans what it ruled out. The floor never goes back, so no readable
      message between `after` and `next` is skipped.
    - `top` is the highest position: 0 for an empty store. `channel list`
      carries it as `next`, the start of a follower.

Dependencies: `rusqlite` and `serde` for the store; `aoide-protocol`,
`aoide-storage` and `serde_json` for the `commands` module, which is the only
code that reads them. Add nothing else.

Caller rule (`commands.rs`): the caller is `caller()`. A network caller
(`aoide_protocol::caller::net_caller`, set by the MCP HTTP door for one call)
comes first: an agent token is that agent acting for its person, and a person
token is that person. Otherwise a sealed session is the agent, with the session
id, and the caller is the OS user. The OS user comes from the euid's passwd
entry, never `$USER`. Handlers take their caller from `caller()` and only the
pure functions below them see a `Who`, so tests inject one.

Every integer flag, and `seen`'s number, is read by `int_flag` or `whole`: a
value that is not a whole number is a usage refusal, never silently absent.

Only `seen` moves a cursor. `read`, `unread`, `wait`, `follow` and `pins` move
none, and `read` with no `--after` starts from the caller's cursor, not from 0.
A follower's position is its own: the store keeps none.

The doors table in the `commands` module is the authority for who may call
what. A command is open to stdio (Mcp) and to the net door (Net) only where its
`doors` say so, and its `level` is the lowest level a net caller needs. Create,
add and unpin are admin and closed to stdio.

`wait` and `follow` sleep at most 250 ms per slice and re-read the file, so a
post from another process ends the wait within that bound.

Extension points: a new operation is a method on `Store` plus a rule here and
a test in `tests/rules.rs`. A change to the schema in `SCHEMA` needs a note in
the commit message, because existing files will not migrate by themselves.
