//! The channel page's door: the page at `/`, its three files, and its API behind
//! a session cookie. It shares the listener of `mcp_http` and answers only the
//! names it was started with, and only API requests the browser marks as its
//! own page's (`Sec-Fetch-Site: same-origin`).
//!
//! A session holds the token's id and hash, in memory, and nothing else. The
//! caller is rebuilt from the tokens file on every request, so a removed,
//! re-minted or lowered token changes the next call. A session ends after
//! `SESSION_LIFE`, at sign-out, or with the process. The cookie is scoped to the
//! host, not the port: another listener on 127.0.0.1 that lures the person can
//! receive it.

use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use aoide_protocol::caller::{with_net_caller, NetCaller, NetKind};
use aoide_protocol::output::{Fix, Kind, Outcome};
use aoide_protocol::registry::Registry;
use aoide_protocol::untrusted::visible;
use aoide_protocol::{Door, Invocation};
use serde_json::{json, Value};

use crate::a2a::HttpRequest;
use crate::mcp::{call_scoped, DispatchFn};
use crate::mcp_http::{in_scope, Call, Reply, State, WAIT_TOOL};
use crate::mcp_tokens;

const COOKIE: &str = "aoide_session";
const SESSION_LIFE: Duration = Duration::from_secs(7 * 24 * 3600);
const PER_TOKEN_SESSIONS: usize = 8;
const CSP: &str = "default-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'";

/// The page's paths: route, content type and bytes. Nothing is read from disk.
const FILES: &[(&str, &str, &[u8])] = &[
    ("/", "text/html; charset=utf-8", include_bytes!("../web/index.html")),
    ("/app.css", "text/css; charset=utf-8", include_bytes!("../web/app.css")),
    ("/app.js", "text/javascript; charset=utf-8", include_bytes!("../web/app.js")),
];

/// The page's door: the names it answers to, and the sessions open on it.
pub(crate) struct Web {
    hosts: Vec<String>,
    sessions: Mutex<HashMap<String, Session>>,
}

/// One open session, keyed in the map by the hash of its cookie value.
struct Session {
    id: String,
    hash: String,
    expires: SystemTime,
}

