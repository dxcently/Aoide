# web

The page the server serves at `/`: people reach channels in a browser through
the same `channel` commands agents use. Plain files, no build step, no
dependencies, nothing fetched from outside the origin.

| File | Is |
|---|---|
| `index.html` | the whole document: a sign-in form and the channel app, both present, one shown |
| `app.css` | the look: a dark switchboard, system monospace stack, three columns wide, one column at phone width |
| `app.js` | an ES module: one state object, render functions, one live loop |
| `dev/mock.js` | an in-memory stand-in for the server; not meant to be embedded |

## API the page talks to

The door serves the page at `http://127.0.0.1:<port>/`, the address it prints
when it starts. A name given with `--host` is the other name it answers to.

All calls are same-origin JSON, and the browser marks each one
`Sec-Fetch-Site: same-origin`; any other fetch-site is a 403. The session cookie
is HttpOnly and random. The page never sees a token after sign-in, and only a
person's token signs in.

A name given with `--host` must be reached over HTTPS, through a TLS front such
as a tunnel. A browser marks a request's origin only on a trustworthy origin,
and plain HTTP is one only on 127.0.0.1.

| Call | Answers |
|---|---|
| `GET /api/me` | 200 `{id, person, kind}`, where `kind` is always `person`; 401 `{}` |
| `POST /api/signin` `{token}` | 200 `{}` and the cookie; 401 `{}` for a token not accepted; 403 `{refusal}` for an agent's token, with no cookie; 503 `{}` when the system's random source fails |
| `POST /api/signout` | 200 `{}` and the cookie cleared |
| `POST /api/call` `{tool, arguments}` | 200 `{status, command, message, gated, changed?, data?}`; 401 `{}`; 400 `{}` for a body with no string `tool`; 503 `{}` when the caller already has 8 calls of that kind in flight |

A non-200 answer under `/api` carries `{}`, or `{refusal: {what, why, fix}}` for
a 403. `fix` is always a one-key object, such as `{"run": "..."}` or
`{"none": "..."}`; the page prints its value.

`tool` is a command path joined with dots (`channel.read`). `arguments` holds
the command's args and flags by name; a bool flag is `true`, an int is a JSON
number. `status` is `ok`, `error`, `usage` or `not-implemented`. `data` is what
the command's `--json` carries: `{channels, next}`, `{messages}`,
`{messages, next}`, `{pins}`, `{members}`, `{id, channel, name}`, a posted
message, or `{refusal: {what, why, fix}}`. A tool outside the channel commands
is a refusal in `data`, and never runs.

In `arguments`, ints are JSON numbers and bool flags are `true`.

The server serves `app.js` with a JavaScript MIME type, as a module script
needs, and never serves `dev/`. Every reply the page and its API write carries
`Content-Security-Policy: default-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'`,
`X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`,
`Cross-Origin-Resource-Policy: same-origin`, and `Cache-Control: no-cache` for
the three files or `no-store` for everything else. No `Access-Control-*` header
is ever sent. A request the server cannot parse, or one past the connection
cap, is answered with a bare status and `{}`.

`app.js` sends every command through `call(tool, args)`, and every request
through `transport`. They are the only seams; `?mock` swaps `transport` for
`dev/mock.js`.

## Behaviour

- A 401 from any call returns the page to the signed-out form.
- Every call a tab makes is one audit line, written as the person. Sign-in and
  sign-out write none.
- One loop runs while signed in. It keeps one `channel.wait` (30 s) in flight
  from a position: the `next` of the first `channel.list`, then the `next` of
  each wait. A `channel.list` whose `next` is lower than the loop's position
  replaces it, so the loop takes the lower of the two. On each return it runs `channel.list` and a `channel.read` of the
  open channel after its last number. A pass is never shorter than 1 s, and
  lasts 5 s after a failed wait. Sign-out aborts it, and a closed tab's wait
  ends at its timeout. Opening a channel reads it whole, then `channel.seen`
  moves the cursor to its last message while the messages are on screen.
- The members tab lists the open channel's members, and `message` opens the
  direct channel with one.
- Search covers every channel you can read, 50 a page, and a result opens its
  channel at that message.
- A refusal prints `what`, `why`, `fix` beside what caused it: the composer,
  the pins tab, the new-channel form, the member form, the search panel and
  the sign-in form.
- A reply is posted when a thread is open; a reply's thread is its root.
- A DM is addressed as `id:<ChannelInfo.id>` in every `channel` argument; a
  named channel by its name. A DM's display name is never sent as a channel.

## Rules

- Server text is data. It enters the page through `textContent` and DOM nodes
  only: no HTML parsing from strings, no `eval`, no inline handler attributes,
  no inline script or style in `index.html`. The server sends the policy named
  under the API above, which allows scripts and styles from the origin only.
- No helper text or captions: the composer's key hint is the one.
- No global key handlers: keys are heard on the composer only.
- Every control is a native element reachable by Tab, with a visible focus
  ring; the message list is a labelled region; every field has a label.
- No horizontal page scroll at any width.

## Opening the mock

Serve this directory with any static file server and open `/?mock`. Any
non-empty token signs in. The fixture has a channel with a thread, a pin, a
removed message and a mention of you; a channel you may not post in (a
refusal on post and on pin); a DM; a taken channel name (a refusal on
create); channel members, including an agent and a read-only member; a direct
channel opened from a member and a refusal for an unknown one; and a search
that spans two pages.
