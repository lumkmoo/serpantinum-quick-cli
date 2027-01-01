import QtQuick
import qs.sdk
import qs.reusables

QuickActionTab {
    id: root

    readonly property var term: plugin ? plugin.main : null
    property int panelWidth: plugin ? plugin.setting("width", 640) : 640
    property int panelHeight: plugin ? plugin.setting("height", 420) : 420
    property int fontSize: plugin ? plugin.setting("fontSize", 12) : 12
    property string savedFont: plugin ? plugin.setting("font", "monospace") : "monospace"
    // a chosen file wins over a chosen name
    readonly property string fontName: term && term.fileFamily !== "" ? term.fileFamily : savedFont
    property string fontNotice: ""
    property bool settingsOpen: false
    property var shells: []
    property var kittyFiles: []
    property var tools: ({ starship: true, zsh: true, omz: true })
    property string draft: ""
    readonly property var promptModes: ["default", "starship", "omz", "custom"]
    readonly property var colorValues: ["theme", "default", "custom"].concat(kittyFiles)

    property real preferredWidth: plugin ? root.s(panelWidth) : panelWidth
    property real preferredExtraLength: plugin ? root.s(panelHeight) : panelHeight
    readonly property bool hasHoveredPopup: fontBox.isOpen || fontBox.popupHovered
        || shellBox.isOpen || shellBox.popupHovered
        || colorBox.isOpen || colorBox.popupHovered
        || promptBox.isOpen || promptBox.popupHovered
    // While typing, every key belongs to the terminal, not to the panel.
    property var interceptedShortcuts: keys.activeFocus
        ? ["Escape", "Tab", "Backtab", "Return", "Enter", "Left", "Right", "Up", "Down"] : []

    readonly property var fonts: ["monospace"].concat(
        Qt.fontFamilies().filter(name => /mono|code|term|nerd|hack|iosevka/i.test(name)))

    function s(value) {
        return plugin ? plugin.s(value) : value;
    }

    function themed(name) {
        return plugin ? plugin.theme[name] : "transparent";
    }

    function tr(key, fallback) {
        return plugin ? plugin.t(key, fallback) : fallback;
    }

    function save(key, value) {
        root[key === "width" ? "panelWidth" : key === "height" ? "panelHeight" : key] = value;
        plugin.setSetting(key === "savedFont" ? "font" : key, value);
    }

    Timer {
        id: settle
        interval: 300
        onTriggered: root.fit()
    }

    function fit() {
        if (!term || !active || settingsOpen || view.width <= 0 || view.height <= 0) return;
        const c = Math.max(20, Math.floor(view.width / cellWidth));
        const r = Math.max(5, Math.floor(view.height / view.cellHeight));
        if (c !== term.columns || r !== term.rows) term.resize(c, r);
    }

    // Changing the prompt starts the shells again.
    function applyPrompt(key, property, value) {
        plugin.setSetting(key, value);
        term[property] = value;
        term.each(item => item.restart());
    }

    // An example of the custom prompt, with made-up values.
    function preview(template) {
        const sample = { user: "user", host: "nixos", dir: "~/project", time: "12:30", git: "main", status: "0", nl: "\n" };
        return template.replace(/\{(\w+)\}/g, (all, name) => sample[name] !== undefined ? sample[name]
            : ["red", "green", "yellow", "blue", "magenta", "cyan", "bold", "reset"].indexOf(name) >= 0 ? "" : all);
    }

    // Accepts any installed font by name, ignoring upper and lower case.
    function useFontName(name) {
        if (name === "") return;
        const found = name === "monospace" ? name
            : Qt.fontFamilies().find(family => family.toLowerCase() === name.toLowerCase());
        if (!found) {
            fontNotice = root.tr("font_missing", "No installed font has that name.");
            return;
        }
        fontNotice = "";
        term.useFontFile("");
        save("savedFont", found);
    }

    function openSettings() {
        settingsOpen = true;
        promptBox.currentIndex = Math.max(0, promptModes.indexOf(term.promptMode));
        draft = term.promptText;
        promptInput.text = draft;
        themeInput.text = term.omzTheme;
        plugin.exec([term.helper, "tools"], (code, out) => { if (code === 0) tools = JSON.parse(out); });
        fontBox.currentIndex = Math.max(0, fonts.indexOf(savedFont));
        plugin.exec([term.helper, "shells"], (code, out) => {
            if (code !== 0) return;
            shells = JSON.parse(out);
            shellBox.currentIndex = Math.max(0, shells.indexOf(term.shellPath));
        });
        plugin.exec([term.helper, "kitty"], (code, out) => {
            if (code !== 0) return;
            kittyFiles = JSON.parse(out);
            colorBox.currentIndex = Math.max(0, colorValues.indexOf(term.colorSource));
        });
    }

    onActiveChanged: {
        if (active) keys.forceActiveFocus();
        if (term) term.show(active);
        if (active) settle.restart();
    }
    onTermChanged: { settle.restart(); if (term) term.show(active); }
    Component.onDestruction: if (term) term.show(false)

    // TextMetrics properties follow font changes; FontMetrics.advanceWidth() in a binding does not.
    TextMetrics {
        id: narrow
        font.family: root.fontName
        font.pixelSize: root.s(root.fontSize)
        text: "iiiiiiiiii"
    }
    TextMetrics {
        id: wide
        font: narrow.font
        text: "MMMMMMMMMM"
    }
    readonly property bool fixedPitch: Math.abs(narrow.advanceWidth - wide.advanceWidth) < 0.5

    FontMetrics {
        id: metrics
        font.family: root.fixedPitch ? root.fontName : "monospace"
        font.pixelSize: root.s(root.fontSize)
    }
    TextMetrics {
        id: cell
        font: metrics.font
        text: "MMMMMMMMMM"
    }
    readonly property real cellWidth: cell.advanceWidth / 10
    onCellWidthChanged: settle.restart()

    Column {
        anchors.fill: parent
        anchors.margins: root.s(10)
        spacing: root.s(8)

        Flow {
            id: bar
            width: parent.width
            spacing: root.s(6)
            PluginButton {
                text: root.settingsOpen ? root.tr("back", "Back") : root.tr("settings", "Settings")
                onClicked: {
                    if (root.settingsOpen) { root.settingsOpen = false; keys.forceActiveFocus(); settle.restart(); }
                    else root.openSettings();
                }
            }
            PluginButton { text: root.tr("restart", "Restart"); onClicked: { root.term.restart(); keys.forceActiveFocus(); } }
            PluginButton {
                text: root.term && root.term.powered ? root.tr("off", "Turn off") : root.tr("on", "Turn on")
                onClicked: { root.term.power(!root.term.powered); keys.forceActiveFocus(); }
            }
            PluginButton { text: root.tr("narrower", "Narrower"); onClicked: root.save("width", Math.max(360, root.panelWidth - 80)) }
            PluginButton { text: root.tr("wider", "Wider"); onClicked: root.save("width", Math.min(1200, root.panelWidth + 80)) }
            PluginButton { text: root.tr("shorter", "Shorter"); onClicked: root.save("height", Math.max(220, root.panelHeight - 60)) }
            PluginButton { text: root.tr("taller", "Taller"); onClicked: root.save("height", Math.min(900, root.panelHeight + 60)) }
        }

        Row {
            id: tabs
            visible: !root.settingsOpen
            spacing: root.s(6)
            Repeater {
                model: root.term ? root.term.sessions : null
                delegate: PluginButton {
                    text: (root.term.currentId === number ? "● " : "") + number
                    onClicked: { root.term.select(number); keys.forceActiveFocus(); }
                }
            }
            PluginButton {
                text: "+"
                enabled: root.term !== null && root.term.sessions.count < root.term.maxSessions
                onClicked: { root.term.addSession(); keys.forceActiveFocus(); }
            }
            PluginButton {
                text: "×"
                enabled: root.term !== null && root.term.sessions.count > 1
                onClicked: { root.term.closeSession(); keys.forceActiveFocus(); }
            }
        }

        Rectangle {
            id: box
            visible: !root.settingsOpen
            width: parent.width
            height: parent.height - bar.height - tabs.height - parent.spacing * 2
            radius: root.plugin ? root.plugin.theme.borderRadius : 0
            color: root.term && root.term.background !== "" ? root.term.background : root.themed("base")

            // The whole screen is painted on one surface, each word at its own column,
            // so fonts with uneven widths cannot push the text away from the cursor.
            Item {
                id: view
                readonly property int cellHeight: Math.ceil(metrics.height)
                anchors.fill: parent
                anchors.margins: root.s(6)
                onWidthChanged: settle.restart()
                onHeightChanged: settle.restart()
                onCellHeightChanged: settle.restart()

                // backgrounds and bars
                Canvas {
                    id: paint
                    anchors.fill: parent
                    readonly property int revision: root.term ? root.term.revision : 0
                    readonly property var screen: root.term ? root.term.screen : null
                    readonly property real cellWidth: root.cellWidth
                    readonly property int cellHeight: view.cellHeight
                    onRevisionChanged: requestPaint()
                    onScreenChanged: requestPaint()
                    onCellWidthChanged: requestPaint()
                    onCellHeightChanged: requestPaint()

                    onPaint: {
                        const ctx = getContext("2d");
                        ctx.clearRect(0, 0, width, height);
                        if (!screen) return;
                        for (let row = 0; row < screen.count; row++) {
                            const top = row * cellHeight;
                            for (const r of JSON.parse(screen.get(row).bg)) {
                                // round both edges, so neighbours meet without seams
                                const x = Math.round(r[0] * cellWidth);
                                const y = Math.round(r[3] * cellHeight);
                                ctx.fillStyle = r[2];
                                ctx.fillRect(x, top + y, Math.round((r[0] + r[1]) * cellWidth) - x,
                                    Math.round((r[3] + r[4]) * cellHeight) - y);
                            }
                        }
                    }
                }

                Repeater {
                    model: root.term ? root.term.screen : null
                    delegate: Item {
                        y: index * view.cellHeight
                        width: view.width
                        height: view.cellHeight

                        Text {
                            textFormat: Text.StyledText
                            font: metrics.font
                            text: model.html
                        }
                        // symbols and other scripts: each at its own column, whatever its width
                        Repeater {
                            model: JSON.parse(marks)
                            delegate: Text {
                                x: modelData[0] * paint.cellWidth
                                textFormat: Text.PlainText
                                font.family: metrics.font.family
                                font.pixelSize: metrics.font.pixelSize
                                font.bold: modelData[3]
                                color: modelData[2]
                                text: modelData[1]
                            }
                        }
                    }
                }
            }

            PluginText {
                anchors.centerIn: parent
                width: parent.width - root.s(20)
                wrapMode: Text.WordWrap
                textFormat: Text.PlainText
                color: root.themed("red")
                text: !root.term ? "" : !root.term.allowed ? root.tr("no_permission", "The Run commands permission is off")
                    : !root.term.powered ? root.tr("is_off", "The terminal is off")
                    : root.term.outdated ? root.tr("outdated", "The helper is old. Run build.sh, then press Restart.")
                    : root.term.error === "quick_exit" ? root.tr("quick_exit", "The shell ended at once. Check its startup files, then press Restart.")
                    : root.term.error === "Run build.sh first" ? root.tr("not_built", "Run build.sh in the plugin folder first.")
                    : root.term.error
            }

            MouseArea {
                anchors.fill: parent
                onClicked: keys.forceActiveFocus()
                onWheel: wheel => scrolling.feed(wheel.angleDelta.y)
            }

            // a touchpad sends many small deltas: add them up to one notch
            WheelStepper {
                id: scrolling
                onStepped: delta => { if (root.term) root.term.send({ k: "scroll", n: delta * 3 }); }
            }

            // Invisible input: keeps the panel open and receives typing, paste and input methods.
            TextInput {
                id: keys
                width: 1
                height: 1
                opacity: 0

                onTextChanged: if (text !== "") { root.term.input(text); text = ""; }
                Keys.onShortcutOverride: event => event.accepted = true
                Keys.onPressed: event => {
                    const ctrl = event.modifiers & Qt.ControlModifier;
                    const special = {};
                    special[Qt.Key_Return] = "\r";
                    special[Qt.Key_Enter] = "\r";
                    special[Qt.Key_Backspace] = "\x7f";
                    special[Qt.Key_Tab] = "\t";
                    special[Qt.Key_Backtab] = "\x1b[Z";
                    special[Qt.Key_Escape] = "\x1b";
                    special[Qt.Key_Up] = "\x1b[A";
                    special[Qt.Key_Down] = "\x1b[B";
                    special[Qt.Key_Right] = "\x1b[C";
                    special[Qt.Key_Left] = "\x1b[D";
                    special[Qt.Key_Home] = "\x1b[H";
                    special[Qt.Key_End] = "\x1b[F";
                    special[Qt.Key_Delete] = "\x1b[3~";
                    special[Qt.Key_PageUp] = "\x1b[5~";
                    special[Qt.Key_PageDown] = "\x1b[6~";
                    ["\x1bOP", "\x1bOQ", "\x1bOR", "\x1bOS", "\x1b[15~", "\x1b[17~", "\x1b[18~",
                     "\x1b[19~", "\x1b[20~", "\x1b[21~"].forEach((code, i) => special[Qt.Key_F1 + i] = code);

                    if (ctrl && (event.modifiers & Qt.ShiftModifier) && event.key === Qt.Key_V) {
                        keys.paste();
                    } else if (special[event.key] !== undefined) {
                        root.term.input(special[event.key]);
                    } else if (ctrl && event.key >= Qt.Key_A && event.key <= Qt.Key_Z) {
                        root.term.input(String.fromCharCode(event.key - Qt.Key_A + 1));
                    } else if (event.text !== "") {
                        root.term.input((event.modifiers & Qt.AltModifier ? "\x1b" : "") + event.text);
                    } else {
                        return;
                    }
                    event.accepted = true;
                }
            }
        }

        Flickable {
            visible: root.settingsOpen
            width: parent.width
            height: parent.height - bar.height - parent.spacing
            contentHeight: settings.implicitHeight
            interactive: !fpsSlider.isDragging
            boundsBehavior: Flickable.StopAtBounds
            clip: true

            Column {
                id: settings
                width: parent.width
                spacing: root.s(8)

                PluginText { text: root.tr("colors", "Colours (theme, default or a kitty config)"); font.bold: true }
                PluginDropdown {
                    id: colorBox
                    width: parent.width
                    z: 4
                    options: [root.tr("colors_theme", "Serpantinum theme"), root.tr("colors_default", "Default dark"),
                              root.tr("custom", "Custom colours")].concat(
                        root.kittyFiles.map(path => "kitty: " + path.split("/kitty/").pop()))
                    onValueChanged: index => {
                        root.plugin.setSetting("colors", root.colorValues[index]);
                        root.term.colorSource = root.colorValues[index];
                    }
                }

                Column {
                    width: parent.width
                    spacing: root.s(8)
                    visible: root.term !== null && root.term.colorSource === "custom"

                    Row {
                        spacing: root.s(8)
                        Repeater {
                            model: [1, 2, 3]
                            delegate: PluginButton {
                                text: (root.term && root.term.tones === modelData ? "● " : "")
                                    + modelData + " " + root.tr("tones", "colour(s)")
                                onClicked: { root.plugin.setSetting("tones", modelData); root.term.tones = modelData; }
                            }
                        }
                    }

                    Repeater {
                        model: root.term ? root.term.tones : 0
                        delegate: Column {
                            id: slot
                            readonly property string key: "color" + (index + 1)
                            width: parent.width
                            spacing: root.s(4)

                            function choose(value) {
                                if (!/^#[0-9a-fA-F]{6}$/.test(value)) return;
                                root.plugin.setSetting(key, value);
                                root.term[key] = value;
                            }

                            PluginText {
                                text: (root.term.tones === 1 ? [root.tr("main_colour", "Colour")]
                                    : [root.tr("bg_colour", "Background"), root.tr("fg_colour", "Text"),
                                       root.tr("accent_colour", "Accent")])[index] + ": " + root.term[slot.key]
                            }
                            Flow {
                                width: parent.width
                                spacing: root.s(6)
                                Repeater {
                                    model: ["#11111b", "#1e1e2e", "#282828", "#eff1f5", "#cdd6f4", "#f38ba8",
                                            "#f5a97f", "#f9e2af", "#a6e3a1", "#89dceb", "#89b4fa", "#cba6f7"]
                                    delegate: Rectangle {
                                        width: root.s(24)
                                        height: width
                                        radius: width / 2
                                        color: modelData
                                        border.width: root.term && root.term[slot.key] === modelData ? 3 : 0
                                        border.color: root.themed("text")
                                        MouseArea {
                                            anchors.fill: parent
                                            cursorShape: Qt.PointingHandCursor
                                            onClicked: slot.choose(modelData)
                                        }
                                    }
                                }
                            }
                            PluginInput {
                                width: root.s(180)
                                placeholderText: "#rrggbb + Enter"
                                onAccepted: text => slot.choose(text.trim())
                            }
                        }
                    }
                }

                PluginText { text: root.tr("font", "Font"); font.bold: true }
                PluginDropdown {
                    id: fontBox
                    width: parent.width
                    z: 3
                    options: root.fonts
                    onValueChanged: index => root.useFontName(root.fonts[index])
                }

                PluginText { text: root.tr("font_custom", "Or type an installed font name, then Enter") }
                PluginInput {
                    width: parent.width
                    onAccepted: text => root.useFontName(text.trim())
                }
                Row {
                    spacing: root.s(8)
                    PluginButton {
                        text: root.tr("font_file", "Choose font file...")
                        onClicked: root.term.chooseFontFile()
                    }
                    PluginButton {
                        text: root.tr("font_reset", "Default font")
                        onClicked: root.useFontName("monospace")
                    }
                }
                PluginText {
                    width: parent.width
                    wrapMode: Text.WordWrap
                    textFormat: Text.PlainText
                    text: root.tr("font_now", "In use:") + " " + root.fontName
                }
                PluginText {
                    width: parent.width
                    wrapMode: Text.WordWrap
                    textFormat: Text.PlainText
                    color: root.themed("red")
                    visible: text !== ""
                    text: root.term && root.term.fontFailed ? root.tr("font_bad", "The font file could not be loaded.")
                        : root.term && root.term.fontNotice === "no_ski" ? root.tr("no_ski", "Ski is not installed.")
                        : root.term && root.term.fontNotice === "no_exec" ? root.tr("no_permission", "The Run commands permission is off")
                        : root.fontNotice
                }
                PluginText {
                    width: parent.width
                    wrapMode: Text.WordWrap
                    color: root.themed("red")
                    visible: !root.fixedPitch
                    text: root.tr("uneven_font", "This font has uneven widths, so monospace is used.")
                }

                SettingsRow {
                    width: parent.width
                    searchable: false
                    stackBelowWidth: 0
                    title: root.tr("font_size", "Font size")

                    PluginNumber {
                        settingKey: "fontSize"
                        from: 8
                        to: 24
                        defaultValue: 12
                        onValueChanged: if (value >= from) root.fontSize = value
                    }
                }

                PluginText { text: root.tr("shell", "Shell (changing it restarts the terminal)"); font.bold: true }
                PluginDropdown {
                    id: shellBox
                    width: parent.width
                    z: 2
                    options: root.shells.map(path => path.split("/").pop())
                    onValueChanged: index => {
                        root.plugin.setSetting("shell", root.shells[index]);
                        root.term.shellPath = root.shells[index];
                        root.term.restart();
                    }
                }

                PluginText { text: root.tr("prompt", "Prompt (changing it restarts the shells)"); font.bold: true }
                PluginDropdown {
                    id: promptBox
                    width: parent.width
                    z: 1
                    options: [root.tr("prompt_default", "Shell default"), "Starship", "Oh My Zsh",
                              root.tr("prompt_custom", "Custom")]
                    onValueChanged: index => root.applyPrompt("prompt", "promptMode", root.promptModes[index])
                }

                PluginText {
                    width: parent.width
                    wrapMode: Text.WordWrap
                    color: root.themed("red")
                    visible: text !== ""
                    text: !root.term ? ""
                        : root.term.promptMode === "starship" && !root.tools.starship ? root.tr("no_starship", "starship is not installed.")
                        : root.term.promptMode === "omz" && !(root.tools.zsh && root.tools.omz) ? root.tr("no_omz", "zsh and Oh My Zsh must be installed.")
                        : ""
                }

                Column {
                    width: parent.width
                    spacing: root.s(6)
                    visible: root.term !== null && root.term.promptMode === "omz"

                    PluginText { text: root.tr("omz_theme", "Theme name, then Enter (for example agnoster)") }
                    PluginInput {
                        id: themeInput
                        width: parent.width
                        onAccepted: text => root.applyPrompt("omzTheme", "omzTheme", text.trim())
                    }
                }

                Column {
                    width: parent.width
                    spacing: root.s(6)
                    visible: root.term !== null && root.term.promptMode === "custom"

                    PluginText { text: root.tr("add_part", "Press to add a part, or type below") }
                    Flow {
                        width: parent.width
                        spacing: root.s(6)
                        Repeater {
                            model: ["{user}", "{host}", "{dir}", "{git}", "{time}", "{status}", "{nl}", "❯ ", "$ ",
                                    "{red}", "{green}", "{yellow}", "{blue}", "{magenta}", "{cyan}", "{bold}", "{reset}"]
                            delegate: PluginButton {
                                text: modelData
                                onClicked: { promptInput.text += modelData; root.draft = promptInput.text; }
                            }
                        }
                    }
                    PluginInput {
                        id: promptInput
                        width: parent.width
                        onTextChanged: root.draft = text
                    }
                    PluginText {
                        width: parent.width
                        wrapMode: Text.WrapAnywhere
                        textFormat: Text.PlainText
                        font.family: root.fontName
                        text: root.preview(root.draft)
                    }
                    Row {
                        spacing: root.s(8)
                        PluginButton {
                            text: root.tr("apply", "Apply")
                            onClicked: root.applyPrompt("promptText", "promptText", root.draft)
                        }
                        PluginButton { text: root.tr("clear", "Clear"); onClicked: { promptInput.text = ""; root.draft = ""; } }
                    }
                }

                PluginText {
                    text: root.tr("fps", "Frame rate limit") + ": " + (root.term ? root.term.fps : 20)
                        + " fps  (" + root.tr("fps_now", "now") + " " + (root.term ? root.term.realFps : 0) + ")"
                    font.bold: true
                }
                PluginSlider {
                    id: fpsSlider
                    width: parent.width
                    settingKey: "fps"
                    from: 10
                    to: 120
                    stepSize: 5
                    defaultValue: 20
                    onValueChanged: if (root.term && value >= from) root.term.fps = value
                }

                SettingsRow {
                    width: parent.width
                    searchable: false
                    stackBelowWidth: 0
                    wrapText: true
                    title: root.tr("keep", "Keep text after closing (saved to disk)")

                    PluginSwitch {
                        settingKey: "keep"
                        defaultValue: false
                        onToggled: value => root.term.keepText = value
                    }
                }

                SettingsRow {
                    width: parent.width
                    searchable: false
                    stackBelowWidth: 0
                    wrapText: true
                    title: root.tr("auto_off", "Turn off after 1 minute out of view")

                    PluginSwitch {
                        settingKey: "autoOff"
                        defaultValue: false
                        onToggled: value => root.term.autoOff = value
                    }
                }

                PluginButton {
                    text: root.tr("reset_size", "Reset size to default")
                    onClicked: {
                        root.save("width", 640);
                        root.save("height", 420);
                        root.save("fontSize", 12);
                    }
                }

            }
        }
    }
}
