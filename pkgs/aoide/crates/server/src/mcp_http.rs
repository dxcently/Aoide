//! The MCP HTTP door (`aoide mcp serve --http`): the channel tools over
//! loopback HTTP, behind a token from `mcp_tokens`.
//!
//! It binds 127.0.0.1 only and has no bind flag; a tunnel or Tailscale fronts it.
//! `POST /mcp` takes one JSON-RPC message and answers with one `application/json`
//! response, through the same per-message handler stdio uses. Each call runs
//! inside `with_net_caller`, so the gate and the audit apply as on stdio. Only
//! commands of kind `channel` are offered or callable here.
//!
//! The same listener serves the channel page and its API (`web`), which answer
//! people behind a session cookie. `/mcp` is untouched by them.

use std::collections::BTreeMap;
use std::io::{self, BufReader};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use aoide_protocol::caller::with_net_caller;
use aoide_protocol::registry::{Command, Registry};
use aoide_protocol::wire::JsonRpcResponse;
use aoide_protocol::{Door, Invocation};
use serde_json::Value;

use crate::a2a::{parse_http_request, write_http_response_typed, write_http_response_with, ConnGuard, HttpRequest, IN_FLIGHT, MAX_CONN};
use crate::mcp::{handle_scoped, DispatchFn};
use crate::mcp_tokens;

/// The most calls of each kind one caller may have in flight at once. A ninth
/// is a 503. Waits and other calls count apart, so a caller's open waits cannot
/// take every slot its reads and posts need.
pub(crate) const PER_CALLER: usize = 8;

/// The tool a long poll names. Only a call of it takes the wait counter.
pub(crate) const WAIT_TOOL: &str = "channel.wait";

/// Which of a caller's two counters a call takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Call {
    Wait,
    Other,
}

/// One caller's calls in flight, by kind. The entry goes when both are 0.
#[derive(Default)]
pub(crate) struct Busy {
    pub(crate) wait: usize,
    pub(crate) other: usize,
}

impl Busy {
    fn count(&mut self, call: Call) -> &mut usize {
        match call {
            Call::Wait => &mut self.wait,
            Call::Other => &mut self.other,
        }
    }
}

/// What the door shares across connections: the tokens file, and each caller's
/// calls in flight.
pub struct State {
    pub(crate) tokens: PathBuf,
    pub(crate) busy: Mutex<BTreeMap<String, Busy>>,
    pub(crate) web: crate::web::Web,
}

impl State {
    /// `hosts` are the names the page answers to besides `127.0.0.1`.
    pub fn new(tokens: PathBuf, hosts: Vec<String>) -> State {
        State { tokens, busy: Mutex::new(BTreeMap::new()), web: crate::web::Web::new(hosts) }
    }

    /// A slot for one `call` by `id`, or `None` when `id` already holds
    /// `PER_CALLER` calls of that kind.
    pub(crate) fn enter(self: &Arc<State>, id: &str, call: Call) -> Option<Slot> {
        let mut busy = self.busy.lock().unwrap_or_else(|e| e.into_inner());
        let full = {
            let entry = busy.entry(id.to_string()).or_default();
            let count = entry.count(call);
            if *count >= PER_CALLER {
                true
            } else {
                *count += 1;
                false
            }
        };
        if full {
            return None;
        }
        Some(Slot { state: Arc::clone(self), id: id.to_string(), call })
    }
}

/// One in-flight call. Dropping it frees the caller's slot.
pub(crate) struct Slot {
    state: Arc<State>,
    id: String,
    call: Call,
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut busy = self.state.busy.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = busy.get_mut(&self.id) {
            *entry.count(self.call) -= 1;
            let empty = entry.wait == 0 && entry.other == 0;
            if empty {
                busy.remove(&self.id);
            }
        }
    }
}

/// The kind of a JSON-RPC message: a `tools/call` of `channel.wait` is a wait;
/// any other message, or one that names no tool, is an other call.
fn mcp_call_kind(body: &Value) -> Call {
    let names_wait = body.get("method").and_then(Value::as_str) == Some("tools/call")
        && body.pointer("/params/name").and_then(Value::as_str) == Some(WAIT_TOOL);
    if names_wait {
        Call::Wait
    } else {
        Call::Other
    }
}

