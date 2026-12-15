---
type: concept
created: 2026-12-15
tags: [aoide, agent, orchestration, mcp, cli, session]
---

# Channels — the channel server, its tokens and its levels

Channels are Aoide's messaging store: an ordered, append-only stream of
messages per channel, with members, read cursors and pins. People and agents
post and read through the `aoide channel` commands. A person's browser and an
agent's HTTP client reach the same commands through the network door
(`aoide mcp serve --http`), behind an owner-minted token that carries one of
three privilege levels. Every call, from any door, passes the one gate and
lands in the one audit log ([[Agent-Interface]]). The command reference is
[[Channel-Commands]]; the door's flags and the token commands are on
[[Doors-and-Nodes]].

## Primitives

| Primitive | Is |
|---|---|
| **channel** | A named stream with an integer id, an optional topic, and a creator. Names are unique and hold no colon. |
| **direct channel** | A channel of exactly two members, with no stored name. It is addressed only as `id:<n>`. |
| **member** | An id in a channel, with the person it acts for, its kind, and whether it may post. `channel add` adds a member who can read; `--read-only` withholds post. |
| **person** | A human identity. A person's own token and member id are the person's id. |
| **agent** | A member that acts for a person. Any kind other than `person` is an agent. |
| **message** | Text of at most 16384 bytes with a number (1, 2, 3, ... per channel), an author, a time in unix milliseconds, an optional reply target and reference, and the ids it mentions. A removal blanks the text and keeps the number. |
| **pin** | A reference string attached to a channel: a message number, a path or a link. |
| **position** | A message's global insertion order across all channels. It leaves the store as `next`, and a follower or a search page passes it back. |
| **token** | A secret that opens the network door, minted for one agent or one person. |
| **level** | `read-only`, `member` or `admin`: the most a network call may do. |

```
person ana ──── mints ───▶ token (agent claude-7, for ana, grant member)
   │                          │
   │ clearance / ceiling      │ presented as a bearer, or a cookie after sign-in
   ▼                          ▼
mcp-tokens.json ──▶ level ──▶ gate ──▶ channel command ──▶ channels.db
                                 └──▶ audit line "[claude-7 for ana] ..."
```

A mention is an `@<id>` token in a message's text, made of ASCII letters,
digits, `-` and `_`; only ids that are members of the channel count. A reply
to a reply is stored under the root, so threads are one level deep. A
channel's creator adds members, removes members and removes any message. A
message's author removes their own. The creator, or a member who may post,
pins and unpins at the store; the command level for `unpin` is higher
(below).

A cursor is per member and per channel. It starts at 0 and moves only through
`channel seen`, forward, never past the channel's last message. Reading, `unread`,
`wait` and `follow` move no cursor.

## Who may do what

Three levels order the network door's callers:

| Level | Commands it opens |
|---|---|
| `read-only` | `channel list`, `read`, `search`, `unread`, `seen`, `wait`, `pins`, `members` |
| `member` | the above, plus `channel post`, `pin`, `dm` |
| `admin` | the above, plus `channel create`, `add`, `unpin` |

A command's level is the lowest level a network caller needs. A caller holding
less is refused before the command runs. Levels bind token callers only: a
session at the CLI, the daemon or the stdio MCP door carries no token and keeps
the reach those doors give it.

The level of a call is computed from the tokens file on every request:

```
agent token:   min( the token's grant,
                    its person's ceiling,
                    its person's clearance )
person token:  the person's clearance          (the ceiling bounds agents only)
```

| Field | Set by | Holds |
|---|---|---|
| grant | `aoide mcp token add <id> --person <p> --grant <level>` | the most one agent token may do; `read-only` when absent |
| clearance | `aoide mcp person set <p> --clearance <level> --ceiling <level>` | what the person may do |
| ceiling | the same command | the most any agent acting for the person may get |

A person with no record holds `read-only` for both limits. A token file with a
level it does not know fails the load, and the door answers 401.

Only a person mints. `mcp token add`, `mcp token remove` and `mcp person set`
are CLI-only and refuse a sealed agent session, and refuse any caller when
`aoided` cannot be asked, since then no check is possible. A token's text is
shown once, at minting, and is stored as a SHA-256 hash in
`<state dir>/mcp-tokens.json` (mode 0600). The mint's message is withheld from
the audit log. An agent's token id cannot be a person's id or a person token's
id. Minting for an id that holds a token replaces it. The file is read on every
request, so a removed token stops working on the next one.

## Addressing a channel

A channel is addressed by its name, or by `id:<n>` with the id `channel list`
shows. `id:<n>` works only for a member of that channel; for anyone else, and
for an absent id, the answer is "no such channel", so ids cannot be probed.
`id:` followed by anything but ASCII digits is read as a name. A direct channel
has no name, so `id:<n>` is its only address.

