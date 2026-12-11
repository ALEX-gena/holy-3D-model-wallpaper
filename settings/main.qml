import QtCore
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Kirigami.ApplicationWindow {
    id: win

    width: Kirigami.Units.gridUnit * 48
    height: Kirigami.Units.gridUnit * 32
    title: "3D Model Wallpaper"

    readonly property url file: StandardPaths.writableLocation(StandardPaths.ConfigLocation) + "/holy-wallpaper/settings.json"

    property var s: ({
        view: { x: 0, y: 0, zoom: 1 },
        look: { enabled: true, reach: 0.6, eye_speed: 14, head_speed: 5, eye: [14, 9], head: [22, 12], neck: [8, 4] },
        order: "random",
        idle_fps: 10
    })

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

    Component.onCompleted: load()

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
        collapsible: false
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
                    Kirigami.FormData.label: "Frame rate while idle:"
                    from: 1; to: 30; stepSize: 1; decimals: 0; unit: " fps"
                    value: win.s.idle_fps
                    onEdited: v => { win.s.idle_fps = Math.round(v); win.touch(); }
                }
            }
        }
    }
}