impl Web {
    pub(crate) fn new(extra_hosts: Vec<String>) -> Web {
        let mut hosts = vec!["127.0.0.1".to_string()];
        hosts.extend(extra_hosts.into_iter().map(|h| h.to_ascii_lowercase()));
        Web { hosts, sessions: Mutex::new(HashMap::new()) }
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, Session>> {
        self.sessions.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Open a session for the token with hash `hash`, held by `id`: the cookie
    /// value. Expired sessions go first; when `id` holds `PER_TOKEN_SESSIONS`,
    /// its own soonest-expiring one goes. No other id's session is touched.
    fn open(&self, id: &str, hash: &str, now: SystemTime) -> io::Result<String> {
        let mut raw = [0u8; 32];
        aoide_protocol::host_random::fill(&mut raw)?;
        let value = aoide_storage::seal::hex_encode(&raw);
        let mut sessions = self.lock();
        sessions.retain(|_, s| s.expires > now);
        if sessions.values().filter(|s| s.id == id).count() >= PER_TOKEN_SESSIONS {
            let soonest = sessions
                .iter()
                .filter(|(_, s)| s.id == id)
                .min_by_key(|(_, s)| s.expires)
                .map(|(key, _)| key.clone());
            if let Some(key) = soonest {
                sessions.remove(&key);
            }
        }
        sessions.insert(
            mcp_tokens::hash_of(&value),
            Session { id: id.to_string(), hash: hash.to_string(), expires: now + SESSION_LIFE },
        );
        Ok(value)
    }

    /// The person a request's cookie opens, now. Every `aoide_session` pair is
    /// tried in order. A pair that matches nothing is skipped; an expired session
    /// is removed; a session whose token is gone, re-minted or no longer a
    /// person's is removed. A tokens file that cannot be read opens nothing and
    /// removes nothing: the session is kept for the next request.
    fn find(&self, cookie: Option<&str>, tokens: &Path, now: SystemTime) -> Option<NetCaller> {
        for value in session_values(cookie) {
            let key = mcp_tokens::hash_of(value);
            let held = {
                let mut sessions = self.lock();
                let found = sessions.get(&key).map(|s| (s.expires <= now, s.id.clone(), s.hash.clone()));
                match found {
                    None => None,
                    Some((true, _, _)) => {
                        sessions.remove(&key);
                        None
                    }
                    Some((false, id, hash)) => Some((id, hash)),
                }
            };
            let Some((id, hash)) = held else { continue };
            match mcp_tokens::resolve_held(tokens, &id, &hash) {
                Ok(Some(net)) if net.kind == NetKind::Person => return Some(net),
                Ok(_) => {
                    self.lock().remove(&key);
                }
                Err(_) => {}
            }
        }
        None
    }

    /// Drop every session the request's cookie names.
    fn close(&self, cookie: Option<&str>) {
        let mut sessions = self.lock();
        for value in session_values(cookie) {
            sessions.remove(&mcp_tokens::hash_of(value));
        }
    }
}

/// The value of every `aoide_session` pair in a `Cookie` header, in order.
fn session_values(cookie: Option<&str>) -> impl Iterator<Item = &str> {
    cookie.unwrap_or("").split(';').filter_map(|pair| pair.trim().strip_prefix(COOKIE)?.strip_prefix('='))
}

/// The name a `Host` line names: lowercased, with a trailing `:<port>` removed.
fn host_name(host: Option<&str>) -> String {
    let lower = host.unwrap_or("").to_ascii_lowercase();
    let bare = lower
        .rsplit_once(':')
        .filter(|(_, port)| !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()))
        .map(|(name, _)| name.to_string());
    bare.unwrap_or(lower)
}

fn headers(cache: &'static str) -> Vec<(&'static str, String)> {
    vec![
        ("Content-Security-Policy", CSP.to_string()),
        ("X-Content-Type-Options", "nosniff".to_string()),
        ("Referrer-Policy", "no-referrer".to_string()),
        ("Cross-Origin-Resource-Policy", "same-origin".to_string()),
        ("Cache-Control", cache.to_string()),
    ]
}

fn reply(status: u16, content_type: &'static str, body: Vec<u8>, cache: &'static str) -> Reply {
    Reply { status, body, extra: headers(cache), content_type }
}

fn api(status: u16, body: &Value) -> Reply {
    reply(status, "application/json", body.to_string().into_bytes(), "no-store")
}

fn refusal(status: u16, what: String, why: &str, fix: &str) -> Reply {
    api(status, &json!({ "refusal": { "what": what, "why": why, "fix": { "none": fix } } }))
}

/// The cookie line: HttpOnly, SameSite=Strict, scoped to the API. `Secure` on
/// every name but 127.0.0.1, which the browser may send over plain HTTP.
fn set_cookie(value: &str, name: &str, max_age: u64) -> String {
    let secure = if name == "127.0.0.1" { "" } else { "; Secure" };
    format!("{COOKIE}={value}; HttpOnly; SameSite=Strict; Path=/api; Max-Age={max_age}{secure}")
}

/// Answer one request on the page's paths. Order: the path, the method, the
/// `Host` name, the file, then for `/api/*` the fetch-site rule and the route.
pub(crate) fn route(req: &HttpRequest, registry: &'static Registry, dispatch: DispatchFn, state: &Arc<State>) -> Reply {
    let path = req.path.split('?').next().unwrap_or_default();
    let (known, get) = match path {
        "/" | "/app.css" | "/app.js" | "/api/me" => (true, true),
        "/api/signin" | "/api/signout" | "/api/call" => (true, false),
        _ => (false, false),
    };
    if !known {
        return api(404, &json!({}));
    }
    let wanted = if get { "GET" } else { "POST" };
    if req.method != wanted {
        return api(405, &json!({}));
    }
    let name = host_name(req.host.as_deref());
    if !state.web.hosts.contains(&name) {
        return refusal(
            403,
            format!("This door does not answer to `{}`.", visible(&name)),
            "it answers 127.0.0.1 and the names it was started with",
            "open the page at 127.0.0.1, or start the door with --host and that name",
        );
    }
    if let Some(&(_, content_type, bytes)) = FILES.iter().find(|(p, _, _)| *p == path) {
        return reply(200, content_type, bytes.to_vec(), "no-cache");
    }
    if req.sec_fetch_site.as_deref() != Some("same-origin") {
        return refusal(
            403,
            "This request did not come from the page.".to_string(),
            "the page's API answers only requests the browser marks same-origin",
            "open the page at the address the door serves, in a current browser",
        );
    }
    match path {
        "/api/signin" => signin(req, state, &name),
        "/api/signout" => {
            state.web.close(req.cookie.as_deref());
            let mut out = api(200, &json!({}));
            out.extra.push(("Set-Cookie", set_cookie("", &name, 0)));
            out
        }
        "/api/me" => match state.web.find(req.cookie.as_deref(), &state.tokens, SystemTime::now()) {
            Some(net) => api(200, &json!({ "id": net.agent, "person": net.person, "kind": "person" })),
            None => api(401, &json!({})),
        },
        _ => call(req, registry, dispatch, state),
    }
}

/// Sign-in takes only a person's token, from a JSON body. An agent's token is a
/// refusal; a wrong one is a bare 401. The cookie is random and derives from nothing.
fn signin(req: &HttpRequest, state: &Arc<State>, name: &str) -> Reply {
    let token = serde_json::from_slice::<Value>(&req.body)
        .ok()
        .and_then(|v| v.get("token").and_then(Value::as_str).map(str::to_string));
    let Some(token) = token else { return api(401, &json!({})) };
    match mcp_tokens::resolve(&state.tokens, &token) {
        Ok(Some(net)) if net.kind == NetKind::Person => {
            match state.web.open(&net.agent, &mcp_tokens::hash_of(&token), SystemTime::now()) {
                Ok(value) => {
                    let mut out = api(200, &json!({}));
                    out.extra.push(("Set-Cookie", set_cookie(&value, name, SESSION_LIFE.as_secs())));
                    out
                }
                Err(_) => api(503, &json!({})),
            }
        }
        Ok(Some(_)) => refusal(
            403,
            "That token belongs to an agent.".to_string(),
            "the page signs in people; an agent uses the MCP door",
            "sign in with your own token",
        ),
        Ok(None) | Err(_) => api(401, &json!({})),
    }
}

/// One channel command, as the person the cookie opens. The gate and the audit
/// are the ones the MCP door uses. A tool outside the channel set is a refusal
/// and never runs.
fn call(req: &HttpRequest, registry: &'static Registry, dispatch: DispatchFn, state: &Arc<State>) -> Reply {
    let Some(net) = state.web.find(req.cookie.as_deref(), &state.tokens, SystemTime::now()) else {
        return api(401, &json!({}));
    };
    let parsed = serde_json::from_slice::<Value>(&req.body);
    let kind = match &parsed {
        Ok(body) if body.get("tool").and_then(Value::as_str) == Some(WAIT_TOOL) => Call::Wait,
        _ => Call::Other,
    };
    let Some(_slot) = state.enter(&net.agent, kind) else {
        return api(503, &json!({}));
    };
    let Ok(body) = parsed else {
        return api(400, &json!({}));
    };
    let Some(tool) = body.get("tool").and_then(Value::as_str) else {
        return api(400, &json!({}));
    };
    let arguments = body.get("arguments").cloned().unwrap_or_else(|| json!({}));
    let run = |inv: &Invocation| with_net_caller(net.clone(), || dispatch(inv));
    let out = match call_scoped(tool, &arguments, registry, Door::Net, run, &in_scope) {
        Some(outcome) => serde_json::to_vec(&outcome).expect("an Outcome always serializes"),
        None => {
            let shown = visible(tool);
            let outcome = Outcome::refuse(
                shown.clone(),
                Kind::Usage,
                format!("No tool named `{shown}`."),
                "the page reaches the channel commands only",
                Fix::None("reload the page; if it persists it is a fault in the page"),
            );
            serde_json::to_vec(&outcome).expect("an Outcome always serializes")
        }
    };
    reply(200, "application/json", out, "no-store")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp_http::testkit::{env_guard, fixture, fixture_with_hosts, send, GUIDE_RUNS};
    use crate::mcp_http::PER_CALLER;
    use aoide_channels::Store;
    use aoide_protocol::caller::Level;
    use std::net::SocketAddr;
    use std::sync::atomic::Ordering;
    use std::time::Instant;

    /// The headers `route` promises on every reply, and no CORS header; a 204 is
    /// never sent.
    fn assert_promised_headers(status: u16, head: &str) {
        assert_ne!(status, 204, "{head}");
        let promised = [
            format!("Content-Security-Policy: {CSP}"),
            "X-Content-Type-Options: nosniff".to_string(),
            "Referrer-Policy: no-referrer".to_string(),
            "Cross-Origin-Resource-Policy: same-origin".to_string(),
        ];
        for line in promised {
            assert!(head.contains(&line), "{line}: {head}");
        }
        let cache = head.lines().find_map(|l| l.strip_prefix("Cache-Control: ")).unwrap_or_else(|| panic!("{head}"));
        assert!(cache == "no-cache" || cache == "no-store", "{head}");
        assert!(!head.to_ascii_lowercase().contains("access-control-"), "{head}");
    }

    /// One request over the socket. `Host` names `127.0.0.1:<port>`, and
    /// `Sec-Fetch-Site: same-origin` is sent unless `extra` names its own.
    fn page(addr: SocketAddr, method: &str, path: &str, extra: &str, body: &str) -> (u16, String, String) {
        let fetch = if extra.contains("Sec-Fetch-Site") { "" } else { "Sec-Fetch-Site: same-origin\r\n" };
        let raw = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n{fetch}{extra}Content-Length: {}\r\n\r\n{body}",
            addr.port(),
            body.len()
        );
        send(addr, &raw)
    }

