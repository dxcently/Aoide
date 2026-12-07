//! The desktop's focus verbs: jump to a window, a session's window, a workspace or a monitor,
//! show or hide a special workspace, and read the focused workspace. A window jump and the
//! focused-workspace read run `hyprctl`; every other jump is one Lua dispatch on the request
//! socket. Refusals carry a stable reason so the bridge can say what happened.

use super::client::exchange;
use aoide_conduct::graph::normalize_addr;
use aoide_conduct::shellbridge::{outcome_triple, run_core_step, safe_session_id};
use serde_json::Value;

/// The taught refusal an omitted workspace gets when no compositor can say which one is focused.
pub const NO_COMPOSITOR: &str =
    "no compositor adapter here to say which workspace is focused — give the workspace id";

/// Does `want` name a live window in the parsed `hyprctl clients -j` array?
/// Pure over the already-decoded JSON so it is unit-testable without a
/// compositor. Matches on the normalised `address` field of any client.
pub(crate) fn window_present(clients: &[Value], want: &str) -> bool {
    let want = normalize_addr(want);
    clients.iter().any(|c| {
        c.get("address")
            .and_then(Value::as_str)
            .map(|a| normalize_addr(a) == want)
            .unwrap_or(false)
    })
}

/// The compositor's currently FOCUSED workspace id — the one fact an omitted
/// `<workspace>` needs (`aoide workspace set <project>`, `aoide workspace root`).
/// `hyprctl activeworkspace -j`'s `id`, read through the same
/// `HYPRLAND_INSTANCE_SIGNATURE` gate as [`hyprctl_clients`]. `None` whenever
/// the compositor cannot be consulted authoritatively — no signature, a
/// missing/failed `hyprctl`, or JSON with no integer `id` — which the caller
/// turns into a taught error asking for the number, never a guess. Note it is
/// the CALLER's process that can answer this: `aoided` runs as a service with
/// no compositor environment, so a forwarded invocation always carries a
/// resolved integer.
pub fn focused_workspace() -> Option<i64> {
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() {
        return None;
    }
    let out = std::process::Command::new("hyprctl")
        .args(["activeworkspace", "-j"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let v: Value = serde_json::from_slice(&out.stdout).ok()?;
    v.get("id").and_then(Value::as_i64)
}

/// A structured failure from a jump. `reason` is a stable machine code
/// (`hyprctl-unavailable` / `hyprctl-failed` / `window-not-found` /
/// `no-window-address` / `not-special`) reused verbatim by every focus-jump caller's own
/// error envelope (the `strillix focus session` verb and the bridge's socket loop).
#[derive(Debug, Clone)]
pub struct FocusError {
    pub reason: &'static str,
    pub message: String,
}

/// The shared verify-then-dispatch used by BOTH the `strillix focus session`
/// verb (run through the AOIDE_FOCUS_CMD wrapper, which the conductor's Enter
/// key runs) and the bridge's socket loop (a widget click).
/// Hyprland only warns, and hyprctl exits 0, when `hl.dsp.focus`'s target
/// window is already gone, so we first list live clients (`hyprctl clients -j`) and
/// confirm the address is actually present before dispatching — a vanished
/// terminal is a `window-not-found` error, not a silent no-op. Returns
/// `Ok(())` only on a dispatched focus; every failure (empty address,
/// missing/failed hyprctl, unparseable JSON, absent window) is a structured
/// `Err` — this fn NEVER panics, so a socket loop can call it on arbitrary
/// input without risk.
pub fn focus_window(addr: &str) -> Result<(), FocusError> {
    let addr = addr.trim();
    if addr.is_empty() {
        return Err(FocusError {
            reason: "no-window-address",
            message: "empty window address".to_string(),
        });
    }

    // Verify the window exists before dispatching: hl.dsp.focus can't tell us.
    let clients: Vec<Value> = match std::process::Command::new("hyprctl")
        .args(["clients", "-j"])
        .output()
    {
        Err(e) => {
            return Err(FocusError {
                reason: "hyprctl-unavailable",
                message: format!("hyprctl unavailable: {e}"),
            });
        }
        Ok(out) if !out.status.success() => {
            return Err(FocusError {
                reason: "hyprctl-failed",
                message: format!("hyprctl clients failed (exit {:?})", out.status.code()),
            });
        }
        Ok(out) => match serde_json::from_slice(&out.stdout) {
            Ok(Value::Array(a)) => a,
            _ => {
                return Err(FocusError {
                    reason: "hyprctl-failed",
                    message: "hyprctl clients: unparseable JSON".to_string(),
                });
            }
        },
    };
    if !window_present(&clients, addr) {
        return Err(FocusError {
            reason: "window-not-found",
            message: format!("window {addr} is gone (terminal closed?)"),
        });
    }

    let dispatch = format!(r#"hl.dsp.focus({{ window = "address:{addr}" }})"#);
    match std::process::Command::new("hyprctl")
        .args(["dispatch", &dispatch])
        .output()
    {
        Err(e) => Err(FocusError {
            reason: "hyprctl-unavailable",
            message: format!("hyprctl unavailable: {e}"),
        }),
        Ok(out) if !out.status.success() => Err(FocusError {
            reason: "hyprctl-failed",
            message: format!("hyprctl dispatch failed (exit {:?})", out.status.code()),
        }),
        Ok(_) => Ok(()),
    }
}

/// Resolve a `sessionId` to a live jump and dispatch it. The `strillix focus session`
/// verb and the bridge's focussession arm both run this. shellbridge drives this on a
/// session row's click: QML sends only the row's sessionId (a row with no session, a
/// window no session runs in, sends `focuswindow` with its address instead), and
/// this function owns the id→window resolution, so a widget never carries a stale or
/// empty address (the bug this fixes: the old socket command took a window address, but
/// the widgets passed a sessionId, so every tracked-row jump silently no-op'd as
/// `window-not-found`). Prefers the exact `windowAddress` (which also brings its
/// workspace forward); if that isn't resolved yet but a numbered `workspace` is known, falls
/// back to switching to that workspace. Both come from one `aoide session show <id>`,
/// exec'd directly: that verb reads core's stage and needs no aoided, so this runs
/// whether or not aoided listens. It does not panic — a socket loop calls it on
/// arbitrary input.
pub fn focus_session(id: &str) -> Result<(), FocusError> {
    let id = id.strip_prefix("session:").unwrap_or(id).trim();
    if !safe_session_id(id) {
        return Err(FocusError {
            reason: "no-session-id",
            message: "a session id is required".to_string(),
        });
    }
    // The session is core state: aoide answers its window and workspace, so the desktop does not
    // read sessions.json for it. With no aoide program on this host there is no answer to ask for.
    if !aoide_protocol::bin::core_present() {
        return Err(FocusError {
            reason: "no-aoide",
            message: "the session's window is core's to answer, and Aoide is not installed on this host".to_string(),
        });
    }
    let argv = ["session".to_string(), "show".to_string(), id.to_string()];
    let (exited_ok, stdout, stderr) = run_core_step(&argv).map_err(|message| FocusError {
        reason: "core-unavailable",
        message,
    })?;
    let (ok, message, data) = outcome_triple("session", "show", exited_ok, &stdout, &stderr);
    let data = data.unwrap_or(Value::Null);
    if !ok {
        let reason = match data.get("reason").and_then(Value::as_str) {
            Some("session-not-found") => "session-not-found",
            _ => "session-show-failed",
        };
        return Err(FocusError { reason, message });
    }
    // Prefer the exact window — hl.dsp.focus also brings its workspace forward.
    if let Some(window) = data.get("windowAddress").and_then(Value::as_str).filter(|w| !w.trim().is_empty()) {
        return focus_window(window);
    }
    // The window isn't resolved yet (discovery is best-effort), but if we know
    // the workspace we can still take the user there: a numbered one, the only
    // kind whose id is also its selector.
    let workspace = data.get("workspace").and_then(Value::as_i64);
    if let Some(ws) = workspace.filter(|ws| *ws > 0) {
        return focus_workspace(&ws.to_string());
    }
    Err(FocusError {
        reason: "no-window-address",
        message: format!("session `{id}` has no window or workspace to focus"),
    })
}

/// Switch to a workspace by its `key` in `stage/desktop.json` (CONTRACTS.md §4): the number of a
/// numbered workspace, the name of a named one, `special:<name>` for a special one, which this
/// opens on the focused monitor. A key that names no workspace yet makes it, as Hyprland's own
/// workspace jump does. The bridge's `focusworkspace` runs it, and so does a session jump whose
/// window address isn't resolved yet but whose numbered workspace is known. Never panics.
pub fn focus_workspace(key: &str) -> Result<(), FocusError> {
    let workspace = lua_string(&workspace_selector(key));
    dispatch(&format!("hl.dsp.focus({{ workspace = {workspace} }})"))
}

/// Move focus to a monitor by its `name` in `stage/desktop.json`: the bridge's `focusmonitor`.
pub fn focus_monitor(name: &str) -> Result<(), FocusError> {
    let monitor = lua_string(name);
    dispatch(&format!("hl.dsp.focus({{ monitor = {monitor} }})"))
}

/// Show a special workspace on the focused monitor, or hide it when it shows there: the bridge's
/// `togglespecial`. `key` is its `key` in `stage/desktop.json`, `special:<name>`; any other key
/// is refused as `not-special` and nothing is sent. So is `special:` with no name, which
/// Hyprland would read as its default special workspace.
pub fn toggle_special(key: &str) -> Result<(), FocusError> {
    let Some(name) = key.strip_prefix("special:").filter(|n| !n.is_empty()) else {
        return Err(FocusError {
            reason: "not-special",
            message: format!("{key} is not a special workspace"),
        });
    };
    let special = lua_string(name);
    dispatch(&format!("hl.dsp.workspace.toggle_special({special})"))
}

/// One Lua dispatch on the request socket, framed as `hyprctl dispatch` frames it: Hyprland runs
/// `/dispatch <lua>` as `hl.dispatch(<lua>)` and answers `ok`. Any other answer is
/// `hyprctl-failed`, with the answer in the message, and no answer is `hyprctl-unavailable`.
fn dispatch(lua: &str) -> Result<(), FocusError> {
    let Some(reply) = exchange(&format!("/dispatch {lua}")) else {
        return Err(FocusError {
            reason: "hyprctl-unavailable",
            message: "Hyprland's request socket did not answer".to_string(),
        });
    };
    match String::from_utf8_lossy(&reply).trim() {
        "ok" => Ok(()),
        answer => Err(FocusError {
            reason: "hyprctl-failed",
            message: format!("Hyprland answered: {answer}"),
        }),
    }
}

/// Hyprland's selector for the workspace `key` names. A number and a `special:` key select
/// themselves; a name is `name:<key>`, because Hyprland reads a bare `next`, `+1` or `empty` as
/// another kind of selector.
fn workspace_selector(key: &str) -> String {
    let number = !key.is_empty() && key.bytes().all(|b| b.is_ascii_digit());
    if number || key.starts_with("special:") {
        key.to_string()
    } else {
        format!("name:{key}")
    }
}

/// `text` as a Lua string literal: its JSON form, which Lua reads as the same text when it holds
/// no control character (the bridge drops a key or name holding one).
fn lua_string(text: &str) -> String {
    Value::from(text).to_string()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::bridge::testutil::{env_lock, stub_core_answering};
    use crate::hypr::testutil::{fake_hypr_answers, EnvVars};
    use std::sync::{Arc, Mutex};

    /// A session core does not know is refused through the door, and the refusal keeps core's own
    /// reason: the desktop reads no `sessions.json` to say so.
    #[test]
    fn focus_session_takes_the_core_refusal_for_an_unknown_session() {
        let _guard = env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let (_env, _root) = stub_core_answering(
            "focus-unknown-session",
            r#"{"status":"error","command":"session.show","message":"no local session with id `nobody`","data":{"reason":"session-not-found","sessionId":"nobody"}}"#,
            1,
        );
        let err = focus_session("nobody").unwrap_err();
        assert_eq!(err.reason, "session-not-found");
        assert!(err.message.contains("no local session"), "{}", err.message);
    }

    /// An id that could read as a flag does not become one of core's argv tokens.
    #[test]
    fn focus_session_refuses_an_id_that_is_not_one_argv_token() {
        let err = focus_session("--json").unwrap_err();
        assert_eq!(err.reason, "no-session-id");
    }

    /// Each jump is one Lua dispatch on the request socket, framed as `hyprctl dispatch` frames
    /// it: a workspace by its selector with any quote escaped, a special workspace toggled by its
    /// bare name, and a session whose window is not known yet by its workspace. An answer other
    /// than `ok` is `hyprctl-failed`, and a key that is not a special workspace's is refused
    /// unsent.
    #[test]
    fn each_jump_is_one_lua_dispatch_on_the_request_socket() {
        let _guard = env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let (_core, _core_root) = stub_core_answering(
            "focus-dispatch-core",
            r#"{"status":"ok","command":"session.show","message":"session","data":{"workspace":3}}"#,
            0,
        );
        let sent = Arc::new(Mutex::new(Vec::new()));
        let heard = Arc::clone(&sent);
        let (_hypr, _hypr_root) = fake_hypr_answers("focus-dispatch", move |request| {
            heard.lock().unwrap().push(request.to_string());
            let answer = if request.contains("HDMI-A-9") {
                "error: no such monitor"
            } else {
                "ok"
            };
            Some(answer.to_string())
        });
        focus_workspace("4").unwrap();
        focus_workspace("chat").unwrap();
        focus_workspace("next").unwrap();
        focus_workspace(r#"a "b" \c"#).unwrap();
        focus_workspace("special:scratch").unwrap();
        toggle_special("special:scratch").unwrap();
        focus_monitor("DP-1").unwrap();
        focus_session("4f2a").unwrap();
        let refused = focus_monitor("HDMI-A-9").unwrap_err();
        assert_eq!(refused.reason, "hyprctl-failed");
        assert_eq!(refused.message, "Hyprland answered: error: no such monitor");
        assert_eq!(toggle_special("chat").unwrap_err().reason, "not-special");
        let bare = toggle_special("special:").unwrap_err();
        assert_eq!(bare.reason, "not-special");
        assert_eq!(
            *sent.lock().unwrap(),
            [
                r#"/dispatch hl.dsp.focus({ workspace = "4" })"#,
                r#"/dispatch hl.dsp.focus({ workspace = "name:chat" })"#,
                r#"/dispatch hl.dsp.focus({ workspace = "name:next" })"#,
                r#"/dispatch hl.dsp.focus({ workspace = "name:a \"b\" \\c" })"#,
                r#"/dispatch hl.dsp.focus({ workspace = "special:scratch" })"#,
                r#"/dispatch hl.dsp.workspace.toggle_special("scratch")"#,
                r#"/dispatch hl.dsp.focus({ monitor = "DP-1" })"#,
                r#"/dispatch hl.dsp.focus({ workspace = "3" })"#,
                r#"/dispatch hl.dsp.focus({ monitor = "HDMI-A-9" })"#,
            ]
        );
    }

    /// With no compositor to ask, or one that closes the request unanswered, a jump is
    /// `hyprctl-unavailable`.
    #[test]
    fn a_jump_with_no_compositor_is_unavailable() {
        let _guard = env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["HYPRLAND_INSTANCE_SIGNATURE"]);
        std::env::remove_var("HYPRLAND_INSTANCE_SIGNATURE");
        assert_eq!(
            focus_workspace("1").unwrap_err().reason,
            "hyprctl-unavailable"
        );
        let (_hypr, _hypr_root) = fake_hypr_answers("focus-silent", |_| None);
        assert_eq!(
            focus_workspace("1").unwrap_err().reason,
            "hyprctl-unavailable"
        );
    }

    /// A session whose workspace has no positive id is not jumped to by it: only a numbered
    /// workspace's id is its selector, and Hyprland would read `-98` as a step back.
    #[test]
    fn a_session_on_an_unnumbered_workspace_is_not_jumped() {
        let _guard = env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let show = r#"{"status":"ok","data":{"workspace":-98}}"#;
        let (_core, _core_root) = stub_core_answering("focus-unnumbered-core", show, 0);
        let (_hypr, _hypr_root) = fake_hypr_answers("focus-unnumbered", |_| Some("ok".into()));
        let refused = focus_session("4f2a").unwrap_err();
        assert_eq!(refused.reason, "no-window-address");
    }
}