/// The port `mcp serve --http` binds when `--port` is absent.
pub const DEFAULT_PORT: u16 = 8711;

/// The whole read of one request, from accept, must finish within this. The
/// handler runs after the read, so a `channel.wait` of up to 300 s is not cut.
const READ_BUDGET: Duration = Duration::from_secs(15);

/// A reply must be written within this; a client that stops reading is dropped.
const WRITE_TIMEOUT: Duration = Duration::from_secs(30);

/// A read source that stops at one instant for the whole request: each read is
/// bounded by what is left of the budget, so a client that trickles bytes cannot
/// hold a connection past it.
struct Deadline<R> {
    inner: R,
    stream: TcpStream,
    until: Instant,
}

impl<R: io::Read> io::Read for Deadline<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "request read deadline"));
        }
        self.stream.set_read_timeout(Some(left))?;
        self.inner.read(buf)
    }
}

/// The route the MCP door serves. Every other path is the page's, in `web`.
const ROUTE: &str = "/mcp";

/// Bind `127.0.0.1:port` and serve until the process ends. `hosts` are the names
/// the page answers to besides `127.0.0.1`.
pub fn serve(registry: &'static Registry, dispatch: DispatchFn, port: u16, hosts: Vec<String>) -> io::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    eprintln!("aoide mcp serve: the page is at http://127.0.0.1:{port}/");
    serve_on(listener, registry, dispatch, Arc::new(State::new(mcp_tokens::path(), hosts)))
}

/// [`serve`] on a listener the caller already bound, with the shared state given.
pub fn serve_on(listener: TcpListener, registry: &'static Registry, dispatch: DispatchFn, state: Arc<State>) -> io::Result<()> {
    for incoming in listener.incoming() {
        let mut stream = match incoming {
            Ok(s) => s,
            Err(e) => {
                eprintln!("aoide mcp serve: accept error: {e}");
                continue;
            }
        };
        let prior = IN_FLIGHT.fetch_add(1, Ordering::SeqCst);
        if prior >= MAX_CONN {
            IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
            let _ = write_http_response_with(&mut stream, 503, b"{}", &[]);
            continue;
        }
        let state = Arc::clone(&state);
        std::thread::spawn(move || {
            let _guard = ConnGuard;
            if let Err(e) = handle_connection(stream, registry, dispatch, &state) {
                eprintln!("aoide mcp serve: connection error: {e}");
            }
        });
    }
    Ok(())
}

/// One response, before it is written: status, body, any extra headers and the
/// content type.
pub(crate) struct Reply {
    pub(crate) status: u16,
    pub(crate) body: Vec<u8>,
    pub(crate) extra: Vec<(&'static str, String)>,
    pub(crate) content_type: &'static str,
}

impl Reply {
    pub(crate) fn empty(status: u16) -> Self {
        Reply { status, body: b"{}".to_vec(), extra: Vec::new(), content_type: "application/json" }
    }

    pub(crate) fn json(status: u16, value: &Value) -> Self {
        Reply { status, body: value.to_string().into_bytes(), extra: Vec::new(), content_type: "application/json" }
    }

