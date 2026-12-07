//! The desktop model: `stage/desktop.json` under the rice runtime root, the monitors, workspaces
//! and windows the compositor shows, so a widget reads the desktop from one file and needs no
//! compositor connection of its own. A thread of its own follows its own `socket2` connection,
//! rebuilds the model from the request socket once each burst of events ends, and writes it whole
//! when it changed ([`Desktop`]). The bridge's `desktoprefresh` rebuilds it at once
//! ([`refresh_desktop`]). Core is not told.

use super::client::request;
use super::door::Latch;
use super::listener::{hypr_event_socket_path, is_read_timeout};
use super::terminals::write_stage;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// A burst of events ends once the event socket has been quiet for `QUIET`, and `BURST` after its
/// first event at the latest. With no event the model is rebuilt every `TICK`.
const QUIET: Duration = Duration::from_millis(10);
const BURST: Duration = Duration::from_millis(50);
const TICK: Duration = Duration::from_secs(5);

/// The model of one moment, from the compositor's answers to `ja/clients`, `j/workspaces`,
/// `j/monitors`, `j/activewindow` and `j/devices`, and the windows marked urgent, by address.
/// CONTRACTS.md §4 (`/stage/desktop.json`) states each field. Only the mapped clients are shown,
/// as Hyprland counts only those for a workspace's urgency. A field the compositor leaves out
/// reads as empty.
fn model(
    clients: &[Value],
    workspaces: &[Value],
    monitors: &[Value],
    active: &Value,
    devices: &Value,
    urgent: &BTreeMap<String, Option<String>>,
) -> Value {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let flag = |v: &Value| v.as_bool().unwrap_or(false);
    let mapped: Vec<&Value> = clients.iter().filter(|c| flag(&c["mapped"])).collect();
    let focused = monitors.iter().find(|m| flag(&m["focused"]));
    let focused_key = focused.map(|m| text(&m["activeWorkspace"]["address"]));
    let shown: Vec<String> = monitors
        .iter()
        .flat_map(|m| {
            [
                &m["activeWorkspace"]["address"],
                &m["specialWorkspace"]["address"],
            ]
        })
        .map(text)
        .filter(|key| !key.is_empty())
        .collect();
    let mut rows: Vec<Value> = workspaces
        .iter()
        .map(|ws| {
            let key = text(&ws["address"]);
            let held: Vec<String> = mapped
                .iter()
                .filter(|c| c["workspace"]["address"] == key.as_str())
                .map(|c| text(&c["address"]))
                .collect();
            json!({
                "key": key,
                "id": ws["id"].as_i64(),
                "name": text(&ws["name"]),
                "special": ws["type"] == "special",
                "monitor": ws["monitor"].as_str().filter(|m| *m != "?").unwrap_or(""),
                "active": shown.contains(&key),
                "focused": focused_key.as_ref() == Some(&key),
                "urgent": held.iter().any(|address| urgent.contains_key(address)),
                "persistent": flag(&ws["ispersistent"]),
                "layout": text(&ws["tiledLayout"]),
                "windows": held,
            })
        })
        .collect();
    rows.sort_by_key(|row| {
        (
            row["special"].as_bool(),
            row["id"].is_null(),
            row["id"].as_i64(),
            text(&row["key"]),
        )
    });
    json!({
        "schemaVersion": "0",
        "focusedMonitor": focused.map(|m| text(&m["name"])).unwrap_or_default(),
        "activeWindow": active["address"].as_str().map(|address| json!({
            "address": address,
            "title": text(&active["title"]),
        })),
        "keyboardLayout": devices["keyboards"]
            .as_array()
            .and_then(|keyboards| keyboards.iter().find(|k| flag(&k["main"])))
            .map(|k| text(&k["active_keymap"]))
            .unwrap_or_default(),
        "monitors": monitors
            .iter()
            .map(|m| json!({
                "name": text(&m["name"]),
                "focused": flag(&m["focused"]),
                "specialWorkspace": text(&m["specialWorkspace"]["address"]),
            }))
            .collect::<Vec<_>>(),
        "workspaces": rows,
        "windows": mapped
            .iter()
            .map(|c| json!({
                "address": text(&c["address"]),
                "class": text(&c["class"]),
                "title": text(&c["title"]),
                "workspace": text(&c["workspace"]["address"]),
                "focusHistoryID": c["focusHistoryID"].as_i64(),
                "at": c["at"],
                "size": c["size"],
                "hidden": flag(&c["hidden"]),
                "floating": flag(&c["floating"]),
            }))
            .collect::<Vec<_>>(),
    })
}

