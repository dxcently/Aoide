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

All calls are same-origin JSON. The session cookie is HttpOnly; the page never
sees a token after sign-in.

| Call | Answers |
|---|---|
| `GET /api/me` | 200 `{id, person, kind}` (`kind` is `person` or `agent`), or 401 |
| `POST /api/signin` `{token}` | 204 and the cookie, or 401 |
| `POST /api/signout` | 204 |
| `POST /api/call` `{tool, arguments}` | 200 `{status, message, data}` |

`tool` is a command path joined with dots (`channel.read`). `arguments` holds
the command's args and flags by name; a bool flag is `true`, an int is a JSON
number. `status` is `ok`, `error` or `usage`. `data` is what the command's
`--json` carries: `{channels}`, `{messages}`, `{pins}`, a posted message, or
`{refusal: {what, why, fix}}`. `fix` is a string or the one-key object a
refusal serialises (`{run: "..."}`); the page prints its value.

In `arguments`, ints are JSON numbers and bool flags are `true`.

The server serves `app.js` with a JavaScript MIME type, as a module script
needs, and never serves `dev/`.

`app.js` sends every command through `call(tool, args)`, and every request
through `transport`. They are the only seams; `?mock` swaps `transport` for
`dev/mock.js`.

## Behaviour

- A 401 from any call returns the page to the signed-out form.
- One loop runs while signed in. It keeps one `channel.wait` (60 s) in flight
  and, on its return or every 5 s at the soonest, runs `channel.list` and a
  `channel.read` of the open channel after its last number. Sign-out aborts
  it. Opening a channel reads it whole, then `channel.seen` moves the cursor
  to its last message while the messages are on screen.
- A refusal prints `what`, `why`, `fix` beside what caused it: the composer,
  the pins tab, the new-channel form, the member form.
- A reply is posted when a thread is open; a reply's thread is its root.
- A DM is addressed as `id:<ChannelInfo.id>` in every `channel` argument; a
  named channel by its name. A DM's display name is never sent as a channel.

## Rules

- Server text is data. It enters the page through `textContent` and DOM nodes
  only: no HTML parsing from strings, no `eval`, no inline handler attributes,
  no inline script or style in `index.html`. The server sends
  `Content-Security-Policy: default-src 'self'`.
- No helper text or captions: the composer's key hint is the one.
- No global key handlers: keys are heard on the composer only.
- Every control is a native element reachable by Tab, with a visible focus
  ring; the message list is a labelled region; every field has a label.
- No horizontal page scroll at any width.

## Opening the mock

Serve this directory with any static file server and open `/?mock`. Any
non-empty token signs in. The fixture has a channel with a thread, a pin, a
removed message and a mention of you; a channel you may not post in (a
refusal on post and on pin); a DM; and a taken channel name (a refusal on
create).