    pub(crate) fn unauthorized() -> Self {
        Reply { extra: vec![("WWW-Authenticate", "Bearer".to_string())], ..Reply::empty(401) }
    }
}

fn handle_connection(stream: TcpStream, registry: &'static Registry, dispatch: DispatchFn, state: &Arc<State>) -> io::Result<()> {
    let until = Instant::now() + READ_BUDGET;
    let source = Deadline { inner: stream.try_clone()?, stream: stream.try_clone()?, until };
    let mut reader = BufReader::new(source);
    let mut writer = stream;
    let reply = match parse_http_request(&mut reader, Instant::now()) {
        Ok(req) => route(&req, registry, dispatch, state),
        Err(e) if e.idle => return Ok(()),
        Err(e) => Reply::empty(e.status),
    };
    writer.set_write_timeout(Some(WRITE_TIMEOUT))?;
    write_http_response_typed(&mut writer, reply.status, reply.content_type, &reply.body, &reply.extra)
}

/// What a request is answered with, in this order: its route and method, the
/// `Origin` refusal (a browser's request, never an agent's), the bearer token,
/// the JSON-RPC body, the caller's slot (of the kind the body names), then the
/// call itself.
fn route(req: &HttpRequest, registry: &'static Registry, dispatch: DispatchFn, state: &Arc<State>) -> Reply {
    if req.path != ROUTE {
        return crate::web::route(req, registry, dispatch, state);
    }
    if req.method != "POST" {
        return Reply::empty(405);
    }
    if req.origin.is_some() {
        return Reply::empty(403);
    }
    let Some(presented) = req.bearer.as_deref() else {
        return Reply::unauthorized();
    };
    let net = match mcp_tokens::resolve(&state.tokens, presented) {
        Ok(Some(net)) => net,
        Ok(None) | Err(_) => return Reply::unauthorized(),
    };
    let parsed: Result<Value, serde_json::Error> = serde_json::from_slice(&req.body);
    let kind = match &parsed {
        Ok(body) => mcp_call_kind(body),
        Err(_) => Call::Other,
    };
    let Some(_slot) = state.enter(&net.agent, kind) else {
        return Reply::empty(503);
    };
    let body = match parsed {
        Ok(v) => v,
        Err(e) => {
            let resp = JsonRpcResponse::err(Value::Null, -32700, format!("parse error: {e}"));
            return Reply::json(400, &serde_json::to_value(resp).expect("JsonRpcResponse always serializes"));
        }
    };
    let call = |inv: &Invocation| with_net_caller(net.clone(), || dispatch(inv));
    match handle_scoped(&body, registry, Door::Net, call, &in_scope) {
        Some(resp) => Reply::json(200, &resp),
        None => Reply { status: 202, body: Vec::new(), extra: Vec::new(), content_type: "application/json" },
    }
}

/// The commands this door offers and calls: channel-kind commands that open to the net door.
pub(crate) fn in_scope(c: &Command) -> bool {
    c.kind == "channel" && c.opens(Door::Net)
}

/// Shared fixtures for this door and the page (`web`): a door on a loopback
/// port over a state dir with its channels and tokens, and raw requests over the
/// socket.
#[cfg(test)]
pub(crate) mod testkit {
    use super::*;
    use aoide_channels::{Kind as ChannelKind, Store, Who};
    use aoide_protocol::caller::Level;
    use aoide_protocol::output::Outcome;
    use aoide_protocol::registry::cmd;
    use std::io::{Read, Write};
    use std::net::SocketAddr;
    use std::path::Path;
    use std::sync::atomic::AtomicUsize;
    use std::sync::OnceLock;

    pub(crate) static GUIDE_RUNS: AtomicUsize = AtomicUsize::new(0);

    fn guide_handler(_inv: &Invocation) -> Outcome {
        GUIDE_RUNS.fetch_add(1, Ordering::SeqCst);
        Outcome::ok("guide", "onboarding")
    }

    /// The channel commands and one non-channel command (`guide`), both open to MCP.
    pub(crate) fn registry() -> &'static Registry {
        static REG: OnceLock<Registry> = OnceLock::new();
        REG.get_or_init(|| {
            let mut r = Registry::new();
            aoide_channels::commands::register(&mut r);
            r.insert(cmd!(
                path: ["guide"],
                summary: "Onboarding.",
                args: [],
                flags: [],
                gated: false,
                implemented: true,
                handler: guide_handler,
                doors: &[Door::Cli, Door::Daemon, Door::Mcp],
                kind: "none", verb: "none",
            ));
            r
        })
    }

    pub(crate) fn dispatch(inv: &Invocation) -> Outcome {
        registry().get(&inv.path).expect("a registered command").invoke("aoide", inv)
    }

    pub(crate) struct Fixture {
        pub(crate) addr: SocketAddr,
        pub(crate) tokens: PathBuf,
        pub(crate) state: PathBuf,
        pub(crate) shared: Arc<State>,
    }

    /// A door on a fresh loopback port, with a state dir holding a channel
    /// `general` that `ana` created and `claude-7` (an agent acting for `ana`)
    /// is a member of. Run it under the env lock: the channel commands read
    /// `AOIDE_STATE_DIR`.
    pub(crate) fn fixture(tag: &str) -> Fixture {
        fixture_with_hosts(tag, Vec::new())
    }