    fn json_of(body: &str) -> Value {
        serde_json::from_str(body).unwrap_or_else(|e| panic!("not JSON ({e}): {body}"))
    }

    /// The `aoide_session=<value>` pair a sign-in answer sets.
    fn cookie_of(head: &str) -> String {
        head.lines()
            .find_map(|l| l.strip_prefix("Set-Cookie: "))
            .and_then(|v| v.split(';').next())
            .unwrap_or_else(|| panic!("no cookie in {head}"))
            .to_string()
    }

    fn sign_in(addr: SocketAddr, token: &str) -> String {
        let (status, head, body) = page(addr, "POST", "/api/signin", "", &json!({ "token": token }).to_string());
        assert_eq!(status, 200, "{body}");
        cookie_of(&head)
    }

    fn call_page(addr: SocketAddr, cookie: &str, tool: &str, arguments: Value) -> (u16, String, String) {
        let body = json!({ "tool": tool, "arguments": arguments }).to_string();
        page(addr, "POST", "/api/call", &format!("Cookie: {cookie}\r\n"), &body)
    }

    #[test]
    fn the_root_is_the_page_with_its_type_and_every_security_header() {
        let f = fixture("root");
        let (status, head, body) = page(f.addr, "GET", "/", "", "");
        assert_eq!(status, 200, "{head}");
        assert!(head.contains("Content-Type: text/html; charset=utf-8"), "{head}");
        assert!(
            head.contains("Content-Security-Policy: default-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'"),
            "{head}"
        );
        for line in ["X-Content-Type-Options: nosniff", "Referrer-Policy: no-referrer", "Cross-Origin-Resource-Policy: same-origin", "Cache-Control: no-cache"] {
            assert!(head.contains(line), "{line}: {head}");
        }
        assert_eq!(body.as_bytes(), &include_bytes!("../web/index.html")[..]);
    }

