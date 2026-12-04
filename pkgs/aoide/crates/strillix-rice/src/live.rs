//! Live-apply helpers — the compositor and terminal halves of `rice stage`.
//!
//! `handle_rice_stage` (dispatch.rs) already hot-reloads the palette by
//! staging `stage/theme.json`; Quickshell's own FileView watches that file
//! and needs no compositor call. Geometry (gaps/border-size/rounding/blur)
//! and the border *colours* have no such watcher on the Hyprland side, so
//! this module turns the staged notes into the Hyprland options they set,
//! and (when on Hyprland) sets them with one best-effort `hyprctl eval` of
//! `hl.config`: Hyprland 0.57 reads its config through Lua and has no
//! `keyword` request.
//!
//! [`apply_live`] runs `hyprctl reload config-only` first, as its own call:
//! the compositor re-reads the host's baked `hyprland.lua`, so every field
//! starts from what the host bakes, and the eval sets only what the rice has
//! an opinion about over it. A field the rice says nothing about therefore
//! shows the host's baked value, whatever the previous rice or an out-of-band
//! `hyprctl eval` set, and no baked value is named in this crate: only the
//! compositor knows its host's.
//!
//! The terminal half (below the compositor functions) renders the staged
//! terminal file (every colour slot through the theme engine's `kitty`
//! emitter, plus a `background_opacity` only when the rice has an opinion)
//! and tells every open kitty over its control socket to reload its own
//! config, which includes that file. The
//! write itself stays with the caller (`commands::rice::stage_terminal_colors`),
//! like the stage file's: this module holds no storage dependency.
//!
//! The lock-screen half ([`lockscreen_fragment`]) renders the staged rice's
//! hyprlock dress, which nothing pushes: hyprlock reads its config afresh on
//! every lock. Its writer is `commands::rice::stage_lockscreen`.

use crate::theme::emit::hyprctl::{hl_config, lua_rgb};
use crate::theme::schema;
use serde_json::Value;

/// The Hyprland options one staged notes document sets, each with its Lua
/// value, in the fixed order CONTRACTS.md §1's geometry table lists them
/// (gaps, border size, border colours, rounding, blur), then the two
/// hyprglass switches. The names are the dotted ones `hl.config` takes.
///
/// Only emits an option for a field that actually resolves to a concrete
/// value:
///
/// * **Border colours** (`window.border` / `window.borderInactive`) are the
///   component tier, which the stage file always carries fully resolved
///   (CONTRACTS.md §4 — "Quickshell reads concrete colours, never `null`"),
///   so these two options are effectively unconditional for any valid
///   staged notes document.
/// * **Geometry** (`geometry.*`) is additive-optional (§1): a notes file with
///   no `geometry` block, or a block with a `null` field, means "this rice
///   never opted in" — we skip that option rather than asserting the
///   compositor's own fallback constant (8/6/2/0/true/8/3). The reload
///   [`apply_live`] runs first has already put the host's baked value there,
///   so a rice with no opinion shows that.
pub fn geometry_options(notes: &Value) -> Vec<(&'static str, String)> {
    let geo = notes.get("geometry");
    let mut out = Vec::new();

    push_int(&mut out, geo, "gapsOut", "general.gaps_out");
    push_int(&mut out, geo, "gapsIn", "general.gaps_in");
    push_int(&mut out, geo, "borderSize", "general.border_size");

    // `lua_rgb` lints BEFORE the value ever reaches the eval — this string is
    // written into Lua the compositor runs, so anything that isn't a clean
    // `#rrggbb`/`rrggbb` hex (e.g. `0)"}) os.execute("<cmd>") --`) must never
    // reach it. A staged notes document is normally already `rice
    // lint`-clean by the time it lands here, but this is the last line of
    // defense in the actual hot path (`handle_rice_stage` stages+applies
    // without re-linting), so an invalid value is silently skipped — same "no
    // opinion" treatment as an absent geometry field — rather than passed
    // through or defaulted.
    for (pointer, option) in [
        ("/window/border", "general.col.active_border"),
        ("/window/borderInactive", "general.col.inactive_border"),
    ] {
        if let Some(rgb) = notes.pointer(pointer).and_then(Value::as_str).and_then(lua_rgb) {
            out.push((option, rgb));
        }
    }

    push_int(&mut out, geo, "rounding", "decoration.rounding");
    push_bool(&mut out, geo, "blurEnabled", "decoration.blur.enabled");
    push_int(&mut out, geo, "blurSize", "decoration.blur.size");
    push_int(&mut out, geo, "blurPasses", "decoration.blur.passes");

    // hyprglass follows the same switch: a rice with blur off wants no glass
    // either, and one with blur on gets it back. Both of the plugin's own
    // enable keys are read per frame (static config pointers), so setting
    // them turns the glass off live without unloading the plugin: `enabled`
    // is the global window-glass switch, `layers.enabled` the layer-surface
    // one the compositor lane resolves for the strillix-* namespaces — the
    // BAKE takes both from that same `blurEnabled`, so a staged rice agrees
    // with a desktop that booted straight into it. A rice with no opinion
    // sends neither: the reload put the host's glass back. [`lua_chunk`] sets
    // them behind the plugin guard the bake uses, so a host without the
    // plugin still takes the borders, gaps and blur.
    push_bool(&mut out, geo, "blurEnabled", "plugin.hyprglass.enabled");
    push_bool(&mut out, geo, "blurEnabled", "plugin.hyprglass.layers.enabled");

    out
}

