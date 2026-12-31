import QtQuick
import QtQml.Models
import Quickshell
import qs.sdk

// Sessions live here, so they survive the tab being unloaded.
PluginMain {
    id: root

    property string shellPath: plugin ? plugin.setting("shell", "") : ""
    readonly property string helper: Quickshell.env("HOME") + "/.local/bin/quick-cli-term"
    // prompt: "default", "starship", "omz" or "custom"
    property string promptMode: plugin ? plugin.setting("prompt", "default") : "default"
    property string omzTheme: plugin ? plugin.setting("omzTheme", "robbyrussell") : "robbyrussell"
    property string promptText: plugin ? plugin.setting("promptText", "{green}{user}@{host} {blue}{dir} {yellow}{git}{reset} $ ")
        : "$ "
    readonly property string promptSettings: JSON.stringify({ mode: promptMode,
        text: promptMode === "omz" ? omzTheme : promptText })
    // A .ttf/.otf file chosen by the user. It does not need to be installed.
    property string fontFile: plugin ? plugin.setting("fontFile", "") : ""
    readonly property string fileFamily: fontFile !== "" && loader.status === FontLoader.Ready ? loader.name : ""
    readonly property bool fontFailed: fontFile !== "" && loader.status === FontLoader.Error

    FontLoader {
        id: loader
        source: root.fontFile === "" ? "" : "file://" + root.fontFile.split("/").map(encodeURIComponent).join("/")
    }

    function useFontFile(path) {
        plugin.setSetting("fontFile", path);
        fontFile = path;
    }

    // "", "no_ski" or "no_exec", shown by the tab
    property string fontNotice: ""

    // Runs here rather than in the tab, which may be unloaded while Ski is open.
    function chooseFontFile() {
        fontNotice = "";
        const started = plugin.exec(["ski", "--chooser", "--mode", "open", "--title", "Choose a font",
                     "--filter", "Fonts\tg:*.ttf\tg:*.otf\tg:*.TTF\tg:*.OTF"], (code, out) => {
            if (code === -1) fontNotice = "no_ski";
            const uri = out.split("\n")[0];
            if (code === 0 && uri.indexOf("file://") === 0)
                useFontFile(decodeURIComponent(uri.slice(7)));
        });
        if (!started) fontNotice = "no_exec";
    }

    property int columns: 80
    property int rows: 24
    readonly property bool allowed: plugin ? plugin.permissions.has("exec") : false
    property bool viewing: false
    property bool powered: true
    property bool keepText: plugin ? plugin.setting("keep", false) === true : false
    property bool autoOff: plugin ? plugin.setting("autoOff", false) === true : false
    property int fps: plugin ? plugin.setting("fps", 20) : 20
    property int frames: 0
    property int realFps: 0

    // session tabs
    readonly property int maxSessions: 6
    property ListModel sessions: ListModel {}
    property int currentId: 0
    property var current: null
    readonly property var screen: current ? current.screen : null
    readonly property string error: current ? current.error : ""
    readonly property int revision: current ? current.revision : 0
    readonly property bool outdated: current ? current.outdated : false
    readonly property string background: current ? current.background : ""

    // "theme", "default", "custom" or the path of a kitty config
    property string colorSource: plugin ? plugin.setting("colors", "theme") : "theme"
    property int tones: plugin ? plugin.setting("tones", 2) : 2
    property string color1: plugin ? plugin.setting("color1", "#1e1e2e") : "#1e1e2e"
    property string color2: plugin ? plugin.setting("color2", "#cdd6f4") : "#cdd6f4"
    property string color3: plugin ? plugin.setting("color3", "#f5a97f") : "#f5a97f"

    readonly property string colorMessage: {
        if (!plugin) return "";
        if (colorSource === "default") return JSON.stringify({ k: "colors" });
        if (colorSource === "custom")
            return JSON.stringify({ k: "colors", custom: [color1, color2, color3].slice(0, tones) });
        if (colorSource !== "theme") return JSON.stringify({ k: "colors", file: colorSource });
        const t = plugin.theme;
        const c = [t.surface1, t.red, t.green, t.yellow, t.blue, t.pink, t.teal, t.subtext1,
                   t.surface2, t.red, t.green, t.yellow, t.blue, t.pink, t.teal, t.subtext0];
        return JSON.stringify({ k: "colors", palette: c.map(String), fg: String(t.text), bg: String(t.base) });
    }

    function each(action) {
        for (let i = 0; i < pool.count; i++) {
            const item = pool.objectAt(i);
            if (item) action(item);
        }
    }

    function pick() {
        let found = null;
        each(item => { if (item.sid === currentId) found = item; });
        current = found;
    }

    function store() {
        const ids = [];
        for (let i = 0; i < sessions.count; i++) ids.push(sessions.get(i).number);
        plugin.setSetting("sessions", ids);
    }

    function select(id) {
        currentId = id;
        pick();
    }

    function addSession() {
        if (sessions.count >= maxSessions) return;
        let id = 1;
        const used = [];
        for (let i = 0; i < sessions.count; i++) used.push(sessions.get(i).number);
        while (used.indexOf(id) >= 0) id++;
        sessions.append({ number: id });
        store();
        select(id);
    }

    function closeSession() {
        if (current && sessions.count > 1) current.close();
    }

    function remove(id) {
        for (let i = 0; i < sessions.count; i++) {
            if (sessions.get(i).number !== id) continue;
            sessions.remove(i);
            store();
            if (currentId === id) select(sessions.get(Math.max(0, i - 1)).number);
            return;
        }
    }

    function send(message) {
        if (current) current.send(message);
    }

    function input(data) {
        send({ k: "input", d: data });
    }

    function resize(c, r) {
        columns = c;
        rows = r;
        send({ k: "resize", c: c, r: r });
    }

    function show(on) {
        viewing = on;
        if (!on) return;
        if (autoOff && !powered) power(true);
        start();
    }

    function restart() {
        if (current) current.restart();
    }

    // No shell runs until the tab has been looked at.
    function start() {
        if (!plugin || !allowed || !viewing) return;
        if (sessions.count === 0) {
            const saved = plugin.setting("sessions", [1]);
            for (const id of saved) sessions.append({ number: id });
            if (sessions.count === 0) sessions.append({ number: 1 });
            currentId = sessions.get(0).number;
        }
        each(item => item.start());
        pick();
    }

    function power(on) {
        powered = on;
        each(item => { item.error = ""; if (on) item.start(); else item.stop(); });
    }

    onFpsChanged: each(item => item.send({ k: "fps", v: fps }))
    onKeepTextChanged: each(item => item.send({ k: "keep", v: keepText }))
    onColorMessageChanged: each(item => item.sendRaw(colorMessage))
    // Switching the permission off ends every running shell.
    onAllowedChanged: {
        if (allowed) start();
        else each(item => item.stop());
    }

    Instantiator {
        id: pool
        model: root.sessions
        delegate: Session {
            required property int number
            sid: number
            hub: root
        }
        onObjectAdded: root.pick()
        onObjectRemoved: root.pick()
    }

    Timer {
        interval: 1000
        repeat: true
        running: root.viewing
        onTriggered: { root.realFps = root.frames; root.frames = 0; }
    }

    // Optional: close the shells a minute after the tab goes out of view.
    Timer {
        interval: 60000
        running: root.autoOff && root.powered && !root.viewing && root.sessions.count > 0
        onTriggered: root.power(false)
    }
}