    /// [`fixture`] with the names the page answers to besides 127.0.0.1.
    pub(crate) fn fixture_with_hosts(tag: &str, hosts: Vec<String>) -> Fixture {
        let state = aoide_test_support::unique_tmp(&format!("mcp-http-{tag}"));
        std::fs::create_dir_all(&state).unwrap();
        let store = Store::open(&state.join("channels.db")).unwrap();
        let ana = Who { id: "ana".into(), person: "ana".into(), kind: ChannelKind::Person };
        let general = store.create_channel(&ana, "general", "").unwrap();
        let claude = Who { id: "claude-7".into(), person: "ana".into(), kind: ChannelKind::Agent };
        store.add_member(general, "ana", &claude, true, true).unwrap();
        let tokens = state.join("mcp-tokens.json");
        mcp_tokens::set_person(&tokens, "ana", Level::Admin, Level::Admin).unwrap();
        let shared = Arc::new(State::new(tokens.clone(), hosts));
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let door = Arc::clone(&shared);
        std::thread::spawn(move || {
            let _ = serve_on(listener, registry(), dispatch, door);
        });
        Fixture { addr, tokens, state, shared }
    }

    /// Send one raw request; read the status, the header block and the body.
    pub(crate) fn send(addr: SocketAddr, raw: &str) -> (u16, String, String) {
        let mut conn = TcpStream::connect(addr).unwrap();
        conn.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        conn.write_all(raw.as_bytes()).unwrap();
        let mut buf = String::new();
        conn.read_to_string(&mut buf).unwrap();
        let (head, body) = buf.split_once("\r\n\r\n").unwrap_or((buf.as_str(), ""));
        let status: u16 = head.split_whitespace().nth(1).unwrap().parse().unwrap();
        (status, head.to_string(), body.to_string())
    }

    /// The env the channel commands and the audit read, pointed at `state`.
    /// Field order matters: the saved env is restored while the lock is still held.
    pub(crate) struct Env {
        _saved: aoide_test_support::EnvSaver,
        _lock: std::sync::MutexGuard<'static, ()>,
    }

    pub(crate) fn env_guard(state: &Path) -> Env {
        let lock = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let saved = aoide_test_support::EnvSaver::capture(&["AOIDE_STATE_DIR", "AOIDE_AUDIT_LOG"]);
        std::env::set_var("AOIDE_STATE_DIR", state);
        std::env::set_var("AOIDE_AUDIT_LOG", state.join("log"));
        Env { _saved: saved, _lock: lock }
    }
}

#[cfg(test)]
mod tests {
    use super::testkit::*;
    use super::*;
    use aoide_channels::Store;
    use aoide_protocol::caller::Level;
    use serde_json::json;
    use std::io::{Read, Write};
    use std::net::SocketAddr;

    fn post(addr: SocketAddr, auth: Option<&str>, extra: &str, body: &Value) -> (u16, String, String) {
        let body = body.to_string();
        let auth = auth.map(|t| format!("Authorization: Bearer {t}\r\n")).unwrap_or_default();
        let raw = format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\n{auth}{extra}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        send(addr, &raw)
    }

    fn call(addr: SocketAddr, token: &str, name: &str, args: Value) -> Value {
        let (status, _, body) = post(
            addr,
            Some(token),
            "",
            &json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": args } }),
        );
        assert_eq!(status, 200, "{body}");
        let resp: Value = serde_json::from_str(&body).unwrap();
        let text = resp["result"]["content"][0]["text"].as_str().unwrap_or_else(|| panic!("{resp}"));
        serde_json::from_str(text).unwrap()
    }

    /// The one refusal or answer a call's Outcome carries: its status and message.
    fn outcome(addr: SocketAddr, token: &str, name: &str, args: Value) -> (String, String) {
        let out = call(addr, token, name, args);
        (out["status"].as_str().unwrap().to_string(), out["message"].as_str().unwrap().to_string())
    }