fn push_int(
    out: &mut Vec<(&'static str, String)>,
    geo: Option<&Value>,
    field: &str,
    option: &'static str,
) {
    if let Some(n) = geo.and_then(|g| g.get(field)).and_then(Value::as_i64) {
        out.push((option, n.to_string()));
    }
}

fn push_bool(
    out: &mut Vec<(&'static str, String)>,
    geo: Option<&Value>,
    field: &str,
    option: &'static str,
) {
    if let Some(b) = geo.and_then(|g| g.get(field)).and_then(Value::as_bool) {
        out.push((option, b.to_string()));
    }
}

/// Guarded, best-effort live-apply. Returns a short status string for the
/// caller's outcome envelope; NEVER a `Result` — a failed or absent `hyprctl`
/// must not fail `rice stage` (the stage file is already the source of
/// truth for the hot-reload half; this is best-effort on top of it).
///
/// Guard: only runs `hyprctl` when `$HYPRLAND_INSTANCE_SIGNATURE` is set
/// (off-Hyprland — headless, VM, or the common test path — is a silent
/// no-op). An empty option list is not a reason to skip: a rice with no
/// opinion at all still gets the reload, which is what puts the host's bake
/// back under it.
///
/// What it runs is [`hyprctl_calls`]: the config reload, then the eval. The
/// reload is the reset and the eval the overlay, so out-of-band `hyprctl
/// eval` tweaks do not survive a stage, and a rice's no-opinion fields show
/// the host's bake. Off-Hyprland, all of it is skipped together.
pub fn apply_live(options: &[(&'static str, String)]) -> &'static str {
    if !on_hyprland() {
        return "skipped (HYPRLAND_INSTANCE_SIGNATURE unset)";
    }
    // `cfg!(test)` is evaluated when THIS CRATE is compiled, so it protects
    // this crate's own unit tests and nothing else: a `strillix`/CLI integration
    // test, or any other crate linking this library, still reaches the
    // compositor when the operator's `HYPRLAND_INSTANCE_SIGNATURE` is set —
    // and every call would reload the live config and set its options.
    // Nothing in the tree does that today.
    if cfg!(test) {
        return "skipped (this crate's own test build: no live hyprctl)";
    }

    let (mut reload, mut overlay) = (Reply::Applied, Reply::Applied);
    for (call, args) in hyprctl_calls(options) {
        let outcome = run_hyprctl(&args);
        match call {
            Call::Reload => reload = outcome,
            Call::Overlay => overlay = outcome,
        }
    }
    live_status(reload, overlay)
}

/// Whether this process runs inside a Hyprland session: the compositor's own
/// instance signature is set and non-empty. Off-Hyprland every live call here
/// is skipped together.
fn on_hyprland() -> bool {
    std::env::var("HYPRLAND_INSTANCE_SIGNATURE").map(|v| !v.is_empty()).unwrap_or(false)
}

/// `hyprctl reload config-only`, alone: the compositor re-reads its config,
/// dropping what a stage set live. The declarative arm of `strillix reload`
/// (`commands/reload.rs`) asks for it. Guarded and inert exactly as
/// [`apply_live`] is, and reports the same way.
pub fn reload_config() -> &'static str {
    if !on_hyprland() {
        return "skipped (HYPRLAND_INSTANCE_SIGNATURE unset)";
    }
    if cfg!(test) {
        return "skipped (this crate's own test build: no live hyprctl)";
    }
    match run_hyprctl(&["reload".to_string(), "config-only".to_string()]) {
        Reply::Applied => "reloaded",
        Reply::Failed => "best-effort: hyprctl reported an error",
        Reply::Unavailable => "best-effort: hyprctl unavailable",
    }
}

/// The `hyprctl` calls one [`apply_live`] makes, IN ORDER, each with its role
/// and arguments: the config reload first, then the eval of [`lua_chunk`]
/// when there is an option to set. Pure, so a test can pin the order
/// ([`apply_live`] itself is inert in this crate's test builds).
pub fn hyprctl_calls(options: &[(&'static str, String)]) -> Vec<(Call, Vec<String>)> {
    let mut calls = vec![(Call::Reload, vec!["reload".to_string(), "config-only".to_string()])];
    if let Some(chunk) = lua_chunk(options) {
        calls.push((Call::Overlay, vec!["eval".to_string(), chunk]));
    }
    calls
}

/// What one of [`hyprctl_calls`] is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    Reload,
    Overlay,
}

/// The Lua [`apply_live`] evaluates for an option list: one `hl.config` call
/// for the core options, then the `plugin.hyprglass.*` ones in a second call
/// behind `if hl.plugin.hyprglass then … end`, the guard the bake's own
/// hyprglass block uses (`hl.plugin.hyprglass` exists only while the plugin
/// is loaded). A host that never loaded the plugin (a compositor without it,
/// or a non-nix host) thus sets the borders, gaps and blur with no error,
/// and the core call comes first, so a plugin that refuses its keys cannot
/// undo them. `None` when the list is empty: nothing to set.
pub fn lua_chunk(options: &[(&'static str, String)]) -> Option<String> {
    let (glass, core): (Vec<_>, Vec<_>) =
        options.iter().cloned().partition(|(option, _)| option.starts_with("plugin.hyprglass."));
    let mut calls = Vec::new();
    if !core.is_empty() {
        calls.push(hl_config(&core));
    }
    if !glass.is_empty() {
        calls.push(format!("if hl.plugin.hyprglass then {} end", hl_config(&glass)));
    }
    (!calls.is_empty()).then(|| calls.join(" "))
}

/// The status string for a stage's two call outcomes — the whole
/// outcome→envelope mapping, pure so a test can reach it (`apply_live` itself
/// is inert in this crate's test builds). A bad eval reports its own cause. A
/// failed RELOAD is reported beside a good eval: the options applied, but the
/// host's bake was not put back under them.
pub fn live_status(reload: Reply, overlay: Reply) -> &'static str {
    match (reload, overlay) {
        (_, Reply::Failed) => "best-effort: hyprctl reported an error (stage file already updated)",
        (_, Reply::Unavailable) => "best-effort: hyprctl unavailable (stage file already updated)",
        (Reply::Applied, Reply::Applied) => "applied",
        (_, Reply::Applied) => {
            "applied; best-effort: the config reload failed, so a field with no opinion may \
             show an earlier value — stage file already updated"
        }
    }
}

/// How one `hyprctl` call went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    /// It exited 0 and the compositor answered `ok`.
    Applied,
    /// Any other answer: an error (an unknown option is one), a warning, or a
    /// request this Hyprland does not have.
    Failed,
    /// No `hyprctl` on `PATH`.
    Unavailable,
}

/// Run ONE `hyprctl` call. Never a `Result`: the caller only reports which
/// way it went.
fn run_hyprctl(args: &[String]) -> Reply {
    match std::process::Command::new("hyprctl").args(args).output() {
        Ok(out) => reply(&out),
        Err(_) => Reply::Unavailable,
    }
}

/// What one `hyprctl` call's exit and answer mean. hyprctl exits 0 on every
/// answer that does not start with `error:`, an unknown request included
/// (Hyprland 0.57 answers `keyword`, a request it does not have, that way),
/// so only an exit 0 whose answer is `ok` is applied.
fn reply(out: &std::process::Output) -> Reply {
    if out.status.success() && out.stdout.trim_ascii() == b"ok" {
        Reply::Applied
    } else {
        Reply::Failed
    }
}


// ── The terminal half ────────────────────────────────────────────────────
//
// kitty has no FileView: a colour file on disk reaches a NEW window through
// the kitty dendrite's `include` of it, and an OPEN window only when kitty is
// told. The telling goes through kitty's own control socket
// (`kitty @ load-config`, with no path, so kitty re-reads its own kitty.conf
// and every include), never a raw OSC write to a pty — an OSC write
// interleaves with whatever the program in that pty is printing and gets
// eaten. A reload resets every window to the configured state, so a rice
// with no opinion lands on the host's bake with no value copied here. The
// sockets are found by the path pattern the kitty dendrite configures
// (`listen_on unix:${XDG_RUNTIME_DIR}/kitty-{kitty_pid}`), a plain directory
// listing — no process-table or /proc walk.

/// The staged terminal colour file's name inside the stage dir — the runtime
/// root's contract path `$STRILLIX_ROOT/stage/terminal-colors.conf`, the
/// file the kitty dendrite includes.
pub const TERMINAL_COLORS_FILE: &str = "terminal-colors.conf";

/// How long one `kitty @` call may take before it is abandoned. A socket
/// whose kitty is wedged must not stall `rice stage`.
const KITTY_CALL_LIMIT: std::time::Duration = std::time::Duration::from_secs(3);

/// The rice's terminal background opacity opinion: `geometry.terminalOpacity`
/// when it is a plain number in [0, 1]. `None` is no opinion (absent, null,
/// or a value lint would reject, which is never written): the host's bake
/// shows, because kitty falls through to its own config.
pub fn terminal_opacity(notes: &Value) -> Option<f64> {
    notes
        .get("geometry")
        .and_then(|g| g.get("terminalOpacity"))
        .and_then(schema::terminal_opacity_value)
}

/// Render the staged terminal file one notes document implies: the theme
/// engine's `kitty` emitter (every colour slot), then a `background_opacity`
/// line from [`terminal_opacity`] only for a rice with an opinion. The file
/// is the last include of kitty.conf, so a line here beats the declared
/// fragment and the bake; without one kitty falls through to them. `None`
/// when the notes don't resolve (a torn or reference-cyclic notes file) — the
/// caller leaves the previous file in place rather than writing a guess.
pub fn terminal_colors(notes: &Value) -> Option<String> {
    let r = crate::theme::resolve(notes).ok()?;
    let mut out = crate::theme::emit::kitty::emit_kitty(&r);
    if let Some(o) = terminal_opacity(notes) {
        out.push_str(&format!("background_opacity {o}\n"));
    }
    Some(out)
}

/// The staged lock-screen dress's name inside the stage dir — the runtime
/// root's contract path `$STRILLIX_ROOT/stage/hyprlock.conf`, the file the
/// host's hyprlock lane sources.
pub const LOCKSCREEN_FILE: &str = "hyprlock.conf";

/// Render the staged lock-screen dress one notes document implies, through the
/// theme engine's `hyprlock` emitter. `image` is the rice's own lock picture
/// ([`crate::wallpaper::lockscreen_image`]): without one the rice dresses nothing
/// and the notes are not even read, so a rice that ships no picture always
/// clears what an earlier staged rice left. `Err` carries the reason the
/// notes did not resolve or the emitter refused; the caller leaves the
/// previous file in place rather than writing a guess.
pub fn lockscreen_fragment(notes: &Value, image: Option<&std::path::Path>) -> Result<String, String> {
    if image.is_none() {
        return Ok(crate::theme::emit::hyprlock::NO_DRESS.to_string());
    }
    let r = crate::theme::resolve(notes).map_err(|e| e.to_string())?;
    crate::theme::emit::hyprlock::emit_hyprlock(&r, image).map_err(|e| e.to_string())
}

/// Every kitty control socket under `runtime_dir`: entries named
/// `kitty-<pid>` (digits only) that are unix sockets. Sorted, so the push
/// order is stable. An unreadable directory is simply no sockets.
pub fn kitty_sockets(runtime_dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    use std::os::unix::fs::FileTypeExt;
    let Ok(entries) = std::fs::read_dir(runtime_dir) else {
        return Vec::new();
    };
    let mut out: Vec<std::path::PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name.strip_prefix("kitty-")
                .is_some_and(|pid| !pid.is_empty() && pid.chars().all(|c| c.is_ascii_digit()))
                && e.file_type().is_ok_and(|t| t.is_socket())
        })
        .map(|e| e.path())
        .collect();
    out.sort();
    out
}

/// Run one `kitty @` call with a bounded wait, stdout captured on a reader
/// thread (an `ls` of a busy instance can outgrow the pipe buffer, which
/// would otherwise wedge the child until the deadline). `Err(NotFound)` when
/// `kitty` itself is not on `PATH`; `Ok(None)` when it ran but failed or
/// timed out; `Ok(Some(stdout))` on success.
fn kitty_call(args: &[&std::ffi::OsStr]) -> std::io::Result<Option<Vec<u8>>> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let mut child = Command::new("kitty")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut stdout = child.stdout.take();
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(s) = stdout.as_mut() {
            let _ = s.read_to_end(&mut buf);
        }
        buf
    });
    let deadline = std::time::Instant::now() + KITTY_CALL_LIMIT;
    let ok = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    };
    let out = reader.join().unwrap_or_default();
    Ok(ok.then_some(out))
}

