const $ = (id) => document.getElementById(id);
const mocked = new URLSearchParams(location.search).has("mock");
const PAGE = 200;
const WAIT_SECONDS = 30;
const PASS_MS = 1000;
const RETRY_MS = 5000;
const WIDE = window.matchMedia("(min-width: 900px)");

const state = {
  me: null,
  channels: [],
  open: null,
  messages: [],
  thread: null,
  pins: [],
  tab: "thread",
  seenTo: new Map(),
  next: null,
  members: [],
  found: [],
  foundNext: null,
  foundQuery: "",
};
let live = null;
const SIGNED_OUT = Symbol("signed out");

const BIDI = /[\u202A-\u202E\u2066-\u2069]/g;
const ATTRS = new Set([
  "type", "role", "aria-current", "aria-hidden",
  "data-key", "data-channel", "data-thread", "data-pin", "data-unpin", "data-number", "data-dm",
]);

// Every piece of server text is shown through here: bidi controls are dropped.
function clean(text) {
  return String(text).replace(BIDI, "");
}

function put(el, text) {
  el.textContent = clean(text);
}

function h(tag, props = {}, ...kids) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (v === false || v == null) continue;
    if (k === "class") el.className = v;
    else if (k === "text") put(el, v);
    else if (ATTRS.has(k)) el.setAttribute(k, v === true ? "" : v);
    else throw new Error(`attribute not allowed: ${k}`);
  }
  for (const kid of kids) if (kid != null) el.append(typeof kid === "string" ? clean(kid) : kid);
  return el;
}

// Re-render a container without dropping the keyboard focus it held.
function keepFocus(container, render) {
  const at = document.activeElement;
  const key = at && container.contains(at) ? at.dataset.key : undefined;
  render();
  if (key) {
    const again = [...container.querySelectorAll("[data-key]")].find((el) => el.dataset.key === key);
    if (again) again.focus();
  }
}

const target = (c) => (c.dm ? `id:${c.id}` : c.name);

let sending = false;

// The one transport. Everything the page says to the server goes through here.
async function transport(method, path, body, signal) {
  if (mocked) return (await import("./dev/mock.js")).serve(method, path, body, signal);
  const res = await fetch(path, {
    method,
    headers: body === undefined ? {} : { "content-type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
    credentials: "same-origin",
    signal,
  });
  const text = await res.text();
  let json = null;
  try { json = text ? JSON.parse(text) : null; } catch { json = null; }
  return { code: res.status, body: json };
}

// The one seam for commands: call("channel.read", { channel, after, limit }).
async function call(tool, args = {}, signal) {
  let res;
  try {
    res = await transport("POST", "/api/call", { tool, arguments: args }, signal);
  } catch (e) {
    if (e.name === "AbortError") throw e;
    return { status: "error", message: "The server did not answer.", data: null };
  }
  if (res.code === 401) {
    signedOut();
    throw SIGNED_OUT;
  }
  if (res.code !== 200 || !res.body) {
    return { status: "error", message: "The server refused the call.", data: null };
  }
  return res.body;
}

function refusalOf(r) {
  if (r.data && r.data.refusal) return r.data.refusal;
  if (r.status !== "ok") return { what: r.message || "The call failed.", why: "", fix: "" };
  return null;
}

function fixText(fix) {
  if (!fix) return "";
  if (typeof fix === "string") return fix;
  const [key, value] = Object.entries(fix)[0] || [];
  return key === undefined ? "" : String(value);
}

function showRefusal(el, r) {
  el.replaceChildren(
    h("p", { class: "what", text: r.what || "" }),
    r.why ? h("p", { class: "why", text: r.why }) : null,
    fixText(r.fix) ? h("p", { class: "fix", text: fixText(r.fix) }) : null,
  );
  el.hidden = false;
}

function clearRefusal(el) {
  el.replaceChildren();
  el.hidden = true;
}

function guard(fn) {
  return async (...args) => {
    try { await fn(...args); } catch (e) {
      if (e !== SIGNED_OUT && e.name !== "AbortError") throw e;
    }
  };
}

function sleep(ms, signal) {
  return new Promise((resolve) => {
    const stop = () => { clearTimeout(t); resolve(); };
    const t = setTimeout(() => { signal.removeEventListener("abort", stop); resolve(); }, ms);
    signal.addEventListener("abort", stop, { once: true });
  });
}

function openChannel() {
  return state.channels.find((c) => c.id === state.open) || null;
}

function messagesShown() {
  return document.visibilityState === "visible" && (WIDE.matches || $("app").dataset.view === "main");
}

// ---- rendering ----

function fmtTime(ms) {
  const d = new Date(ms);
  const t = d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false });
  if (d.toDateString() === new Date().toDateString()) return t;
  return `${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")} ${t}`;
}

