import QtQuick
import Quickshell
import Quickshell.Io

// One terminal tab: its own shell, screen and saved text.
Item {
    id: session

    property int sid: 0
    property var hub: null
    property ListModel screen: ListModel {}
    property string error: ""
    property string background: "" // empty until a frame arrives
    property bool closing: false
    property bool stopping: false // we ended the shell ourselves
    property real startedAt: 0
    property bool outdated: false
    property int revision: 0 // grows with every frame, so the canvas repaints
    readonly property bool viewing: hub.viewing && hub.currentId === sid
    readonly property string textFile: hub.plugin.dataDir + "/scrollback-" + sid + ".txt"

    function send(message) {
        if (hub.allowed && proc.running) proc.write(JSON.stringify(message) + "\n");
    }

    function start() {
        if (!hub.allowed || !hub.powered || proc.running || closing) return;
        // sh only explains a missing build, then replaces itself with the helper
        proc.command = ["sh", "-c", '[ -x "$1" ] || { echo "Run build.sh first" >&2; exit 127; }; exec "$@"',
                        "sh", hub.helper, "run", hub.shellPath, textFile, hub.keepText ? "1" : "0",
                        hub.promptSettings];
        stopping = false;
        startedAt = Date.now();
        proc.running = true;
    }

    function stop() {
        stopping = proc.running;
        proc.running = false;
    }

    function restart() {
        error = "";
        screen.clear();
        if (proc.running) {
            stopping = true;
            proc.running = false; // onExited starts it again
        } else {
            start();
        }
    }

    function close() {
        closing = true;
        if (hub.allowed && proc.running) {
            send({ k: "close" }); // the helper deletes its saved text and exits
        } else {
            // without the permission nothing may run, so the saved text stays
            if (hub.allowed) Quickshell.execDetached(["rm", "-f", textFile]);
            hub.remove(sid);
        }
    }

    onViewingChanged: {
        send({ k: "visible", v: viewing });
        if (viewing) send({ k: "resize", c: hub.columns, r: hub.rows });
    }

    Component.onCompleted: start()

    // Acknowledge a frame only after the interface had a chance to draw it.
    Timer {
        id: ack
        interval: 4
        onTriggered: session.send({ k: "ack" })
    }

    Process {
        id: proc
        stdinEnabled: true
        onStarted: {
            session.send({ k: "resize", c: session.hub.columns, r: session.hub.rows });
            session.send({ k: "fps", v: session.hub.fps });
            if (session.hub.colorMessage !== "") write(session.hub.colorMessage + "\n");
            session.send({ k: "visible", v: session.viewing });
        }
        stdout: SplitParser {
            onRead: line => {
                const frame = JSON.parse(line);
                while (session.screen.count < frame.n) session.screen.append({ html: "", marks: "[]", bg: "[]" });
                while (session.screen.count > frame.n) session.screen.remove(session.screen.count - 1);
                for (const y in frame.rows)
                    session.screen.set(Number(y), { html: frame.rows[y][0], marks: frame.rows[y][1], bg: frame.rows[y][2] });
                session.background = frame.bg;
                session.outdated = frame.v !== "1.0.2";
                session.revision++;
                session.hub.frames++;
                ack.restart();
            }
        }
        stderr: SplitParser { onRead: line => session.error = line }
        onExited: code => {
            session.screen.clear();
            session.background = "";
            session.revision++;
            if (session.closing) { session.hub.remove(session.sid); return; }
            // A shell that ends at once (an "exit" in .bashrc, say) would be started without end.
            if (!session.stopping && Date.now() - session.startedAt < 2000 && session.error === "") {
                session.error = "quick_exit";
                return;
            }
            session.stopping = false;
            // Restart after a normal exit, but never loop on a broken setup.
            if (code !== 127 && (code === 0 || session.error === "")) Qt.callLater(session.start);
        }
    }

    function sendRaw(line) {
        if (hub.allowed && proc.running && line !== "") proc.write(line + "\n");
    }
}