    #[test]
    fn app_js_is_javascript_and_app_css_is_css_byte_for_byte() {
        let f = fixture("files");
        let (status, head, body) = page(f.addr, "GET", "/app.js", "", "");
        assert_eq!(status, 200, "{head}");
        assert!(head.contains("Content-Type: text/javascript; charset=utf-8"), "{head}");
        assert_eq!(body.as_bytes(), &include_bytes!("../web/app.js")[..]);
        let (status, head, body) = page(f.addr, "GET", "/app.css", "", "");
        assert_eq!(status, 200, "{head}");
        assert!(head.contains("Content-Type: text/css; charset=utf-8"), "{head}");
        assert_eq!(body.as_bytes(), &include_bytes!("../web/app.css")[..]);
    }

    #[test]
    fn dev_the_readme_and_every_other_path_are_404() {
        let f = fixture("paths");
        for path in ["/dev/mock.js", "/README.md", "/index.html", "/app.js/", "/..%2fdev/mock.js", "/web/dev/mock.js"] {
            let (status, head, _) = page(f.addr, "GET", path, "", "");
            assert_eq!(status, 404, "{path}: {head}");
        }
    }

    #[test]
    fn a_query_does_not_hide_the_page() {
        let f = fixture("query");
        let (status, _, _) = page(f.addr, "GET", "/?mock", "", "");
        assert_eq!(status, 200);
    }

    #[test]
    fn localhost_and_any_unnamed_host_are_403_on_the_page_and_the_api() {
        let f = fixture("hosts");
        let p = f.addr.port();
        let cases = [
            format!("GET / HTTP/1.1\r\nHost: localhost:{p}\r\nSec-Fetch-Site: same-origin\r\n\r\n"),
            "GET / HTTP/1.1\r\nSec-Fetch-Site: same-origin\r\n\r\n".to_string(),
            format!("GET /api/me HTTP/1.1\r\nHost: localhost:{p}\r\nSec-Fetch-Site: same-origin\r\n\r\n"),
            format!("POST /api/signin HTTP/1.1\r\nHost: localhost:{p}\r\nSec-Fetch-Site: same-origin\r\nContent-Length: 2\r\n\r\n{{}}"),
            format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{p}\r\nHost: 127.0.0.1:{p}\r\nSec-Fetch-Site: same-origin\r\n\r\n"),
        ];
        for raw in cases {
            let (status, head, body) = send(f.addr, &raw);
            assert_eq!(status, 403, "{raw}\n{head}");
            assert!(body.contains("does not answer to"), "{body}");
        }
    }

    #[test]
    fn a_named_host_is_answered_and_its_cookie_is_secure() {
        let f = fixture_with_hosts("named", vec!["Tunnel.Example".to_string()]);
        let minted = mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 1).unwrap();
        let raw = "GET / HTTP/1.1\r\nHost: tunnel.example\r\nSec-Fetch-Site: same-origin\r\n\r\n";
        let (status, head, _) = send(f.addr, raw);
        assert_eq!(status, 200, "{head}");
        let body = json!({ "token": minted }).to_string();
        let raw = format!(
            "POST /api/signin HTTP/1.1\r\nHost: tunnel.example:443\r\nSec-Fetch-Site: same-origin\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        let (status, head, _) = send(f.addr, &raw);
        assert_eq!(status, 200, "{head}");
        assert!(head.contains("; Secure"), "{head}");
        let (status, head, _) = page(f.addr, "POST", "/api/signin", "", &body);
        assert_eq!(status, 200, "{head}");
        assert!(!head.contains("Secure"), "the 127.0.0.1 cookie is not Secure: {head}");
    }