function appendText(parent, text, mentions) {
  const known = new Set(mentions || []);
  let last = 0;
  for (const m of text.matchAll(/@[A-Za-z0-9_-]+/g)) {
    const id = m[0].slice(1);
    if (!known.has(id)) continue;
    parent.append(clean(text.slice(last, m.index)));
    parent.append(h("span", { class: id === state.me.id ? "mention me" : "mention", text: m[0] }));
    last = m.index + m[0].length;
  }
  parent.append(clean(text.slice(last)));
}

function authorLine(m) {
  const agent = m.author !== m.person;
  return h("span", { class: agent ? "author agent" : "author" },
    m.author,
    agent ? h("span", { class: "for", text: ` · ${m.person}` }) : null);
}

function renderRail() {
  const rows = (list) => list.map((c) => {
    const badge = c.mentions > 0
      ? h("span", { class: "badge mention", text: `@${c.mentions}` })
      : c.unread > 0 ? h("span", { class: "badge", text: String(c.unread) }) : null;
    return h("li", {}, h("button", {
      type: "button",
      class: c.unread > 0 ? "chan has" : "chan",
      "data-key": `chan:${c.id}`,
      "data-channel": c.id,
      "aria-current": c.id === state.open ? "true" : false,
    }, h("span", { class: "glyph", "aria-hidden": "true", text: c.dm ? "@" : "#" }),
    h("span", { class: "name", text: c.name }), badge));
  });
  keepFocus($("rail"), () => {
    $("channels").replaceChildren(...rows(state.channels.filter((c) => !c.dm)));
    $("directs").replaceChildren(...rows(state.channels.filter((c) => c.dm)));
  });
}

function renderHead() {
  const c = openChannel();
  put($("ctitle"), c ? `${c.dm ? "@" : "#"} ${c.name}` : "");
  put($("ctopic"), c ? c.topic : "");
  $("text").disabled = !c;
  $("text").setAttribute("aria-label", c ? clean(`Message ${c.name}`) : "Message");
}

function replyCount(number) {
  return state.messages.filter((m) => m.reply_to === number).length;
}

function renderMessages(stick) {
  const box = $("messages");
  const nearEnd = box.scrollHeight - box.scrollTop - box.clientHeight < 80;
  keepFocus(box, () => box.replaceChildren(...state.messages.map((m) => {
    const body = h("div", {});
    if (m.removed) body.append(h("span", { class: "removed", text: "removed" }));
    else {
      const text = h("div", { class: "body-text" });
      appendText(text, m.text, m.mentions);
      body.append(text);
    }
    if (m.reference && !m.removed) body.append(h("span", { class: "ref", text: m.reference }));
    const acts = h("div", { class: "acts" });
    if (m.reply_to != null) {
      acts.append(h("button", { type: "button", "data-key": `up:${m.number}`, "data-thread": m.reply_to, text: `↳ #${m.reply_to}` }));
    }
    const n = replyCount(m.number);
    if (m.reply_to == null) {
      acts.append(h("button", { type: "button", "data-key": `thread:${m.number}`, "data-thread": m.number, text: n > 0 ? `${n} ${n === 1 ? "reply" : "replies"}` : "reply" }));
    }
    if (!m.removed) acts.append(h("button", { type: "button", "data-key": `pin:${m.number}`, "data-pin": m.number, text: "pin" }));
    body.append(acts);
    const toMe = !m.removed && (m.mentions || []).includes(state.me.id);
    return h("div", { class: toMe ? "msg to-me" : "msg", "data-number": m.number },
      h("span", { class: "time", text: fmtTime(m.at_ms) }), authorLine(m), body);
  })));
  if (stick || nearEnd) box.scrollTop = box.scrollHeight;
}