/// How long the next read may wait: `TICK` between bursts; within one, `QUIET`, cut so the burst
/// ends `BURST` after its `first` event. `None` once that moment has come.
fn read_wait(first: Option<Instant>, now: Instant) -> Option<Duration> {
    let Some(first) = first else {
        return Some(TICK);
    };
    (first + BURST)
        .checked_duration_since(now)
        .filter(|left| !left.is_zero())
        .map(|left| left.min(QUIET))
}

/// What the model keeps between rebuilds: the windows marked urgent, which only the event socket
/// reports, each by address with the `stableId` of the window marked once a read has listed it,
/// and the model last written.
#[derive(Default)]
struct Desktop {
    urgent: BTreeMap<String, Option<String>>,
    written: Option<Value>,
    latch: Latch,
}

impl Desktop {
    /// One event line. `urgent>>ADDR` marks the window at that address, and the mark lasts as long
    /// as Hyprland's own hint: it clears when the window takes focus, which `activewindowv2>>ADDR`
    /// reports, and stays through an unmap (`closewindow`). [`Desktop::read`] ties it to the window
    /// and drops it once that window is gone. ADDR is bare hex; the request socket writes the same
    /// address with `0x` in front.
    fn note(&mut self, line: &str) {
        let Some((event, data)) = line.trim_end().split_once(">>") else {
            return;
        };
        if data.is_empty() {
            return;
        }
        let address = format!("0x{data}");
        match event {
            "urgent" => {
                self.urgent.insert(address, None);
            }
            "activewindowv2" => {
                self.urgent.remove(&address);
            }
            _ => {}
        }
    }

    /// Read the compositor and write the model to `file` when it changed.
    fn rebuild(&mut self, file: &Path) {
        if let Some(model) = self.read() {
            self.settle(model, file);
        }
    }

    /// The model as the compositor shows it now, `None` when any of the five reads fails. A mark is
    /// tied to the `stableId` of the window `ja/clients` first lists at its address, an id no other
    /// window of that compositor takes, and goes once that window is no longer listed, mapped or
    /// not, even when a new window holds the address.
    fn read(&mut self) -> Option<Value> {
        let listed = request("ja/clients")?;
        let clients = listed.as_array()?;
        self.urgent.retain(|address, marked| {
            let Some(window) = clients.iter().find(|c| c["address"] == address.as_str()) else {
                return false;
            };
            let id = window["stableId"].as_str().unwrap_or("");
            marked.get_or_insert_with(|| id.to_string()) == id
        });
        let workspaces = request("j/workspaces")?;
        let monitors = request("j/monitors")?;
        let active = request("j/activewindow")?;
        let devices = request("j/devices")?;
        Some(model(
            clients,
            workspaces.as_array()?,
            monitors.as_array()?,
            &active,
            &devices,
            &self.urgent,
        ))
    }

    /// Write `model` to `file` when it differs from the model last written. A write that fails is
    /// logged once and tried again on the next rebuild.
    fn settle(&mut self, model: Value, file: &Path) {
        if self.written.as_ref() == Some(&model) {
            return;
        }
        match write_stage(file, &model) {
            Ok(()) => {
                self.latch.recovered("desktop-write");
                self.written = Some(model);
            }
            Err(e) => self.latch.problem(
                "desktop-write",
                &format!("[strillix/shellbridge] the desktop model was not written: {e}"),
            ),
        }
    }
}

/// Follow one connection until it ends: each event is noted, and the model is rebuilt when its
/// burst ends and on each `TICK` with no event. The model is locked for one note or one rebuild,
/// never while it waits for an event, so [`refresh_desktop`] can rebuild it between events. A
/// line a timed-out read cut short is kept, and the next read finishes it.
fn follow(model: &Mutex<Desktop>, stream: UnixStream, file: &Path) {
    let lock = || model.lock().unwrap_or_else(|e| e.into_inner());
    let mut reader = BufReader::new(stream);
    let mut line = Vec::new();
    let mut first = None;
    loop {
        let Some(wait) = read_wait(first, Instant::now()) else {
            first = None;
            lock().rebuild(file);
            continue;
        };
        if reader.get_ref().set_read_timeout(Some(wait)).is_err() {
            return;
        }
        match reader.read_until(b'\n', &mut line) {
            Ok(0) => return,
            Ok(_) if line.ends_with(b"\n") => {
                lock().note(&String::from_utf8_lossy(&line));
                line.clear();
                first.get_or_insert_with(Instant::now);
            }
            Ok(_) => {}
            Err(e) if is_read_timeout(&e) => {
                first = None;
                lock().rebuild(file);
            }
            Err(_) => return,
        }
    }
}