    #[test]
    fn a_wrong_token_or_a_form_body_is_401_and_sets_no_cookie() {
        let f = fixture("wrong");
        let token = mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 1).unwrap();
        let (status, head, body) = page(f.addr, "POST", "/api/signin", "", &json!({ "token": "0000" }).to_string());
        assert_eq!((status, body.as_str()), (401, "{}"), "{head}");
        assert!(!head.contains("Set-Cookie"), "{head}");
        let (status, head, _) = page(f.addr, "POST", "/api/signin", "", &format!("token={token}"));
        assert_eq!(status, 401, "{head}");
        assert!(!head.contains("Set-Cookie"), "{head}");
    }

    #[test]
    fn an_agent_token_is_403_with_a_refusal_and_sets_no_cookie() {
        let f = fixture("agent-signin");
        let token = mcp_tokens::mint(&f.tokens, "claude-7", Some("ana"), Level::Admin, 1).unwrap();
        let (status, head, body) = page(f.addr, "POST", "/api/signin", "", &json!({ "token": token }).to_string());
        assert_eq!(status, 403, "{head}");
        assert_eq!(json_of(&body)["refusal"]["what"], "That token belongs to an agent.", "{body}");
        assert!(!head.contains("Set-Cookie"), "{head}");
    }

    #[test]
    fn a_person_token_signs_in_and_the_cookie_is_httponly_strict_and_neither_the_token_nor_its_hash() {
        let f = fixture("person-signin");
        let token = mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 1).unwrap();
        let (status, head, body) = page(f.addr, "POST", "/api/signin", "", &json!({ "token": token }).to_string());
        assert_eq!(status, 200, "{body}");
        assert_eq!(body, "{}");
        let line = head.lines().find(|l| l.starts_with("Set-Cookie: ")).expect("a cookie");
        for attr in ["HttpOnly", "SameSite=Strict", "Path=/api", "Max-Age=604800"] {
            assert!(line.contains(attr), "{line}");
        }
        assert!(!line.contains("Secure"), "{line}");
        assert!(!head.contains(&token) && !head.contains(&mcp_tokens::hash_of(&token)), "{head}");
    }

    #[test]
    fn me_answers_the_person_with_the_cookie_and_401_without() {
        let f = fixture("me");
        let token = mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 1).unwrap();
        let cookie = sign_in(f.addr, &token);
        let (status, head, body) = page(f.addr, "GET", "/api/me", &format!("Cookie: {cookie}\r\n"), "");
        assert_eq!(status, 200, "{head}");
        assert_eq!(json_of(&body), json!({ "id": "ana", "person": "ana", "kind": "person" }));
        let (status, _, body) = page(f.addr, "GET", "/api/me", "", "");
        assert_eq!((status, body.as_str()), (401, "{}"));
    }

    #[test]
    fn a_call_posts_as_the_person_and_answers_the_outcome() {
        let f = fixture("call");
        let _g = env_guard(&f.state);
        let token = mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 1).unwrap();
        let cookie = sign_in(f.addr, &token);
        let (status, _, body) = call_page(f.addr, &cookie, "channel.post", json!({ "channel": "general", "text": "from the page" }));
        assert_eq!(status, 200, "{body}");
        assert_eq!(json_of(&body)["status"], "ok", "{body}");
        let store = Store::open(&f.state.join("channels.db")).unwrap();
        let ch = store.channel_id("general").unwrap();
        let last = store.read(ch, "ana", 0, 10).unwrap().pop().unwrap();
        assert_eq!((last.author.as_str(), last.person.as_str(), last.text.as_str()), ("ana", "ana", "from the page"));
    }

    #[test]
    fn a_non_channel_tool_is_a_taught_refusal_and_never_runs() {
        let f = fixture("guide");
        let _g = env_guard(&f.state);
        let token = mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 1).unwrap();
        let cookie = sign_in(f.addr, &token);
        let before = GUIDE_RUNS.load(Ordering::SeqCst);
        let (status, _, body) = call_page(f.addr, &cookie, "guide", json!({}));
        assert_eq!(status, 200, "{body}");
        let what = json_of(&body)["data"]["refusal"]["what"].clone();
        assert_eq!(what, "No tool named `guide`.", "{body}");
        assert_eq!(GUIDE_RUNS.load(Ordering::SeqCst), before, "guide never ran");
    }

    #[test]
    fn channel_create_from_the_page_runs_for_an_admin_and_is_the_level_refusal_for_a_member() {
        let f = fixture("create");
        let _g = env_guard(&f.state);
        let admin = mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 1).unwrap();
        let admin_cookie = sign_in(f.addr, &admin);
        mcp_tokens::set_person(&f.tokens, "bo", Level::Member, Level::Admin).unwrap();
        let member = mcp_tokens::mint(&f.tokens, "bo", None, Level::Admin, 1).unwrap();
        let member_cookie = sign_in(f.addr, &member);
        let (_, _, body) = call_page(f.addr, &admin_cookie, "channel.create", json!({ "name": "from-page" }));
        assert_eq!(json_of(&body)["status"], "ok", "{body}");
        let (_, _, body) = call_page(f.addr, &member_cookie, "channel.create", json!({ "name": "room-m" }));
        let out = json_of(&body);
        assert_eq!(out["status"], "error", "{body}");
        assert!(out["message"].as_str().unwrap().contains("needs the admin level"), "{body}");
        let store = Store::open(&f.state.join("channels.db")).unwrap();
        assert!(store.channel_id("from-page").is_ok());
        assert!(store.channel_id("room-m").is_err(), "the member created nothing");
    }

    #[test]
    fn a_request_without_same_origin_fetch_site_is_403_with_a_good_cookie() {
        let f = fixture("fetch-site");
        let token = mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 1).unwrap();
        let cookie = sign_in(f.addr, &token);
        let auth = format!("Cookie: {cookie}\r\n");
        let (status, _, _) = page(f.addr, "GET", "/api/me", &auth, "");
        assert_eq!(status, 200, "the control: same-origin is answered");
        for fetch in [
            "Sec-Fetch-Site: same-site\r\n",
            "Sec-Fetch-Site: cross-site\r\n",
            "Sec-Fetch-Site: same-origin\r\nSec-Fetch-Site: same-origin\r\n",
        ] {
            let (status, head, body) = page(f.addr, "GET", "/api/me", &format!("{auth}{fetch}"), "");
            assert_eq!(status, 403, "{fetch}: {head}");
            assert!(body.contains("did not come from the page"), "{body}");
        }
        let raw = format!("GET /api/me HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n{auth}\r\n", f.addr.port());
        let (status, _, _) = send(f.addr, &raw);
        assert_eq!(status, 403, "an absent Sec-Fetch-Site is refused");
    }

    #[test]
    fn a_removed_token_ends_its_session() {
        let f = fixture("removed");
        let token = mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 1).unwrap();
        let auth = format!("Cookie: {}\r\n", sign_in(f.addr, &token));
        assert_eq!(page(f.addr, "GET", "/api/me", &auth, "").0, 200);
        assert!(mcp_tokens::remove(&f.tokens, "ana").unwrap());
        assert_eq!(page(f.addr, "GET", "/api/me", &auth, "").0, 401);
    }

    #[test]
    fn a_reminted_token_ends_its_session() {
        let f = fixture("reminted");
        let token = mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 1).unwrap();
        let auth = format!("Cookie: {}\r\n", sign_in(f.addr, &token));
        assert_eq!(page(f.addr, "GET", "/api/me", &auth, "").0, 200);
        mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 2).unwrap();
        assert_eq!(page(f.addr, "GET", "/api/me", &auth, "").0, 401);
    }

    #[test]
    fn lowering_a_clearance_changes_the_next_call_of_a_live_session() {
        let f = fixture("lowered");
        let _g = env_guard(&f.state);
        let token = mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 1).unwrap();
        let cookie = sign_in(f.addr, &token);
        mcp_tokens::set_person(&f.tokens, "ana", Level::ReadOnly, Level::Admin).unwrap();
        let (status, _, body) = call_page(f.addr, &cookie, "channel.post", json!({ "channel": "general", "text": "x" }));
        assert_eq!(status, 200, "{body}");
        let out = json_of(&body);
        assert_eq!(out["status"], "error", "{body}");
        assert!(out["message"].as_str().unwrap().contains("holds read-only"), "{body}");
        assert_eq!(page(f.addr, "GET", "/api/me", &format!("Cookie: {cookie}\r\n"), "").0, 200, "the session lives");
    }

    #[test]
    fn signout_ends_the_session_and_clears_the_cookie() {
        let f = fixture("signout");
        let token = mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 1).unwrap();
        let cookie = sign_in(f.addr, &token);
        let auth = format!("Cookie: {cookie}\r\n");
        let (status, head, body) = page(f.addr, "POST", "/api/signout", &auth, "");
        assert_eq!((status, body.as_str()), (200, "{}"), "{head}");
        assert!(head.contains("Max-Age=0"), "{head}");
        assert_eq!(page(f.addr, "GET", "/api/me", &auth, "").0, 401);
    }

    #[test]
    fn a_junk_cookie_beside_the_real_one_changes_nothing() {
        let f = fixture("junk");
        let token = mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 1).unwrap();
        let cookie = sign_in(f.addr, &token);
        let auth = format!("Cookie: aoide_session=junk; {cookie}\r\n");
        assert_eq!(page(f.addr, "GET", "/api/me", &auth, "").0, 200);
        assert_eq!(page(f.addr, "GET", "/api/me", &auth, "").0, 200, "the real session still lives");
    }

    #[test]
    fn an_expired_session_is_gone() {
        let f = fixture("expired");
        let token = mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 1).unwrap();
        let web = Web::new(Vec::new());
        let now = SystemTime::now();
        let value = web.open("ana", &mcp_tokens::hash_of(&token), now).unwrap();
        let cookie = format!("aoide_session={value}");
        assert!(web.find(Some(cookie.as_str()), &f.tokens, now).is_some(), "the live session resolves");
        assert!(web.find(Some(cookie.as_str()), &f.tokens, now + SESSION_LIFE).is_none(), "an expired session resolves to nothing");
        assert!(web.lock().is_empty(), "the expired session was removed");
    }

    #[test]
    fn a_ninth_session_drops_that_tokens_oldest_and_no_one_elses() {
        let web = Web::new(Vec::new());
        let t0 = SystemTime::now();
        let ana: Vec<String> = (0..PER_TOKEN_SESSIONS)
            .map(|i| web.open("ana", "h", t0 + Duration::from_secs(i as u64)).unwrap())
            .collect();
        web.open("bo", "h", t0 - Duration::from_secs(1)).unwrap();
        let oldest = mcp_tokens::hash_of(&ana[0]);
        web.open("ana", "h", t0 + Duration::from_secs(100)).unwrap();
        let sessions = web.lock();
        assert!(!sessions.contains_key(&oldest), "ana's oldest session is dropped");
        assert_eq!(sessions.values().filter(|s| s.id == "ana").count(), PER_TOKEN_SESSIONS);
        assert_eq!(sessions.values().filter(|s| s.id == "bo").count(), 1, "bo's session is kept");
    }

    #[test]
    fn a_cookie_does_not_open_mcp_and_a_bearer_does_not_open_the_api() {
        let f = fixture("cross");
        let token = mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 1).unwrap();
        let cookie = sign_in(f.addr, &token);
        let raw = format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nCookie: {cookie}\r\nContent-Length: 2\r\n\r\n{{}}",
            f.addr.port()
        );
        assert_eq!(send(f.addr, &raw).0, 401, "a cookie is not a bearer");
        let bearer = format!("Authorization: Bearer {token}\r\n");
        assert_eq!(page(f.addr, "GET", "/api/me", &bearer, "").0, 401, "a bearer is not a session");
        assert_eq!(page(f.addr, "POST", "/api/call", &bearer, &json!({ "tool": "channel.list" }).to_string()).0, 401);
    }

    #[test]
    fn options_is_405_and_no_reply_carries_an_access_control_header() {
        let f = fixture("cors");
        let p = f.addr.port();
        let replies = [
            send(f.addr, &format!("OPTIONS /api/me HTTP/1.1\r\nHost: 127.0.0.1:{p}\r\n\r\n")),
            send(f.addr, &format!("HEAD / HTTP/1.1\r\nHost: 127.0.0.1:{p}\r\n\r\n")),
            page(f.addr, "GET", "/", "", ""),
            page(f.addr, "GET", "/nope", "", ""),
            page(f.addr, "POST", "/api/me", "", ""),
        ];
        assert_eq!(replies[0].0, 405, "{}", replies[0].1);
        assert_eq!(replies[1].0, 405, "{}", replies[1].1);
        for (_, head, _) in &replies {
            assert!(!head.contains("Access-Control-"), "{head}");
        }
    }

    #[test]
    fn channel_wait_with_timeout_zero_answers_200_over_the_api() {
        let f = fixture("wait-page");
        let _g = env_guard(&f.state);
        let token = mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 1).unwrap();
        let cookie = sign_in(f.addr, &token);
        let (status, _, body) = call_page(f.addr, &cookie, "channel.wait", json!({ "timeout": 0 }));
        assert_eq!(status, 200, "{body}");
        assert_eq!(json_of(&body)["status"], "ok", "{body}");
    }

    #[test]
    fn every_reply_keeps_the_promised_headers_and_no_cors_header() {
        let f = fixture("promised");
        let _g = env_guard(&f.state);
        let person = mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 1).unwrap();
        let agent = mcp_tokens::mint(&f.tokens, "claude-7", Some("ana"), Level::Admin, 1).unwrap();
        let mut seen = Vec::new();
        let mut check = |status: u16, head: String| {
            assert_promised_headers(status, &head);
            seen.push(status);
        };
        let (s, h, _) = page(f.addr, "GET", "/", "", "");
        check(s, h);
        let (s, h, _) = page(f.addr, "GET", "/app.js", "", "");
        check(s, h);
        let (s, h, _) = page(f.addr, "GET", "/nope", "", "");
        check(s, h);
        let (s, h, _) = page(f.addr, "GET", "/api/signin", "", "");
        check(s, h);
        let (s, h, _) = send(f.addr, "GET / HTTP/1.1\r\nHost: evil.example\r\nSec-Fetch-Site: same-origin\r\n\r\n");
        check(s, h);
        let (s, h, _) = page(f.addr, "GET", "/api/me", "Sec-Fetch-Site: cross-site\r\n", "");
        check(s, h);
        let (s, h, _) = page(f.addr, "POST", "/api/signin", "", &json!({ "token": person }).to_string());
        check(s, h.clone());
        let cookie = cookie_of(&h);
        let (s, h, _) = page(f.addr, "POST", "/api/signin", "", &json!({ "token": "0000" }).to_string());
        check(s, h);
        let (s, h, _) = page(f.addr, "POST", "/api/signin", "", &json!({ "token": agent }).to_string());
        check(s, h);
        let (s, h, _) = page(f.addr, "GET", "/api/me", &format!("Cookie: {cookie}\r\n"), "");
        check(s, h);
        let (s, h, _) = page(f.addr, "GET", "/api/me", "", "");
        check(s, h);
        let (s, h, _) = call_page(f.addr, &cookie, "channel.list", json!({}));
        check(s, h);
        let (s, h, _) = call_page(f.addr, &cookie, "guide", json!({}));
        check(s, h);
        let (s, h, _) = page(f.addr, "POST", "/api/signout", &format!("Cookie: {cookie}\r\n"), "");
        check(s, h);
        assert_eq!(seen, vec![200, 200, 404, 405, 403, 403, 200, 401, 403, 200, 401, 200, 200, 200], "every reply was checked");
    }

    #[test]
    fn a_host_that_only_starts_with_the_loopback_name_is_403() {
        let f = fixture("host-prefix");
        for host in ["127.0.0.1.evil.example", "127.0.0.1.", "127.0.0.1:", "127.0.0.1:x", "evil.example:8711"] {
            let raw = format!("GET /api/me HTTP/1.1\r\nHost: {host}\r\nSec-Fetch-Site: same-origin\r\n\r\n");
            let (status, head, body) = send(f.addr, &raw);
            assert_eq!(status, 403, "{host}: {head}");
            assert!(body.contains("does not answer to"), "{body}");
        }
    }

    #[test]
    fn two_sign_ins_with_one_token_get_two_random_cookie_values() {
        let f = fixture("cookies");
        let token = mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 1).unwrap();
        let first = sign_in(f.addr, &token);
        let second = sign_in(f.addr, &token);
        for cookie in [&first, &second] {
            let value = cookie.strip_prefix("aoide_session=").unwrap_or_else(|| panic!("{cookie}"));
            assert_eq!(value.len(), 64, "{cookie}");
            assert!(value.bytes().all(|c| c.is_ascii_hexdigit()), "{cookie}");
        }
        assert_ne!(first, second);
    }

    #[test]
    fn the_sign_out_cookie_clears_with_the_sign_in_attributes() {
        let f = fixture_with_hosts("clear", vec!["tunnel.example".to_string()]);
        let token = mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 1).unwrap();
        let body = json!({ "token": token }).to_string();
        let raw = format!(
            "POST /api/signin HTTP/1.1\r\nHost: tunnel.example:443\r\nSec-Fetch-Site: same-origin\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        let (status, head, _) = send(f.addr, &raw);
        assert_eq!(status, 200, "{head}");
        let signed_in = head.lines().find(|l| l.starts_with("Set-Cookie: ")).unwrap().to_string();
        let cookie = cookie_of(&head);
        let raw = format!(
            "POST /api/signout HTTP/1.1\r\nHost: tunnel.example:443\r\nSec-Fetch-Site: same-origin\r\nCookie: {cookie}\r\nContent-Length: 0\r\n\r\n"
        );
        let (status, head, body) = send(f.addr, &raw);
        assert_eq!((status, body.as_str()), (200, "{}"), "{head}");
        assert_promised_headers(status, &head);
        let cleared = head.lines().find(|l| l.starts_with("Set-Cookie: ")).unwrap();
        let attrs = |line: &str| -> Vec<String> {
            line.split(';').skip(1).map(|a| a.trim().to_string()).filter(|a| !a.starts_with("Max-Age")).collect()
        };
        assert!(cleared.starts_with("Set-Cookie: aoide_session=;") && cleared.contains("Max-Age=0"), "{cleared}");
        assert_eq!(attrs(&signed_in), attrs(cleared), "the clearing cookie keeps every attribute");
        assert!(cleared.ends_with("; Secure"), "{cleared}");
    }

    #[test]
    fn a_call_without_a_tool_is_400() {
        let f = fixture("no-tool");
        let _g = env_guard(&f.state);
        let token = mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 1).unwrap();
        let cookie = sign_in(f.addr, &token);
        let (status, _, body) = page(f.addr, "POST", "/api/call", &format!("Cookie: {cookie}\r\n"), &json!({ "arguments": {} }).to_string());
        assert_eq!((status, body.as_str()), (400, "{}"));
    }

    #[test]
    fn an_unreadable_tokens_file_is_401_and_the_session_survives() {
        let f = fixture("unreadable");
        let token = mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 1).unwrap();
        let auth = format!("Cookie: {}\r\n", sign_in(f.addr, &token));
        assert_eq!(page(f.addr, "GET", "/api/me", &auth, "").0, 200);
        let good = std::fs::read(&f.tokens).unwrap();
        std::fs::write(&f.tokens, b"{ not json").unwrap();
        assert_eq!(page(f.addr, "GET", "/api/me", &auth, "").0, 401, "an unreadable file opens nothing");
        std::fs::write(&f.tokens, &good).unwrap();
        assert_eq!(page(f.addr, "GET", "/api/me", &auth, "").0, 200, "the same cookie works once the file is restored");
    }

    /// Eight waits open on the page: a ninth wait is a 503, and a read still answers.
    #[test]
    fn eight_open_waits_on_the_page_leave_its_reads_answered() {
        let f = fixture("page-cap");
        let _g = env_guard(&f.state);
        let token = mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 1).unwrap();
        let cookie = sign_in(f.addr, &token);
        let waiters: Vec<_> = (0..PER_CALLER)
            .map(|_| {
                let cookie = cookie.clone();
                let addr = f.addr;
                std::thread::spawn(move || call_page(addr, &cookie, "channel.wait", json!({ "timeout": 3 })).0)
            })
            .collect();
        let started = Instant::now();
        while f.shared.busy.lock().unwrap().get("ana").map_or(0, |b| b.wait) < PER_CALLER {
            assert!(started.elapsed() < Duration::from_secs(10), "the eight waits never went in flight");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(call_page(f.addr, &cookie, "channel.wait", json!({ "timeout": 0 })).0, 503, "a ninth wait");
        let (status, _, body) = call_page(f.addr, &cookie, "channel.list", json!({}));
        assert_eq!((status, json_of(&body)["status"].as_str()), (200, Some("ok")), "a read on the page");
        for w in waiters {
            assert_eq!(w.join().unwrap(), 200);
        }
    }

    /// Eight other calls held: a ninth is a 503 on the page, a wait still runs.
    #[test]
    fn a_ninth_other_call_on_the_page_is_503_and_a_wait_is_not_taken() {
        let f = fixture("page-other");
        let _g = env_guard(&f.state);
        let token = mcp_tokens::mint(&f.tokens, "ana", None, Level::Admin, 1).unwrap();
        let cookie = sign_in(f.addr, &token);
        let held: Vec<_> = (0..PER_CALLER).map(|_| f.shared.enter("ana", Call::Other).expect("a free slot")).collect();
        assert_eq!(call_page(f.addr, &cookie, "channel.list", json!({})).0, 503, "a ninth other call");
        assert_eq!(call_page(f.addr, &cookie, "channel.wait", json!({ "timeout": 0 })).0, 200, "a wait has its own slots");
        drop(held);
        assert_eq!(call_page(f.addr, &cookie, "channel.list", json!({})).0, 200, "a slot is free again");
    }
}