function renderThread() {
  const box = $("thread");
  const root = state.messages.find((m) => m.number === state.thread);
  if (!root) {
    box.replaceChildren();
    $("replying").hidden = true;
    return;
  }
  const items = [root, ...state.messages.filter((m) => m.reply_to === root.number)];
  box.replaceChildren(...items.map((m) => {
    const agent = m.author !== m.person;
    const text = h("div", { class: "body-text" });
    if (m.removed) text.append(h("span", { class: "removed", text: "removed" }));
    else appendText(text, m.text, m.mentions);
    return h("div", { class: "tmsg" },
      h("div", { class: "meta" }, h("b", { class: agent ? "agent" : "", text: m.author }),
        agent ? ` · ${m.person}` : "", ` ${fmtTime(m.at_ms)}`),
      text);
  }));
  put($("replying-to"), `reply to #${root.number}`);
  $("replying").hidden = false;
}

function renderPins() {
  const rows = state.pins.map((ref) => {
    const m = /^\d+$/.test(ref) ? state.messages.find((x) => x.number === Number(ref)) : null;
    const label = m ? `#${m.number} ${m.author}: ${m.removed ? "removed" : m.text}` : ref;
    return h("li", { class: "pin" }, h("span", { class: "label", text: label }),
      h("button", { type: "button", "data-key": `unpin:${ref}`, "data-unpin": ref, text: "unpin" }));
  });
  keepFocus($("pins"), () => $("pins").replaceChildren(...rows));
}

function setTab(tab) {
  state.tab = tab;
  for (const b of document.querySelectorAll("[data-tab]")) b.setAttribute("aria-pressed", String(b.dataset.tab === tab));
  for (const name of ["thread", "pins", "members", "search"]) $(`tab-${name}`).hidden = name !== tab;
  if (tab === "members") guard(loadMembers)();
}

function setView(view) {
  $("app").dataset.view = view;
  for (const b of document.querySelectorAll(".views [data-view]")) b.setAttribute("aria-pressed", String(b.dataset.view === view));
}

// ---- data ----

async function loadChannels(signal) {
  const r = await call("channel.list", {}, signal);
  if (!r.data || !r.data.channels) return false;
  const next = r.data.channels;
  const changed = JSON.stringify(next) !== JSON.stringify(state.channels);
  state.channels = next;
  const n = r.data.next;
  if (Number.isInteger(n) && (state.next == null || n < state.next)) state.next = n;
  if (changed) { renderRail(); renderHead(); }
  return true;
}

async function readFrom(name, after, signal) {
  const out = [];
  for (;;) {
    const r = await call("channel.read", { channel: name, after, limit: PAGE }, signal);
    const refusal = refusalOf(r);
    if (refusal) return { refusal };
    const got = r.data.messages;
    out.push(...got);
    if (got.length < PAGE) return { messages: out };
    after = got[got.length - 1].number;
  }
}

// The highest number such that every message up to it, since load, is held.
function held() {
  let top = 0;
  for (const m of state.messages) {
    if (m.number !== top + 1) break;
    top = m.number;
  }
  return top;
}

function atEnd() {
  const box = $("messages");
  return box.scrollHeight - box.scrollTop - box.clientHeight < 80;
}

let marking = false;

async function markSeen(signal) {
  if (marking) return;
  marking = true;
  try {
    const c = openChannel();
    const last = held();
    if (!c || last === 0 || (state.seenTo.get(c.id) || 0) >= last || !messagesShown() || !atEnd()) return;
    const r = await call("channel.seen", { channel: target(c), number: last }, signal);
    if (!refusalOf(r)) state.seenTo.set(c.id, last);
    await loadChannels(signal);
  } finally {
    marking = false;
  }
}

async function open(id) {
  state.open = id;
  state.messages = [];
  state.thread = null;
  state.pins = [];
  state.members = [];
  clearRefusal($("composer-refusal"));
  clearRefusal($("pins-refusal"));
  clearRefusal($("member-refusal"));
  renderRail();
  renderHead();
  renderMessages(true);
  renderThread();
  renderPins();
  renderMembers();
  setView("main");
  const c = openChannel();
  if (!c) return;
  const got = await readFrom(target(c), 0);
  if (state.open !== id) return;
  if (got.refusal) { showRefusal($("composer-refusal"), got.refusal); return; }
  state.messages = got.messages;
  renderMessages(true);
  await markSeen();
  await loadPins();
  if (state.tab === "members") await loadMembers();
}

