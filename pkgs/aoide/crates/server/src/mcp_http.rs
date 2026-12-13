//! The MCP HTTP door (`aoide mcp serve --http`): the channel tools over
//! loopback HTTP, behind a token from `mcp_tokens`.
//!
//! It binds 127.0.0.1 only and has no bind flag; a tunnel or Tailscale fronts it.
//! `POST /mcp` takes one JSON-RPC message and answers with one `application/json`
//! response, through the same per-message handler stdio uses. Each call runs
//! inside `with_net_caller`, so the gate and the audit apply as on stdio. Only
//! commands of kind `channel` are offered or callable here.

use std::io::{self, BufReader};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use aoide_protocol::caller::{with_net_caller, NetCaller, NetKind};
use aoide_protocol::registry::{Command, Registry};
use aoide_protocol::wire::JsonRpcResponse;
use aoide_protocol::{Door, Invocation};
use serde_json::Value;

use crate::a2a::{parse_http_request, write_http_response_with, ConnGuard, HttpRequest, IN_FLIGHT, MAX_CONN};
use crate::mcp::{handle_scoped, DispatchFn};
use crate::mcp_tokens::{self, Token};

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

/// The one route this door serves.
const ROUTE: &str = "/mcp";

/// Bind `127.0.0.1:port` and serve until the process ends.
pub fn serve(registry: &'static Registry, dispatch: DispatchFn, port: u16) -> io::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    serve_on(listener, registry, dispatch, mcp_tokens::path())
}

/// [`serve`] on a listener the caller already bound, with the token file named.
pub fn serve_on(listener: TcpListener, registry: &'static Registry, dispatch: DispatchFn, tokens: PathBuf) -> io::Result<()> {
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
        let tokens = tokens.clone();
        std::thread::spawn(move || {
            let _guard = ConnGuard;
            if let Err(e) = handle_connection(stream, registry, dispatch, &tokens) {
                eprintln!("aoide mcp serve: connection error: {e}");
            }
        });
    }
    Ok(())
}

/// One response, before it is written: status, body and any extra headers.
struct Reply {
    status: u16,
    body: Vec<u8>,
    extra: Vec<(&'static str, String)>,
}

impl Reply {
    fn empty(status: u16) -> Self {
        Reply { status, body: b"{}".to_vec(), extra: Vec::new() }
    }

    fn json(status: u16, value: &Value) -> Self {
        Reply { status, body: value.to_string().into_bytes(), extra: Vec::new() }
    }

