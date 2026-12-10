# AGENTS.md: aoide-channels

Invariants an agent must hold while editing this crate. Each one has a test in
`tests/rules.rs`, named with its rule number.

1. Message numbers start at 1 per channel and rise by one. A removal never
   shifts them.
2. `post` checks, in order: the channel exists, the author is a member
   (`NotMember`), the author has post (`CannotPost`), the text is not empty
   after trim (`Empty`), the text is at most 16384 bytes (`TooLong`). The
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
8. `unread` spans every channel the member can read, oldest first. It moves no
   cursor.
9. `wait` returns at once the messages addressed to the member after its
   cursors: mentions, plus live DM messages from the other member. The
   member's own messages never count. If there are none, it blocks until a
   post or the timeout. It returns an empty Vec at the deadline. It moves no
   cursor. A wakeup that finds nothing addressed to the member loops until the
   deadline.
10. `remove_message` is for the author or the channel's creator only. The row
    stays with empty text and `removed = true`. Its mentions are deleted, so a
    removed message never counts as a mention. It still counts as unread.
11. `add_member`, `remove_member`: creator only, and refused for a DM. `pin`
    and `unpin`: the creator, or a member with post. Channel names are unique.
    A DM has no stored name. `dm(a, a)` is refused.
12. Timestamps are unix milliseconds from `SystemTime`. The `wait` deadline
    uses `Instant`, which is monotonic, so a clock change cannot cut the wait
    short.

Dependencies: `rusqlite` and `serde` only. Add nothing else.

Extension points: a new operation is a method on `Store` plus a rule here and
a test in `tests/rules.rs`. A change to the schema in `SCHEMA` needs a note in
the commit message, because existing files will not migrate by themselves.