async function loadPins(signal) {
  const c = openChannel();
  if (!c) return;
  const r = await call("channel.pins", { channel: target(c) }, signal);
  if (state.open !== c.id) return;
  const refusal = refusalOf(r);
  if (refusal) { showRefusal($("pins-refusal"), refusal); return; }
  clearRefusal($("pins-refusal"));
  state.pins = r.data.pins;
  renderPins();
}

async function loadMembers(signal) {
  const c = openChannel();
  if (!c) { state.members = []; renderMembers(); return; }
  const r = await call("channel.members", { channel: target(c) }, signal);
  if (state.open !== c.id) return;
  const refusal = refusalOf(r);
  if (refusal) { showRefusal($("member-refusal"), refusal); return; }
  clearRefusal($("member-refusal"));
  state.members = r.data.members;
  renderMembers();
}

function renderMembers() {
  const rows = state.members.map((m) => h("li", { class: "member" },
    h("span", { class: "label", text: `${m.id}${m.kind === "agent" ? ` · ${m.person}` : ""}${m.read_only ? " read-only" : ""}` }),
    state.me && m.id !== state.me.id
      ? h("button", { type: "button", "data-key": `dm:${m.id}`, "data-dm": m.id, text: "message" })
      : null));
  keepFocus($("members"), () => $("members").replaceChildren(...rows));
}

function channelLabel(id) {
  const c = state.channels.find((x) => x.id === id);
  return c ? `${c.dm ? "@" : "#"}${c.name}` : `id:${id}`;
}

function renderFound() {
  const rows = state.found.map((m) => h("li", {},
    h("button", {
      type: "button",
      class: "hit",
      "data-key": `found:${m.channel}:${m.number}`,
      "data-channel": m.channel,
      "data-number": m.number,
    },
    h("span", { class: "meta", text: `${channelLabel(m.channel)} · ${m.author} · ${fmtTime(m.at_ms)}` }),
    h("span", { class: "body-text", text: m.text }))));
  keepFocus($("found"), () => $("found").replaceChildren(...rows));
  $("found-more").hidden = state.foundNext == null;
}

async function search(more) {
  const query = more ? state.foundQuery : $("search-q").value.trim();
  if (!query) return;
  const args = { query };
  if (more && state.foundNext != null) args.before = state.foundNext;
  const me = state.me;
  const r = await call("channel.search", args);
  if (state.me !== me) return;
  const refusal = refusalOf(r);
  setTab("search");
  if (!WIDE.matches) setView("side");
  if (refusal) { showRefusal($("search-refusal"), refusal); return; }
  clearRefusal($("search-refusal"));
  state.foundQuery = query;
  state.found = more ? [...state.found, ...r.data.messages] : r.data.messages;
  state.foundNext = Number.isInteger(r.data.next) ? r.data.next : null;
  renderFound();
}

function mergeMessages(got) {
  const have = new Set(state.messages.map((m) => m.number));
  const fresh = got.filter((m, i) => !have.has(m.number) && got.findIndex((x) => x.number === m.number) === i);
  if (fresh.length) state.messages = [...state.messages, ...fresh].sort((a, b) => a.number - b.number);
  return fresh.length > 0;
}

async function refresh(signal) {
  await loadChannels(signal);
  const c = openChannel();
  if (!c) return;
  const got = await readFrom(target(c), held(), signal);
  if (got.refusal || state.open !== c.id) return;
  if (mergeMessages(got.messages)) {
    renderMessages(false);
    renderThread();
    renderPins();
  }
  if (state.tab === "pins") await loadPins(signal);
  await markSeen(signal);
}

