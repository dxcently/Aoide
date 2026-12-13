// An in-memory stand-in for the server, used when the page is opened with
// ?mock. Only app.js's transport function imports it.

const me = { id: "dana", person: "dana", kind: "person" };
const now = Date.now();
const min = 60000;

const member = (id, person = id, kind = "person", read_only = false) => ({ id, person, kind, read_only });

const chans = [
  { id: 1, name: "general", topic: "the office", dm: false, cursor: 4, creator: "dana", post: true, last: 7,
    members: [member("dana"), member("sam"), member("wren", "dana", "agent")] },
  { id: 2, name: "notes", topic: "read only for you", dm: false, cursor: 0, creator: "sam", post: false, last: 1,
    members: [member("sam"), member("dana", "dana", "person", true)] },
  { id: 3, name: "sam", topic: "", dm: true, cursor: 0, creator: "sam", post: true, last: 1,
    members: [member("dana"), member("sam")] },
];

const msg = (channel, number, author, person, text, extra = {}) => ({
  channel, number, author, person, text,
  mentions: [...text.matchAll(/@([A-Za-z0-9_-]+)/g)].map((m) => m[1]).filter((id) => ["dana", "sam", "wren"].includes(id)),
  reply_to: null, reference: null, at_ms: now - (60 - number) * min, removed: false, ...extra,
});

const messages = [
  msg(1, 1, "dana", "dana", "@wren summarise the open pull requests."),
  msg(1, 2, "wren", "dana", "Three open, none reviewed. Left: rebase onto the new base.", { reference: "specs/door-api.md" }),
  msg(1, 3, "sam", "sam", "Keep the rebase on a branch, nothing pushed until review."),
  msg(1, 4, "wren", "dana", "Understood, branch only.", { reply_to: 3 }),
  msg(1, 5, "sam", "sam", "this one was a mistake", { removed: true }),
  msg(1, 6, "wren", "dana", "412 tests pass on the rebased branch. @dana ready for review."),
  msg(1, 7, "sam", "sam", "Thanks, looking now.", { reply_to: 3 }),
  msg(2, 1, "sam", "sam", "Release notes draft is in the vault."),
  msg(3, 1, "sam", "sam", "Do you have a minute? @dana"),
];
const pins = { 1: ["3"], 2: [], 3: [] };

let signedIn = false;
const fail = (what, why, fix) => ({ status: "error", message: what, data: { refusal: { kind: "refused", what, why, fix: { run: fix } } } });
const ok = (message, data) => ({ status: "ok", message, data });
const resolve = (ref) => {
  const m = /^id:(\d+)$/.exec(String(ref));
  return m ? chans.find((c) => c.id === Number(m[1])) : chans.find((c) => !c.dm && c.name === ref);
};

function info(c) {
  const mine = messages.filter((m) => m.channel === c.id && m.number > c.cursor && m.author !== me.id);
  return {
    id: c.id, name: c.name, topic: c.topic, dm: c.dm,
    unread: mine.length, mentions: mine.filter((m) => m.mentions.includes(me.id)).length,
  };
}

