//! The desktop's focus verbs: jump to a window, a session's window, or a workspace, and read
//! the focused workspace. Each is one `hyprctl dispatch` (or one client read) over the request
//! socket. Refusals carry a stable reason so the bridge can say what happened.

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

/// A structured failure from [`focus_window`]. `reason` is a stable machine
/// code (`hyprctl-unavailable` / `hyprctl-failed` / `window-not-found` /
/// `no-window-address`) reused verbatim by every focus-jump caller's own
/// error envelope (the `strillix focus session` verb and the bridge's socket
/// loop).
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
/// workspace forward); if that isn't resolved yet but the `workspace` is known, falls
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
    // the workspace we can still take the user there.
    if let Some(ws) = data.get("workspace").and_then(Value::as_i64) {
        return focus_workspace(ws);
    }
    Err(FocusError {
        reason: "no-window-address",
        message: format!("session `{id}` has no window or workspace to focus"),
    })
}

/// Switch to a Hyprland workspace by numeric id (`hl.dsp.focus` with a
/// `workspace`) — the fallback jump for a session whose window address isn't resolved
/// yet but whose workspace is known. Structured `Err` on a missing/failed
/// hyprctl; never panics.
pub fn focus_workspace(ws: i64) -> Result<(), FocusError> {
    match std::process::Command::new("hyprctl")
        .args(["dispatch", &format!("hl.dsp.focus({{ workspace = {ws} }})")])
        .output()
    {
        Err(e) => Err(FocusError {
            reason: "hyprctl-unavailable",
            message: format!("hyprctl unavailable: {e}"),
        }),
        Ok(out) if !out.status.success() => Err(FocusError {
            reason: "hyprctl-failed",
            message: format!(
                "hyprctl workspace dispatch failed (exit {:?})",
                out.status.code()
            ),
        }),
        Ok(_) => Ok(()),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::bridge::testutil::{env_lock, stub_core_answering};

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
}