    fn list_names(addr: SocketAddr, token: &str) -> Vec<String> {
        let (status, _, body) = post(addr, Some(token), "", &json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }));
        assert_eq!(status, 200, "{body}");
        let resp: Value = serde_json::from_str(&body).unwrap();
        let mut names: Vec<String> =
            resp["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
        names.sort();
        names
    }


    #[test]
    fn no_token_is_401_with_the_bearer_challenge_and_nothing_else() {
        let f = fixture("no-token");
        let (status, head, body) = post(f.addr, None, "", &json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }));
        assert_eq!(status, 401, "{head}");
        assert!(head.contains("WWW-Authenticate: Bearer"), "{head}");
        assert_eq!(body, "{}");
    }

    #[test]
    fn a_wrong_or_removed_token_is_401() {
        let f = fixture("wrong");
        let _g = env_guard(&f.state);
        let token = mcp_tokens::mint(&f.tokens, "claude-7", Some("ana"), Level::Admin, 1).unwrap();
        let (status, _, _) = post(f.addr, Some("0000"), "", &json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }));
        assert_eq!(status, 401, "a wrong token");
        assert!(list_names(f.addr, &token).contains(&"channel.list".to_string()), "the right token works");
        assert!(mcp_tokens::remove(&f.tokens, "claude-7").unwrap());
        let (status, _, _) = post(f.addr, Some(&token), "", &json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }));
        assert_eq!(status, 401, "a removed token dies on the next request");
        std::fs::remove_dir_all(&f.state).ok();
    }

    #[test]
    fn a_request_with_an_origin_is_403_even_with_a_good_token() {
        let f = fixture("origin");
        let _g = env_guard(&f.state);
        let token = mcp_tokens::mint(&f.tokens, "claude-7", Some("ana"), Level::Admin, 1).unwrap();
        let (status, _, _) = post(
            f.addr,
            Some(&token),
            "Origin: http://evil.example\r\n",
            &json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
        );
        assert_eq!(status, 403);
    }

    #[test]
    fn get_is_405_and_another_path_is_404() {
        let f = fixture("routes");
        let _g = env_guard(&f.state);
        let (status, _, _) = send(f.addr, "GET /mcp HTTP/1.1\r\nHost: x\r\n\r\n");
        assert_eq!(status, 405);
        let (status, _, _) = send(f.addr, "POST /other HTTP/1.1\r\nHost: x\r\nContent-Length: 0\r\n\r\n");
        assert_eq!(status, 404);
    }

    #[test]
    fn tools_list_is_every_channel_tool_and_nothing_else() {
        let f = fixture("list");
        let _g = env_guard(&f.state);
        let agent = mcp_tokens::mint(&f.tokens, "claude-7", Some("ana"), Level::Admin, 1).unwrap();
        let person = mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 1).unwrap();
        let mut channel: Vec<String> = registry()
            .commands()
            .filter(|c| c.path.first() == Some(&"channel"))
            .map(|c| c.dotted())
            .collect();
        channel.sort();
        let names = list_names(f.addr, &agent);
        assert_eq!(names, channel);
        assert!(names.contains(&"channel.create".to_string()), "{names:?}");
        assert!(!names.contains(&"guide".to_string()), "{names:?}");
        assert_eq!(list_names(f.addr, &person), channel);
    }

    #[test]
    fn channel_post_over_the_door_is_authored_by_the_token_agent_with_its_person() {
        let f = fixture("post");
        let _g = env_guard(&f.state);
        let token = mcp_tokens::mint(&f.tokens, "claude-7", Some("ana"), Level::Admin, 1).unwrap();
        let out = call(f.addr, &token, "channel.post", json!({ "channel": "general", "text": "hello from the door" }));
        assert_eq!(out["status"], "ok", "{out}");
        let store = Store::open(&f.state.join("channels.db")).unwrap();
        let ch = store.channel_id("general").unwrap();
        let msgs = store.read(ch, "claude-7", 0, 10).unwrap();
        let last = msgs.last().expect("the post landed");
        assert_eq!((last.author.as_str(), last.person.as_str()), ("claude-7", "ana"));
        assert_eq!(last.text, "hello from the door");
    }

    #[test]
    fn a_non_channel_tool_is_an_error_and_is_never_dispatched() {
        let f = fixture("guide");
        let _g = env_guard(&f.state);
        let token = mcp_tokens::mint(&f.tokens, "claude-7", Some("ana"), Level::Admin, 1).unwrap();
        let before = GUIDE_RUNS.load(Ordering::SeqCst);
        let (status, _, body) = post(
            f.addr,
            Some(&token),
            "",
            &json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "guide", "arguments": {} } }),
        );
        assert_eq!(status, 200);
        let resp: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(resp["error"]["code"], -32602, "{resp}");
        assert_eq!(GUIDE_RUNS.load(Ordering::SeqCst), before, "guide never ran");
    }

    #[test]
    fn channel_wait_with_timeout_zero_returns_200_over_the_socket() {
        let f = fixture("wait");
        let _g = env_guard(&f.state);
        let token = mcp_tokens::mint(&f.tokens, "claude-7", Some("ana"), Level::Admin, 1).unwrap();
        let out = call(f.addr, &token, "channel.wait", json!({ "timeout": 0 }));
        assert_eq!(out["status"], "ok", "{out}");
    }

    #[test]
    fn a_person_token_posts_as_the_person() {
        let f = fixture("person");
        let _g = env_guard(&f.state);
        let store = Store::open(&f.state.join("channels.db")).unwrap();
        let token = mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 1).unwrap();
        let out = call(f.addr, &token, "channel.post", json!({ "channel": "general", "text": "as the person" }));
        assert_eq!(out["status"], "ok", "{out}");
        let ch = store.channel_id("general").unwrap();
        let last = store.read(ch, "ana", 0, 10).unwrap().pop().unwrap();
        assert_eq!((last.author.as_str(), last.person.as_str(), last.text.as_str()), ("ana", "ana", "as the person"));
    }

    /// A request whose `Origin` line is empty is still a browser's: 403.
    #[test]
    fn an_empty_origin_line_is_403() {
        let f = fixture("origin-empty");
        let token = mcp_tokens::mint(&f.tokens, "claude-7", Some("ana"), Level::Admin, 1).unwrap();
        let (status, _, _) = post(f.addr, Some(&token), "Origin:\r\n", &json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }));
        assert_eq!(status, 403);
    }

    /// A later `Origin` line cannot clear an earlier one: 403.
    #[test]
    fn a_later_empty_origin_line_does_not_clear_an_earlier_one() {
        let f = fixture("origin-later");
        let token = mcp_tokens::mint(&f.tokens, "claude-7", Some("ana"), Level::Admin, 1).unwrap();
        let (status, _, _) = post(
            f.addr,
            Some(&token),
            "Origin: x\r\nOrigin:\r\n",
            &json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
        );
        assert_eq!(status, 403);
    }

    /// The token is checked before the body is parsed: a body that is not JSON
    /// from a caller with no token, or the wrong one, is 401, never 400.
    #[test]
    fn auth_is_checked_before_the_body_is_parsed() {
        let f = fixture("auth-first");
        let not_json = "this is not json";
        let (status, _, _) = send(
            f.addr,
            &format!("POST /mcp HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{not_json}", not_json.len()),
        );
        assert_eq!(status, 401, "no token");
        let (status, _, _) = send(
            f.addr,
            &format!(
                "POST /mcp HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer 0000\r\nContent-Length: {}\r\n\r\n{not_json}",
                not_json.len()
            ),
        );
        assert_eq!(status, 401, "wrong token");
    }

    /// A client that sends headers and then stalls is answered within the read
    /// budget (a 400), and a normal request on a new connection still succeeds.
    /// This takes about the budget, 15 s.
    #[test]
    fn a_stalled_request_is_cut_within_the_read_budget() {
        let f = fixture("stall");
        let token = mcp_tokens::mint(&f.tokens, "claude-7", Some("ana"), Level::Admin, 1).unwrap();
        let started = Instant::now();
        let mut conn = TcpStream::connect(f.addr).unwrap();
        conn.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        conn.write_all(b"POST /mcp HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer t\r\nContent-Length: 1000\r\n\r\n0123456789").unwrap();
        let mut buf = String::new();
        let _ = conn.read_to_string(&mut buf);
        assert!(started.elapsed() < Duration::from_secs(20), "cut after {:?}", started.elapsed());
        assert!(buf.starts_with("HTTP/1.1 400"), "{buf}");
        assert!(list_names(f.addr, &token).contains(&"channel.list".to_string()), "the next request succeeds");
    }

    /// `channel.create` is open to the net door at admin: a member's token is refused
    /// by the gate, and nothing is created.
    #[test]
    fn each_layer_alone_refuses_channel_create() {
        let f = fixture("layers");
        let _g = env_guard(&f.state);
        // grant binds: the agent's token is granted member, its person is admin all round.
        let by_grant = mcp_tokens::mint(&f.tokens, "g-7", Some("ana"), Level::Member, 1).unwrap();
        // ceiling binds: the person's agents may get member at most.
        mcp_tokens::set_person(&f.tokens, "cy", Level::Admin, Level::Member).unwrap();
        let by_ceiling = mcp_tokens::mint(&f.tokens, "c-7", Some("cy"), Level::Admin, 1).unwrap();
        // clearance binds: the person may do member only.
        mcp_tokens::set_person(&f.tokens, "bo", Level::Member, Level::Admin).unwrap();
        let by_clearance = mcp_tokens::mint(&f.tokens, "k-7", Some("bo"), Level::Admin, 1).unwrap();
        for (token, name) in [(by_grant, "room-g"), (by_ceiling, "room-c"), (by_clearance, "room-k")] {
            let (status, message) = outcome(f.addr, &token, "channel.create", json!({ "name": name }));
            assert_eq!(status, "error", "{message}");
            assert!(message.contains("needs the admin level"), "{message}");
        }
        let store = Store::open(&f.state.join("channels.db")).unwrap();
        assert!(store.channel_id("room-g").is_err() && store.channel_id("room-c").is_err() && store.channel_id("room-k").is_err(), "no channel was created");
    }

    /// The ceiling is read on every request: lowering it cuts the agent's next call.
    #[test]
    fn lowering_a_ceiling_cuts_the_agent_on_its_next_request() {
        let f = fixture("ceiling");
        let _g = env_guard(&f.state);
        let token = mcp_tokens::mint(&f.tokens, "claude-7", Some("ana"), Level::Admin, 1).unwrap();
        assert_eq!(outcome(f.addr, &token, "channel.create", json!({ "name": "room-1" })).0, "ok");
        mcp_tokens::set_person(&f.tokens, "ana", Level::Admin, Level::Member).unwrap();
        let (status, message) = outcome(f.addr, &token, "channel.create", json!({ "name": "room-2" }));
        assert_eq!(status, "error", "{message}");
        assert_eq!(outcome(f.addr, &token, "channel.post", json!({ "channel": "general", "text": "still member" })).0, "ok");
        mcp_tokens::set_person(&f.tokens, "ana", Level::Admin, Level::ReadOnly).unwrap();
        let (status, message) = outcome(f.addr, &token, "channel.post", json!({ "channel": "general", "text": "no more" }));
        assert_eq!(status, "error", "{message}");
        assert!(message.contains("needs the member level"), "{message}");
        assert_eq!(outcome(f.addr, &token, "channel.read", json!({ "channel": "general" })).0, "ok");
    }

    /// A token minted before levels existed: its file has no grant and no person
    /// record, so it reads and cannot post.
    #[test]
    fn a_token_minted_before_levels_can_read_and_cannot_post() {
        let f = fixture("old");
        let _g = env_guard(&f.state);
        let token = "old-token-text";
        std::fs::write(
            &f.tokens,
            format!(
                r#"{{"tokens":[{{"id":"claude-7","person":"ana","kind":"agent","hash":"{}","created":1}}]}}"#,
                mcp_tokens::hash_of(token)
            ),
        )
        .unwrap();
        assert_eq!(outcome(f.addr, token, "channel.read", json!({ "channel": "general" })).0, "ok");
        let (status, message) = outcome(f.addr, token, "channel.post", json!({ "channel": "general", "text": "nope" }));
        assert_eq!(status, "error", "{message}");
    }

    /// A person's token acts at the person's clearance; the agent ceiling does not bind it.
    #[test]
    fn a_person_token_acts_at_the_persons_clearance() {
        let f = fixture("clearance");
        let _g = env_guard(&f.state);
        let token = mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 1).unwrap();
        mcp_tokens::set_person(&f.tokens, "ana", Level::ReadOnly, Level::Admin).unwrap();
        let (status, message) = outcome(f.addr, &token, "channel.post", json!({ "channel": "general", "text": "x" }));
        assert_eq!(status, "error", "{message}");
        assert!(message.contains("holds read-only"), "{message}");
        mcp_tokens::set_person(&f.tokens, "ana", Level::Member, Level::ReadOnly).unwrap();
        assert_eq!(outcome(f.addr, &token, "channel.post", json!({ "channel": "general", "text": "y" })).0, "ok");
    }

    /// `channel.seen` is read-only: a read-only token moves its own cursor.
    #[test]
    fn seen_works_at_read_only() {
        let f = fixture("seen");
        let _g = env_guard(&f.state);
        let poster = mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 1).unwrap();
        assert_eq!(outcome(f.addr, &poster, "channel.post", json!({ "channel": "general", "text": "one" })).0, "ok");
        let token = mcp_tokens::mint(&f.tokens, "claude-7", Some("ana"), Level::ReadOnly, 1).unwrap();
        assert_eq!(outcome(f.addr, &token, "channel.seen", json!({ "channel": "general", "number": 1 })).0, "ok");
    }

    /// Eight waits in flight for one token: a ninth wait is a 503, and a read
    /// is still answered, on this door and on the page's.
    #[test]
    fn eight_waits_in_flight_do_not_take_the_other_slots() {
        let f = fixture("cap");
        let _g = env_guard(&f.state);
        let token = mcp_tokens::mint(&f.tokens, "claude-7", Some("ana"), Level::Admin, 1).unwrap();
        let waiters: Vec<_> = (0..PER_CALLER)
            .map(|_| {
                let token = token.clone();
                let addr = f.addr;
                std::thread::spawn(move || call(addr, &token, "channel.wait", json!({ "timeout": 3 })))
            })
            .collect();
        let started = Instant::now();
        while f.shared.busy.lock().unwrap().get("claude-7").map_or(0, |b| b.wait) < PER_CALLER {
            assert!(started.elapsed() < Duration::from_secs(10), "the eight calls never went in flight");
            std::thread::sleep(Duration::from_millis(10));
        }
        let wait_nine = json!({ "jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": { "name": "channel.wait", "arguments": { "timeout": 0 } } });
        assert_eq!(post(f.addr, Some(&token), "", &wait_nine).0, 503, "a ninth wait");
        assert_eq!(outcome(f.addr, &token, "channel.list", json!({})).0, "ok", "a read on /mcp");
        assert_eq!(post(f.addr, Some(&token), "", &json!({ "jsonrpc": "2.0", "id": 10, "method": "tools/list" })).0, 200);
        let other = mcp_tokens::mint(&f.tokens, "claude-8", Some("ana"), Level::Admin, 1).unwrap();
        assert_eq!(outcome(f.addr, &other, "channel.list", json!({})).0, "ok", "another token has its own slots");
        for w in waiters {
            assert_eq!(w.join().unwrap()["status"], "ok");
        }
        assert_eq!(outcome(f.addr, &token, "channel.wait", json!({ "timeout": 0 })).0, "ok", "a wait slot is free again");
    }

    /// Eight other calls in flight: a ninth is a 503 on /mcp, and a wait still runs.
    #[test]
    fn a_ninth_other_call_in_flight_is_503_and_a_wait_is_not_taken() {
        let f = fixture("cap-other");
        let _g = env_guard(&f.state);
        let token = mcp_tokens::mint(&f.tokens, "claude-7", Some("ana"), Level::Admin, 1).unwrap();
        let held: Vec<_> = (0..PER_CALLER).map(|_| f.shared.enter("claude-7", Call::Other).expect("a free slot")).collect();
        assert!(f.shared.enter("claude-7", Call::Other).is_none(), "a ninth other call is refused");
        let (status, _, _) = post(
            f.addr,
            Some(&token),
            "",
            &json!({ "jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": { "name": "channel.list", "arguments": {} } }),
        );
        assert_eq!(status, 503);
        assert_eq!(outcome(f.addr, &token, "channel.wait", json!({ "timeout": 0 })).0, "ok", "a wait has its own slots");
        drop(held);
        assert_eq!(outcome(f.addr, &token, "channel.list", json!({})).0, "ok", "an other slot is free again");
        assert!(f.shared.busy.lock().unwrap().is_empty(), "both counts at 0 remove the entry");
    }
}
