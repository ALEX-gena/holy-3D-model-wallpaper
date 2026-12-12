import QtCore
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Kirigami.ApplicationWindow {
    id: win

    width: Kirigami.Units.gridUnit * 48
    height: Kirigami.Units.gridUnit * 32
    minimumWidth: Kirigami.Units.gridUnit * 18
    minimumHeight: Kirigami.Units.gridUnit * 20
    title: "3D Model Wallpaper"

    readonly property url file: StandardPaths.writableLocation(StandardPaths.ConfigLocation) + "/holy-wallpaper/settings.json"

    property var s: ({
        view: { x: 0, y: 0, zoom: 1 },
        look: { enabled: true, reach: 0.6, eye_speed: 14, head_speed: 5, eye: [14, 9], head: [22, 12], neck: [8, 4] },
        order: "random",
        fps: 60,
        sleep_after: 120,
        sleep_fps: 5,
        model: "",
        touch: true,
        hold: "",
        fix_camera: false,
        play: { pose: "", n: 0 }
    })
    property var poseNames: []
    property var models: []
    property string currentModel: ""
    readonly property url modelsFile: StandardPaths.writableLocation(StandardPaths.ConfigLocation) + "/holy-wallpaper/models.json"

    function loadModels() {
        var r = new XMLHttpRequest();
        r.open("GET", modelsFile);
        r.onreadystatechange = function () {
            if (r.readyState === XMLHttpRequest.DONE && r.responseText) {
                try {
                    var d = JSON.parse(r.responseText);
                    currentModel = d.current;
                    models = d.models;
                } catch (e) {
                    console.log("models.json: " + e);
                }
            }
        };
        r.send();
    }
    readonly property url posesFile: StandardPaths.writableLocation(StandardPaths.ConfigLocation) + "/holy-wallpaper/poses.json"

    function loadPoses() {
        var r = new XMLHttpRequest();
        r.open("GET", posesFile);
        r.onreadystatechange = function () {
            if (r.readyState === XMLHttpRequest.DONE && r.responseText) {
                try {
                    poseNames = JSON.parse(r.responseText).poses;
                } catch (e) {
                    console.log("poses.json: " + e);
                }
            }
        };
        r.send();
    }

    function play(name) {
        s.play = { pose: name, n: Date.now() };
        touch();
    }

    function merge(dst, src) {
        for (var k in src) {
            if (src[k] !== null && typeof src[k] === "object" && !Array.isArray(src[k]) && dst[k]) {
                merge(dst[k], src[k]);
            } else {
                dst[k] = src[k];
            }
        }
    }

    function load() {
        var r = new XMLHttpRequest();
        r.open("GET", file);
        r.onreadystatechange = function () {
            if (r.readyState === XMLHttpRequest.DONE && r.responseText) {
                try {
                    var d = JSON.parse(r.responseText);
                    var cur = JSON.parse(JSON.stringify(s));
                    merge(cur, d);
                    s = cur;
                } catch (e) {
                    console.log("settings.json: " + e);
                }
            }
        };
        r.send();
    }

    function save() {
        var r = new XMLHttpRequest();
        r.open("PUT", file);
        r.send(JSON.stringify(s, null, 2));
    }

    // the renderer applies the file as soon as it is written, so the changes can be watched live
    Timer {
        id: saver
        interval: 60
        onTriggered: win.save()
    }

    function touch() {
        s = JSON.parse(JSON.stringify(s));
        saver.restart();
    }

    Component.onCompleted: { load(); loadPoses(); }

    component Slide: RowLayout {
        id: row
        property alias from: sl.from
        property alias to: sl.to
        property alias stepSize: sl.stepSize
        property real value
        property int decimals: 2
        property string unit: ""
        signal edited(real v)

        QQC2.Slider {
            id: sl
            Layout.preferredWidth: Kirigami.Units.gridUnit * 14
            Layout.minimumWidth: Kirigami.Units.gridUnit * 6
            Layout.fillWidth: true
            value: row.value
            onMoved: row.edited(value)
        }
        QQC2.Label {
            Layout.preferredWidth: Kirigami.Units.gridUnit * 4
            text: row.value.toFixed(row.decimals) + row.unit
        }
    }

    globalDrawer: Kirigami.GlobalDrawer {
        modal: false
        collapsible: true
        collapsed: win.width < Kirigami.Units.gridUnit * 36
        width: Kirigami.Units.gridUnit * 12
        actions: [
            Kirigami.Action {
                text: "Position and size"
                icon.name: "transform-move"
                onTriggered: win.pageStack.replace(displayPage)
            },
            Kirigami.Action {
                text: "Gaze"
                icon.name: "view-visible"
                onTriggered: win.pageStack.replace(gazePage)
            },
            Kirigami.Action {
                text: "Model"
                icon.name: "user-identity"
                onTriggered: win.pageStack.replace(modelPage)
            },
            Kirigami.Action {
                text: "Poses"
                icon.name: "view-list-icons"
                onTriggered: win.pageStack.replace(posesPage)
            },
            Kirigami.Action {
                text: "Behavior"
                icon.name: "configure"
                onTriggered: win.pageStack.replace(behaviorPage)
            }
        ]
    }

    pageStack.initialPage: displayPage
    pageStack.globalToolBar.style: Kirigami.ApplicationHeaderStyle.None

    Component {
        id: displayPage

        Kirigami.ScrollablePage {
            title: "Position and size"

            Kirigami.FormLayout {
                Slide {
                    Kirigami.FormData.label: "Horizontal:"
                    from: -0.5; to: 0.5; stepSize: 0.005
                    value: win.s.view.x
                    onEdited: v => { win.s.view.x = v; win.touch(); }
                }
                Slide {
                    Kirigami.FormData.label: "Vertical:"
                    from: -0.5; to: 0.5; stepSize: 0.005
                    value: win.s.view.y
                    onEdited: v => { win.s.view.y = v; win.touch(); }
                }
                Slide {
                    Kirigami.FormData.label: "Size:"
                    from: 0.3; to: 2.0; stepSize: 0.01
                    value: win.s.view.zoom
                    onEdited: v => { win.s.view.zoom = v; win.touch(); }
                }
                QQC2.Button {
                    text: "Reset"
                    icon.name: "edit-undo"
                    onClicked: {
                        win.s.view = { x: 0, y: 0, zoom: 1 };
                        win.touch();
                    }
                }
            }
        }
    }

    Component {
        id: gazePage

        Kirigami.ScrollablePage {
            title: "Gaze"

            Kirigami.FormLayout {
                QQC2.Switch {
                    Kirigami.FormData.label: "Follow the pointer:"
                    checked: win.s.look.enabled
                    onToggled: { win.s.look.enabled = checked; win.touch(); }
                }
                Slide {
                    Kirigami.FormData.label: "Reach:"
                    from: 0.2; to: 1.5; stepSize: 0.05
                    value: win.s.look.reach
                    onEdited: v => { win.s.look.reach = v; win.touch(); }
                }

                Kirigami.Separator { Kirigami.FormData.isSection: true; Kirigami.FormData.label: "Limits" }

                Slide {
                    Kirigami.FormData.label: "Eyes, sideways:"
                    from: 0; to: 40; stepSize: 1; decimals: 0; unit: "°"
                    value: win.s.look.eye[0]
                    onEdited: v => { win.s.look.eye[0] = v; win.touch(); }
                }
                Slide {
                    Kirigami.FormData.label: "Eyes, up and down:"
                    from: 0; to: 30; stepSize: 1; decimals: 0; unit: "°"
                    value: win.s.look.eye[1]
                    onEdited: v => { win.s.look.eye[1] = v; win.touch(); }
                }
                Slide {
                    Kirigami.FormData.label: "Head, sideways:"
                    from: 0; to: 70; stepSize: 1; decimals: 0; unit: "°"
                    value: win.s.look.head[0]
                    onEdited: v => { win.s.look.head[0] = v; win.touch(); }
                }
                Slide {
                    Kirigami.FormData.label: "Head, up and down:"
                    from: 0; to: 40; stepSize: 1; decimals: 0; unit: "°"
                    value: win.s.look.head[1]
                    onEdited: v => { win.s.look.head[1] = v; win.touch(); }
                }
                Slide {
                    Kirigami.FormData.label: "Neck, sideways:"
                    from: 0; to: 40; stepSize: 1; decimals: 0; unit: "°"
                    value: win.s.look.neck[0]
                    onEdited: v => { win.s.look.neck[0] = v; win.touch(); }
                }
                Slide {
                    Kirigami.FormData.label: "Neck, up and down:"
                    from: 0; to: 30; stepSize: 1; decimals: 0; unit: "°"
                    value: win.s.look.neck[1]
                    onEdited: v => { win.s.look.neck[1] = v; win.touch(); }
                }

                Kirigami.Separator { Kirigami.FormData.isSection: true; Kirigami.FormData.label: "Speed" }

                Slide {
                    Kirigami.FormData.label: "Eyes:"
                    from: 2; to: 30; stepSize: 1; decimals: 0
                    value: win.s.look.eye_speed
                    onEdited: v => { win.s.look.eye_speed = v; win.touch(); }
                }
                Slide {
                    Kirigami.FormData.label: "Head:"
                    from: 1; to: 15; stepSize: 0.5; decimals: 1
                    value: win.s.look.head_speed
                    onEdited: v => { win.s.look.head_speed = v; win.touch(); }
                }
            }
        }
    }

    Component {
        id: modelPage

        Kirigami.Page {
            id: page
            title: "Model"

            readonly property string applied: win.s.model !== "" ? win.s.model : win.currentModel
            property string picked: applied
            readonly property var current: {
                for (var i = 0; i < win.models.length; i++) {
                    if (win.models[i].path === picked) {
                        return win.models[i];
                    }
                }
                return null;
            }

            Timer {
                interval: 2000
                running: true
                repeat: true
                onTriggered: win.loadModels()
            }

            Component.onCompleted: win.loadModels()

            ColumnLayout {
                anchors.fill: parent
                spacing: Kirigami.Units.largeSpacing

                QQC2.Label {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    opacity: 0.7
                    text: "Models found next to the current one. Changing the model restarts the wallpaper, which takes a few seconds."
                }

                ListView {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    clip: true
                    model: win.models
                    delegate: QQC2.RadioDelegate {
                        width: ListView.view.width
                        text: modelData.name
                        QQC2.ToolTip.text: modelData.path
                        QQC2.ToolTip.visible: hovered
                        QQC2.ToolTip.delay: 600
                        checked: modelData.path === page.picked
                        onClicked: page.picked = modelData.path
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    Layout.alignment: Qt.AlignBottom

                    Item { Layout.fillWidth: true }

                    ColumnLayout {
                        Layout.alignment: Qt.AlignBottom
                        spacing: Kirigami.Units.smallSpacing

                        Rectangle {
                            Layout.preferredWidth: Kirigami.Units.gridUnit * 12
                            Layout.preferredHeight: Kirigami.Units.gridUnit * 15
                            color: "#0d141f"
                            radius: Kirigami.Units.smallSpacing

                            Image {
                                anchors.fill: parent
                                anchors.margins: 2
                                fillMode: Image.PreserveAspectFit
                                source: page.current && page.current.thumb ? "file://" + page.current.thumb : ""
                                cache: false
                            }
                            QQC2.Label {
                                anchors.centerIn: parent
                                visible: !page.current || !page.current.thumb
                                text: page.current ? "Rendering preview..." : "No model selected"
                                opacity: 0.6
                            }
                        }
                        QQC2.Button {
                            Layout.fillWidth: true
                            text: "Use this model"
                            icon.name: "dialog-ok-apply"
                            enabled: page.picked !== "" && page.picked !== page.applied
                            onClicked: { win.s.model = page.picked; win.touch(); }
                        }
                    }
                }
            }
        }
    }

    Component {
        id: posesPage

        Kirigami.ScrollablePage {
            title: "Poses"

            ColumnLayout {
                spacing: Kirigami.Units.largeSpacing

                Flow {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.largeSpacing

                    QQC2.Button {
                        text: "Turn (desktop switch)"
                        icon.name: "object-rotate-right"
                        onClicked: win.play("@spin")
                    }
                    QQC2.Switch {
                        text: "React to the cursor resting on her"
                        checked: win.s.touch
                        onToggled: { win.s.touch = checked; win.touch(); }
                    }
                }

                Flow {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.largeSpacing

                    QQC2.Label {
                        text: "Stay in pose"
                        height: holdBox.height
                        verticalAlignment: Text.AlignVCenter
                    }
                    QQC2.ComboBox {
                        id: holdBox
                        model: ["off"].concat(win.poseNames)
                        currentIndex: Math.max(0, win.poseNames.indexOf(win.s.hold) + 1)
                        onActivated: { win.s.hold = currentIndex > 0 ? currentText : ""; win.touch(); }
                    }
                    QQC2.Switch {
                        text: "Fixed camera"
                        checked: win.s.fix_camera
                        onToggled: { win.s.fix_camera = checked; win.touch(); }
                    }
                }

                QQC2.Label {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: "Press a pose to play it now.\n\nTouch reactions need no click: move the cursor onto her head, hand or shoulder and keep moving it there for a moment (the wallpaper sits behind windows, so it cannot receive clicks). Head: pat, hand: shy, shoulder: ticklish."
                    opacity: 0.7
                }

                Flow {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing

                    Repeater {
                        model: win.poseNames
                        QQC2.Button {
                            text: modelData
                            onClicked: win.play(modelData)
                        }
                    }
                }
            }
        }
    }

    Component {
        id: behaviorPage

        Kirigami.ScrollablePage {
            title: "Behavior"

            Kirigami.FormLayout {
                QQC2.ComboBox {
                    Kirigami.FormData.label: "When a rule lists several poses:"
                    model: ["random", "sequential"]
                    currentIndex: win.s.order === "sequential" ? 1 : 0
                    onActivated: { win.s.order = currentText; win.touch(); }
                }
                Slide {
                    Kirigami.FormData.label: "Frame rate:"
                    from: 10; to: 60; stepSize: 5; decimals: 0; unit: " fps"
                    value: win.s.fps
                    onEdited: v => { win.s.fps = Math.round(v); win.touch(); }
                }
                Slide {
                    Kirigami.FormData.label: "Slow down after no input for:"
                    from: 30; to: 600; stepSize: 10; decimals: 0; unit: " s"
                    value: win.s.sleep_after
                    onEdited: v => { win.s.sleep_after = Math.round(v); win.touch(); }
                }
                Slide {
                    Kirigami.FormData.label: "Frame rate after that:"
                    from: 1; to: 30; stepSize: 1; decimals: 0; unit: " fps"
                    value: win.s.sleep_fps
                    onEdited: v => { win.s.sleep_fps = Math.round(v); win.touch(); }
                }
                QQC2.Label {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    opacity: 0.7
                    text: "Drawing stops while windows cover her completely. Terminals listed under see_through in config.toml are treated as transparent."
                }
            }
        }
    }
}