/// The model [`run_desktop_model`] keeps, which [`refresh_desktop`] rebuilds too.
static MODEL: OnceLock<Mutex<Desktop>> = OnceLock::new();

/// `$STRILLIX_ROOT/stage/desktop.json`.
fn desktop_file() -> PathBuf {
    strillix_rice::paths::stage_dir().join("desktop.json")
}

/// Keep the desktop model FOREVER: the shellbridge service spawns this on its own thread, beside
/// the window listener. Each connect writes the model even when it is unchanged, and a dropped
/// socket or a failed connect tries again after 2 s. A failed connect leaves the empty desktop in
/// the file, not one that is gone, and the failure is logged once. With no Hyprland signature or
/// runtime dir the empty desktop is written once and the thread returns.
pub fn run_desktop_model() {
    let file = desktop_file();
    let empty = || model(&[], &[], &[], &Value::Null, &Value::Null, &BTreeMap::new());
    let shared = MODEL.get_or_init(Mutex::default);
    let lock = || shared.lock().unwrap_or_else(|e| e.into_inner());
    let Some(sock) = hypr_event_socket_path() else {
        lock().settle(empty(), &file);
        return;
    };
    loop {
        match UnixStream::connect(&sock) {
            Ok(stream) => {
                let mut desktop = lock();
                desktop.latch.recovered("desktop-connect");
                desktop.written = None;
                desktop.rebuild(&file);
                drop(desktop);
                follow(shared, stream, &file);
            }
            Err(e) => {
                let mut desktop = lock();
                desktop.latch.problem(
                    "desktop-connect",
                    &format!("[strillix/shellbridge] hypr event socket connect failed for the desktop model ({e}); retrying"),
                );
                desktop.settle(empty(), &file);
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// Rebuild the model at once, as the end of a burst does, and write it when it changed: the
/// bridge's `desktoprefresh`. Nothing happens before [`run_desktop_model`] has started.
pub fn refresh_desktop() {
    if let Some(shared) = MODEL.get() {
        let mut desktop = shared.lock().unwrap_or_else(|e| e.into_inner());
        desktop.rebuild(&desktop_file());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::testutil::env_lock;
    use crate::hypr::testutil::{fake_hypr_answers, fake_hypr_clients, unique_stage, EnvVars};
    use std::sync::{Arc, Mutex};

    /// Marks on `addresses`, none of them tied to a window yet.
    fn marks(addresses: &[&str]) -> BTreeMap<String, Option<String>> {
        addresses.iter().map(|a| (a.to_string(), None)).collect()
    }

    /// The focused monitor DP-1 shows workspace 1 and the special workspace `scratch`, HDMI-A-1
    /// shows the named workspace `chat`, and the persistent workspace 4 has no monitor; the
    /// persistent named workspace `zeta` is on HDMI-A-1 but not shown. Each of 1, `scratch` and
    /// `chat` holds one window, 4 holds one that is unmapped, and the second keyboard is the
    /// seat's main one.
    fn compositor() -> (Vec<Value>, Vec<Value>, Vec<Value>, Value, Value) {
        let window = |address: &str, workspace: Value, history: i64| {
            json!({
                "address": address,
                "mapped": true,
                "class": "kitty",
                "title": address,
                "workspace": workspace,
                "focusHistoryID": history,
                "at": [10, 20],
                "size": [800, 600],
                "hidden": false,
                "floating": history == 1,
            })
        };
        let mut unmapped = window(
            "0xd4",
            json!({ "address": "4", "id": 4, "type": "normal", "name": "4" }),
            3,
        );
        unmapped["mapped"] = json!(false);
        let clients = vec![
            window(
                "0xa1",
                json!({ "address": "1", "id": 1, "type": "normal", "name": "web" }),
                0,
            ),
            window(
                "0xb2",
                json!({ "address": "special:scratch", "type": "special" }),
                1,
            ),
            window(
                "0xc3",
                json!({ "address": "chat", "type": "normal", "name": "chat" }),
                2,
            ),
            unmapped,
        ];
        let workspaces = vec![
            json!({ "address": "zeta", "type": "normal", "name": "zeta", "monitor": "HDMI-A-1",
                    "ispersistent": true, "tiledLayout": "dwindle" }),
            json!({ "address": "chat", "type": "normal", "name": "chat", "monitor": "HDMI-A-1",
                    "ispersistent": false, "tiledLayout": "dwindle" }),
            json!({ "address": "special:scratch", "type": "special", "name": "special:scratch",
                    "monitor": "DP-1", "ispersistent": false, "tiledLayout": "dwindle" }),
            json!({ "address": "4", "id": 4, "type": "normal", "name": "4", "monitor": "?",
                    "ispersistent": true, "tiledLayout": "master" }),
            json!({ "address": "1", "id": 1, "type": "normal", "name": "web", "monitor": "DP-1",
                    "ispersistent": false, "tiledLayout": "dwindle" }),
        ];
        let monitors = vec![
            json!({ "name": "DP-1", "focused": true,
                    "activeWorkspace": { "address": "1", "id": 1, "type": "normal", "name": "web" },
                    "specialWorkspace": { "address": "special:scratch", "type": "special" } }),
            json!({ "name": "HDMI-A-1", "focused": false,
                    "activeWorkspace": { "address": "chat", "type": "normal", "name": "chat" },
                    "specialWorkspace": { "address": "", "type": "", "name": "" } }),
        ];
        let active = json!({ "address": "0xa1", "title": "0xa1", "class": "kitty" });
        let devices = json!({ "keyboards": [
            { "name": "virtual", "active_keymap": "English (US)", "main": false },
            { "name": "at-keyboard", "active_keymap": "German", "main": true },
        ] });
        (clients, workspaces, monitors, active, devices)
    }

    /// Numbered workspaces come first by id, then the named ones by key, then the special ones by
    /// key. A workspace is active where a monitor shows it, focused only on the focused monitor,
    /// and urgent while a window on it is marked; `?` is no monitor. An unmapped window is not
    /// shown, and its mark makes no workspace urgent.
    #[test]
    fn the_model_holds_what_the_compositor_shows() {
        let (clients, workspaces, monitors, active, devices) = compositor();
        let urgent = marks(&["0xc3", "0xd4"]);
        let m = model(&clients, &workspaces, &monitors, &active, &devices, &urgent);
        assert_eq!(m["schemaVersion"], "0");
        assert_eq!(m["focusedMonitor"], "DP-1");
        assert_eq!(
            m["activeWindow"],
            json!({ "address": "0xa1", "title": "0xa1" })
        );
        assert_eq!(m["keyboardLayout"], "German");
        assert_eq!(
            m["monitors"],
            json!([
                { "name": "DP-1", "focused": true, "specialWorkspace": "special:scratch" },
                { "name": "HDMI-A-1", "focused": false, "specialWorkspace": "" },
            ])
        );
        assert_eq!(
            m["workspaces"],
            json!([
                { "key": "1", "id": 1, "name": "web", "special": false, "monitor": "DP-1",
                  "active": true, "focused": true, "urgent": false, "persistent": false,
                  "layout": "dwindle", "windows": ["0xa1"] },
                { "key": "4", "id": 4, "name": "4", "special": false, "monitor": "",
                  "active": false, "focused": false, "urgent": false, "persistent": true,
                  "layout": "master", "windows": [] },
                { "key": "chat", "id": null, "name": "chat", "special": false,
                  "monitor": "HDMI-A-1", "active": true, "focused": false, "urgent": true,
                  "persistent": false, "layout": "dwindle", "windows": ["0xc3"] },
                { "key": "zeta", "id": null, "name": "zeta", "special": false,
                  "monitor": "HDMI-A-1", "active": false, "focused": false, "urgent": false,
                  "persistent": true, "layout": "dwindle", "windows": [] },
                { "key": "special:scratch", "id": null, "name": "special:scratch",
                  "special": true, "monitor": "DP-1", "active": true, "focused": false,
                  "urgent": false, "persistent": false, "layout": "dwindle",
                  "windows": ["0xb2"] },
            ])
        );
        let shown: Vec<&Value> = m["windows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| &w["address"])
            .collect();
        assert_eq!(
            shown,
            ["0xa1", "0xb2", "0xc3"],
            "the unmapped window is not shown"
        );
        assert_eq!(
            m["windows"][1],
            json!({ "address": "0xb2", "class": "kitty", "title": "0xb2",
                    "workspace": "special:scratch", "focusHistoryID": 1, "at": [10, 20],
                    "size": [800, 600], "hidden": false, "floating": true })
        );
    }

    /// With nothing to read the model is the empty desktop, and an empty `j/activewindow` answer
    /// (`{}`) is no active window.
    #[test]
    fn with_nothing_shown_the_model_is_the_empty_desktop() {
        let empty = json!({
            "schemaVersion": "0",
            "focusedMonitor": "",
            "activeWindow": null,
            "keyboardLayout": "",
            "monitors": [],
            "workspaces": [],
            "windows": [],
        });
        let none = marks(&[]);
        let (no_window, no_keyboard) = (json!({}), json!({ "keyboards": [] }));
        let nothing = model(&[], &[], &[], &Value::Null, &Value::Null, &none);
        assert_eq!(nothing, empty);
        let answered = model(&[], &[], &[], &no_window, &no_keyboard, &none);
        assert_eq!(answered, empty);
    }

    /// A window is urgent from its `urgent` event until it takes focus, under the address the
    /// request socket gives it; an unmap (`closewindow`) keeps the mark.
    #[test]
    fn a_window_is_urgent_until_it_takes_focus() {
        let mut desktop = Desktop::default();
        desktop.note("urgent>>c3\n");
        desktop.note("urgent>>b2\n");
        desktop.note("workspace>>4\n");
        desktop.note("closewindow>>b2\n");
        assert_eq!(desktop.urgent, marks(&["0xb2", "0xc3"]));
        desktop.note("activewindowv2>>c3\n");
        desktop.note("activewindowv2>>\n");
        assert_eq!(desktop.urgent, marks(&["0xb2"]));
        desktop.note("activewindowv2>>b2\n");
        assert!(desktop.urgent.is_empty());
    }

    /// A read ties each mark to the `stableId` of the window `ja/clients` lists at its address.
    /// The mark stays while that window is listed, mapped or not, and goes once it is not, even
    /// when a new window holds the address; a new `urgent` event ties it afresh. The fake answers
    /// only the client list, so each read returns `None` at `j/workspaces`, after its marks are
    /// settled: the test checks the marks, not the model.
    #[test]
    fn a_mark_goes_with_its_window() {
        let _guard = env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let window = |address: &str, mapped: bool, id: &str| {
            json!({
                "address": address,
                "mapped": mapped,
                "stableId": id,
            })
        };
        let tied = |pairs: &[(&str, &str)]| -> BTreeMap<String, Option<String>> {
            pairs
                .iter()
                .map(|(address, id)| (address.to_string(), Some(id.to_string())))
                .collect()
        };
        let listed = Arc::new(Mutex::new(json!([
            window("0xb2", false, "18000001"),
            window("0xc3", true, "18000002"),
        ])));
        let served = Arc::clone(&listed);
        let (_socket, _root) =
            fake_hypr_clients("desktop-marks", move || served.lock().unwrap().clone());
        let mut desktop = Desktop::default();
        desktop.note("urgent>>b2\n");
        desktop.note("urgent>>c3\n");
        desktop.note("urgent>>d4\n");

        desktop.read();
        assert_eq!(
            desktop.urgent,
            tied(&[("0xb2", "18000001"), ("0xc3", "18000002")])
        );
        *listed.lock().unwrap() = json!([
            window("0xb2", true, "18000001"),
            window("0xc3", true, "18000003"),
        ]);
        desktop.read();
        assert_eq!(desktop.urgent, tied(&[("0xb2", "18000001")]));
        *listed.lock().unwrap() = json!([window("0xb2", true, "18000004")]);
        desktop.note("urgent>>b2\n");
        desktop.read();
        assert_eq!(desktop.urgent, tied(&[("0xb2", "18000004")]));
    }

    /// An event line that a timed-out read cuts in two is finished by the next read, not dropped.
    #[test]
    fn a_line_cut_by_a_timeout_is_finished_by_the_next_read() {
        let _guard = env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["HYPRLAND_INSTANCE_SIGNATURE"]);
        std::env::remove_var("HYPRLAND_INSTANCE_SIGNATURE");
        let (mut compositor, events) = UnixStream::pair().unwrap();
        let writer = std::thread::spawn(move || {
            use std::io::Write;
            compositor.write_all(b"workspace>>1\nurgent>>c").unwrap();
            std::thread::sleep(QUIET * 10);
            compositor.write_all(b"3\n").unwrap();
        });
        let desktop = Mutex::new(Desktop::default());
        let file = unique_stage("desktop-follow").join("desktop.json");
        follow(&desktop, events, &file);
        writer.join().unwrap();
        assert_eq!(desktop.into_inner().unwrap().urgent, marks(&["0xc3"]));
    }

    /// Between bursts a read waits the tick. Within one it waits the quiet gap, cut so the burst
    /// ends 50 ms after its first event, and not at all once that has passed.
    #[test]
    fn a_burst_ends_when_it_goes_quiet_or_runs_too_long() {
        let t0 = Instant::now();
        let ms = Duration::from_millis;
        assert_eq!(read_wait(None, t0), Some(TICK));
        assert_eq!(read_wait(Some(t0), t0), Some(ms(10)));
        assert_eq!(read_wait(Some(t0), t0 + ms(45)), Some(ms(5)));
        assert_eq!(read_wait(Some(t0), t0 + ms(50)), None);
        assert_eq!(read_wait(Some(t0), t0 + ms(60)), None);
    }

    /// The model is written when it first exists and again only when it changes. A write that
    /// fails is logged once however often it is tried, and the model is written once it can be.
    #[test]
    fn the_model_is_written_when_it_changes() {
        let _guard = env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let root = unique_stage("desktop-write");
        let file = root.join("stage").join("desktop.json");
        let read = |file: &Path| -> Value {
            serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
        };
        let none = marks(&[]);
        let empty = model(&[], &[], &[], &Value::Null, &Value::Null, &none);
        let (clients, workspaces, monitors, active, devices) = compositor();
        let full = model(&clients, &workspaces, &monitors, &active, &devices, &none);
        let mut desktop = Desktop::default();

        desktop.settle(empty.clone(), &file);
        assert_eq!(read(&file), empty);
        std::fs::remove_file(&file).unwrap();
        desktop.settle(empty.clone(), &file);
        assert!(!file.exists(), "an unchanged model is not written again");
        desktop.settle(full.clone(), &file);
        assert_eq!(read(&file), full);

        let blocked = root.join("blocked");
        std::fs::write(&blocked, "").unwrap();
        let unwritable = blocked.join("desktop.json");
        desktop.settle(empty.clone(), &unwritable);
        desktop.settle(empty.clone(), &unwritable);
        desktop.settle(empty.clone(), &unwritable);
        assert_eq!(desktop.latch.logged(), 1, "the failed write is logged once");
        std::fs::remove_file(&blocked).unwrap();
        desktop.settle(empty.clone(), &unwritable);
        assert_eq!(read(&unwritable), empty);
    }

    /// The bridge's `desktoprefresh` rebuilds the model at once: when it returns, the file holds
    /// the desktop the compositor shows.
    #[test]
    fn a_refresh_writes_the_desktop_at_once() {
        let _guard = env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let (clients, workspaces, monitors, active, devices) = compositor();
        let none = marks(&[]);
        let shown = model(&clients, &workspaces, &monitors, &active, &devices, &none);
        let answers = json!({
            "ja/clients": clients,
            "j/workspaces": workspaces,
            "j/monitors": monitors,
            "j/activewindow": active,
            "j/devices": devices,
        });
        let (_socket, _root) = fake_hypr_answers("desktop-refresh", move |request| {
            answers.get(request).map(Value::to_string)
        });
        MODEL.get_or_init(Mutex::default);
        refresh_desktop();
        let written = std::fs::read_to_string(desktop_file()).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&written).unwrap(), shown);
    }

    /// While `follow` waits for an event the model is free, so a refresh is never held behind
    /// the wait.
    #[test]
    fn the_model_is_free_while_a_read_waits() {
        let _guard = env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _env = EnvVars::save(&["HYPRLAND_INSTANCE_SIGNATURE"]);
        std::env::remove_var("HYPRLAND_INSTANCE_SIGNATURE");
        let (compositor, events) = UnixStream::pair().unwrap();
        let desktop = Arc::new(Mutex::new(Desktop::default()));
        let followed = Arc::clone(&desktop);
        let file = unique_stage("desktop-free").join("desktop.json");
        let follower = std::thread::spawn(move || follow(&followed, events, &file));
        std::thread::sleep(QUIET * 10);
        assert!(desktop.try_lock().is_ok(), "held while a read waits");
        drop(compositor);
        follower.join().unwrap();
    }
}
