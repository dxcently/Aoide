// Desktop.qml — Strillix's desktop model, `$STRILLIX_ROOT/stage/desktop.json`
// (CONTRACTS.md, `/stage/desktop.json`), parsed for a widget that shows the
// desktop. A HELPER (uppercase — never a slot); each widget holds its own.
// An absent file is the empty desktop; garbage keeps the last good one.
import QtQuick
import Quickshell
import Quickshell.Io

FileView {
    id: file

    property var doc: ({})
    readonly property string focusedMonitor: typeof doc.focusedMonitor === "string" ? doc.focusedMonitor : ""
    readonly property string keyboardLayout: typeof doc.keyboardLayout === "string" ? doc.keyboardLayout : ""
    readonly property var activeWindow: doc.activeWindow || null
    readonly property var monitors: Array.isArray(doc.monitors) ? doc.monitors : []
    readonly property var workspaces: Array.isArray(doc.workspaces) ? doc.workspaces : []
    readonly property var windows: Array.isArray(doc.windows) ? doc.windows : []

    path: (Quickshell.env("STRILLIX_ROOT") || (Quickshell.env("HOME") + "/.strillix")) + "/stage/desktop.json"
    watchChanges: true
    printErrors: false
    onFileChanged: reload()
    onTextChanged: {
        try {
            var d = JSON.parse(file.text())
            if (d && typeof d === "object") file.doc = d
        } catch (e) {}
    }
    onLoadFailed: file.doc = ({})
}