// The one live loop. One channel.wait is ever outstanding. It follows a
// position: list gives the first one, each wait gives the next.
async function liveLoop(signal) {
  while (!signal.aborted) {
    const started = Date.now();
    let good = false;
    try {
      if (state.next == null) {
        await loadChannels(signal);
        good = state.next != null;
      } else {
        const r = await call("channel.wait", { after: state.next, timeout: WAIT_SECONDS }, signal);
        if (signal.aborted) return;
        good = r.status === "ok" && Boolean(r.data) && Number.isInteger(r.data.next);
        if (good) state.next = r.data.next;
        await refresh(signal);
      }
    } catch (e) {
      if (e === SIGNED_OUT || e.name === "AbortError") return;
    }
    await sleep(Math.max(0, (good ? PASS_MS : RETRY_MS) - (Date.now() - started)), signal);
  }
}

// ---- session ----

function showSignedOut() {
  $("app").hidden = true;
  $("signin").hidden = false;
}

function clearDom() {
  for (const id of ["channels", "directs", "messages", "thread", "pins", "members", "found"]) $(id).replaceChildren();
  for (const id of ["ctitle", "ctopic", "who", "newchan-note", "member-note", "replying-to"]) $(id).textContent = "";
  for (const id of ["composer-refusal", "pins-refusal", "newchan-refusal", "member-refusal", "search-refusal"]) clearRefusal($(id));
  $("found-more").hidden = true;
  $("replying").hidden = true;
  $("text").value = "";
  $("text").disabled = true;
  $("newchan-form").reset();
  $("member-form").reset();
  $("search-form").reset();
}

function signedOut() {
  if (live) live.abort();
  live = null;
  state.me = null;
  state.channels = [];
  state.open = null;
  state.messages = [];
  state.thread = null;
  state.pins = [];
  state.seenTo.clear();
  state.next = null;
  state.members = [];
  state.found = [];
  state.foundNext = null;
  state.foundQuery = "";
  sending = false;
  clearDom();
  showSignedOut();
}

async function start(me) {
  if (live) live.abort();
  state.me = me;
  put($("who"), `/ ${me.person}${me.id !== me.person ? ` · ${me.id}` : ""}`);
  $("signin").hidden = true;
  $("app").hidden = false;
  setView("rail");
  setTab("thread");
  renderHead();
  renderMessages(true);
  renderThread();
  renderPins();
  live = new AbortController();
  await loadChannels(live.signal);
  renderRail();
  renderHead();
  liveLoop(live.signal).catch(() => {});
}

async function boot() {
  const res = await transport("GET", "/api/me").catch(() => ({ code: 0 }));
  if (res.code === 200 && res.body) await guard(start)(res.body);
  else showSignedOut();
}

// ---- events ----

$("signin").addEventListener("submit", async (e) => {
  e.preventDefault();
  const field = $("token");
  const button = $("signin").querySelector("button");
  if (button.disabled) return;
  button.disabled = true;
  const res = await transport("POST", "/api/signin", { token: field.value }).catch(() => ({ code: 0 }));
  field.value = "";
  button.disabled = false;
  if (res.code === 200) {
    clearRefusal($("signin-refusal"));
    await boot();
  } else if (res.body && res.body.refusal) {
    showRefusal($("signin-refusal"), res.body.refusal);
  } else {
    showRefusal($("signin-refusal"), { what: res.code === 401 ? "That token was not accepted." : "The server did not answer." });
  }
});

$("signout").addEventListener("click", async () => {
  await transport("POST", "/api/signout").catch(() => null);
  signedOut();
});

for (const b of document.querySelectorAll(".views [data-view]")) {
  b.addEventListener("click", () => setView(b.dataset.view));
}
for (const b of document.querySelectorAll("[data-tab]")) {
  b.addEventListener("click", () => setTab(b.dataset.tab));
}

$("rail").addEventListener("click", guard(async (e) => {
  const b = e.target.closest("[data-channel]");
  if (b) await open(Number(b.dataset.channel));
}));

$("messages").addEventListener("click", guard(async (e) => {
  const t = e.target.closest("[data-thread]");
  if (t) {
    state.thread = Number(t.dataset.thread);
    renderThread();
    setTab("thread");
    setView("side");
    return;
  }
  const p = e.target.closest("[data-pin]");
  if (p) await pin(p.dataset.pin);
}));

async function pin(reference) {
  const c = openChannel();
  if (!c) return;
  setTab("pins");
  const r = await call("channel.pin", { channel: target(c), reference: String(reference) });
  const refusal = refusalOf(r);
  if (refusal) {
    showRefusal($("pins-refusal"), refusal);
    if (!WIDE.matches) setView("side");
    return;
  }
  await loadPins();
}