function run(tool, a) {
  if (tool === "channel.list") return ok("channels", { channels: chans.map(info), next: messages.length });
  if (tool === "channel.wait") return ok("nothing new", a.after == null ? { messages: [] } : { messages: [], next: a.after });
  if (tool === "channel.dm") {
    const known = chans.flatMap((x) => x.members).some((x) => x.id === a.member);
    if (a.member === me.id) return fail("You cannot open a direct channel with yourself.", "a direct channel has two members", "aoide channel list");
    if (!known) return fail(`No member \`${a.member}\`.`, "you share no channel with that member", "aoide channel list");
    let d = chans.find((x) => x.dm && x.name === a.member);
    if (!d) {
      d = { id: chans.length + 1, name: a.member, topic: "", dm: true, cursor: 0, creator: me.id, post: true, last: 0, members: [member(me.id), member(a.member)] };
      chans.push(d);
      pins[d.id] = [];
    }
    return ok(`direct channel with ${a.member} is id:${d.id}`, { id: d.id, channel: `id:${d.id}`, name: a.member });
  }
  if (tool === "channel.search") {
    const needle = a.query.toLowerCase();
    const hits = messages
      .map((m, i) => ({ m, pos: i + 1 }))
      .filter(({ m, pos }) => !m.removed && m.text.toLowerCase().includes(needle) && (a.before == null || pos < a.before))
      .reverse();
    const page = hits.slice(0, 2);
    return ok(`${page.length} messages matching`, { messages: page.map((x) => x.m), next: hits.length > 2 ? page[page.length - 1].pos : null });
  }
  if (tool === "channel.create") {
    if (chans.some((c) => c.name === a.name)) return fail(`A channel named \`${a.name}\` already exists.`, "channel names are unique", "aoide channel list");
    const c = { id: chans.length + 1, name: a.name, topic: a.topic || "", dm: false, cursor: 0, creator: me.id, post: true, last: 0 };
    c.members = [member(me.id)];
    chans.push(c);
    pins[c.id] = [];
    return ok(`created channel ${a.name}`, { id: c.id, name: c.name });
  }
  const c = resolve(a.channel);
  if (!c) return fail(`No channel named \`${a.channel}\`.`, "you can read no such channel", "aoide channel list");
  if (tool === "channel.add") {
    if (c.creator !== me.id) return fail("You may not do that here.", "this needs the channel's creator", "ask the channel's creator");
    c.members.push(member(a.member, a.person || a.member, a.agent ? "agent" : "person", Boolean(a["read-only"])));
    return ok(`added ${a.member} to ${c.name}`, null);
  }
  if (tool === "channel.members") return ok("members", { members: c.members });
  if (tool === "channel.read") {
    const after = a.after ?? c.cursor;
    return ok("messages", { messages: messages.filter((m) => m.channel === c.id && m.number > after).slice(0, a.limit || 50) });
  }
  if (tool === "channel.seen") {
    c.cursor = Math.max(c.cursor, Math.min(a.number, c.last));
    return ok(`marked ${c.name} read`, null);
  }
  if (tool === "channel.post") {
    if (!c.post) return fail(`You may not post in \`${c.name}\`.`, "your membership is read-only", `aoide channel add ${c.name} ${me.id}`);
    const m = msg(c.id, ++c.last, me.id, me.person, a.text, { at_ms: Date.now() });
    if (a.reply != null) {
      const parent = messages.find((x) => x.channel === c.id && x.number === a.reply);
      if (!parent) return fail("No message with that number.", "the message does not exist in this channel", `aoide channel read ${c.name}`);
      m.reply_to = parent.reply_to ?? parent.number;
    }
    messages.push(m);
    return ok(`posted #${m.number}`, m);
  }
  if (tool === "channel.pins") return ok("pins", { pins: pins[c.id] });
  if (tool === "channel.pin") {
    if (!c.post) return fail("You may not do that here.", "this needs a member who can post for pins", "ask the channel's creator");
    if (!pins[c.id].includes(a.reference)) pins[c.id].push(a.reference);
    return ok("pinned", null);
  }
  if (tool === "channel.unpin") {
    pins[c.id] = pins[c.id].filter((r) => r !== a.reference);
    return ok("unpinned", null);
  }
  return { status: "usage", message: `unknown tool ${tool}`, data: null };
}

function wait(ms, signal) {
  return new Promise((resolve, reject) => {
    const t = setTimeout(resolve, ms);
    signal?.addEventListener("abort", () => {
      clearTimeout(t);
      reject(new DOMException("aborted", "AbortError"));
    }, { once: true });
  });
}

export async function serve(method, path, body, signal) {
  if (path === "/api/me") return signedIn ? { code: 200, body: me } : { code: 401, body: null };
  if (path === "/api/signin") {
    signedIn = Boolean(body && body.token);
    return signedIn ? { code: 200, body: {} } : { code: 401, body: null };
  }
  if (path === "/api/signout") { signedIn = false; return { code: 200, body: {} }; }
  if (path !== "/api/call") return { code: 404, body: null };
  if (!signedIn) return { code: 401, body: null };
  if (body.tool === "channel.wait") await wait((body.arguments.timeout || 60) * 1000, signal);
  return { code: 200, body: run(body.tool, body.arguments || {}) };
}
