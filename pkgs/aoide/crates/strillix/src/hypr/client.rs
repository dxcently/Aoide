//! The Hyprland request socket: one exchange ([`exchange`]), one JSON request ([`request`]), and
//! the client list (`j/clients`). Every call on the request socket goes through here.

use aoide_protocol::local_socket::connect_bounded;
use serde_json::Value;
use std::path::PathBuf;

/// One exchange on Hyprland's request socket,
/// `$XDG_RUNTIME_DIR/hypr/$HYPRLAND_INSTANCE_SIGNATURE/.socket.sock`: `command` is what
/// `hyprctl` sends for it (`j/clients` for `hyprctl clients -j`, `/dispatch <lua>` for
/// `hyprctl dispatch <lua>`), and the whole reply is read to EOF. No `hyprctl` binary and no PATH
/// lookup: the socket is the only route, so the answer does not depend on the unit's PATH.
/// Returns `None` whenever the compositor cannot be consulted authoritatively: no
/// `HYPRLAND_INSTANCE_SIGNATURE` or `XDG_RUNTIME_DIR`, no socket, a connect, request or reply
/// that outlasts the 2 s budget, or an empty reply. The connect, the request and the whole reply
/// share that one budget, so a listener that never accepts, or a reply that trickles, cannot hold
/// the caller past it.
pub(super) fn exchange(command: &str) -> Option<Vec<u8>> {
    use std::io::{Read, Write};
    let signature = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?;
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    let socket = PathBuf::from(runtime)
        .join("hypr")
        .join(signature)
        .join(".socket.sock");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    let left = || {
        deadline
            .checked_duration_since(std::time::Instant::now())
            .filter(|d| !d.is_zero())
    };
    let mut stream = connect_bounded(&socket, left()?).ok()?;
    stream.set_write_timeout(Some(left()?)).ok()?;
    stream.write_all(command.as_bytes()).ok()?;
    let mut reply = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        stream.set_read_timeout(Some(left()?)).ok()?;
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => reply.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
    (!reply.is_empty()).then_some(reply)
}

/// One JSON request: [`exchange`], with the reply decoded. `None` when the exchange fails or the
/// reply is not JSON.
pub(super) fn request(command: &str) -> Option<Value> {
    serde_json::from_slice(&exchange(command)?).ok()
}

/// The compositor's client list: [`request`] for `j/clients`, decoded into a JSON array, and
/// `None` when the reply is not one. This is the single clients-reading seam every desktop
/// consumer shares (the window sweep, the terminal list and the tests), so they all degrade
/// identically (never a panic, never a false result).
pub fn hyprctl_clients() -> Option<Vec<Value>> {
    match request("j/clients")? {
        Value::Array(clients) => Some(clients),
        _ => None,
    }
}