$("pins").addEventListener("click", guard(async (e) => {
  const b = e.target.closest("[data-unpin]");
  const c = openChannel();
  if (!b || !c) return;
  const r = await call("channel.unpin", { channel: target(c), reference: b.dataset.unpin });
  const refusal = refusalOf(r);
  if (refusal) { showRefusal($("pins-refusal"), refusal); return; }
  await loadPins();
}));

$("messages").addEventListener("scroll", guard(() => markSeen()));

$("replying-cancel").addEventListener("click", () => {
  state.thread = null;
  renderThread();
  $("text").focus();
});

async function send() {
  const c = openChannel();
  const box = $("text");
  const text = box.value.trim();
  if (sending || !c || !text) return;
  sending = true;
  try {
    const before = held();
    const args = { channel: target(c), text };
    if (state.thread != null) args.reply = state.thread;
    const r = await call("channel.post", args);
    const refusal = refusalOf(r);
    if (refusal) { showRefusal($("composer-refusal"), refusal); return; }
    clearRefusal($("composer-refusal"));
    box.value = "";
    if (state.open !== c.id) return;
    const got = await readFrom(target(c), before);
    if (state.open !== c.id) return;
    mergeMessages(got.messages || []);
    mergeMessages([r.data]);
    renderMessages(true);
    renderThread();
    await markSeen();
  } finally {
    sending = false;
  }
}

$("composer").addEventListener("submit", guard(async (e) => {
  e.preventDefault();
  await send();
}));

$("text").addEventListener("keydown", (e) => {
  if (e.key !== "Enter" || e.shiftKey || e.isComposing) return;
  e.preventDefault();
  $("composer").requestSubmit();
});

$("newchan-form").addEventListener("submit", guard(async (e) => {
  e.preventDefault();
  const name = $("newchan-name").value.trim();
  const topic = $("newchan-topic").value.trim();
  if (!name) return;
  const args = { name };
  if (topic) args.topic = topic;
  const r = await call("channel.create", args);
  const refusal = refusalOf(r);
  $("newchan-note").textContent = "";
  if (refusal) { showRefusal($("newchan-refusal"), refusal); return; }
  clearRefusal($("newchan-refusal"));
  put($("newchan-note"), r.message || "");
  $("newchan-name").value = "";
  $("newchan-topic").value = "";
  await loadChannels();
}));

$("member-form").addEventListener("submit", guard(async (e) => {
  e.preventDefault();
  const c = openChannel();
  const member = $("member-id").value.trim();
  if (!c || !member) return;
  const args = { channel: target(c), member };
  const person = $("member-person").value.trim();
  if (person) args.person = person;
  if ($("member-agent").checked) args.agent = true;
  if ($("member-readonly").checked) args["read-only"] = true;
  const r = await call("channel.add", args);
  const refusal = refusalOf(r);
  $("member-note").textContent = "";
  if (refusal) { showRefusal($("member-refusal"), refusal); return; }
  clearRefusal($("member-refusal"));
  put($("member-note"), r.message || "");
  $("member-id").value = "";
  $("member-person").value = "";
  $("member-agent").checked = false;
  $("member-readonly").checked = false;
  await loadMembers();
}));

$("members").addEventListener("click", guard(async (e) => {
  const b = e.target.closest("[data-dm]");
  if (!b) return;
  const r = await call("channel.dm", { member: b.dataset.dm });
  const refusal = refusalOf(r);
  if (refusal) { showRefusal($("member-refusal"), refusal); return; }
  clearRefusal($("member-refusal"));
  await loadChannels();
  await open(r.data.id);
}));

$("search-form").addEventListener("submit", guard(async (e) => {
  e.preventDefault();
  await search(false);
}));

$("found-more").addEventListener("click", guard(() => search(true)));

$("found").addEventListener("click", guard(async (e) => {
  const b = e.target.closest("[data-channel]");
  if (!b) return;
  await open(Number(b.dataset.channel));
  document.querySelector(`#messages [data-number="${Number(b.dataset.number)}"]`)?.scrollIntoView({ block: "center" });
}));

boot();