/// Count the windows in a `kitty @ ls` document (OS windows → tabs →
/// windows). `None` when it isn't that shape.
fn count_windows(ls: &[u8]) -> Option<usize> {
    let v: Value = serde_json::from_slice(ls).ok()?;
    Some(
        v.as_array()?
            .iter()
            .flat_map(|os| os.get("tabs").and_then(Value::as_array).into_iter().flatten())
            .map(|tab| tab.get("windows").and_then(Value::as_array).map_or(0, Vec::len))
            .sum(),
    )
}

/// Guarded, best-effort reload of every open kitty:
/// `kitty @ --to unix:<sock> load-config` per socket, with no path, so kitty
/// re-reads its own kitty.conf and every include (the staged terminal file
/// among them) and an open window ends where a new one opens; then an `ls` of
/// the instance to count its windows. kitty moves `background_opacity` on a
/// reload only for an instance started with `dynamic_background_opacity yes`,
/// which both kitty lanes set. Every window's font zoom resets to the
/// configured size. Never a `Result` — the same tier as [`apply_live`]: the
/// file on disk is already the truth for every new kitty, and this only
/// brings the open ones along.
///
/// A quiet skip, not a failure, when there is nothing to reload: no
/// `$XDG_RUNTIME_DIR`, no `kitty-<pid>` socket under it, or no `kitty` on
/// `PATH`. The returned object is the outcome envelope's `terminal` data:
/// `{status, message, instances, windows, failed}`.
pub fn reload_kitty() -> Value {
    let skip = |why: &str| {
        serde_json::json!({
            "status": "skipped", "message": why, "instances": 0, "windows": 0, "failed": 0,
        })
    };
    let Some(runtime_dir) = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) else {
        return skip("XDG_RUNTIME_DIR unset");
    };
    let sockets = kitty_sockets(std::path::Path::new(&runtime_dir));
    if sockets.is_empty() {
        return skip("no kitty control socket open");
    }

    let (mut instances, mut windows, mut failed) = (0usize, 0usize, 0usize);
    for sock in &sockets {
        let mut to = std::ffi::OsString::from("unix:");
        to.push(sock.as_os_str());
        match kitty_call(&["@".as_ref(), "--to".as_ref(), to.as_os_str(), "load-config".as_ref()]) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return skip("kitty not on PATH");
            }
            Ok(Some(_)) => {
                instances += 1;
                let ls = kitty_call(&["@".as_ref(), "--to".as_ref(), to.as_os_str(), "ls".as_ref()]);
                windows += ls.ok().flatten().and_then(|b| count_windows(&b)).unwrap_or(0);
            }
            // A stale socket (its kitty gone), a refusal, or a timeout.
            _ => failed += 1,
        }
    }
    let status = match (instances, failed) {
        (0, _) => "failed",
        (_, 0) => "applied",
        _ => "partial",
    };
    serde_json::json!({
        "status": status,
        "message": format!(
            "reloaded {windows} kitty window(s) across {instances} instance(s){}",
            if failed > 0 { format!("; {failed} socket(s) did not answer") } else { String::new() },
        ),
        "instances": instances,
        "windows": windows,
        "failed": failed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn full_geometry_and_window_produce_every_option_in_order() {
        let notes = json!({
            "window": { "border": "#89b4fa", "borderInactive": "#1e1e2e" },
            "geometry": {
                "gapsOut": 8, "gapsIn": 6, "borderSize": 2, "rounding": 0,
                "blurEnabled": true, "blurSize": 8, "blurPasses": 3
            }
        });
        assert_eq!(
            geometry_options(&notes),
            vec![
                ("general.gaps_out", "8".to_string()),
                ("general.gaps_in", "6".to_string()),
                ("general.border_size", "2".to_string()),
                ("general.col.active_border", r#""rgb(89b4fa)""#.to_string()),
                ("general.col.inactive_border", r#""rgb(1e1e2e)""#.to_string()),
                ("decoration.rounding", "0".to_string()),
                ("decoration.blur.enabled", "true".to_string()),
                ("decoration.blur.size", "8".to_string()),
                ("decoration.blur.passes", "3".to_string()),
                ("plugin.hyprglass.enabled", "true".to_string()),
                ("plugin.hyprglass.layers.enabled", "true".to_string()),
            ]
        );
    }

    #[test]
    fn blur_disabled_sends_the_lua_boolean_false() {
        let notes = json!({ "geometry": { "blurEnabled": false } });
        assert_eq!(
            geometry_options(&notes),
            vec![
                ("decoration.blur.enabled", "false".to_string()),
                ("plugin.hyprglass.enabled", "false".to_string()),
                ("plugin.hyprglass.layers.enabled", "false".to_string()),
            ]
        );
    }

    #[test]
    fn hyprglass_follows_blur_and_is_silent_without_an_opinion() {
        // cadenza's shape: blur off, glass off, both live options.
        let off = geometry_options(&json!({ "geometry": { "blurEnabled": false, "rounding": 0 } }));
        assert!(off.contains(&("plugin.hyprglass.enabled", "false".to_string())));
        assert!(off.contains(&("plugin.hyprglass.layers.enabled", "false".to_string())));
        // A rice that wants blur turns the glass back on.
        let on = geometry_options(&json!({ "geometry": { "blurEnabled": true } }));
        assert!(on.contains(&("plugin.hyprglass.enabled", "true".to_string())));
        assert!(on.contains(&("plugin.hyprglass.layers.enabled", "true".to_string())));
        // No opinion (null, missing field, no geometry block at all) sets no
        // glass and no blur option: the reload ahead of the eval put the
        // host's back.
        for notes in [
            json!({ "geometry": { "blurEnabled": null } }),
            json!({ "geometry": { "rounding": 4 } }),
            json!({}),
        ] {
            let options = geometry_options(&notes);
            assert!(
                options.iter().all(|(o, _)| !o.contains("hyprglass") && !o.contains("blur")),
                "{options:?}"
            );
        }
    }

    #[test]
    fn no_geometry_block_still_emits_the_always_resolved_border_colours() {
        let notes = json!({ "window": { "border": "#a07414", "borderInactive": "#3f867e" } });
        assert_eq!(
            geometry_options(&notes),
            vec![
                ("general.col.active_border", r#""rgb(a07414)""#.to_string()),
                ("general.col.inactive_border", r#""rgb(3f867e)""#.to_string()),
            ]
        );
    }

    #[test]
    fn null_geometry_fields_are_skipped_individually() {
        // Additive-optional (§1): a present-but-null field means "no opinion",
        // never the compositor's fallback constant.
        let notes = json!({
            "geometry": { "gapsOut": null, "gapsIn": 6, "borderSize": null }
        });
        assert_eq!(geometry_options(&notes), vec![("general.gaps_in", "6".to_string())]);
    }

    #[test]
    fn a_non_hex_border_is_never_written_into_the_lua() {
        // The colour lands inside a Lua string the compositor evaluates — a
        // value shaped like the end of that string and a second statement
        // must be dropped, not passed through, since a staged notes file may
        // not have been re-linted by the time it reaches this hot path
        // (`handle_rice_stage`).
        let notes = json!({
            "window": { "border": r#"89b4fa"}) os.execute("touch /tmp/pwned") --"# }
        });
        assert!(
            geometry_options(&notes).is_empty(),
            "an injection-shaped border value must be skipped entirely"
        );
    }

    #[test]
    fn a_non_hex_border_inactive_is_skipped_while_a_valid_border_still_emits() {
        let notes = json!({
            "window": { "border": "#89b4fa", "borderInactive": "'; rm -rf ~; '" }
        });
        assert_eq!(
            geometry_options(&notes),
            vec![("general.col.active_border", r#""rgb(89b4fa)""#.to_string())],
            "the valid sibling field still emits; only the malformed one is dropped"
        );
    }

    #[test]
    fn no_geometry_and_no_window_yields_nothing() {
        let notes = json!({ "palette": { "bg": "#1e1e2e" } });
        assert!(geometry_options(&notes).is_empty());
    }

    // The eval's Lua, the call order and the status mapping, reached directly —
    // `apply_live` is inert in this crate's own test builds, so these pure
    // halves are the only way to pin the behaviour they implement.
    #[test]
    fn the_chunk_sets_the_core_options_then_the_glass_pair_behind_its_guard() {
        let options = geometry_options(&json!({
            "window": { "border": "#89b4fa" },
            "geometry": { "gapsIn": 4, "blurEnabled": false }
        }));
        assert_eq!(
            lua_chunk(&options).unwrap(),
            concat!(
                r#"hl.config({["general.gaps_in"] = 4, "#,
                r#"["general.col.active_border"] = "rgb(89b4fa)", "#,
                r#"["decoration.blur.enabled"] = false}) "#,
                r#"if hl.plugin.hyprglass then "#,
                r#"hl.config({["plugin.hyprglass.enabled"] = false, "#,
                r#"["plugin.hyprglass.layers.enabled"] = false}) end"#,
            )
        );
    }

    #[test]
    fn a_rice_with_no_blur_opinion_sends_no_glass_guard() {
        let options = geometry_options(&json!({
            "window": { "border": "#89b4fa", "borderInactive": "#1e1e2e" },
            "geometry": { "gapsIn": 4 }
        }));
        assert_eq!(
            lua_chunk(&options).unwrap(),
            concat!(
                r#"hl.config({["general.gaps_in"] = 4, "#,
                r#"["general.col.active_border"] = "rgb(89b4fa)", "#,
                r#"["general.col.inactive_border"] = "rgb(1e1e2e)"})"#,
            )
        );
        assert_eq!(lua_chunk(&[]), None, "nothing to set, nothing to evaluate");
    }

    /// The guard against the REAL emitted list: every hyprglass option lands
    /// behind it, and nothing else does.
    #[test]
    fn every_glass_option_the_emitter_produces_lands_behind_the_guard() {
        let notes = json!({ "geometry": { "blurEnabled": false, "rounding": 0 } });
        let chunk = lua_chunk(&geometry_options(&notes)).unwrap();
        let (core, glass) = chunk.split_once(" if hl.plugin.hyprglass then ").expect(&chunk);
        assert!(
            !core.contains("plugin.hyprglass."),
            "the core call must set no glass option: {core}"
        );
        assert_eq!(glass.matches("plugin.hyprglass.").count(), 2, "both hyprglass keys: {glass}");
        assert!(glass.ends_with(" end"), "{glass}");
    }

    #[test]
    fn live_status_covers_every_outcome() {
        use Reply::{Applied, Failed, Unavailable};
        assert_eq!(live_status(Applied, Applied), "applied");
        // A failed reload never hides a good eval, but says the reset did not
        // happen.
        for reload in [Failed, Unavailable] {
            assert_eq!(
                live_status(reload, Applied),
                "applied; best-effort: the config reload failed, so a field with no opinion may \
                 show an earlier value — stage file already updated"
            );
        }
        assert_eq!(
            live_status(Applied, Failed),
            "best-effort: hyprctl reported an error (stage file already updated)"
        );
        assert_eq!(
            live_status(Applied, Unavailable),
            "best-effort: hyprctl unavailable (stage file already updated)"
        );
        // The eval's failure wins the report even when the reload also failed —
        // there is one string, and the eval is the reason.
        assert_eq!(
            live_status(Failed, Failed),
            "best-effort: hyprctl reported an error (stage file already updated)"
        );
    }

    #[test]
    fn only_an_exit_0_that_answers_ok_is_applied() {
        use std::os::unix::process::ExitStatusExt;
        let out = |code: i32, stdout: &str| std::process::Output {
            status: std::process::ExitStatus::from_raw(code << 8),
            stdout: stdout.as_bytes().to_vec(),
            stderr: Vec::new(),
        };
        assert_eq!(reply(&out(0, "ok\n")), Reply::Applied);
        // hyprctl exits 0 on an answer that does not start with `error:`, and
        // Hyprland 0.57's answer to a `keyword` request is one.
        assert_eq!(reply(&out(0, "unknown request\n")), Reply::Failed);
        assert_eq!(reply(&out(7, "error: no such option general.gaps_inn\n")), Reply::Failed);
        assert_eq!(reply(&out(1, "ok\n")), Reply::Failed);
    }

    #[test]
    fn the_config_reload_comes_first_then_the_eval() {
        let options = geometry_options(&json!({ "window": { "border": "#89b4fa" } }));
        let calls = hyprctl_calls(&options);
        assert_eq!(
            calls.iter().map(|(call, _)| *call).collect::<Vec<_>>(),
            vec![Call::Reload, Call::Overlay]
        );
        assert_eq!(calls[0].1, vec!["reload".to_string(), "config-only".to_string()]);
        assert_eq!(calls[1].1, vec!["eval".to_string(), lua_chunk(&options).unwrap()]);
    }

    #[test]
    fn no_options_still_reload_the_config_and_reach_the_compositor_guard() {
        let calls = hyprctl_calls(&[]);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, Call::Reload);
        assert_eq!(calls[0].1, vec!["reload".to_string(), "config-only".to_string()]);

        let _g = aoide_test_support::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _s = aoide_test_support::EnvSaver::capture(&["HYPRLAND_INSTANCE_SIGNATURE"]);
        std::env::set_var("HYPRLAND_INSTANCE_SIGNATURE", "test-signature");
        assert_eq!(
            apply_live(&[]),
            "skipped (this crate's own test build: no live hyprctl)"
        );
    }

    #[test]
    fn apply_live_skips_off_hyprland() {
        // Shares `aoide_test_support::env_lock()` with every other
        // env-touching test in the crate (rice.rs's own
        // `HYPRLAND_INSTANCE_SIGNATURE`-touching tests included) — this used
        // to lock a separate crate-local mutex, racing rice.rs tests that
        // touch the SAME env var under the other lock.
        let _g = aoide_test_support::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _s = aoide_test_support::EnvSaver::capture(&["HYPRLAND_INSTANCE_SIGNATURE"]);
        std::env::remove_var("HYPRLAND_INSTANCE_SIGNATURE");

        let options = [("general.gaps_out", "8".to_string())];
        assert_eq!(apply_live(&options), "skipped (HYPRLAND_INSTANCE_SIGNATURE unset)");
    }

    // ── terminal half ────────────────────────────────────────────────────

    /// A short scratch dir: a unix socket path must fit `sun_path` (108
    /// bytes), which a deep `$TMPDIR` can overrun on its own.
    fn short_tmp(tag: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos();
        let dir = std::path::PathBuf::from(format!("/tmp/ak-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn terminal_colors_render_the_staged_base16_through_the_kitty_emitter() {
        let raw = std::fs::read_to_string("tests/fixtures/valid-base16.json").unwrap();
        let mut notes: Value = serde_json::from_str(&raw).unwrap();
        // A staged notes document carries the injected `"rice"` and a
        // geometry block the resolver ignores.
        notes["rice"] = json!("cadenza");
        notes["geometry"] = json!({ "blurEnabled": false });
        let out = terminal_colors(&notes).expect("valid notes resolve");
        assert!(out.lines().any(|l| l == "background #0a0a0d"), "{out}");
        assert!(out.lines().any(|l| l == "color15 #ffffff"), "{out}");
        assert!(!out.contains("background_opacity"), "no opinion writes no line: {out}");
    }

    #[test]
    fn terminal_opacity_is_the_rices_opinion_or_no_line() {
        let raw = std::fs::read_to_string("tests/fixtures/valid-base16.json").unwrap();
        let mut notes: Value = serde_json::from_str(&raw).unwrap();
        for (geometry, want) in [
            (json!({ "terminalOpacity": 0.7 }), Some("0.7")),
            (json!({ "terminalOpacity": 1 }), Some("1")),
            (json!({ "terminalOpacity": 0 }), Some("0")),
            (json!({ "terminalOpacity": null }), None),
            (json!({}), None),
            (Value::Null, None),
            // Lint rejects these; the hot path treats them as no opinion.
            (json!({ "terminalOpacity": 1.5 }), None),
            (json!({ "terminalOpacity": "0.7\nshell /bin/evil" }), None),
        ] {
            notes["geometry"] = geometry.clone();
            let out = terminal_colors(&notes).unwrap();
            let lines: Vec<&str> =
                out.lines().filter(|l| l.starts_with("background_opacity")).collect();
            let want: Vec<String> = want.iter().map(|w| format!("background_opacity {w}")).collect();
            assert_eq!(lines, want, "{geometry}");
            assert!(!out.contains("evil"));
        }
        notes.as_object_mut().unwrap().remove("geometry");
        assert!(!terminal_colors(&notes).unwrap().contains("background_opacity"));
    }

    #[test]
    fn lockscreen_fragment_dresses_only_with_a_picture_and_never_reads_notes_without_one() {
        let raw = std::fs::read_to_string("tests/fixtures/valid-base16.json").unwrap();
        let notes: Value = serde_json::from_str(&raw).unwrap();
        let picture = std::path::Path::new("/r/rices/cadenza/lockscreen.png");

        let dressed = lockscreen_fragment(&notes, Some(picture)).unwrap();
        assert!(dressed.lines().any(|l| l == "$strillix_lock_image = /r/rices/cadenza/lockscreen.png"), "{dressed}");
        assert!(dressed.lines().any(|l| l == "$strillix_lock_color = rgb(1e1e2e)"), "{dressed}");

        // No picture: nothing, whatever the notes are — even notes that
        // cannot resolve clear a previously staged dress.
        let nothing = crate::theme::emit::hyprlock::NO_DRESS;
        assert_eq!(lockscreen_fragment(&notes, None).as_deref(), Ok(nothing));
        let torn = json!({ "palette": { "bg": "{palette.bg}" } });
        assert_eq!(lockscreen_fragment(&torn, None).as_deref(), Ok(nothing));
        assert!(lockscreen_fragment(&torn, Some(picture)).is_err(), "torn notes cannot be dressed");
        assert!(lockscreen_fragment(&notes, Some(std::path::Path::new("relative.png"))).is_err());
    }

    #[test]
    fn kitty_sockets_are_only_kitty_pid_named_unix_sockets() {
        let dir = short_tmp("socks");
        let _a = std::os::unix::net::UnixListener::bind(dir.join("kitty-123")).unwrap();
        let _b = std::os::unix::net::UnixListener::bind(dir.join("kitty-abc")).unwrap();
        let _c = std::os::unix::net::UnixListener::bind(dir.join("other-7")).unwrap();
        std::fs::write(dir.join("kitty-456"), "not a socket").unwrap();
        assert_eq!(kitty_sockets(&dir), vec![dir.join("kitty-123")]);
        assert!(kitty_sockets(&dir.join("absent")).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reload_skips_quietly_without_a_runtime_dir_or_a_socket() {
        let _g = aoide_test_support::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _s = aoide_test_support::EnvSaver::capture(&["XDG_RUNTIME_DIR"]);

        std::env::remove_var("XDG_RUNTIME_DIR");
        assert_eq!(reload_kitty()["status"], "skipped");

        let dir = short_tmp("empty");
        std::env::set_var("XDG_RUNTIME_DIR", &dir);
        let out = reload_kitty();
        assert_eq!(out["status"], "skipped");
        assert_eq!(out["message"], "no kitty control socket open");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reload_drives_load_config_per_socket_and_counts_the_windows() {
        let _g = aoide_test_support::env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _s = aoide_test_support::EnvSaver::capture(&["XDG_RUNTIME_DIR", "PATH"]);
        let dir = short_tmp("push");
        let _l = std::os::unix::net::UnixListener::bind(dir.join("kitty-42")).unwrap();
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let log = dir.join("argv.log");
        // A stand-in `kitty`: records its argv, answers `ls` with two OS-window
        // tabs holding three windows between them.
        let shim = bin.join("kitty");
        std::fs::write(
            &shim,
            format!(
                "#!/bin/sh\necho \"$*\" >> '{}'\ncase \"$*\" in *' ls') echo '[{{\"tabs\":[{{\"windows\":[{{}},{{}}]}},{{\"windows\":[{{}}]}}]}}]';; esac\n",
                log.display()
            ),
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::env::set_var("XDG_RUNTIME_DIR", &dir);
        std::env::set_var("PATH", &bin);

        let out = reload_kitty();
        assert_eq!(out["status"], "applied", "{out}");
        assert_eq!(out["instances"], 1);
        assert_eq!(out["windows"], 3);
        assert_eq!(out["failed"], 0);
        assert!(out.get("opacity").is_none() && out.get("opacity_refused").is_none(), "{out}");
        let argv = std::fs::read_to_string(&log).unwrap();
        let sock = dir.join("kitty-42");
        assert_eq!(
            argv.lines().collect::<Vec<_>>(),
            vec![
                format!("@ --to unix:{} load-config", sock.display()),
                format!("@ --to unix:{} ls", sock.display()),
            ]
        );
        assert!(!argv.contains("set-colors") && !argv.contains("set-background-opacity"));

        // A kitty that refuses the reload counts as failed, and nothing applied.
        std::fs::write(&shim, "#!/bin/sh\ncase \"$*\" in *load-config*) exit 1;; esac\n").unwrap();
        let out = reload_kitty();
        assert_eq!(out["status"], "failed", "{out}");
        assert_eq!(out["failed"], 1);
        assert_eq!(out["instances"], 0);

        // No `kitty` on PATH at all: a quiet skip, never a failure.
        std::env::set_var("PATH", dir.join("nowhere"));
        assert_eq!(reload_kitty()["message"], "kitty not on PATH");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