    fn unauthorized() -> Self {
        Reply { extra: vec![("WWW-Authenticate", "Bearer".to_string())], ..Reply::empty(401) }
    }
}

fn handle_connection(stream: TcpStream, registry: &'static Registry, dispatch: DispatchFn, tokens: &Path) -> io::Result<()> {
    let until = Instant::now() + READ_BUDGET;
    let source = Deadline { inner: stream.try_clone()?, stream: stream.try_clone()?, until };
    let mut reader = BufReader::new(source);
    let mut writer = stream;
    let reply = match parse_http_request(&mut reader, Instant::now()) {
        Ok(req) => route(&req, registry, dispatch, tokens),
        Err(e) if e.idle => return Ok(()),
        Err(e) => Reply::empty(e.status),
    };
    writer.set_write_timeout(Some(WRITE_TIMEOUT))?;
    write_http_response_with(&mut writer, reply.status, &reply.body, &reply.extra)
}

/// What a request is answered with, in this order: its route and method, the
/// `Origin` refusal (a browser's request, never an agent's), the bearer token,
/// the JSON-RPC body, then the call itself.
fn route(req: &HttpRequest, registry: &'static Registry, dispatch: DispatchFn, tokens: &Path) -> Reply {
    if req.path != ROUTE {
        return Reply::empty(404);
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
    let held = match mcp_tokens::authenticate(tokens, presented) {
        Ok(Some(held)) => held,
        Ok(None) | Err(_) => return Reply::unauthorized(),
    };
    let body: Value = match serde_json::from_slice(&req.body) {
        Ok(v) => v,
        Err(e) => {
            let resp = JsonRpcResponse::err(Value::Null, -32700, format!("parse error: {e}"));
            return Reply::json(400, &serde_json::to_value(resp).expect("JsonRpcResponse always serializes"));
        }
    };
    let net = net_caller(&held);
    let call = |inv: &Invocation| with_net_caller(net.clone(), || dispatch(inv));
    match handle_scoped(&body, registry, call, &in_scope) {
        Some(resp) => Reply::json(200, &resp),
        None => Reply { status: 202, body: Vec::new(), extra: Vec::new() },
    }
}

/// The commands this door offers and calls: channel-kind commands that open to MCP.
fn in_scope(c: &Command) -> bool {
    c.kind == "channel" && c.opens(Door::Mcp)
}

/// The identity a token's call acts as. A person's token is that person.
fn net_caller(held: &Token) -> NetCaller {
    let kind = if held.kind == "person" { NetKind::Person } else { NetKind::Agent };
    NetCaller { agent: held.id.clone(), person: held.person.clone(), kind }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aoide_channels::{Kind as ChannelKind, Store, Who};
    use aoide_protocol::output::Outcome;
    use aoide_protocol::registry::cmd;
    use aoide_protocol::Door;
    use serde_json::json;
    use std::io::{Read, Write};
    use std::net::SocketAddr;
    use std::sync::atomic::AtomicUsize;
    use std::sync::OnceLock;

    static GUIDE_RUNS: AtomicUsize = AtomicUsize::new(0);

    fn guide_handler(_inv: &Invocation) -> Outcome {
        GUIDE_RUNS.fetch_add(1, Ordering::SeqCst);
        Outcome::ok("guide", "onboarding")
    }

    /// The channel commands and one non-channel command (`guide`), both open to MCP.
    fn registry() -> &'static Registry {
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

    fn dispatch(inv: &Invocation) -> Outcome {
        registry().get(&inv.path).expect("a registered command").invoke("aoide", inv)
    }

    struct Fixture {
        addr: SocketAddr,
        tokens: PathBuf,
        state: PathBuf,
    }

    /// A door on a fresh loopback port, with a state dir holding a channel
    /// `general` that `ana` created and `claude-7` (an agent acting for `ana`)
    /// is a member of. Run it under the env lock: the channel commands read
    /// `AOIDE_STATE_DIR`.
    fn fixture(tag: &str) -> Fixture {
        let state = aoide_test_support::unique_tmp(&format!("mcp-http-{tag}"));
        std::fs::create_dir_all(&state).unwrap();
        let store = Store::open(&state.join("channels.db")).unwrap();
        let ana = Who { id: "ana".into(), person: "ana".into(), kind: ChannelKind::Person };
        let general = store.create_channel(&ana, "general", "").unwrap();
        let claude = Who { id: "claude-7".into(), person: "ana".into(), kind: ChannelKind::Agent };
        store.add_member(general, "ana", &claude, true, true).unwrap();
        let tokens = state.join("mcp-tokens.json");
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let door_tokens = tokens.clone();
        std::thread::spawn(move || {
            let _ = serve_on(listener, registry(), dispatch, door_tokens);
        });
        Fixture { addr, tokens, state }
    }

    /// Send one raw request; read the status, the header block and the body.
    fn send(addr: SocketAddr, raw: &str) -> (u16, String, String) {
        let mut conn = TcpStream::connect(addr).unwrap();
        conn.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        conn.write_all(raw.as_bytes()).unwrap();
        let mut buf = String::new();
        conn.read_to_string(&mut buf).unwrap();
        let (head, body) = buf.split_once("\r\n\r\n").unwrap_or((buf.as_str(), ""));
        let status: u16 = head.split_whitespace().nth(1).unwrap().parse().unwrap();
        (status, head.to_string(), body.to_string())
    }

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

    fn list_names(addr: SocketAddr, token: &str) -> Vec<String> {
        let (status, _, body) = post(addr, Some(token), "", &json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }));
        assert_eq!(status, 200, "{body}");
        let resp: Value = serde_json::from_str(&body).unwrap();
        let mut names: Vec<String> =
            resp["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
        names.sort();
        names
    }

    /// The env the channel commands and the audit read, pointed at `state`.
    /// Field order matters: the saved env is restored while the lock is still held.
    struct Env {
        _saved: aoide_test_support::EnvSaver,
        _lock: std::sync::MutexGuard<'static, ()>,
    }

    fn env_guard(state: &Path) -> Env {
        let lock = crate::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let saved = aoide_test_support::EnvSaver::capture(&["AOIDE_STATE_DIR", "AOIDE_AUDIT_LOG"]);
        std::env::set_var("AOIDE_STATE_DIR", state);
        std::env::set_var("AOIDE_AUDIT_LOG", state.join("log"));
        Env { _saved: saved, _lock: lock }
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
        let token = mcp_tokens::mint(&f.tokens, "claude-7", Some("ana"), 1).unwrap();
        let (status, _, _) = post(f.addr, Some("0000"), "", &json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }));
        assert_eq!(status, 401, "a wrong token");
        assert_eq!(list_names(f.addr, &token).len(), 8, "the right token works");
        assert!(mcp_tokens::remove(&f.tokens, "claude-7").unwrap());
        let (status, _, _) = post(f.addr, Some(&token), "", &json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }));
        assert_eq!(status, 401, "a removed token dies on the next request");
        std::fs::remove_dir_all(&f.state).ok();
    }

    #[test]
    fn a_request_with_an_origin_is_403_even_with_a_good_token() {
        let f = fixture("origin");
        let _g = env_guard(&f.state);
        let token = mcp_tokens::mint(&f.tokens, "claude-7", Some("ana"), 1).unwrap();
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
    fn tools_list_is_exactly_the_eight_channel_tools_for_an_agent_and_a_person() {
        let f = fixture("list");
        let _g = env_guard(&f.state);
        let agent = mcp_tokens::mint(&f.tokens, "claude-7", Some("ana"), 1).unwrap();
        let person = mcp_tokens::mint(&f.tokens, "ana", None, 1).unwrap();
        let eight = [
            "channel.list", "channel.pin", "channel.pins", "channel.post", "channel.read", "channel.seen",
            "channel.unread", "channel.wait",
        ];
        assert_eq!(list_names(f.addr, &agent), eight);
        assert_eq!(list_names(f.addr, &person), eight);
    }

    #[test]
    fn channel_post_over_the_door_is_authored_by_the_token_agent_with_its_person() {
        let f = fixture("post");
        let _g = env_guard(&f.state);
        let token = mcp_tokens::mint(&f.tokens, "claude-7", Some("ana"), 1).unwrap();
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
        let token = mcp_tokens::mint(&f.tokens, "claude-7", Some("ana"), 1).unwrap();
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
        let token = mcp_tokens::mint(&f.tokens, "claude-7", Some("ana"), 1).unwrap();
        let out = call(f.addr, &token, "channel.wait", json!({ "timeout": 0 }));
        assert_eq!(out["status"], "ok", "{out}");
    }

    #[test]
    fn a_person_token_posts_as_the_person() {
        let f = fixture("person");
        let _g = env_guard(&f.state);
        let store = Store::open(&f.state.join("channels.db")).unwrap();
        let token = mcp_tokens::mint(&f.tokens, "ana", None, 1).unwrap();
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
        let token = mcp_tokens::mint(&f.tokens, "claude-7", Some("ana"), 1).unwrap();
        let (status, _, _) = post(f.addr, Some(&token), "Origin:\r\n", &json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }));
        assert_eq!(status, 403);
    }

    /// A later `Origin` line cannot clear an earlier one: 403.
    #[test]
    fn a_later_empty_origin_line_does_not_clear_an_earlier_one() {
        let f = fixture("origin-later");
        let token = mcp_tokens::mint(&f.tokens, "claude-7", Some("ana"), 1).unwrap();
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

    /// `channel.create` is channel-kind but closed to MCP: the same unknown-tool
    /// error `guide` gets, and no channel is created.
    #[test]
    fn channel_create_over_the_door_is_an_unknown_tool_and_creates_nothing() {
        let f = fixture("create");
        let token = mcp_tokens::mint(&f.tokens, "claude-7", Some("ana"), 1).unwrap();
        let _g = env_guard(&f.state);
        let (status, _, body) = post(
            f.addr,
            Some(&token),
            "",
            &json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "channel.create", "arguments": { "name": "newroom" } } }),
        );
        assert_eq!(status, 200);
        let resp: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(resp["error"]["code"], -32602, "{resp}");
        let store = Store::open(&f.state.join("channels.db")).unwrap();
        assert!(store.channel_id("newroom").is_err(), "no channel was created");
    }

    /// A client that sends headers and then stalls is answered within the read
    /// budget (a 400), and a normal request on a new connection still succeeds.
    /// This takes about the budget, 15 s.
    #[test]
    fn a_stalled_request_is_cut_within_the_read_budget() {
        let f = fixture("stall");
        let token = mcp_tokens::mint(&f.tokens, "claude-7", Some("ana"), 1).unwrap();
        let started = Instant::now();
        let mut conn = TcpStream::connect(f.addr).unwrap();
        conn.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        conn.write_all(b"POST /mcp HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer t\r\nContent-Length: 1000\r\n\r\n0123456789").unwrap();
        let mut buf = String::new();
        let _ = conn.read_to_string(&mut buf);
        assert!(started.elapsed() < Duration::from_secs(20), "cut after {:?}", started.elapsed());
        assert!(buf.starts_with("HTTP/1.1 400"), "{buf}");
        assert_eq!(list_names(f.addr, &token).len(), 8, "the next request succeeds");
    }
}