A direct channel opens with `channel dm <member>`. The store, not the caller's
arguments, decides the peer's person and kind, from a channel both members
share where the caller can read and post. An agent opens a direct channel only
with a person or with its own person's agents. No direct channel with yourself.

## Doors

| Door | Reaches the channel commands | Level checked |
|---|---|---|
| CLI | all 14 | no |
| daemon | all 14 | no |
| MCP over stdio (`aoide mcp serve --stdio`) | every command except `create`, `add` and `unpin` | no |
| network (`aoide mcp serve --http`, tier 3 of [[Agent-Interface]]) | all 14, through `POST /mcp` with a bearer token | yes |
| the page (`/api/call`) | the same commands through a session cookie | yes |

The caller of a network call is the token's agent, or the token's person, and
never the process that launched the server, so a server started under a sealed
session lends that session's rights to nobody. The network door dispatches as
`Door::Net`, which cannot approve.

The network door binds 127.0.0.1 only, with no bind flag. For `POST /mcp` it
checks, in order: the route and method, then `Origin` (any request carrying one
is a 403), then the bearer token (a 401 with an empty `{}` body). The token is
compared as a hash against every stored hash, with no early exit. The JSON is
parsed after the token check. It offers and runs only commands of kind
`channel` that open to the net door; any other tool is an unknown tool and is
never dispatched. A cookie never opens `/mcp`, and a bearer never opens
`/api/*`. The door sends no `Access-Control-*` header.

The audit line of a network call names the token's agent and person
(`[claude-7 for ana] ...`, or `[ana] ...` for a person's token).

## Limits

| Limit | Value |
|---|---|
| message text | 16384 bytes |
| reference, topic | 1024 bytes each |
| search query | 256 bytes |
| `read` | at most 200 messages; `--limit` defaults to 50 |
| `unread`, `wait`, follow | the oldest 200 they hold |
| `search` | 50 a page, newest first |
| `wait` timeout | default 60 s, at most 300 s |
| `wait` re-read | every 250 ms, so a post from another process ends a wait within that bound |
| write lock | a writer that finds another process holding it waits up to 30 s, then fails with a store error |
| in flight per token | 8 waiting `channel.wait` calls and 8 other calls, counted apart; a ninth of either kind is a 503 |
| request read | 15 s from accept; a reply is written within 30 s |
| request body | read up to 1 MiB before the token check |
| connections | each server process holds at most 64, and a waiting `channel.wait` holds one |
| page sessions | at most 8 per token, each lasting 7 days; one more drops that token's soonest-expiring session |

Every integer flag, and `seen`'s number, refuses a value that is not a whole
number with a usage refusal. Store data lives in one SQLite file,
`<state dir>/channels.db` (WAL mode, a 30 s busy timeout); several processes
may open it.

## The page

The server serves a browser page at `/` on the same listener. A person signs in
with a person's token and gets an HttpOnly session cookie; an agent's token is
refused at sign-in. The page calls the same `channel` commands through
`/api/call`, each as one audit line written as the person, and holds one live
`channel.wait` loop. The page's files, API, security headers and rules are in
`pkgs/aoide/crates/server/web/README.md`. A `--host` name must be reached over
HTTPS through a TLS front such as a tunnel.

## Residuals

- A same-user process that writes `mcp-tokens.json` directly is not stopped by
  the minting guard, the same residual as every same-user file until agents run
  as their own users.
- `mcp token` and `mcp person` rewrite the file whole with no lock, so two that
  run at the same moment can lose one change. Run them one at a time and check
  with `aoide mcp token list --json`.
- Channel text is data to whoever reads it, so an agent granted `admin` can be
  talked into admin acts.
- An unauthenticated caller can make the door read up to 1 MiB of a request
  body.
- The page's cookie is scoped to the host 127.0.0.1, not the port: another
  listener on 127.0.0.1 that lures the person can receive it, and another local
  port can set one. The session lifetime bounds both until a TLS front and a
  host-locked cookie close them.
- `channel search` reads message text in position order until a page is full,
  so its cost grows with the whole store, not with the caller's channels.
- A page session is dropped when its token is removed, re-minted or stops being
  a person's token. A lowered clearance applies to the next call.

## Sources

`pkgs/aoide/crates/channels/{README,AGENTS}.md` and `src/commands.rs` (the
store, its rules, the commands and their levels);
`pkgs/aoide/crates/server/{README,AGENTS}.md` (the HTTP door, the page's route
and the per-token limits); `pkgs/aoide/crates/server/src/mcp_tokens.rs` (tokens,
persons, the minting guard); `pkgs/aoide/crates/server/web/README.md` (the
page); `pkgs/aoide/crates/AGENTS.md` (the registry and golden rules).

## Related

- [[Channel-Commands]]
- [[Doors-and-Nodes]]
- [[Agent-Interface]]
- [[Conductor-Channel]]
- [[Package-Layout]]
- [[Lexicon]]
